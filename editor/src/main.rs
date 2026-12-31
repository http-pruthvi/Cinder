//! Cinder editor: hierarchy, inspector, viewport and Play/Stop.

mod export;
mod gizmo;
mod history;
mod view3d;

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use cinder::{
    egui, vec2, Assets, Audio, BodyKind, RigidBody, Runtime, Script, Camera2d, Game, Input, Name, Scene, Sprite, SpriteBatch, SpriteRender,
    Animation, Goal, KeyCode, Label, TextureId, Transform, Vec2, Velocity,
};
use cinder::{Meshes, Scene3d};
use gizmo::Handle;
use history::History;
use view3d::View3d;

const BOUNDS: Vec2 = Vec2::new(400.0, 280.0);
/// The `assets` folder next to the executable (a packaged build), or the source tree's.
static ASSET_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    beside_exe("assets")
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"))
});

fn beside_exe(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(name))
}

#[derive(Default)]
struct Editor {
    scene: Scene,
    camera: Camera2d,
    selected: Option<cinder::hecs::Entity>,
    /// The scene as it was when Play was pressed; `Some` while playing.
    snapshot: Option<String>,
    runtime: Option<Runtime>,
    audio: Audio,
    viewport_width: f32,
    /// Offset from the pointer to the centre of the entity being dragged.
    drag: Option<Vec2>,
    /// The gizmo handle in use, with the transform and pointer at the start.
    handle: Option<(Handle, (Transform, Vec2))>,
    /// PNG files found in the asset folder.
    textures: Vec<String>,
    reload_missing: bool,
    mode_3d: bool,
    view3d: View3d,
    white: Option<TextureId>,
    status: String,
    created: u32,
    history: History,
    /// Running as an exported game: no panels, playing from the start.
    player: bool,
    /// The scene file that Save and Load use, inside the asset folder.
    file: String,
    /// The level being played, as it started.
    level_start: String,
    /// Seconds played, which drives sprite animation.
    clock: f32,
    /// Coins the level began with, and the score brought from earlier levels.
    level_coins: usize,
    banked: usize,
}

impl Editor {
    fn add_entity(&mut self) {
        self.created += 1;
        if self.mode_3d {
            self.selected = Some(self.view3d.add(&mut self.scene, "cube", self.created));
            return;
        }
        let entity = self.scene.spawn((
            Name(format!("Entity {}", self.created)),
            Transform { position: self.camera.position, size: Vec2::splat(64.0), rotation: 0.0 },
            SpriteRender { texture: "ball.png".into(), color: [1.0, 0.35, 0.05, 1.0] },
        ));
        self.selected = Some(entity);
    }

    fn play(&mut self) {
        match self.scene.to_json() {
            Ok(json) => {
                self.level_start = json.clone();
                self.level_coins = self.scene.count_named("Coin");
                self.banked = 0;
                self.snapshot = Some(json);
                let mut errors = Vec::new();
                self.runtime = Some(Runtime::new(&self.scene, ASSET_DIR.as_path(), &mut errors));
                self.status = errors.join("; ");
            }
            Err(error) => self.status = format!("Cannot play: {error}"),
        }
    }

    fn stop(&mut self) {
        let Some(json) = self.snapshot.take() else { return };
        self.runtime = None;
        match Scene::from_json(&json) {
            Ok(scene) => self.replace_scene(scene),
            Err(error) => self.status = format!("Cannot restore: {error}"),
        }
    }

    fn duplicate(&mut self) {
        let Some(copy) = self.selected.and_then(|e| self.scene.duplicate(e)) else { return };
        if let Ok(mut t) = self.scene.world.get::<&mut Transform>(copy) {
            t.position += vec2(24.0, -24.0);
        }
        if let Ok(mut t) = self.scene.world.get::<&mut cinder::Transform3d>(copy) {
            t.position.x += 1.0;
        }
        self.selected = Some(copy);
    }

    fn delete(&mut self) {
        if let Some(entity) = self.selected.take() {
            self.scene.despawn(entity);
        }
    }

    fn record(&mut self) {
        if self.snapshot.is_none() && let Ok(json) = self.scene.to_json() {
            self.history.record(json);
        }
    }

