use std::collections::HashSet;
use winit::keyboard::KeyCode;

/// Which keys are held down right now.
#[derive(Default)]
pub struct Input {
    held: HashSet<KeyCode>,
}

impl Input {
    pub fn is_down(&self, key: KeyCode) -> bool {
        self.held.contains(&key)
    }

    pub(crate) fn set(&mut self, key: KeyCode, down: bool) {
        if down {
            self.held.insert(key);
        } else {
            self.held.remove(&key);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }
}
