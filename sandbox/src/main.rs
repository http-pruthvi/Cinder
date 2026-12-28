//! Phase 1 test: 10,000 bouncing sprites. WASD moves the camera, Q/E zooms.

use cinder::{vec2, Assets, Camera2d, Game, Input, KeyCode, Sprite, SpriteBatch, TextureId, Vec2};

const COUNT: usize = 10_000;
/// Half the size of the area the balls bounce in.
const BOUNDS: Vec2 = Vec2::new(640.0, 360.0);

struct Ball {
    position: Vec2,
    velocity: Vec2,
    color: [f32; 4],
}

#[derive(Default)]
struct Sandbox {
    camera: Camera2d,
    texture: Option<TextureId>,
    balls: Vec<Ball>,
}

/// Tiny pseudo-random generator, returns a number from 0 to 1.
fn random(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed % 10_000) as f32 / 10_000.0
}

impl Game for Sandbox {
    fn start(&mut self, assets: &mut Assets) {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ball.png");
        self.texture = Some(assets.load_texture(path).expect("could not load ball.png"));

        let seed = &mut 0x1234_5678;
        self.balls = (0..COUNT)
            .map(|_| Ball {
                position: (vec2(random(seed), random(seed)) * 2.0 - Vec2::ONE) * BOUNDS,
                velocity: (vec2(random(seed), random(seed)) * 2.0 - Vec2::ONE) * 150.0,
                color: [1.0, random(seed) * 0.6, random(seed) * 0.1, 0.9],
            })
            .collect();
    }

    fn update(&mut self, dt: f32, input: &Input) {
        let axis = |negative, positive| {
            input.is_down(positive) as i32 as f32 - input.is_down(negative) as i32 as f32
        };
        let direction = vec2(axis(KeyCode::KeyA, KeyCode::KeyD), axis(KeyCode::KeyS, KeyCode::KeyW));
        self.camera.position += direction.normalize_or_zero() * 500.0 * dt / self.camera.zoom;
        self.camera.zoom = (self.camera.zoom * (1.0 + axis(KeyCode::KeyQ, KeyCode::KeyE) * dt)).clamp(0.1, 10.0);

        for ball in &mut self.balls {
            ball.position += ball.velocity * dt;
            if ball.position.x.abs() > BOUNDS.x {
                ball.velocity.x = -ball.velocity.x.abs() * ball.position.x.signum();
            }
            if ball.position.y.abs() > BOUNDS.y {
                ball.velocity.y = -ball.velocity.y.abs() * ball.position.y.signum();
            }
        }
    }

    fn render(&mut self, batch: &mut SpriteBatch) {
        batch.camera = self.camera;
        let Some(texture) = self.texture else { return };
        for ball in &self.balls {
            batch.draw(Sprite { color: ball.color, ..Sprite::new(texture, ball.position, Vec2::splat(12.0)) });
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu=warn,naga=warn")).init();
    cinder::run("Cinder Sandbox", Sandbox::default()).expect("event loop failed");
}
