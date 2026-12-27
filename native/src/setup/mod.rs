mod screen;
mod steps;

use crate::{configure_surface, gfx, pick_alpha_mode, pick_color_space, pick_surface_format, thumb_bar, ui, window_hwnd, window_icon};
use screen::{Job, Screen, Stage, Wish, HIGH, WIDE};
use std::sync::Arc;
use std::time::{Duration, Instant};
use steps::Places;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

pub(crate) const INSTALL: &str = "--setup";
pub(crate) const REMOVE: &str = "--uninstall";
const QUIET: &str = "--quiet";
const PICTURE: &str = "--setup-shot";
const FRAME: Duration = Duration::from_millis(15);

pub(crate) use steps::{answer_discord, keep_listed};

pub(crate) fn run(args: &[String]) -> bool {
    let has = |name: &str| args.iter().any(|a| a == name);
    let job = if has(REMOVE) { Job::Remove } else { Job::Install };
    if let Some(at) = args.iter().position(|a| a == PICTURE) {
        let word = |k: usize| args.get(at + k).map(String::as_str).unwrap_or_default();
        if let Err(why) = picture(word(1), word(2), job) {
            eprintln!("{why}");
        }
        return true;
    }
    if !has(REMOVE) && !has(INSTALL) {
        return false;
    }
    let quiet = has(QUIET);
    if job == Job::Remove && steps::step_aside(quiet) {
        return true;
    }
    let ended = if quiet { silently(job) } else { open(job) };
    if let Err(why) = &ended {
        if quiet {
            eprintln!("{why}");
        } else {
            crate::diag::fatal(why);
        }
    }
    if job == Job::Remove {
        steps::sweep_up();
    }
    if quiet && ended.is_err() {
        std::process::exit(1);
    }
    true
}

fn silently(job: Job) -> Result<(), String> {
    let plan = screen(job)?;
    match job {
        Job::Install => steps::install(&plan.places, &plan.source, plan.desktop, |_| {}),
        Job::Remove => steps::remove(&plan.places, false, |_| {}),
    }
}

fn screen(job: Job) -> Result<Screen, String> {
    let places = Places::find().ok_or("Windows didn't say where programs go.")?;
    let source = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(Screen::new(job, places, source))
}

fn open(job: Job) -> Result<(), String> {
    let events = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App { screen: screen(job)?, view: None, failed: None };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    app.failed.map_or(Ok(()), Err)
}

struct View {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: gfx::Gpu,
    renderer: gfx::Renderer,
    text: gfx::TextSystem,
    scene: gfx::Scene,
    ui: ui::Ui,
    began: Instant,
    last: Instant,
}

struct App {
    screen: Screen,
    view: Option<View>,
    failed: Option<String>,
}

