//! Undo and redo as whole-scene snapshots.

const LIMIT: usize = 100;

#[derive(Default)]
pub struct History {
    past: Vec<String>,
    current: String,
    future: Vec<String>,
}

impl History {
    /// Forgets everything and starts from `scene`.
    pub fn reset(&mut self, scene: String) {
        *self = Self { current: scene, ..Self::default() };
    }

    pub fn record(&mut self, scene: String) {
        if scene == self.current {
            return;
        }
        self.past.push(std::mem::replace(&mut self.current, scene));
        if self.past.len() > LIMIT {
            self.past.remove(0);
        }
        self.future.clear();
    }

    pub fn undo(&mut self) -> Option<&str> {
        let previous = self.past.pop()?;
        self.future.push(std::mem::replace(&mut self.current, previous));
        Some(&self.current)
    }

    pub fn redo(&mut self) -> Option<&str> {
        let next = self.future.pop()?;
        self.past.push(std::mem::replace(&mut self.current, next));
        Some(&self.current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_walk_the_snapshots() {
        let mut history = History::default();
        history.reset("a".into());
        history.record("b".into());
        history.record("b".into());
        history.record("c".into());
        assert_eq!(history.undo(), Some("b"));
        assert_eq!(history.undo(), Some("a"));
        assert_eq!(history.undo(), None);
        assert_eq!(history.redo(), Some("b"));
        history.record("d".into());
        assert_eq!(history.redo(), None);
    }
}
