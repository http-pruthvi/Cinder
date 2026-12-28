//! Sound playback with left/right panning.

use std::{collections::HashMap, path::{Path, PathBuf}};

use kira::{sound::static_sound::StaticSoundData, AudioManager, AudioManagerSettings, DefaultBackend};

#[derive(Default)]
pub struct Audio {
    /// `None` when the computer has no usable sound device.
    manager: Option<AudioManager<DefaultBackend>>,
    sounds: HashMap<PathBuf, StaticSoundData>,
}

impl Audio {
    pub fn new() -> Self {
        let manager = AudioManager::new(AudioManagerSettings::default())
            .map_err(|error| log::warn!("no audio: {error}"))
            .ok();
        Self { manager, sounds: HashMap::new() }
    }

    /// Plays a sound file. `pan` runs from -1 (left) to 1 (right).
    pub fn play(&mut self, path: &Path, pan: f32) -> Result<(), String> {
        let Some(manager) = &mut self.manager else { return Ok(()) };
        if !self.sounds.contains_key(path) {
            let data = StaticSoundData::from_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
            self.sounds.insert(path.to_owned(), data);
        }
        let sound = self.sounds[path].panning(pan.clamp(-1.0, 1.0));
        manager.play(sound).map(drop).map_err(|e| e.to_string())
    }
}
