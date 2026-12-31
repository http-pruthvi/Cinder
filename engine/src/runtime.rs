//! Everything that exists only while the game is playing: physics and Lua scripts.

use std::{collections::HashMap, fs, path::Path};

use mlua::{Function, Lua, Table};
use rapier2d::prelude::{
    ColliderBuilder, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, Rotation, Vector,
};

use crate::{hecs::Entity, BodyKind, Goal, Input, KeyCode, Name, RigidBody, Scene, Script, Transform, Vec2};

/// Rapier works in metres; this many world pixels make one metre.
const PIXELS_PER_METRE: f32 = 50.0;
const STEP: f32 = 1.0 / 60.0;
const KEYS: [(&str, KeyCode); 9] = [
    ("left", KeyCode::ArrowLeft),
    ("right", KeyCode::ArrowRight),
    ("up", KeyCode::ArrowUp),
    ("down", KeyCode::ArrowDown),
    ("space", KeyCode::Space),
    ("w", KeyCode::KeyW),
    ("a", KeyCode::KeyA),
    ("s", KeyCode::KeyS),
    ("d", KeyCode::KeyD),
];

/// A sound a script asked for, with the world x position it came from.
#[derive(Debug, PartialEq)]
pub struct SoundRequest {
    pub file: String,
    pub x: f32,
}

/// What one script call asked the engine to do.
#[derive(Default)]
struct Requests {
    sound: Option<String>,
    /// Remove touching entities whose name starts with this.
    collect: Option<String>,
    collect_sound: Option<String>,
}

pub struct Runtime {
    sounds: Vec<SoundRequest>,
    reached: Option<String>,
    finished: bool,
    physics: PhysicsWorld,
    bodies: HashMap<Entity, RigidBodyHandle>,
    lua: Lua,
    scripts: Vec<(Entity, Function)>,
    /// Time not yet simulated, so physics runs in fixed steps.
    pending: f32,
}

impl Runtime {
    /// Builds bodies and loads scripts. Script paths are relative to `asset_dir`.
    /// Problems are added to `errors`; the rest of the scene still runs.
    pub fn new(scene: &Scene, asset_dir: &Path, errors: &mut Vec<String>) -> Self {
        let mut physics = PhysicsWorld::new();
        let mut bodies = HashMap::new();
        let lua = Lua::new();
        let mut scripts = Vec::new();

        for &entity in scene.entities() {
            let transform = scene.world.get::<&Transform>(entity).ok().map(|t| *t);
            if let (Some(t), Ok(body)) = (transform, scene.world.get::<&RigidBody>(entity)) {
                let builder = match body.kind {
                    BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
                    BodyKind::Fixed => RigidBodyBuilder::fixed(),
                };
                let at = t.position / PIXELS_PER_METRE;
                let half = (t.size.abs() / (2.0 * PIXELS_PER_METRE)).max(Vec2::splat(0.01));
                let (handle, _) = physics.insert(
                    builder.translation(Vector::new(at.x, at.y)).rotation(t.rotation),
                    ColliderBuilder::cuboid(half.x, half.y).restitution(body.restitution),
                );
                bodies.insert(entity, handle);
            }
            if let Ok(script) = scene.world.get::<&Script>(entity) {
                match load_script(&lua, &asset_dir.join(&script.0)) {
                    Ok(update) => scripts.push((entity, update)),
                    Err(error) => errors.push(format!("{}: {error}", script.0)),
                }
            }
        }
        Self { sounds: Vec::new(), reached: None, finished: false, physics, bodies, lua, scripts, pending: 0.0 }
    }

    /// Advances the game. A script that fails is reported once and then stopped.
    pub fn update(&mut self, scene: &mut Scene, dt: f32, input: &Input, errors: &mut Vec<String>) {
        self.pending += dt.min(0.1);
        while self.pending >= STEP {
            self.pending -= STEP;
            self.step(scene, input, errors);
        }
    }

    /// Sounds requested since the last call.
    pub fn take_sounds(&mut self) -> Vec<SoundRequest> {
        std::mem::take(&mut self.sounds)
    }

    /// The `Goal` value, once, when the level has just been completed.
    pub fn take_goal(&mut self) -> Option<String> {
        self.reached.take()
    }

