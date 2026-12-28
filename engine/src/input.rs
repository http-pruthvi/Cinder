use std::collections::HashSet;
use winit::keyboard::KeyCode;

/// Which keys are held down right now.
#[derive(Default)]
pub struct Input {
    held: HashSet<KeyCode>,
    pressed: HashSet<KeyCode>,
}

impl Input {
    pub fn is_down(&self, key: KeyCode) -> bool {
        self.held.contains(&key)
    }

    /// True only in the first update after the key goes down.
    pub fn just_pressed(&self, key: KeyCode) -> bool {
        self.pressed.contains(&key)
    }

    pub(crate) fn end_update(&mut self) {
        self.pressed.clear();
    }

    pub(crate) fn set(&mut self, key: KeyCode, down: bool) {
        if down {
            // Key repeat must not count as a new press.
            if self.held.insert(key) {
                self.pressed.insert(key);
            }
        } else {
            self.held.remove(&key);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.held.clear();
        self.pressed.clear();
    }
}
