use std::{sync::Arc, time::Instant};

use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

use crate::{gpu::Gpu, sprite::SpriteRenderer, ui::UiLayer, Assets, Input, SpriteBatch};

/// A game implements this trait; the engine calls it from the game loop.
pub trait Game {
    /// Called once, after the GPU is ready. Load textures here.
    fn start(&mut self, assets: &mut Assets);
    fn update(&mut self, delta_seconds: f32, input: &Input);
    /// Queue this frame's sprites.
    fn render(&mut self, batch: &mut SpriteBatch, assets: &mut Assets);
    /// Optional panels drawn over the scene. `viewport` is the window size in pixels.
    fn ui(&mut self, _ui: &mut egui::Ui, _viewport: glam::Vec2) {}
}

/// Opens a window and runs the game until the window is closed or Esc is pressed.
pub fn run(title: &str, game: impl Game) -> Result<(), winit::error::EventLoopError> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        title: title.to_owned(),
        game,
        state: None,
        input: Input::default(),
        batch: SpriteBatch::default(),
        last: Instant::now(),
        stats_since: Instant::now(),
        frames: 0,
    };
    event_loop.run_app(&mut app)
}

struct App<G: Game> {
    title: String,
    game: G,
    state: Option<State>,
    input: Input,
    batch: SpriteBatch,
    last: Instant,
    stats_since: Instant,
    frames: u32,
}

/// Everything that needs a GPU, created once the window exists.
struct State {
    gpu: Gpu,
    assets: Assets,
    sprites: SpriteRenderer,
    ui: UiLayer,
}

impl<G: Game> App<G> {
    fn draw(&mut self) {
        let Some(State { gpu, assets, sprites, ui }) = &mut self.state else { return };

        let now = Instant::now();
        // Cap the step so a stall does not teleport objects.
        self.game.update((now - self.last).as_secs_f32().min(0.1), &self.input);
        self.last = now;

        self.batch.clear();
        self.input.end_update();
        self.game.render(&mut self.batch, assets);
        let viewport = glam::vec2(gpu.config.width as f32, gpu.config.height as f32);
        sprites.prepare(&gpu.device, &gpu.queue, &self.batch, viewport);

        use wgpu::CurrentSurfaceTexture as Current;
        let texture = match gpu.surface.get_current_texture() {
            Current::Success(texture) | Current::Suboptimal(texture) => texture,
            Current::Outdated | Current::Lost => return gpu.reconfigure(),
            _ => return, // try again next frame
        };
        let view = texture.texture.create_view(&Default::default());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.007, g: 0.008, b: 0.011, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            sprites.render(&mut pass, &self.batch, assets);
        }
        ui.draw(
            &gpu.window,
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &view,
            [gpu.config.width, gpu.config.height],
            |root| self.game.ui(root, viewport),
        );
        gpu.queue.submit([encoder.finish()]);
        gpu.window.pre_present_notify();
        gpu.queue.present(texture);

        self.frames += 1;
        let elapsed = self.stats_since.elapsed().as_secs_f32();
        if elapsed >= 1.0 {
            let stats = format!(
                "{:.0} FPS | {} sprites | {} draw calls",
                self.frames as f32 / elapsed,
                self.batch.sprite_count(),
                self.batch.draw_calls()
            );
            log::info!("{stats}");
            gpu.window.set_title(&format!("{} | {stats}", self.title));
            self.frames = 0;
            self.stats_since = Instant::now();
        }
    }
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes).expect("could not create a window"));
        let gpu = Gpu::new(event_loop, window);
        let mut assets = Assets::new(&gpu.device, &gpu.queue);
        let sprites = SpriteRenderer::new(&gpu.device, gpu.config.format, &assets);
        self.game.start(&mut assets);
        self.last = Instant::now();
        self.stats_since = Instant::now();
        let ui = UiLayer::new(&gpu.window, &gpu.device, gpu.config.format);
        self.state = Some(State { gpu, assets, sprites, ui });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let mut typing = false;
        if let Some(state) = &mut self.state {
            state.ui.on_window_event(&state.gpu.window, &event);
            typing = state.ui.context.egui_wants_keyboard_input();
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    let down = event.state == ElementState::Pressed;
                    if key == KeyCode::Escape && down && !typing {
                        event_loop.exit();
                    }
                    // Keys typed into a text box do not reach the game.
                    self.input.set(key, down && !typing);
                }
            }
            // Releases are not delivered to an unfocused window.
            WindowEvent::Focused(false) => self.input.clear(),
            WindowEvent::Resized(size) => {
                if let Some(state) = &mut self.state {
                    state.gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = &self.state {
            state.gpu.window.request_redraw();
        }
    }
}