    fn check_goal(&mut self, scene: &Scene) {
        if self.finished {
            return;
        }
        let mut player = None;
        let mut goals = Vec::new();
        for &entity in scene.entities() {
            if let Ok(name) = scene.world.get::<&Name>(entity) {
                if name.0.starts_with("Coin") {
                    return;
                }
                if name.0 == "Player" {
                    player = scene.world.get::<&Transform>(entity).ok().map(|t| *t);
                }
            }
            if let (Ok(goal), Ok(t)) = (scene.world.get::<&Goal>(entity), scene.world.get::<&Transform>(entity)) {
                goals.push((goal.0.clone(), *t));
            }
        }
        let Some(a) = player else { return };
        let touched = goals
            .into_iter()
            .find(|(_, b)| (a.position - b.position).abs().cmplt((a.size + b.size) / 2.0).all());
        if let Some((next, _)) = touched {
            self.reached = Some(next);
            self.finished = true;
        }
    }

    fn collect(&mut self, scene: &mut Scene, by: Entity, prefix: &str) -> usize {
        let Ok(a) = scene.world.get::<&Transform>(by).map(|t| *t) else { return 0 };
        // Axis-aligned overlap: rotation is ignored for pickups.
        let touching: Vec<Entity> = scene
            .entities()
            .iter()
            .copied()
            .filter(|&e| {
                e != by
                    && scene.world.get::<&Name>(e).is_ok_and(|n| n.0.starts_with(prefix))
                    && scene.world.get::<&Transform>(e).is_ok_and(|b| {
                        (a.position - b.position).abs().cmplt((a.size + b.size) / 2.0).all()
                    })
            })
            .collect();
        for &entity in &touching {
            scene.despawn(entity);
            self.scripts.retain(|(e, _)| *e != entity);
            if let Some(handle) = self.bodies.remove(&entity) {
                self.physics.remove_body(handle);
            }
        }
        touching.len()
    }

    fn step(&mut self, scene: &mut Scene, input: &Input, errors: &mut Vec<String>) {
        let keys = match self.key_table(input) {
            Ok(keys) => keys,
            Err(error) => return errors.push(error.to_string()),
        };
        let Self { lua, scripts, bodies, physics, .. } = self;
        let mut wanted = Vec::new();
        scripts.retain(|(entity, update)| {
            let body = bodies.get(entity).copied();
            match run_script(lua, update, &keys, scene, *entity, body, physics) {
                Ok(requests) => {
                    wanted.push((*entity, requests));
                    true
                }
                Err(error) => {
                    errors.push(error.to_string());
                    false
                }
            }
        });

        for (entity, requests) in wanted {
            let Ok(x) = scene.world.get::<&Transform>(entity).map(|t| t.position.x) else { continue };
            if let Some(file) = requests.sound {
                self.sounds.push(SoundRequest { file, x });
            }
            if let Some(prefix) = requests.collect
                && self.collect(scene, entity, &prefix) > 0
                    && let Some(file) = requests.collect_sound {
                        self.sounds.push(SoundRequest { file, x });
                    }
        }

        let Self { physics, bodies, .. } = self;
        physics.integration_parameters.dt = STEP;
        physics.step();
        for (&entity, &handle) in bodies.iter() {
            if let Ok(mut t) = scene.world.get::<&mut Transform>(entity) {
                let body = &physics.bodies[handle];
                let at = body.translation();
                t.position = Vec2::new(at.x, at.y) * PIXELS_PER_METRE;
                t.rotation = body.rotation().angle();
            }
        }
        self.check_goal(scene);
    }

    fn key_table(&self, input: &Input) -> mlua::Result<Table> {
        let keys = self.lua.create_table()?;
        for (name, code) in KEYS {
            keys.set(name, input.is_down(code))?;
        }
        Ok(keys)
    }
}

/// Each script gets its own globals, so two scripts cannot overwrite each other.
fn load_script(lua: &Lua, path: &Path) -> mlua::Result<Function> {
    let source = fs::read_to_string(path).map_err(mlua::Error::external)?;
    let environment = lua.create_table()?;
    let fallback = lua.create_table()?;
    fallback.set("__index", lua.globals())?;
    environment.set_metatable(Some(fallback))?;
    lua.load(source)
        .set_name(path.to_string_lossy())
        .set_environment(environment.clone())
        .exec()?;
    environment.get("update")
}

/// True if something is holding the body up.
fn is_grounded(physics: &PhysicsWorld, handle: RigidBodyHandle) -> bool {
    physics.bodies[handle].colliders().iter().any(|&mine| {
        physics.narrow_phase.contact_pairs_with(mine).any(|pair| {
            // The normal points from the first collider to the second.
            let down = if pair.collider1 == mine { 1.0 } else { -1.0 };
            pair.has_any_active_contact()
                && pair.manifolds().iter().any(|m| m.data.normal.y * down < -0.5)
        })
    })
}

