use crate::rhythm::Rhythm;
use crate::{configure_surface, gfx, pick_alpha_mode, pick_color_space, pick_surface_format, shell, ui};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, BOOL};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MapWindowPoints, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetCursorPos, GetMessageW, GetParent, GetWindowLongPtrW, IsWindow, PostThreadMessageW, SendMessageTimeoutW, SetLayeredWindowAttributes, SetParent, SetPropW, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, SystemParametersInfoW, UnhookWindowsHookEx, WindowFromPoint, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_MOUSEWHEEL, WM_QUIT,
    GWL_EXSTYLE, GWL_STYLE, HWND_TOP, LWA_ALPHA, SMTO_NORMAL, SPI_SETDESKWALLPAPER, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

const FRAME: Duration = Duration::from_millis(33);
const SAVING: Duration = Duration::from_millis(50);
const SHARE: f64 = 0.9;
const REST: Duration = Duration::from_millis(120);
const LOOK: Duration = Duration::from_millis(300);
const PLACE: Duration = Duration::from_secs(3);

static ROLLED: AtomicI32 = AtomicI32::new(0);

struct Wheel {
    thread: u32,
}

unsafe extern "system" fn heard(code: i32, kind: WPARAM, news: LPARAM) -> LRESULT {
    if code >= 0 && kind.0 as u32 == WM_MOUSEWHEEL {
        let turn = (unsafe { &*(news.0 as *const MSLLHOOKSTRUCT) }.mouseData >> 16) as i16;
        ROLLED.fetch_add(i32::from(turn), Ordering::Relaxed);
    }
    unsafe { CallNextHookEx(None, code, kind, news) }
}

impl Wheel {
    fn listen() -> Self {
        ROLLED.store(0, Ordering::Relaxed);
        let (tell, told) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("vinyl-wheel".into())
            .spawn(move || unsafe {
                let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(heard), GetModuleHandleW(None).ok().map(Into::into), 0);
                let _ = tell.send(hook.is_ok().then(|| GetCurrentThreadId()));
                let Ok(hook) = hook else { return };
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
                let _ = UnhookWindowsHookEx(hook);
            });
        Self { thread: told.recv().ok().flatten().unwrap_or(0) }
    }
}

impl Drop for Wheel {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

pub(crate) struct DeskWindow {
    window: Arc<Window>,
    hwnd: HWND,
    parent: HWND,
    raised: bool,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scene: gfx::Scene,
    ui: ui::Ui,
    screen: RECT,
    bar: i32,
    seen: bool,
    shown: bool,
    saving: bool,
    held: bool,
    wheel: Option<Wheel>,
    moving: bool,
    song: Option<shell::floating::Shown>,
    looked: Option<Instant>,
    placed: Instant,
    last: Instant,
    due: Instant,
    rhythm: Rhythm,
}

fn screen() -> Option<(RECT, i32)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then(|| (info.rcMonitor, (info.rcMonitor.bottom - info.rcWork.bottom).max(0)))
}

unsafe extern "system" fn find_icons(top: HWND, found: LPARAM) -> BOOL {
    if unsafe { FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None) }.is_ok() {
        unsafe { *(found.0 as *mut HWND) = top };
        return false.into();
    }
    true.into()
}