    fn step_history(&mut self, redo: bool) {
        if self.snapshot.is_some() {
            return;
        }
        let json = if redo { self.history.redo() } else { self.history.undo() };
        let Some(scene) = json.map(Scene::from_json) else { return };
        match scene {
            Ok(scene) => self.replace_scene(scene),
            Err(error) => self.status = format!("Cannot undo: {error}"),
        }
    }

    fn export(&mut self) {
        let out = Path::new("export");
        let result = self.scene.to_json().map_err(std::io::Error::from).and_then(|json| {
            export::export(&std::env::current_exe()?, &json, ASSET_DIR.as_path(), out)
        });
        self.status = match result {
            Ok(()) => {
                let full = std::path::absolute(out).unwrap_or_else(|_| out.into());
                format!("Game exported to {}", full.display())
            }
            Err(error) => format!("Export failed: {error}"),
        };
    }

    fn shortcuts(&mut self, ui: &egui::Ui) {
        if ui.ctx().egui_wants_keyboard_input() || self.snapshot.is_some() {
            return;
        }
        use egui::{Key, Modifiers};
        let pressed = |modifiers, key| ui.ctx().input_mut(|i| i.consume_key(modifiers, key));
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            self.step_history(true);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.step_history(false);
        } else if pressed(Modifiers::COMMAND, Key::D) {
            self.duplicate();
        } else if pressed(Modifiers::NONE, Key::Delete) {
            self.delete();
        }
    }

    fn follow_player(&mut self) {
        let player = self.scene.entities().iter().copied().find(|&e| {
            self.scene.world.get::<&Name>(e).is_ok_and(|n| n.0 == "Player")
        });
        if let Some(t) = player.and_then(|e| self.scene.world.get::<&Transform>(e).ok()) {
            self.camera.position = t.position;
        }
    }

    fn coin_label(&mut self) -> Option<String> {
        if self.snapshot.is_none() || !self.level_start.contains("\"Coin") {
            return None;
        }
        let coins = self.scene.world.query_mut::<&Name>().into_iter().filter(|n| n.0.starts_with("Coin")).count();
        Some(if coins == 0 { "All coins collected!".to_owned() } else { format!("Coins left: {coins}") })
    }

    fn score(&self) -> usize {
        if self.snapshot.is_none() {
            return 0;
        }
        self.banked + self.level_coins.saturating_sub(self.scene.count_named("Coin"))
    }

    fn draw_labels(&self, ui: &egui::Ui, viewport: Vec2) {
        let scale = ui.ctx().pixels_per_point();
        let score = self.score().to_string();
        let coins = self.scene.count_named("Coin").to_string();
        for &entity in self.scene.entities() {
            let (Ok(label), Ok(t)) =
                (self.scene.world.get::<&Label>(entity), self.scene.world.get::<&Transform>(entity))
            else {
                continue;
            };
            let (at, size) = if label.screen {
                (viewport / 2.0 + vec2(t.position.x, -t.position.y) * scale, label.size)
            } else {
                (self.camera.world_to_screen(t.position, viewport), label.size * self.camera.zoom)
            };
            ui.painter().text(
                egui::pos2(at.x / scale, at.y / scale),
                egui::Align2::CENTER_CENTER,
                label.text.replace("{score}", &score).replace("{coins}", &coins),
                egui::FontId::proportional(size.clamp(1.0, 200.0)),
                egui::Color32::WHITE,
            );
        }
    }

    fn add_label(&mut self) {
        self.created += 1;
        let entity = self.scene.spawn((
            Name(format!("Text {}", self.created)),
            Transform { position: self.camera.position, size: vec2(200.0, 40.0), rotation: 0.0 },
            Label { text: "Score: {score}".into(), size: 28.0, screen: false },
        ));
        self.selected = Some(entity);
    }

    fn start_level(&mut self, json: &str) {
        match Scene::from_json(json) {
            Ok(scene) => {
                self.replace_scene(scene);
                self.level_start = json.to_owned();
                self.level_coins = self.scene.count_named("Coin");
                let mut errors = Vec::new();
                self.runtime = Some(Runtime::new(&self.scene, ASSET_DIR.as_path(), &mut errors));
                self.status = errors.join("; ");
            }
            Err(error) => self.status = format!("Cannot start the level: {error}"),
        }
    }

    fn restart_level(&mut self) {
        let json = self.level_start.clone();
        self.start_level(&json);
    }

    fn reach_goal(&mut self, next: &str) {
        if next.is_empty() {
            self.status = "You win! Press R to play the last level again.".to_owned();
            return;
        }
        match std::fs::read_to_string(ASSET_DIR.join(next)) {
            Ok(json) => {
                self.banked = self.score();
                self.start_level(&json);
            }
            Err(error) => self.status = format!("Cannot open {next}: {error}"),
        }
    }

    /// Entity ids belong to one scene, so a new scene clears the selection.
    fn replace_scene(&mut self, scene: Scene) {
        self.scene = scene;
        self.selected = None;
        self.drag = None;
        self.handle = None;
    }

    fn scan_assets(&mut self) {
        match std::fs::read_dir(ASSET_DIR.as_path()) {
            Ok(entries) => {
                self.textures = entries
                    .filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .filter(|name| {
                        let name = name.to_lowercase();
                        name.ends_with(".png") || name.ends_with(".gltf") || name.ends_with(".glb")
                    })
                    .collect();
                self.textures.sort();
            }
            Err(error) => self.status = format!("Cannot read assets: {error}"),
        }
    }

    fn asset_browser(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Assets");
            if ui.button("Refresh").clicked() {
                self.scan_assets();
                self.reload_missing = true;
            }
            ui.label(if self.mode_3d {
                "Click a model to add it."
            } else {
                "Click a file to use it on the selected entity."
            });
        });
        ui.horizontal_wrapped(|ui| {
            for name in &self.textures {
                // Each mode lists only what it can use.
                if name.to_lowercase().ends_with(".png") == self.mode_3d {
                    continue;
                }
                if !ui.button(name).clicked() {
                    continue;
                }
                if self.mode_3d {
                    self.created += 1;
                    self.selected = Some(self.view3d.add(&mut self.scene, name, self.created));
                    continue;
                }
                let Some(entity) = self.selected else {
                    self.status = "Select an entity first.".to_owned();
                    continue;
                };
                if let Ok(mut sprite) = self.scene.world.get::<&mut SpriteRender>(entity) {
                    sprite.texture = name.clone();
                }
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let label = if self.mode_3d { "Switch to 2D" } else { "Switch to 3D" };
            if ui.button(label).clicked() {
                self.mode_3d = !self.mode_3d;
                self.selected = None;
                self.drag = None;
                self.handle = None;
            }
            if self.snapshot.is_some() {
                if ui.button("Stop").clicked() {
                    self.stop();
                }
            } else {
                if ui.button("Play").clicked() {
                    self.play();
                }
                ui.add(egui::TextEdit::singleline(&mut self.file).desired_width(110.0));
                let path = ASSET_DIR.join(&self.file);
                if ui.button("Save").clicked() {
                    self.status = match self.scene.save(&path) {
                        Ok(()) => format!("Saved {}", path.display()),
                        Err(error) => format!("Save failed: {error}"),
                    };
                }
                if ui.button("Load").clicked() {
                    match Scene::load(&path) {
                        Ok(scene) => {
                            self.replace_scene(scene);
                            self.record();
                            self.status = format!("Loaded {}", path.display());
                        }
                        Err(error) => self.status = format!("Load failed: {error}"),
                    }
                }
            }
            if self.snapshot.is_none() {
                if ui.button("Undo").clicked() {
                    self.step_history(false);
                }
                if ui.button("Redo").clicked() {
                    self.step_history(true);
                }
                if ui.button("Export game").clicked() {
                    self.export();
                }
            }
            if let Some(coins) = self.coin_label() {
                ui.label(coins);
            }
            ui.label(&self.status);
        });
    }

    fn hierarchy(&mut self, ui: &mut egui::Ui) {
        ui.heading("Hierarchy");
        ui.horizontal(|ui| {
            if ui.button("Add").clicked() {
                self.add_entity();
            }
            if !self.mode_3d && ui.button("Add text").clicked() {
                self.add_label();
            }
            if ui.button("Duplicate").clicked() {
                self.duplicate();
            }
            if ui.button("Delete").clicked() {
                self.delete();
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for &entity in self.scene.entities() {
                let is_3d = self.scene.world.get::<&cinder::Transform3d>(entity).is_ok();
                if is_3d != self.mode_3d {
                    continue;
                }
                let name = self
                    .scene
                    .world
                    .get::<&Name>(entity)
                    .map_or_else(|_| "(unnamed)".to_owned(), |n| n.0.clone());
                ui.push_id(entity, |ui| {
                    if ui.selectable_label(self.selected == Some(entity), name).clicked() {
                        self.selected = Some(entity);
                    }
                });
            }
        });
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        ui.heading("Inspector");
        let Some(entity) = self.selected else {
            ui.label("Select an entity.");
            return;
        };
        if let Ok(mut name) = self.scene.world.get::<&mut Name>(entity) {
            ui.text_edit_singleline(&mut name.0);
        }
        if self.mode_3d {
            view3d::inspector(ui, &mut self.scene, entity);
            return;
        }
        let world = &mut self.scene.world;
        if let Ok(mut t) = world.get::<&mut Transform>(entity) {
            ui.separator();
            ui.label("Transform");
            row(ui, "X", &mut t.position.x, 1.0);
            row(ui, "Y", &mut t.position.y, 1.0);
            row(ui, "Width", &mut t.size.x, 1.0);
            row(ui, "Height", &mut t.size.y, 1.0);
            row(ui, "Rotation", &mut t.rotation, 0.01);
            t.size = t.size.max(Vec2::ONE);
        }
        if let Ok(mut sprite) = world.get::<&mut SpriteRender>(entity) {
            ui.separator();
            ui.label("Sprite");
            ui.text_edit_singleline(&mut sprite.texture);
            ui.color_edit_button_rgba_unmultiplied(&mut sprite.color);
        }

        if let Ok(mut label) = world.get::<&mut Label>(entity) {
            ui.separator();
            ui.label("Text");
            ui.text_edit_singleline(&mut label.text);
            row(ui, "Size", &mut label.size, 0.5);
            ui.checkbox(&mut label.screen, "Fixed on screen");
        }

        ui.separator();
        let mut animated = world.get::<&Animation>(entity).is_ok();
        if ui.checkbox(&mut animated, "Animation").changed() {
            if animated {
                let _ = world.insert_one(entity, Animation { frames: 4, fps: 8.0 });
            } else {
                let _ = world.remove_one::<Animation>(entity);
            }
        }
        if let Ok(mut animation) = world.get::<&mut Animation>(entity) {
            ui.horizontal(|ui| {
                ui.label("Frames");
                ui.add(egui::DragValue::new(&mut animation.frames).range(1..=64));
            });
            row(ui, "FPS", &mut animation.fps, 0.1);
        }

        ui.separator();
        let mut moving = world.get::<&Velocity>(entity).is_ok();
        if ui.checkbox(&mut moving, "Velocity").changed() {
            if moving {
                let _ = world.insert_one(entity, Velocity(vec2(120.0, 90.0)));
            } else {
                let _ = world.remove_one::<Velocity>(entity);
            }
        }
        if let Ok(mut velocity) = world.get::<&mut Velocity>(entity) {
            row(ui, "Speed X", &mut velocity.0.x, 1.0);
            row(ui, "Speed Y", &mut velocity.0.y, 1.0);
        }

        ui.separator();
        let mut solid = world.get::<&RigidBody>(entity).is_ok();
        if ui.checkbox(&mut solid, "Physics body").changed() {
            if solid {
                let body = RigidBody { kind: BodyKind::Dynamic, restitution: 0.3 };
                let _ = world.insert_one(entity, body);
            } else {
                let _ = world.remove_one::<RigidBody>(entity);
            }
        }
        if let Ok(mut body) = world.get::<&mut RigidBody>(entity) {
            ui.horizontal(|ui| {
                ui.radio_value(&mut body.kind, BodyKind::Dynamic, "Dynamic");
                ui.radio_value(&mut body.kind, BodyKind::Fixed, "Fixed");
            });
            ui.add(egui::Slider::new(&mut body.restitution, 0.0..=1.0).text("Bounce"));
        }

        ui.separator();
        let mut goal = world.get::<&Goal>(entity).is_ok();
        if ui.checkbox(&mut goal, "Level goal").changed() {
            if goal {
                let _ = world.insert_one(entity, Goal(String::new()));
            } else {
                let _ = world.remove_one::<Goal>(entity);
            }
        }
        if let Ok(mut goal) = world.get::<&mut Goal>(entity) {
            ui.label("Next level file (empty: win)");
            ui.text_edit_singleline(&mut goal.0);
        }

        ui.separator();
        let mut scripted = world.get::<&Script>(entity).is_ok();
        if ui.checkbox(&mut scripted, "Lua script").changed() {
            if scripted {
                let _ = world.insert_one(entity, Script("player.lua".into()));
            } else {
                let _ = world.remove_one::<Script>(entity);
            }
        }
        if let Ok(mut script) = world.get::<&mut Script>(entity) {
            ui.text_edit_singleline(&mut script.0);
        }
    }

    /// Mouse in the scene: click to select, drag to move, right-drag to pan, scroll to zoom.
    fn viewport_mouse(&mut self, ui: &egui::Ui, viewport: Vec2) {
        let context = ui.ctx();
        let over_panel = context.egui_wants_pointer_input();
        let scale = context.pixels_per_point();
        let (pointer, pressed, down, pan, delta, scroll) = ui.input(|i| {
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
            self.handle = None;
            self.drag = None;
        }
        let Some(pointer) = pointer else { return };
        let world = self.camera.screen_to_world(vec2(pointer.x, pointer.y) * scale, viewport);

        if !over_panel {
            // Handles of the current selection come before picking another entity.
            let grabbed = self.selected.and_then(|e| {
                let t = *self.scene.world.get::<&Transform>(e).ok()?;
                Some((gizmo::hit(&t, self.camera.zoom, world)?, (t, world)))
            });
            if pressed && grabbed.is_some() {
                self.handle = grabbed;
            } else if pressed {
                self.selected = self.scene.pick(world);
                self.drag = self.selected.and_then(|e| {
                    self.scene.world.get::<&Transform>(e).ok().map(|t| t.position - world)
                });
            }
            if pan {
                self.camera.position += vec2(-delta.x, delta.y) * scale / self.camera.zoom;
            }
            self.camera.zoom = (self.camera.zoom * (scroll * 0.002).exp()).clamp(0.1, 10.0);
        }
        if let (Some((handle, start)), Some(entity)) = (self.handle, self.selected)
            && let Ok(mut t) = self.scene.world.get::<&mut Transform>(entity) {
                *t = gizmo::drag(handle, start, world);
            }
        if let (Some(offset), Some(entity)) = (self.drag, self.selected)
            && let Ok(mut t) = self.scene.world.get::<&mut Transform>(entity) {
                t.position = world + offset;
            }
    }
}

fn row(ui: &mut egui::Ui, label: &str, value: &mut f32, speed: f32) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(value).speed(speed));
    });
}