/// Calls `update(entity, dt, keys)` and copies the changes back.
/// Positions and speeds are in pixels. `vx`, `vy` and `grounded` exist only on physics bodies.
fn run_script(
    lua: &Lua,
    update: &Function,
    keys: &Table,
    scene: &mut Scene,
    entity: Entity,
    body: Option<RigidBodyHandle>,
    physics: &mut PhysicsWorld,
) -> mlua::Result<Requests> {
    let Ok(before) = scene.world.get::<&Transform>(entity).map(|t| *t) else { return Ok(Requests::default()) };
    let table = lua.create_table()?;
    table.set("x", before.position.x)?;
    table.set("y", before.position.y)?;
    table.set("rotation", before.rotation)?;
    if let Some(handle) = body {
        let velocity = physics.bodies[handle].linvel();
        table.set("vx", velocity.x * PIXELS_PER_METRE)?;
        table.set("vy", velocity.y * PIXELS_PER_METRE)?;
        table.set("grounded", is_grounded(physics, handle))?;
    }

    update.call::<()>((&table, STEP, keys))?;

    let position = Vec2::new(table.get("x")?, table.get("y")?);
    let rotation: f32 = table.get("rotation")?;
    if let Some(handle) = body {
        let body = &mut physics.bodies[handle];
        let speed = Vector::new(table.get::<f32>("vx")?, table.get::<f32>("vy")?);
        body.set_linvel(speed / PIXELS_PER_METRE, true);
        // Only teleport if the script actually moved it.
        if position != before.position {
            let at = position / PIXELS_PER_METRE;
            body.set_translation(Vector::new(at.x, at.y), true);
        }
        if rotation != before.rotation {
            body.set_rotation(Rotation::new(rotation), true);
        }
    }
    if let Ok(mut t) = scene.world.get::<&mut Transform>(entity) {
        t.position = position;
        t.rotation = rotation;
    }
    Ok(Requests {
        sound: table.get("sound")?,
        collect: table.get("collect")?,
        collect_sound: table.get("collect_sound")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_level_can_be_finished() {
        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../editor/assets"));
        let finished = (0..40).any(|try_at| {
            let jump_from = -170.0 + try_at as f32 * 3.0;
            let mut scene = Scene::load(assets.join("level2.json")).unwrap();
            let player = scene.entities().iter().copied()
                .find(|&e| scene.world.get::<&Name>(e).is_ok_and(|n| n.0 == "Player"))
                .unwrap();
            scene.world.insert_one(player, Script("player.lua".into())).unwrap();
            let mut errors = Vec::new();
            let mut runtime = Runtime::new(&scene, assets, &mut errors);
            (0..600).any(|_| {
                let Vec2 { x, y } = scene.world.get::<&Transform>(player).unwrap().position;
                let mut input = Input::default();
                let hover = y > -170.0 && (95.0..130.0).contains(&x);
                input.set(KeyCode::ArrowRight, !hover);
                input.set(KeyCode::Space, (jump_from..jump_from + 20.0).contains(&x));
                runtime.update(&mut scene, STEP, &input, &mut errors);
                runtime.take_goal().is_some()
            })
        });
        assert!(finished);
    }

    #[test]
    fn the_goal_opens_only_after_the_coins() {
        let at = Transform { position: Vec2::ZERO, size: Vec2::splat(10.0), rotation: 0.0 };
        let mut scene = Scene::default();
        scene.spawn((Name("Player".into()), at));
        scene.spawn((Goal("two.json".into()), at));
        let coin = scene.spawn((Name("Coin 1".into()), at));
        let mut runtime = Runtime::new(&scene, Path::new("."), &mut Vec::new());
        runtime.check_goal(&scene);
        assert_eq!(runtime.take_goal(), None);
        scene.despawn(coin);
        runtime.check_goal(&scene);
        assert_eq!(runtime.take_goal(), Some("two.json".into()));
        runtime.check_goal(&scene);
        assert_eq!(runtime.take_goal(), None);
    }
    use crate::vec2;

    fn body(kind: BodyKind) -> RigidBody {
        RigidBody { kind, restitution: 0.0 }
    }

    fn at(x: f32, y: f32, width: f32, height: f32) -> Transform {
        Transform { position: vec2(x, y), size: vec2(width, height), rotation: 0.0 }
    }

    fn simulate(scene: &mut Scene, dir: &Path, frames: u32) -> Vec<String> {
        let mut errors = Vec::new();
        let mut runtime = Runtime::new(scene, dir, &mut errors);
        for _ in 0..frames {
            runtime.update(scene, STEP, &Input::default(), &mut errors);
        }
        errors
    }

    #[test]
    fn a_dynamic_box_falls_and_rests_on_a_fixed_floor() {
        let mut scene = Scene::default();
        scene.spawn((at(0.0, 0.0, 400.0, 20.0), body(BodyKind::Fixed)));
        let crate_ = scene.spawn((at(0.0, 150.0, 40.0, 40.0), body(BodyKind::Dynamic)));
        assert!(simulate(&mut scene, Path::new("."), 240).is_empty());
        let y = scene.world.get::<&Transform>(crate_).unwrap().position.y;
        // Floor top is at 10 and the box is 40 high, so its centre rests near 30.
        assert!((y - 30.0).abs() < 2.0, "rested at {y}");
    }

    #[test]
    fn a_script_collects_touching_coins_and_asks_for_a_sound() {
        let dir = std::env::temp_dir().join(format!("cinder-coin-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let script = "function update(e) e.collect = 'Coin'; e.collect_sound = 'coin.wav' end";
        fs::write(dir.join("take.lua"), script).unwrap();

        let mut scene = Scene::default();
        scene.spawn((at(0.0, 0.0, 10.0, 10.0), Script("take.lua".into())));
        scene.spawn((Name("Coin near".into()), at(5.0, 0.0, 10.0, 10.0)));
        scene.spawn((Name("Coin far".into()), at(50.0, 0.0, 10.0, 10.0)));
        let mut errors = Vec::new();
        let mut runtime = Runtime::new(&scene, &dir, &mut errors);
        runtime.update(&mut scene, STEP, &Input::default(), &mut errors);
        fs::remove_dir_all(&dir).unwrap();

        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(scene.len(), 2);
        assert_eq!(runtime.take_sounds(), [SoundRequest { file: "coin.wav".into(), x: 0.0 }]);
    }

    #[test]
    fn only_a_supported_body_is_grounded_and_scripts_can_rotate_bodies() {
        let dir = std::env::temp_dir().join(format!("cinder-ground-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let script = "function update(e) e.rotation = 0.5; if e.grounded then e.sound = 'g' end end";
        fs::write(dir.join("probe.lua"), script).unwrap();
        let probe = || Script("probe.lua".into());

        // In the air: never grounded, and the rotation must survive a physics step.
        let mut scene = Scene::default();
        let falling = scene.spawn((at(0.0, 500.0, 40.0, 40.0), body(BodyKind::Dynamic), probe()));
        let mut errors = Vec::new();
        let mut runtime = Runtime::new(&scene, &dir, &mut errors);
        for _ in 0..10 {
            runtime.update(&mut scene, STEP, &Input::default(), &mut errors);
        }
        assert!(runtime.take_sounds().is_empty());
        let angle = scene.world.get::<&Transform>(falling).unwrap().rotation;
        assert!((angle - 0.5).abs() < 0.05, "angle {angle}");

        // Resting on a floor.
        let mut scene = Scene::default();
        scene.spawn((at(0.0, 0.0, 400.0, 20.0), body(BodyKind::Fixed)));
        scene.spawn((at(0.0, 31.0, 40.0, 40.0), body(BodyKind::Dynamic), Script("rest.lua".into())));
        fs::write(dir.join("rest.lua"), "function update(e) if e.grounded then e.sound = 'g' end end").unwrap();
        let mut runtime = Runtime::new(&scene, &dir, &mut errors);
        for _ in 0..30 {
            runtime.update(&mut scene, STEP, &Input::default(), &mut errors);
        }
        fs::remove_dir_all(&dir).unwrap();
        assert!(!runtime.take_sounds().is_empty(), "never grounded");
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_script_moves_its_entity_and_a_broken_one_is_reported_once() {
        let dir = std::env::temp_dir().join(format!("cinder-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("go.lua"), "function update(e, dt, keys) e.x = e.x + 60 * dt end").unwrap();
        fs::write(dir.join("bad.lua"), "function update() error('oops') end").unwrap();

        let mut scene = Scene::default();
        let mover = scene.spawn((at(0.0, 0.0, 10.0, 10.0), Script("go.lua".into())));
        scene.spawn((at(0.0, 0.0, 10.0, 10.0), Script("bad.lua".into())));
        let errors = simulate(&mut scene, &dir, 60);
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(errors.len(), 1, "{errors:?}");
        let x = scene.world.get::<&Transform>(mover).unwrap().position.x;
        assert!((x - 60.0).abs() < 1.5, "moved to {x}");
    }
}