fn desktop() -> Option<(HWND, Option<HWND>)> {
    unsafe {
        let manager = FindWindowW(w!("Progman"), None).ok()?;
        SendMessageTimeoutW(manager, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        if GetWindowLongPtrW(manager, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 {
            let icons = FindWindowExW(Some(manager), None, w!("SHELLDLL_DefView"), None).ok()?;
            return Some((manager, Some(icons)));
        }
        let mut top = HWND::default();
        let _ = EnumWindows(Some(find_icons), LPARAM(&raw mut top as isize));
        let behind = FindWindowExW(None, Some(top).filter(|t| !t.is_invalid()), w!("WorkerW"), None).ok();
        Some((behind.unwrap_or(manager), None))
    }
}

fn on_desktop(point: POINT, mine: HWND) -> bool {
    let under = unsafe { WindowFromPoint(point) };
    if under.is_invalid() {
        return false;
    }
    let mut name = [0u16; 40];
    let long = unsafe { GetClassNameW(under, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..long]);
    under == mine || matches!(name.as_str(), "SysListView32" | "SHELLDLL_DefView" | "Progman" | "WorkerW")
}

fn on_battery() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.ACLineStatus == 0
}

impl DeskWindow {
    pub fn open(event_loop: &ActiveEventLoop, gpu: &gfx::Gpu) -> Result<Self, String> {
        use winit::platform::windows::WindowAttributesExtWindows;
        let (area, bar) = screen().ok_or("There's no screen to draw on.")?;
        let (parent, icons) = desktop().ok_or("The desktop couldn't be found.")?;
        let looks = Window::default_attributes()
            .with_title("Vinyl")
            .with_visible(false)
            .with_active(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_inner_size(PhysicalSize::new((area.right - area.left) as u32, (area.bottom - area.top) as u32))
            .with_skip_taskbar(true);
        let window = Arc::new(event_loop.create_window(looks).map_err(|e| e.to_string())?);
        let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else { return Err("This window has no handle.".into()) };
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        unsafe {
            let _ = SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            SetWindowLongPtrW(hwnd, GWL_STYLE, WS_CHILD.0 as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize);
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA).map_err(|e| e.message())?;
            SetParent(hwnd, Some(parent)).map_err(|e| e.message())?;
        }
        let surface = gpu.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = pick_surface_format(&caps).ok_or("This window can't be drawn into.")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: pick_color_space(&caps, format),
            width: (area.right - area.left).max(1) as u32,
            height: (area.bottom - area.top).max(1) as u32,
            present_mode: wgpu::PresentMode::AutoNoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: pick_alpha_mode(&caps),
            view_formats: vec![],
        };
        configure_surface(&surface, &gpu.device, &config);
        let now = Instant::now();
        let mut desk = Self { window, hwnd, parent, raised: icons.is_some(), surface, config, scene: gfx::Scene::new(), ui: ui::Ui::new(), screen: area, bar, seen: true, shown: false, saving: false, held: false, wheel: None, moving: true, song: None, looked: None, placed: now, last: now, due: now, rhythm: Rhythm::new(SHARE) };
        desk.place();
        Ok(desk)
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn lost(&self) -> bool {
        unsafe { !IsWindow(Some(self.hwnd)).as_bool() || !IsWindow(Some(self.parent)).as_bool() || GetParent(self.hwnd).ok() != Some(self.parent) }
    }

    fn place(&mut self) {
        let mut corner = [POINT { x: self.screen.left, y: self.screen.top }];
        let (wide, tall) = (self.screen.right - self.screen.left, self.screen.bottom - self.screen.top);
        unsafe {
            MapWindowPoints(None, Some(self.parent), &mut corner);
            let icons = FindWindowExW(Some(self.parent), None, w!("SHELLDLL_DefView"), None).ok().filter(|_| self.raised);
            let _ = SetWindowPos(self.hwnd, Some(icons.unwrap_or(HWND_TOP)), corner[0].x, corner[0].y, wide, tall, SWP_NOACTIVATE | SWP_FRAMECHANGED);
            if self.raised {
                if let Ok(paper) = FindWindowExW(Some(self.parent), None, w!("WorkerW"), None) {
                    let _ = SetWindowPos(paper, Some(self.hwnd), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
                }
            }
        }
    }

    fn look(&mut self, now: Instant, gpu: &gfx::Gpu) {
        if self.looked.is_some_and(|at| now.saturating_duration_since(at) < LOOK) {
            return;
        }
        self.looked = Some(now);
        self.saving = on_battery();
        self.rhythm.listen();
        if now.saturating_duration_since(self.placed) > PLACE {
            self.placed = now;
            if let Some((area, bar)) = screen() {
                self.bar = bar;
                if area != self.screen {
                    self.screen = area;
                    self.config.width = (area.right - area.left).max(1) as u32;
                    self.config.height = (area.bottom - area.top).max(1) as u32;
                    configure_surface(&self.surface, &gpu.device, &self.config);
                }
            }
            self.place();
        }
        let area = self.screen;
        let (wide, tall) = (area.right - area.left, area.bottom - area.top);
        self.seen = (0..8).any(|x| (0..6).any(|y| on_desktop(POINT { x: area.left + wide * (2 * x + 1) / 16, y: area.top + tall * (2 * y + 1) / 12 }, self.hwnd)));
    }

    fn feel(&mut self) -> bool {
        let mut at = POINT::default();
        let inside = |p: &POINT| p.x >= self.screen.left && p.x < self.screen.right && p.y >= self.screen.top && p.y < self.screen.bottom;
        let here = unsafe { GetCursorPos(&mut at) }.is_ok() && inside(&at) && on_desktop(at, self.hwnd);
        let down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000 != 0;
        let scale = self.window.scale_factor();
        let spot = here.then(|| (((at.x - self.screen.left) as f64 / scale) as f32, ((at.y - self.screen.top) as f64 / scale) as f32));
        let moved = spot != self.ui.input.pointer;
        match spot {
            Some((x, y)) => self.ui.input.moved(x, y),
            None if !self.held => self.ui.input.left(),
            None => {}
        }
        let hold = down && (self.held || here);
        let turned = hold != self.held;
        if turned {
            self.held = hold;
            self.ui.pointer_button(hold);
        }
        if here && self.wheel.is_none() {
            self.wheel = Some(Wheel::listen());
        } else if !here {
            self.wheel = None;
        }
        let rolled = if here { ROLLED.swap(0, Ordering::Relaxed) } else { 0 };
        let zooming = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } as u16 & 0x8000 != 0;
        if rolled != 0 && !zooming {
            self.ui.input.scrolled(0.0, -rolled as f32 * 0.4, false);
        }
        moved || turned || rolled != 0
    }

    pub fn tick(&mut self, now: Instant, time: f32, beside: Duration, gpu: &gfx::Gpu, renderer: &mut gfx::Renderer, text: &mut gfx::TextSystem, shell: &mut shell::Shell) -> Instant {
        self.look(now, gpu);
        let wanted = shell.has_desk_song();
        if wanted != self.shown {
            self.shown = wanted;
            let _ = unsafe { ShowWindow(self.hwnd, if wanted { SW_SHOWNA } else { SW_HIDE }) };
        }
        shell.prepare_desk(self.seen && wanted);
        if !self.seen || !wanted {
            self.wheel = None;
            return now + LOOK;
        }
        let touched = self.feel();
        let song = shell.floating_shown();
        let fresh = self.song.as_ref() != Some(&song);
        self.song = Some(song);
        self.moving |= touched || fresh || shell.picture_landed();
        self.rhythm.calm = shell.calm_ambience() && !touched && !self.held;
        if touched || self.held {
            self.due = self.due.min(self.rhythm.next(self.last));
        }
        if !self.moving {
            return now + if self.ui.input.pointer.is_some() { FRAME } else { REST };
        }
        if now >= self.due {
            self.moving = self.draw(now, time, gpu, renderer, text, shell);
            self.rhythm.spent(now.elapsed() + beside);
            let calm = self.saving && !touched && !self.held;
            self.due = if calm { now + SAVING } else { self.rhythm.next(now) };
        }
        self.due
    }

    fn draw(&mut self, now: Instant, time: f32, gpu: &gfx::Gpu, renderer: &mut gfx::Renderer, text: &mut gfx::TextSystem, shell: &mut shell::Shell) -> bool {
        let dt = now.saturating_duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                configure_surface(&self.surface, &gpu.device, &self.config);
                return true;
            }
            _ => return true,
        };
        let scale = self.window.scale_factor() as f32;
        let (width, height) = (self.config.width, self.config.height);
        let size = (width as f32 / scale, height as f32 / scale);
        shell.pump(gpu, renderer);
        self.scene.begin(size.0, size.1, scale);
        self.ui.begin(time, dt);
        shell.draw_desk(&mut self.ui, &mut self.scene, text, size, self.bar as f32 / scale);
        let moving = self.ui.end();
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        renderer.render(gpu, &mut self.scene, text, width, height, Some((&view, self.config.format, self.config.color_space)));
        drop(view);
        gpu.queue.present(frame);
        moving
    }
}

