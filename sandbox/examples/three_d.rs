//! 3D test: a floor, a cube and a glTF model.
//! Arrows orbit the camera, Q/E zoom, WASD moves the cube.

use cinder::{
    vec3, Assets, Game, Input, KeyCode, Mat4, MeshData, MeshId, Meshes, Scene3d, SpriteBatch, Vec3,
};

#[derive(Default)]
struct Demo {
    cube: Option<MeshId>,
    model: Option<MeshId>,
    cube_position: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Game for Demo {
    fn start(&mut self, _assets: &mut Assets) {}

    fn start_3d(&mut self, meshes: &mut Meshes) {
        self.cube = Some(meshes.add(&MeshData::cube()));
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/pyramid.gltf");
        match MeshData::load_gltf(path) {
            Ok(data) => self.model = Some(meshes.add(&data)),
            Err(error) => eprintln!("could not load {path}: {error}"),
        }
        (self.cube_position, self.yaw, self.pitch, self.distance) = (vec3(-1.5, 0.5, 0.0), 0.6, 0.5, 8.0);
    }

    fn update(&mut self, dt: f32, input: &Input) {
        let axis = |negative, positive| {
            input.is_down(positive) as i32 as f32 - input.is_down(negative) as i32 as f32
        };
        self.yaw += axis(KeyCode::ArrowLeft, KeyCode::ArrowRight) * 1.5 * dt;
        self.pitch = (self.pitch + axis(KeyCode::ArrowDown, KeyCode::ArrowUp) * dt).clamp(-1.5, 1.5);
        self.distance = (self.distance + axis(KeyCode::KeyE, KeyCode::KeyQ) * 6.0 * dt).clamp(2.0, 40.0);
        let step = vec3(axis(KeyCode::KeyA, KeyCode::KeyD), 0.0, axis(KeyCode::KeyW, KeyCode::KeyS));
        self.cube_position += step * 3.0 * dt;
    }

    fn render(&mut self, _batch: &mut SpriteBatch, _assets: &mut Assets) {}

    fn render_3d(&mut self, scene: &mut Scene3d, _meshes: &mut Meshes) {
        (scene.camera.yaw, scene.camera.pitch, scene.camera.distance) = (self.yaw, self.pitch, self.distance);
        let Some(cube) = self.cube else { return };
        let floor = Mat4::from_translation(vec3(0.0, -0.1, 0.0)) * Mat4::from_scale(vec3(10.0, 0.2, 10.0));
        scene.draw(cube, floor, [0.15, 0.18, 0.22, 1.0]);
        scene.draw(cube, Mat4::from_translation(self.cube_position), [0.9, 0.2, 0.03, 1.0]);
        if let Some(model) = self.model {
            scene.draw(model, Mat4::from_translation(vec3(1.5, 0.0, 0.0)), [0.95, 0.65, 0.05, 1.0]);
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu=warn,naga=warn")).init();
    cinder::run("Cinder 3D", Demo::default()).expect("event loop failed");
}
