use crate::shell::floating::{window_size, Shown};
use crate::{configure_surface, gfx, pick_alpha_mode, pick_color_space, pick_surface_format, shell, ui, window_icon};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId, WindowLevel};

const LOOK: Duration = Duration::from_millis(100);
const FRAME: Duration = Duration::from_millis(16);
const CALM_FRAME: Duration = Duration::from_millis(28);
const SETTLE: Duration = Duration::from_millis(700);
const EDGE: f64 = 24.0;

pub(crate) struct FloatWindow {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scene: gfx::Scene,
    ui: ui::Ui,
    shown: Option<Shown>,
    dirty: bool,
    last: Instant,
    moved: Option<Instant>,
    tall: bool,
}

fn on_a_screen(event_loop: &ActiveEventLoop, spot: (f64, f64)) -> bool {
    event_loop.available_monitors().any(|m| {
        let (at, size) = (m.position(), m.size());
        let inside = |v: f64, from: i32, long: u32| v >= from as f64 - EDGE && v < from as f64 + long as f64 - EDGE;
        inside(spot.0, at.x, size.width) && inside(spot.1, at.y, size.height)
    })
}

fn corner(event_loop: &ActiveEventLoop, (wide, high): (f32, f32)) -> Option<(f64, f64)> {
    let screen = event_loop.primary_monitor()?;
    let (at, size, scale) = (screen.position(), screen.size(), screen.scale_factor());
    let x = at.x as f64 + size.width as f64 - (wide as f64 + EDGE) * scale;
    let y = at.y as f64 + size.height as f64 - (high as f64 + EDGE * 3.0) * scale;
    Some((x, y))
}

impl FloatWindow {
    pub fn open(event_loop: &ActiveEventLoop, gpu: &gfx::Gpu, spot: Option<(f64, f64)>, tall: bool) -> Result<Self, String> {
        let (wide, high) = window_size(tall);
        let size = LogicalSize::new(wide, high);
        let mut looks = Window::default_attributes()
            .with_title("Vinyl")
            .with_inner_size(size)
            .with_resizable(false)
            .with_decorations(false)
            .with_active(false)
            .with_window_icon(window_icon())
            .with_window_level(WindowLevel::AlwaysOnTop);
        if let Some((x, y)) = spot.filter(|spot| on_a_screen(event_loop, *spot)).or_else(|| corner(event_loop, (wide, high))) {
            looks = looks.with_position(PhysicalPosition::new(x, y));
        }
        #[cfg(windows)]
        let looks = {
            use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
            looks.with_skip_taskbar(true).with_undecorated_shadow(true).with_corner_preference(CornerPreference::Round)
        };
        let window = Arc::new(event_loop.create_window(looks).map_err(|e| e.to_string())?);
        let surface = gpu.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = pick_surface_format(&caps).ok_or("This window can't be drawn into.")?;
        let inner = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: pick_color_space(&caps, format),
            width: inner.width.max(1),
            height: inner.height.max(1),
            present_mode: wgpu::PresentMode::AutoNoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: pick_alpha_mode(&caps),
            view_formats: vec![],
        };
        configure_surface(&surface, &gpu.device, &config);
        Ok(Self { window, surface, config, scene: gfx::Scene::new(), ui: ui::Ui::new(), shown: None, dirty: true, last: Instant::now(), moved: None, tall })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn event(&mut self, event: WindowEvent, gpu: &gfx::Gpu) -> bool {
        let scale = self.window.scale_factor();
        match event {
            WindowEvent::CloseRequested => return false,
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                (self.config.width, self.config.height) = (size.width, size.height);
                configure_surface(&self.surface, &gpu.device, &self.config);
            }
            WindowEvent::Moved(_) => self.moved = Some(Instant::now()),
            WindowEvent::CursorMoved { position, .. } => self.ui.input.moved((position.x / scale) as f32, (position.y / scale) as f32),
            WindowEvent::CursorLeft { .. } => self.ui.input.left(),
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy, direct, _) = crate::map_scroll_delta(delta, scale, cfg!(target_os = "linux"));
                self.ui.input.scrolled(dx, dy, direct);
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let down = state == ElementState::Pressed;
                let on_button = self.ui.input.pointer.is_some_and(|(x, y)| self.ui.over_interactive_at(x, y));
                if down && !on_button {
                    let _ = self.window.drag_window();
                } else {
                    self.ui.pointer_button(down);
                }
            }
            WindowEvent::RedrawRequested | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(_) => {}
            _ => return true,
        }
        self.dirty = true;
        true
    }

    pub fn tick(&mut self, now: Instant, time: f32, gpu: &gfx::Gpu, renderer: &mut gfx::Renderer, text: &mut gfx::TextSystem, shell: &mut shell::Shell) -> Option<Instant> {
        if self.moved.is_some_and(|at| now.saturating_duration_since(at) >= SETTLE) {
            self.moved = None;
            if let Ok(at) = self.window.outer_position() {
                shell.keep_floating_spot(at.x, at.y);
            }
        }
        if self.tall != shell.floating_tall() {
            self.tall = shell.floating_tall();
            self.resize();
        }
        shell.prepare_floating();
        let shown = shell.floating_shown();
        if self.shown.as_ref() != Some(&shown) {
            self.shown = Some(shown);
            self.dirty = true;
        }
        self.dirty |= shell.picture_landed();
        let pace = if self.ui.input.pointer.is_some() || self.tall { FRAME } else { CALM_FRAME };
        if self.dirty && now.saturating_duration_since(self.last) >= pace {
            self.dirty = self.draw(now, time, gpu, renderer, text, shell);
        }
        if self.dirty {
            return Some(self.last + pace);
        }
        let settle = self.moved.map(|at| at + SETTLE);
        let look = shell.playing().then(|| now + LOOK);
        settle.into_iter().chain(look).min()
    }

    fn resize(&mut self) {
        let (wide, high) = window_size(self.tall);
        let (scale, before) = (self.window.scale_factor(), self.window.outer_size());
        let grown = (high as f64 * scale) as i32 - before.height as i32;
        if let (Some(screen), Ok(at)) = (self.window.current_monitor(), self.window.outer_position()) {
            let (top, tall) = (screen.position().y, screen.size().height as i32);
            let low = at.y + before.height as i32 / 2 > top + tall / 2;
            let y = if low { (at.y - grown).max(top) } else { at.y };
            self.window.set_outer_position(PhysicalPosition::new(at.x, y));
        }
        let _ = self.window.request_inner_size(LogicalSize::new(wide, high));
        self.dirty = true;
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
            _ => return false,
        };
        let scale = self.window.scale_factor() as f32;
        let (width, height) = (self.config.width, self.config.height);
        let (w, h) = (width as f32 / scale, height as f32 / scale);
        shell.pump(gpu, renderer);
        self.scene.begin(w, h, scale);
        self.ui.begin(time, dt);
        shell.draw_floating(&mut self.ui, &mut self.scene, text, w, h);
        let moving = self.ui.end();
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        renderer.render(gpu, &mut self.scene, text, width, height, Some((&view, self.config.format, self.config.color_space)));
        drop(view);
        self.window.pre_present_notify();
        gpu.queue.present(frame);
        moving
    }
}
