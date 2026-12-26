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

#[cfg(test)]
mod tests {
    use super::*;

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