impl Game for Editor {
    fn start(&mut self, assets: &mut Assets) {
        self.file = "scene.json".to_owned();
        self.white = Some(assets.create_texture(1, 1, &[255; 4]));
        self.scan_assets();
        for _ in 0..3 {
            self.add_entity();
        }
        for (i, &entity) in self.scene.entities().iter().enumerate() {
            if let Ok(mut t) = self.scene.world.get::<&mut Transform>(entity) {
                t.position = vec2((i as f32 - 1.0) * 120.0, 0.0);
            }
        }
        self.audio = Audio::new();
        let game = beside_exe(export::GAME_FILE).filter(|path| path.is_file());
        if let Some(path) = game {
            self.player = true;
            match Scene::load(&path) {
                Ok(scene) => {
                    self.replace_scene(scene);
                    self.play();
                }
                Err(error) => self.status = format!("Cannot open the game: {error}"),
            }
            return;
        }
        // A packaged build opens its demo level when started without a scene.
        let demo = || beside_exe("demo.json").filter(|path| path.is_file());
        if let Some(path) = std::env::args_os().nth(1).map(PathBuf::from).or_else(demo) {
            match Scene::load(&path) {
                Ok(scene) => {
                    self.replace_scene(scene);
                    if let Some(name) = path.file_name() {
                        self.file = name.to_string_lossy().into_owned();
                    }
                }
                Err(error) => self.status = format!("Cannot open {}: {error}", path.display()),
            }
        }
        if let Ok(json) = self.scene.to_json() {
            self.history.reset(json);
        }
    }

