use std::collections::VecDeque;
use std::sync::Arc;

const MAX_EDITS: usize = 100;
const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Edit {
    start: usize,
    removed: String,
    inserted: String,
}

// Compare full blocks before locating the exact boundary inside the last block.
// This keeps an edit in the middle of a long line from walking it byte by byte.
fn matching_bytes(a: &[u8], b: &[u8], reverse: bool) -> usize {
    const BLOCK: usize = 2048;
    fn equal_blocks<'a>(
        a: impl Iterator<Item = &'a [u8]>,
        b: impl Iterator<Item = &'a [u8]>,
    ) -> usize {
        a.zip(b)
            .take_while(|(x, y)| x == y)
            .map(|(x, _)| x.len())
            .sum()
    }
    let len = a.len().min(b.len());
    if reverse {
        let matched = equal_blocks(a.rchunks(BLOCK), b.rchunks(BLOCK));
        let end_a = a.len() - matched;
        let end_b = b.len() - matched;
        matched
            + a[..end_a]
                .iter()
                .rev()
                .zip(b[..end_b].iter().rev())
                .take_while(|(x, y)| x == y)
                .count()
    } else if a[..len] == b[..len] {
        len
    } else {
        let matched = equal_blocks(a.chunks(BLOCK), b.chunks(BLOCK));
        matched
            + a[matched..]
                .iter()
                .zip(&b[matched..])
                .take_while(|(x, y)| x == y)
                .count()
    }
}

impl Edit {
    fn between(old: &str, new: &str) -> Self {
        let matched = matching_bytes(old.as_bytes(), new.as_bytes(), false);
        let start = old.floor_char_boundary(matched);
        // A shared byte suffix can start inside a multibyte character.
        let matched = matching_bytes(&old.as_bytes()[start..], &new.as_bytes()[start..], true);
        let suffix = old.len() - old.ceil_char_boundary(old.len() - matched);
        Self {
            start,
            removed: old[start..old.len() - suffix].to_owned(),
            inserted: new[start..new.len() - suffix].to_owned(),
        }
    }

    fn apply(&self, source: &mut Arc<String>, reverse: bool) {
        let (from, to) = if reverse {
            (&self.inserted, &self.removed)
        } else {
            (&self.removed, &self.inserted)
        };
        Arc::make_mut(source).replace_range(self.start..self.start + from.len(), to);
    }

    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct History {
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    undo_bytes: usize,
    pub revision: u64,
}

impl History {
    pub fn record(&mut self, source: &mut Arc<String>, next: &str) {
        if source.as_str() == next {
            return;
        }
        let edit = Edit::between(source, next);
        self.revision += 1;
        edit.apply(source, false);
        self.redo.clear();
        self.undo_bytes += edit.bytes();
        self.undo.push_back(edit);
        // Always allow undo of the latest edit, including a large paste.
        while self.undo.len() > 1 && (self.undo.len() > MAX_EDITS || self.undo_bytes > MAX_BYTES) {
            self.undo_bytes -= self.undo.pop_front().unwrap().bytes();
        }
    }

    pub fn undo(&mut self, source: &mut Arc<String>) -> Option<usize> {
        let edit = self.undo.pop_back()?;
        let end = edit.start + edit.removed.len();
        self.undo_bytes -= edit.bytes();
        self.revision += 1;
        edit.apply(source, true);
        self.redo.push(edit);
        Some(end)
    }

    pub fn redo(&mut self, source: &mut Arc<String>) -> Option<usize> {
        let edit = self.redo.pop()?;
        let end = edit.start + edit.inserted.len();
        self.undo_bytes += edit.bytes();
        self.revision += 1;
        edit.apply(source, false);
        self.undo.push_back(edit);
        Some(end)
    }
}

/// An inverse cell operation and the selection on either side of it.
/// The caller supplies the operation so it can retain view state with removed cells.
struct Step<T> {
    inverse: T,
    before: usize,
    after: usize,
}

/// Notebook-wide history is separate from each cell's source edits.
pub struct CellHistory<T> {
    undo: VecDeque<Step<T>>,
    redo: Vec<Step<T>>,
}

impl<T> Default for CellHistory<T> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }
}

impl<T> CellHistory<T> {
    pub fn next_operation(&self, redo: bool) -> Option<&T> {
        if redo {
            self.redo.last()
        } else {
            self.undo.back()
        }
        .map(|step| &step.inverse)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Invalidate superseded state on both sides of the current history position.
    pub fn retain_mut(&mut self, mut keep: impl FnMut(&mut T) -> bool) {
        self.undo.retain_mut(|step| keep(&mut step.inverse));
        self.redo.retain_mut(|step| keep(&mut step.inverse));
    }

    pub fn record(&mut self, inverse: T, before: usize, after: usize) {
        self.redo.clear();
        self.undo.push_back(Step {
            inverse,
            before,
            after,
        });
        if self.undo.len() > MAX_EDITS {
            self.undo.pop_front();
        }
    }

    // Capture the other direction at replay time. An inserted cell may have
    // acquired new text or outputs since the original operation.
    pub fn undo(&mut self, apply: impl FnOnce(T) -> T) -> Option<usize> {
        let mut step = self.undo.pop_back()?;
        step.inverse = apply(step.inverse);
        let index = step.before;
        self.redo.push(step);
        Some(index)
    }

    pub fn redo(&mut self, apply: impl FnOnce(T) -> T) -> Option<usize> {
        let mut step = self.redo.pop()?;
        step.inverse = apply(step.inverse);
        let index = step.after;
        self.undo.push_back(step);
        Some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_history_bounds_retained_steps_and_discards_only_the_redo_branch() {
        let mut history = CellHistory::default();
        for i in 0..=MAX_EDITS {
            history.record(i, i, i + 1);
        }
        assert_eq!(history.undo(|v| v + 1), Some(MAX_EDITS));
        assert_eq!(history.redo(|v| v - 1), Some(MAX_EDITS + 1));
        for i in (1..=MAX_EDITS).rev() {
            assert_eq!(history.undo(|v| v), Some(i));
        }
        assert!(!history.can_undo());
        assert!(history.can_redo());
        history.record(123, 1, 2);
        assert!(!history.can_redo());
        assert_eq!(history.undo(|v| v), Some(1));
    }

    #[test]
    fn round_trip_edit_boundaries() {
        for a in ["", "a🪐b", "a🌐b", "é", "aañ", "abc", "e\u{301}"] {
            for b in ["", "a🌕b", "è", "bbı", "abcd", "abc", "🪐b"] {
                let mut source = Arc::new(a.to_owned());
                let edit = Edit::between(a, b);
                edit.apply(&mut source, false);
                assert_eq!(source.as_str(), b);
                edit.apply(&mut source, true);
                assert_eq!(source.as_str(), a);
            }
        }
    }

    #[test]
    fn small_edits_retain_only_the_changes() {
        let mut history = History::default();
        let mut text = "a".repeat(256 * 1024);
        let mut source = Arc::new(text.clone());
        for _ in 0..120 {
            text.push('b');
            history.record(&mut source, &text);
        }
        assert_eq!(history.undo_bytes, MAX_EDITS);
        history.record(&mut source, &"z".repeat(MAX_BYTES + 1));
        assert_eq!(history.undo.len(), 1);
        assert_eq!(history.undo(&mut source), Some(text.len()));
        assert_eq!(&*source, &text);
    }
}
