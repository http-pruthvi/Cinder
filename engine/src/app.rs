use std::{sync::Arc, time::Instant};

use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

use crate::gpu::{Frame, Gpu};

/// A game implements this trait; the engine calls it from the game loop.
pub trait Game {
    /// Called once, after the GPU is ready.
    fn start(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat);
    fn update(&mut self, _delta_seconds: f32) {}
    fn render(&mut self, frame: &mut Frame);
}

/// Opens a window and runs the game until the window is closed or Esc is pressed.
pub fn run(title: &str, game: impl Game) -> Result<(), winit::error::EventLoopError> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { title: title.to_owned(), game, gpu: None, last: Instant::now() };
    event_loop.run_app(&mut app)
}

struct App<G: Game> {
    title: String,
    game: G,
    gpu: Option<Gpu>,
    last: Instant,
}

impl<G: Game> App<G> {
    fn draw(&mut self) {
        let Some(gpu) = &self.gpu else { return };

        let now = Instant::now();
        self.game.update((now - self.last).as_secs_f32());
        self.last = now;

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
            self.game.render(&mut Frame { pass: &mut pass });
        }
        gpu.queue.submit([encoder.finish()]);
        gpu.window.pre_present_notify();
        gpu.queue.present(texture);
    }
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes).expect("could not create a window"));
        let gpu = Gpu::new(event_loop, window);
        self.game.start(&gpu.device, gpu.config.format);
        self.last = Instant::now();
        self.gpu = Some(gpu);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. }
                if event.physical_key == PhysicalKey::Code(KeyCode::Escape)
                    && event.state == ElementState::Pressed =>
            {
                event_loop.exit()
            }
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}
