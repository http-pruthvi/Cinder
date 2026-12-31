//! Phase 2 test: a scene of bouncing entities.
//! Space adds a ball, F5 saves the scene, F9 loads it. WASD and Q/E move the camera.

use std::path::Path;

use cinder::{
    vec2, Assets, Camera2d, Game, Input, KeyCode, Name, Scene, SpriteBatch, SpriteRender,
    Transform, Vec2, Velocity,
};

const SCENE_FILE: &str = "scene.json";
const BOUNDS: Vec2 = Vec2::new(640.0, 360.0);

#[derive(Default)]
struct Sandbox {
    camera: Camera2d,
    scene: Scene,
    spawned: u32,
}

impl Sandbox {
    fn spawn_ball(&mut self) {
        // The golden angle spreads directions evenly without random numbers.
        let angle = self.spawned as f32 * 2.399_963;
        let direction = vec2(angle.cos(), angle.sin());
        self.scene.spawn((
            Name(format!("ball {}", self.spawned)),
            Transform { position: direction * 100.0, size: Vec2::splat(32.0), rotation: 0.0 },
            SpriteRender { texture: "ball.png".into(), color: [1.0, 0.35, 0.05, 1.0] },
            Velocity(direction * (80.0 + (self.spawned % 7) as f32 * 30.0)),
        ));
        self.spawned += 1;
    }
}

impl Game for Sandbox {
    fn start(&mut self, _assets: &mut Assets) {
        for _ in 0..100 {
            self.spawn_ball();
        }
    }

    fn update(&mut self, dt: f32, input: &Input) {
        let axis = |negative, positive| {
            input.is_down(positive) as i32 as f32 - input.is_down(negative) as i32 as f32
        };
        let direction = vec2(axis(KeyCode::KeyA, KeyCode::KeyD), axis(KeyCode::KeyS, KeyCode::KeyW));
        self.camera.position += direction.normalize_or_zero() * 500.0 * dt / self.camera.zoom;
        self.camera.zoom = (self.camera.zoom * (1.0 + axis(KeyCode::KeyQ, KeyCode::KeyE) * dt)).clamp(0.1, 10.0);

        if input.just_pressed(KeyCode::Space) {
            self.spawn_ball();
        }
        if input.just_pressed(KeyCode::F5) {
            match self.scene.save(SCENE_FILE) {
                Ok(()) => println!("saved {} entities to {SCENE_FILE}", self.scene.len()),
                Err(error) => eprintln!("save failed: {error}"),
            }
        }
        if input.just_pressed(KeyCode::F9) {
            match Scene::load(SCENE_FILE) {
                Ok(scene) => {
                    self.scene = scene;
                    println!("loaded {} entities", self.scene.len());
                }
                Err(error) => eprintln!("load failed: {error}"),
            }
        }

        // Movement system: every entity with a transform and a velocity.
        for (transform, velocity) in self.scene.world.query_mut::<(&mut Transform, &mut Velocity)>() {
            transform.position += velocity.0 * dt;
            transform.rotation += dt;
            let (position, v) = (transform.position, &mut velocity.0);
            if position.x.abs() > BOUNDS.x {
                v.x = -v.x.abs() * position.x.signum();
            }
            if position.y.abs() > BOUNDS.y {
                v.y = -v.y.abs() * position.y.signum();
            }
        }
    }

    fn render(&mut self, batch: &mut SpriteBatch, assets: &mut Assets) {
        batch.camera = self.camera;
        let asset_dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"));
        self.scene.draw(batch, assets, asset_dir, 0.0);
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu=warn,naga=warn")).init();
    cinder::run("Cinder Sandbox", Sandbox::default()).expect("event loop failed");
}
