//! Cinder engine: window, game loop and 2D renderer.

mod app;
mod assets;
mod camera;
mod gpu;
mod input;
mod scene;
mod sprite;
mod ui;

pub use app::{run, Game};
pub use assets::{Assets, TextureId};
pub use camera::Camera2d;
pub use egui;
pub use glam::{vec2, Vec2};
pub use input::Input;
pub use scene::{Name, Scene, SpriteRender, Transform, Velocity};
pub use hecs;
pub use sprite::{Sprite, SpriteBatch};
pub use winit::keyboard::KeyCode;
