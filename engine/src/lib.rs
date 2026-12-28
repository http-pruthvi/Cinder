//! Cinder engine: window, game loop and 2D renderer.

mod app;
mod assets;
mod audio;
mod camera;
mod gpu;
mod input;
mod runtime;
mod scene;
mod sprite;
mod ui;

pub use app::{run, Game};
pub use assets::{Assets, TextureId};
pub use audio::Audio;
pub use camera::Camera2d;
pub use egui;
pub use glam::{vec2, Vec2};
pub use input::Input;
pub use runtime::{Runtime, SoundRequest};
pub use scene::{BodyKind, Name, RigidBody, Scene, Script, SpriteRender, Transform, Velocity};
pub use hecs;
pub use sprite::{Sprite, SpriteBatch};
pub use winit::keyboard::KeyCode;