    /// Esc must not throw away unsaved work.
    fn quit_on_escape(&self) -> bool {
        self.player
    }

    fn update(&mut self, dt: f32, input: &Input) {
        if let Some(runtime) = &mut self.runtime {
            self.clock += dt;
            self.scene.move_bodies(dt, BOUNDS);
            let mut errors = Vec::new();
            runtime.update(&mut self.scene, dt, input, &mut errors);
            for sound in runtime.take_sounds() {
                let half = (self.viewport_width / 2.0).max(1.0);
                let pan = (sound.x - self.camera.position.x) * self.camera.zoom / half;
                if let Err(error) = self.audio.play(&ASSET_DIR.as_path().join(&sound.file), pan) {
                    errors.push(error);
                }
            }
            if !errors.is_empty() {
                self.status = errors.join("; ");
            }
            let goal = runtime.take_goal();
            if let Some(next) = goal {
                self.reach_goal(&next);
            } else if input.just_pressed(KeyCode::KeyR) {
                self.restart_level();
            }
        }
        if self.player {
            self.follow_player();
        }
    }

    fn render(&mut self, batch: &mut SpriteBatch, assets: &mut Assets) {
        if self.mode_3d {
            return;
        }
        batch.camera = self.camera;
        if std::mem::take(&mut self.reload_missing) {
            assets.retry_missing();
        }
        let asset_dir = ASSET_DIR.as_path();
        let time = if self.snapshot.is_some() { self.clock } else { 0.0 };
        self.scene.draw(batch, assets, asset_dir, time);

        // Outline around the selected entity.
        let (Some(entity), Some(white)) = (self.selected, self.white) else { return };
        let Ok(t) = self.scene.world.get::<&Transform>(entity) else { return };
        let thick = 2.0 / self.camera.zoom;
        let half = t.size / 2.0;
        let turn = Vec2::from_angle(t.rotation);
        for (offset, size) in [
            (vec2(0.0, half.y), vec2(t.size.x, thick)),
            (vec2(0.0, -half.y), vec2(t.size.x, thick)),
            (vec2(half.x, 0.0), vec2(thick, t.size.y)),
            (vec2(-half.x, 0.0), vec2(thick, t.size.y)),
        ] {
            batch.draw(Sprite {
                rotation: t.rotation,
                ..Sprite::new(white, t.position + turn.rotate(offset), size)
            });
        }
        gizmo::draw(batch, white, &t, self.camera.zoom);
    }

