//! Scenes: entities with components, saved to and loaded from JSON.

use std::{fs, io, path::Path};

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::{Assets, Sprite, SpriteBatch};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Name(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub position: Vec2,
    pub size: Vec2,
    pub rotation: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpriteRender {
    /// Path of the PNG, relative to the asset folder.
    pub texture: String,
    pub color: [f32; 4],
}

/// Plays the sprite's texture as a row of equally wide frames, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub frames: u32,
    /// Frames per second.
    pub fps: f32,
}

impl Animation {
    pub fn uv(&self, time: f32) -> [f32; 4] {
        let frames = self.frames.max(1);
        let frame = (time * self.fps).max(0.0) as u32 % frames;
        let width = 1.0 / frames as f32;
        [frame as f32 * width, 0.0, width, 1.0]
    }
}

/// Text drawn at the entity's position. `{score}` and `{coins}` are filled in by the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub text: String,
    /// Height of the letters in pixels.
    pub size: f32,
    /// Keep it still on screen: the position is then measured from the window's centre.
    pub screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Velocity(pub Vec2);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BodyKind {
    Dynamic,
    Fixed,
}

/// A box-shaped physics body, the same size as the transform.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigidBody {
    pub kind: BodyKind,
    /// Bounciness from 0 to 1.
    pub restitution: f32,
}

/// Path of a Lua file, relative to the asset folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Script(pub String);

/// Touching this with the `Player`, after every `Coin` is collected, ends the level.
/// Holds the next scene's path relative to the asset folder; empty means the game is won.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform3d {
    pub position: Vec3,
    /// Degrees around X, Y and Z.
    pub rotation: Vec3,
    pub scale: Vec3,
}

impl Transform3d {
    pub fn matrix(&self) -> Mat4 {
        let r = self.rotation * std::f32::consts::PI / 180.0;
        let turn = Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z);
        Mat4::from_scale_rotation_translation(self.scale, turn, self.position)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mesh3d {
    /// `"cube"` or a glTF file relative to the asset folder.
    pub mesh: String,
    pub color: [f32; 4],
}

/// One entity as written in a scene file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct EntityData {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transform: Option<Transform>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sprite: Option<SpriteRender>,
    #[serde(skip_serializing_if = "Option::is_none")]
    velocity: Option<Velocity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<RigidBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    script: Option<Script>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transform3d: Option<Transform3d>,
    #[serde(skip_serializing_if = "Option::is_none")]
    goal: Option<Goal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    animation: Option<Animation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<Label>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mesh: Option<Mesh3d>,
}

impl EntityData {
    fn read(e: hecs::EntityRef<'_>) -> Self {
        Self {
            name: e.get::<&Name>().map(|c| (*c).clone()),
            transform: e.get::<&Transform>().map(|c| *c),
            sprite: e.get::<&SpriteRender>().map(|c| (*c).clone()),
            velocity: e.get::<&Velocity>().map(|c| *c),
            body: e.get::<&RigidBody>().map(|c| *c),
            script: e.get::<&Script>().map(|c| (*c).clone()),
            transform3d: e.get::<&Transform3d>().map(|c| *c),
            mesh: e.get::<&Mesh3d>().map(|c| (*c).clone()),
            goal: e.get::<&Goal>().map(|c| (*c).clone()),
            animation: e.get::<&Animation>().map(|c| *c),
            label: e.get::<&Label>().map(|c| (*c).clone()),
        }
    }

    fn components(self) -> hecs::EntityBuilder {
        let mut builder = hecs::EntityBuilder::new();
        if let Some(c) = self.name {
            builder.add(c);
        }
        if let Some(c) = self.transform {
            builder.add(c);
        }
        if let Some(c) = self.sprite {
            builder.add(c);
        }
        if let Some(c) = self.velocity {
            builder.add(c);
        }
        if let Some(c) = self.body {
            builder.add(c);
        }
        if let Some(c) = self.script {
            builder.add(c);
        }
        if let Some(c) = self.transform3d {
            builder.add(c);
        }
        if let Some(c) = self.animation {
            builder.add(c);
        }
        if let Some(c) = self.label {
            builder.add(c);
        }
        if let Some(c) = self.goal {
            builder.add(c);
        }
        if let Some(c) = self.mesh {
            builder.add(c);
        }
        builder
    }
}

#[derive(Default)]
pub struct Scene {
    pub world: hecs::World,
    /// Entities in creation order, which is also draw and save order.
    order: Vec<hecs::Entity>,
}

impl Scene {
    pub fn spawn(&mut self, components: impl hecs::DynamicBundle) -> hecs::Entity {
        let entity = self.world.spawn(components);
        self.order.push(entity);
        entity
    }

    pub fn despawn(&mut self, entity: hecs::Entity) {
        if self.world.despawn(entity).is_ok() {
            self.order.retain(|&e| e != entity);
        }
    }

    /// Spawns a copy of `entity` with all its saved components.
    pub fn duplicate(&mut self, entity: hecs::Entity) -> Option<hecs::Entity> {
        let data = EntityData::read(self.world.entity(entity).ok()?);
        Some(self.spawn(data.components().build()))
    }