impl View {
    fn open(events: &ActiveEventLoop, job: Job) -> Result<Self, String> {
        use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
        let title = crate::i18n::tr_str(if job == Job::Install { "Install Vinyl" } else { "Remove Vinyl" });
        let mut looks = Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(WIDE, HIGH))
            .with_visible(false)
            .with_resizable(false)
            .with_decorations(false)
            .with_window_icon(window_icon())
            .with_taskbar_icon(window_icon())
            .with_undecorated_shadow(true)
            .with_corner_preference(CornerPreference::Round);
        if let Some(desk) = events.primary_monitor() {
            let (at, size, scale) = (desk.position(), desk.size(), desk.scale_factor());
            let middle = |from: i32, long: u32, wide: f32| from as f64 + (long as f64 - wide as f64 * scale) / 2.0;
            looks = looks.with_position(PhysicalPosition::new(middle(at.x, size.width, WIDE), middle(at.y, size.height, HIGH).max(at.y as f64)));
        }
        let window = Arc::new(events.create_window(looks).map_err(|e| e.to_string())?);
        if let Some(hwnd) = window_hwnd(&window) {
            let with = if job == Job::Install { INSTALL } else { REMOVE };
            thumb_bar::introduce_as(hwnd, with, title, "Eduardo2506.Vinyl.Setup");
        }
        let (gpu, surface) = gfx::Gpu::open_window(window.clone(), &gfx::GpuPrefs::default(), Arc::new(|_: &str| {}))?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = pick_surface_format(&caps).ok_or("This window can't be drawn into.")?;
        let inner = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: pick_color_space(&caps, format),
            width: inner.width.max(1),
            height: inner.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: pick_alpha_mode(&caps),
            view_formats: vec![],
        };
        configure_surface(&surface, &gpu.device, &config);
        let text = gfx::TextSystem::new_fast(Arc::new(|| {}));
        let renderer = gfx::Renderer::new(&gpu, &text);
        let now = Instant::now();
        Ok(Self { window, surface, config, gpu, renderer, text, scene: gfx::Scene::new(), ui: ui::Ui::new(), began: now, last: now })
    }

    fn draw(&mut self, screen: &mut Screen) -> Option<Wish> {
        let now = Instant::now();
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                configure_surface(&self.surface, &self.gpu.device, &self.config);
                return None;
            }
            _ => return None,
        };
        let dt = now.saturating_duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.text.poll_fonts();
        let (width, height) = (self.config.width, self.config.height);
        let scale = width as f32 / WIDE;
        self.scene.begin(WIDE, height as f32 / scale, scale);
        self.ui.begin(self.began.elapsed().as_secs_f32(), dt);
        let wish = screen.draw(&mut self.ui, &mut self.scene, &mut self.text);
        self.ui.end();
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer.render(&self.gpu, &mut self.scene, &mut self.text, width, height, Some((&view, self.config.format, self.config.color_space)));
        drop(view);
        self.window.pre_present_notify();
        self.gpu.queue.present(frame);
        wish
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_some() {
            return;
        }
        match View::open(events, self.screen.job) {
            Ok(mut view) => {
                view.draw(&mut self.screen);
                view.window.set_visible(true);
                self.view = Some(view);
            }
            Err(why) => {
                self.failed = Some(why);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.view else { return };
        match event {
            WindowEvent::CloseRequested if self.screen.stage != Stage::Working => events.exit(),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                (view.config.width, view.config.height) = (size.width, size.height);
                configure_surface(&view.surface, &view.gpu.device, &view.config);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = view.config.width as f64 / WIDE as f64;
                view.ui.input.moved((position.x / scale) as f32, (position.y / scale) as f32);
            }
            WindowEvent::CursorLeft { .. } => view.ui.input.left(),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let down = state == ElementState::Pressed;
                let on_button = view.ui.input.pointer.is_some_and(|(x, y)| view.ui.over_interactive_at(x, y));
                if down && !on_button {
                    let _ = view.window.drag_window();
                } else {
                    view.ui.pointer_button(down);
                }
            }
            WindowEvent::RedrawRequested => match view.draw(&mut self.screen) {
                Some(Wish::Close) => events.exit(),
                Some(Wish::Open) => {
                    let _ = std::process::Command::new(self.screen.places.exe()).current_dir(&self.screen.places.folder).spawn();
                    events.exit();
                }
                None => {}
            },
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(view) = &self.view else { return };
        view.window.request_redraw();
        events.set_control_flow(ControlFlow::WaitUntil(Instant::now() + FRAME));
    }
}

fn picture(path: &str, stage: &str, job: Job) -> Result<(), String> {
    let mut screen = screen(job)?;
    match stage {
        "new" => (screen.had, screen.desktop) = (None, true),
        "old" => screen.had = Some("1.0.0".into()),
        "erase" => screen.erase = true,
        "working" => (screen.stage, screen.shown) = (Stage::Working, 0.62),
        "done" => screen.stage = Stage::Done,
        "failed" => screen.stage = Stage::Failed("Acceso denegado. (os error 5)".into()),
        _ => {}
    }
    let gpu = gfx::Gpu::open_headless(&gfx::GpuPrefs::default())?;
    let mut text = gfx::TextSystem::new();
    let mut renderer = gfx::Renderer::new(&gpu, &text);
    let (mut scene, mut ui) = (gfx::Scene::new(), ui::Ui::new());
    let scale = 1.5;
    let (width, height) = ((WIDE * scale) as u32, (HIGH * scale) as u32);
    for k in 0..90 {
        scene.begin(WIDE, HIGH, scale);
        ui.begin(k as f32 / 60.0, 1.0 / 60.0);
        screen.draw(&mut ui, &mut scene, &mut text);
        ui.end();
        renderer.render(&gpu, &mut scene, &mut text, width, height, None);
    }
    let (width, height, rgba) = renderer.read_pixels(&gpu).ok_or("no picture")?;
    image::save_buffer(path, &rgba, width, height, image::ColorType::Rgba8).map_err(|e| e.to_string())
}
