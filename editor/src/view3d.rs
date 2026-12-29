//! The editor's 3D mode: orbit camera, picking, dragging and inspector rows.

use std::{collections::HashMap, path::Path};

use cinder::{
    egui, hecs::Entity, vec2, vec3, Bounds, Camera3d, Mesh3d, Meshes, Name, Scene, Scene3d,
    Transform3d, Vec2, Vec3,
};

#[derive(Default)]
pub struct View3d {
    pub camera: Camera3d,
    /// Box of each mesh seen so far, used for picking.
    bounds: HashMap<String, Bounds>,
    /// Offset from the grabbed ground point to the entity being dragged.
    drag: Option<Vec3>,
}

impl View3d {
    pub fn add(&self, scene: &mut Scene, mesh: &str, number: u32) -> Entity {
        scene.spawn((
            Name(format!("{} {number}", mesh.trim_end_matches(".gltf"))),
            Transform3d {
                // The cube is centred on its origin; lift it so it sits on the floor.
                position: self.camera.target + if mesh == "cube" { Vec3::Y * 0.5 } else { Vec3::ZERO },
                rotation: Vec3::ZERO,
                scale: Vec3::ONE,
            },
            // White leaves a model's own materials unchanged.
            Mesh3d { mesh: mesh.to_owned(), color: if mesh == "cube" { [0.9, 0.35, 0.05, 1.0] } else { [1.0; 4] } },
        ))
    }

    pub fn render(
        &mut self,
        scene: &Scene,
        selected: Option<Entity>,
        out: &mut Scene3d,
        meshes: &mut Meshes,
        asset_dir: &Path,
    ) {
        out.camera = self.camera;
        // A thin floor at height 0 shows where the ground is.
        if let Some(cube) = meshes.named("cube", asset_dir) {
            let floor = Transform3d {
                position: vec3(0.0, -0.05, 0.0),
                rotation: Vec3::ZERO,
                scale: vec3(20.0, 0.1, 20.0),
            };
            out.draw(cube, floor.matrix(), [0.08, 0.1, 0.13, 1.0]);
        }
        for &entity in scene.entities() {
            let Ok(entity_ref) = scene.world.entity(entity) else { continue };
            let (Some(t), Some(mesh)) =
                (entity_ref.get::<&Transform3d>(), entity_ref.get::<&Mesh3d>())
            else {
                continue;
            };
            let Some(id) = meshes.named(&mesh.mesh, asset_dir) else { continue };
            self.bounds.insert(mesh.mesh.clone(), meshes.bounds(id));
            let mut color = mesh.color;
            if selected == Some(entity) {
                // Lighten the selection.
                for channel in &mut color[..3] {
                    *channel = *channel * 0.5 + 0.5;
                }
            }
            out.draw(id, t.matrix(), color);
        }
    }

    /// Left: select and drag along the ground. Right: orbit. Scroll: zoom.
    pub fn mouse(
        &mut self,
        ui: &egui::Ui,
        viewport: Vec2,
        scene: &mut Scene,
        selected: &mut Option<Entity>,
    ) {
        let context = ui.ctx();
        let over_panel = context.egui_wants_pointer_input();
        let scale = context.pixels_per_point();
        let (pointer, pressed, down, orbit, delta, scroll) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.secondary_down(),
                i.pointer.delta(),
                i.smooth_scroll_delta().y,
            )
        });
        if !down {
            self.drag = None;
        }
        let Some(pointer) = pointer else { return };
        let (origin, direction) = self.camera.ray(vec2(pointer.x, pointer.y) * scale, viewport);

        if !over_panel {
            if orbit {
                self.camera.yaw -= delta.x * 0.008;
                self.camera.pitch = (self.camera.pitch + delta.y * 0.008).clamp(-1.5, 1.5);
            }
            self.camera.distance = (self.camera.distance * (-scroll * 0.002).exp()).clamp(2.0, 60.0);
            if pressed {
                *selected = self.pick(scene, origin, direction);
                self.drag = selected.and_then(|e| {
                    let t = scene.world.get::<&Transform3d>(e).ok()?;
                    Some(t.position - on_level(origin, direction, t.position.y)?)
                });
            }
        }
        if let (Some(offset), Some(entity)) = (self.drag, *selected)
            && let Ok(mut t) = scene.world.get::<&mut Transform3d>(entity)
                && let Some(point) = on_level(origin, direction, t.position.y) {
                    t.position = point + offset;
                }
    }

    fn pick(&self, scene: &Scene, origin: Vec3, direction: Vec3) -> Option<Entity> {
        scene
            .entities()
            .iter()
            .filter_map(|&entity| {
                let t = scene.world.get::<&Transform3d>(entity).ok()?;
                let mesh = scene.world.get::<&Mesh3d>(entity).ok()?;
                let distance = self.bounds.get(&mesh.mesh)?.hit(t.matrix(), origin, direction)?;
                Some((entity, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, _)| entity)
    }
}

/// Where the ray crosses the horizontal plane at `height`.
fn on_level(origin: Vec3, direction: Vec3, height: f32) -> Option<Vec3> {
    let distance = (height - origin.y) / direction.y;
    (distance.is_finite() && distance > 0.0).then(|| origin + direction * distance)
}

/// Inspector rows for the 3D components.
pub fn inspector(ui: &mut egui::Ui, scene: &mut Scene, entity: Entity) {
    if let Ok(mut t) = scene.world.get::<&mut Transform3d>(entity) {
        ui.separator();
        vector(ui, "Position", &mut t.position, 0.05);
        vector(ui, "Rotation", &mut t.rotation, 1.0);
        vector(ui, "Scale", &mut t.scale, 0.05);
        // A zero scale cannot be drawn or picked.
        t.scale = t.scale.max(Vec3::splat(0.05));
    }
    if let Ok(mut mesh) = scene.world.get::<&mut Mesh3d>(entity) {
        ui.separator();
        ui.label(format!("Mesh: {}", mesh.mesh));
        ui.color_edit_button_rgba_unmultiplied(&mut mesh.color);
    }
}

fn vector(ui: &mut egui::Ui, label: &str, value: &mut Vec3, speed: f32) {
    ui.label(label);
    ui.horizontal(|ui| {
        for part in [&mut value.x, &mut value.y, &mut value.z] {
            ui.add(egui::DragValue::new(part).speed(speed));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_downward_ray_meets_the_ground_and_an_upward_one_does_not() {
        let from = vec3(0.0, 5.0, 0.0);
        assert_eq!(on_level(from, vec3(0.0, -1.0, 0.0), 0.0), Some(Vec3::ZERO));
        assert_eq!(on_level(from, Vec3::Y, 0.0), None);
    }
}
