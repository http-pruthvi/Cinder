//! Cinder engine: owns the window, the GPU and the game loop.

mod app;
mod gpu;

pub use app::{run, Game};
pub use gpu::Frame;
pub use wgpu;