    /// How many entities have a name starting with `prefix`.
    pub fn count_named(&self, prefix: &str) -> usize {
        self.order
            .iter()
            .filter(|&&e| self.world.get::<&Name>(e).is_ok_and(|n| n.0.starts_with(prefix)))
            .count()
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    pub fn entities(&self) -> &[hecs::Entity] {
        &self.order
    }

    /// Moves everything that has a velocity and bounces it inside `bounds`.
    pub fn move_bodies(&mut self, dt: f32, bounds: Vec2) {
        // Physics bodies are left to the physics engine.
        let query = self.world.query_mut::<hecs::Without<(&mut Transform, &mut Velocity), &RigidBody>>();
        for (transform, velocity) in query {
            transform.position += velocity.0 * dt;
            let (position, v) = (transform.position, &mut velocity.0);
            if position.x.abs() > bounds.x {
                v.x = -v.x.abs() * position.x.signum();
            }
            if position.y.abs() > bounds.y {
                v.y = -v.y.abs() * position.y.signum();
            }
        }
    }

    /// The topmost entity whose rectangle contains `point`.
    pub fn pick(&self, point: Vec2) -> Option<hecs::Entity> {
        self.order.iter().rev().copied().find(|&entity| {
            let Ok(t) = self.world.get::<&Transform>(entity) else { return false };
            let local = Vec2::from_angle(-t.rotation).rotate(point - t.position);
            local.abs().cmple(t.size / 2.0).all()
        })
    }

    pub fn draw(&self, batch: &mut SpriteBatch, assets: &mut Assets, asset_dir: &Path, time: f32) {
        for &entity in &self.order {
            let Ok(entity) = self.world.entity(entity) else { continue };
            let (Some(transform), Some(sprite)) =
                (entity.get::<&Transform>(), entity.get::<&SpriteRender>())
            else {
                continue;
            };
            let texture = assets.texture_or_missing(asset_dir.join(&sprite.texture));
            batch.draw(Sprite {
                texture,
                position: transform.position,
                size: transform.size,
                rotation: transform.rotation,
                color: sprite.color,
                uv: entity.get::<&Animation>().map_or([0.0, 0.0, 1.0, 1.0], |a| a.uv(time)),
            });
        }
    }

    pub fn to_json(&self) -> serde_json::Result<String> {
        let entities: Vec<EntityData> = self
            .order
            .iter()
            .filter_map(|&e| self.world.entity(e).ok())
            .map(EntityData::read)
            .collect();
        serde_json::to_string_pretty(&entities)
    }

    pub fn from_json(json: &str) -> serde_json::Result<Self> {
        let mut scene = Self::default();
        for data in serde_json::from_str::<Vec<EntityData>>(json)? {
            scene.spawn(data.components().build());
        }
        Ok(scene)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        fs::write(path, self.to_json()?)
    }

    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        Ok(Self::from_json(&fs::read_to_string(path)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{vec2, vec3};

    #[test]
    fn saved_scene_reloads_identically() {
        let mut scene = Scene::default();
        scene.spawn((
            Name("player".into()),
            Transform { position: vec2(1.5, -2.0), size: vec2(32.0, 32.0), rotation: 0.3 },
            SpriteRender { texture: "ball.png".into(), color: [1.0, 0.1, 0.2, 1.0] },
            Velocity(vec2(10.0, 0.0)),
            RigidBody { kind: BodyKind::Dynamic, restitution: 0.5 },
            Script("player.lua".into()),
            Transform3d { position: Vec3::ONE, rotation: vec3(0.0, 45.0, 0.0), scale: Vec3::ONE },
            Mesh3d { mesh: "cube".into(), color: [1.0; 4] },
        ));
        scene.spawn((Name("marker".into()),));

        let json = scene.to_json().unwrap();
        let loaded = Scene::from_json(&json).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.to_json().unwrap(), json);
    }

    #[test]
    fn a_duplicate_has_the_same_components() {
        let mut scene = Scene::default();
        let first = scene.spawn((Name("Coin".into()), Velocity(Vec2::ONE)));
        let copy = scene.duplicate(first).unwrap();
        assert_ne!(first, copy);
        assert_eq!(scene.len(), 2);
        assert_eq!(*scene.world.get::<&Name>(copy).unwrap(), Name("Coin".into()));
        assert_eq!(*scene.world.get::<&Velocity>(copy).unwrap(), Velocity(Vec2::ONE));
    }

    #[test]
    fn animation_frames_wrap_around() {
        let spin = Animation { frames: 4, fps: 8.0 };
        assert_eq!(spin.uv(0.0), [0.0, 0.0, 0.25, 1.0]);
        assert_eq!(spin.uv(0.25), [0.5, 0.0, 0.25, 1.0]);
        assert_eq!(spin.uv(0.5), [0.0, 0.0, 0.25, 1.0]);
        assert_eq!(Animation { frames: 0, fps: 8.0 }.uv(1.0), [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn pick_returns_the_topmost_entity() {
        let mut scene = Scene::default();
        let square = Transform { position: Vec2::ZERO, size: vec2(10.0, 10.0), rotation: 0.0 };
        let _below = scene.spawn((square,));
        let above = scene.spawn((square,));
        assert_eq!(scene.pick(vec2(4.0, 4.0)), Some(above));
        assert_eq!(scene.pick(vec2(20.0, 0.0)), None);
    }

    #[test]
    fn despawned_entities_are_not_saved() {
        let mut scene = Scene::default();
        let entity = scene.spawn((Name("gone".into()),));
        scene.despawn(entity);
        assert!(scene.is_empty());
        assert_eq!(scene.to_json().unwrap(), "[]");
    }
}