    fn render_3d(&mut self, scene: &mut Scene3d, meshes: &mut Meshes) {
        if self.mode_3d {
            let dir = ASSET_DIR.as_path();
            self.view3d.render(&self.scene, self.selected, scene, meshes, dir);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, viewport: Vec2) {
        self.viewport_width = viewport.x;
        if self.player {
            self.draw_labels(ui, viewport);
            // A level with its own text does not need the built-in counter.
            let own_text = self.scene.world.query_mut::<&Label>().into_iter().next().is_some();
            let coins = if own_text { None } else { self.coin_label() };
            let text = [coins.unwrap_or_default(), self.status.clone()].join("  ");
            egui::Area::new(egui::Id::unique("hud")).fixed_pos([12.0, 12.0]).show(ui.ctx(), |ui| ui.heading(text));
            return;
        }
        self.shortcuts(ui);
        if !self.mode_3d {
            // Drawn first, so the panels cover any text behind them.
            self.draw_labels(ui, viewport);
        }
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::left("hierarchy").default_size(180.0).show(ui, |ui| self.hierarchy(ui));
        egui::Panel::right("inspector").default_size(220.0).show(ui, |ui| self.inspector(ui));
        egui::Panel::bottom("assets").show(ui, |ui| self.asset_browser(ui));
        if self.mode_3d {
            self.view3d.mouse(ui, viewport, &mut self.scene, &mut self.selected);
        } else {
            self.viewport_mouse(ui, viewport);
        }
        let edited = ui.input(|i| {
            i.pointer.any_released() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. }))
        });
        if edited && !ui.ctx().egui_wants_keyboard_input() {
            self.record();
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu=warn,naga=warn")).init();
    let exported = beside_exe(export::GAME_FILE).is_some_and(|path| path.is_file());
    cinder::run(if exported { "Game" } else { "Cinder Editor" }, Editor::default()).expect("event loop failed");
}
