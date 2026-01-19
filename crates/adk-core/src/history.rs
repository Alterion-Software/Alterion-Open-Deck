//! Undo and redo, as snapshots.
//!
//! What is snapshotted is the caller's business; the deck snapshots its slide
//! list, which is a list of `Arc`s, so a snapshot costs one pointer a slide
//! and only the slides an edit touched are ever copied.

/// The undo and redo stacks for snapshots of `T`.
#[derive(Debug, Clone)]
pub struct History<T> {
    undo: Vec<Step<T>>,
    redo: Vec<Step<T>>,
    limit: usize,
}

/// One step: what it was called, and what things were like before it.
#[derive(Debug, Clone)]
struct Step<T> {
    label: String,
    before: T,
}

/// How many steps are kept, as PowerPoint's default.
pub const DEFAULT_LIMIT: usize = 100;

impl<T> Default for History<T> {
    fn default() -> Self {
        Self::new(DEFAULT_LIMIT)
    }
}

impl<T> History<T> {
    pub fn new(limit: usize) -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), limit: limit.max(1) }
    }

    /// Record that an edit called `label` is about to change things that
    /// are now `before`. A new edit ends any redo.
    pub fn record(&mut self, label: impl Into<String>, before: T) {
        self.redo.clear();
        self.undo.push(Step { label: label.into(), before });
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
    }

    /// Step back: hand over what things are like `now`, get back what they
    /// were before the last edit.
    pub fn undo(&mut self, now: T) -> Option<T> {
        let step = self.undo.pop()?;
        self.redo.push(Step { label: step.label, before: now });
        Some(step.before)
    }

    pub fn redo(&mut self, now: T) -> Option<T> {
        let step = self.redo.pop()?;
        self.undo.push(Step { label: step.label, before: now });
        Some(step.before)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What Undo would undo, for its tooltip.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|step| step.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|step| step.label.as_str())
    }

    /// How many edits deep the history is: zero after every save point that
    /// matches, which is how "unsaved changes" can survive undo.
    pub fn depth(&self) -> usize {
        self.undo.len()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_walk_back_and_forth() {
        let mut history = History::default();
        let mut value = 1;
        history.record("add one", value);
        value += 1;
        history.record("double", value);
        value *= 2;
        assert_eq!(value, 4);
        assert_eq!(history.undo_label(), Some("double"));

        value = history.undo(value).unwrap();
        assert_eq!(value, 2);
        value = history.undo(value).unwrap();
        assert_eq!(value, 1);
        assert!(history.undo(value).is_none());
        assert!(history.can_redo());

        value = history.redo(value).unwrap();
        assert_eq!(value, 2);
        assert_eq!(history.redo_label(), Some("double"));
        value = history.redo(value).unwrap();
        assert_eq!(value, 4);
        assert!(!history.can_redo());
    }

    #[test]
    fn a_new_edit_ends_redo_and_old_steps_fall_off() {
        let mut history = History::new(2);
        history.record("a", 0);
        history.record("b", 1);
        history.record("c", 2);
        assert_eq!(history.depth(), 2);
        let back = history.undo(3).unwrap();
        assert_eq!(back, 2);
        history.record("d", back);
        assert!(!history.can_redo());
        history.clear();
        assert!(!history.can_undo());
    }
}