pub(crate) struct Trial<'a> {
    pub gpu: &'a gfx::Gpu,
    pub renderer: &'a mut gfx::Renderer,
    pub text: &'a mut gfx::TextSystem,
    pub shell: &'a mut shell::Shell,
    pub begun: Instant,
    pub until: Instant,
    pub desk: Option<DeskWindow>,
    pub drawn: u32,
    pub late: u32,
}

impl winit::application::ApplicationHandler for Trial<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        match DeskWindow::open(event_loop, self.gpu) {
            Ok(desk) => {
                println!("desk {:?} in {:?}, raised {}", desk.hwnd, desk.parent, desk.raised);
                self.desk = Some(desk);
            }
            Err(why) => println!("desk failed: {why}"),
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: winit::event::WindowEvent) {}

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let Some(desk) = self.desk.as_mut().filter(|d| now < self.until && !d.lost()) else {
            let seen = self.desk.as_ref().map(|d| (d.seen, d.shown, d.lost()));
            println!("desk drew {} frames in {:.1}s, {:.1} fps at the end, (seen, shown, lost) {seen:?}", self.drawn, self.begun.elapsed().as_secs_f32(), self.late as f32 / 5.0);
            self.desk = None;
            event_loop.exit();
            return;
        };
        let before = desk.last;
        let next = desk.tick(now, self.begun.elapsed().as_secs_f32(), Duration::ZERO, self.gpu, self.renderer, self.text, self.shell);
        self.drawn += u32::from(desk.last != before);
        self.late += u32::from(desk.last != before && self.until - now < Duration::from_secs(5));
        event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(next));
    }
}

impl Drop for DeskWindow {
    fn drop(&mut self) {
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        if !self.raised {
            let _ = unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_wheel_is_heard_and_its_turns_add_up() {
        ROLLED.store(0, Ordering::Relaxed);
        for (kind, turn) in [(WM_MOUSEWHEEL, -120i16), (WM_MOUSEWHEEL, -30), (0x0200, 500), (WM_MOUSEWHEEL, 120)] {
            let news = MSLLHOOKSTRUCT { mouseData: u32::from(turn as u16) << 16, ..Default::default() };
            unsafe { heard(0, WPARAM(kind as usize), LPARAM(&raw const news as isize)) };
        }
        assert_eq!(ROLLED.load(Ordering::Relaxed), -30);
    }

    #[test]
    #[ignore]
    fn listening_starts_and_ends_at_once() {
        let begun = Instant::now();
        let wheel = Wheel::listen();
        assert!(wheel.thread != 0 && begun.elapsed() < Duration::from_millis(200));
    }
}
