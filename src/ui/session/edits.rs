//! Reversible changes to notebook rows. Source edits and kernel events stay
//! outside this history, so moving a cell never rewinds its contents.
use marius::notebook::{Cell, CellId, Kind, Output};
use nsh_core::prelude::*;

use super::{Row, Session};

pub(super) enum Edit {
    Insert(usize, Box<Detached>),
    Remove(usize),
    ReplaceOnly(Box<Detached>),
    Move {
        from: usize,
        to: usize,
    },
    State {
        cell: Signal<Cell>,
        kind: Option<Kind>,
        outputs: Vec<Output>,
        count: Option<usize>,
        output_source: Option<std::sync::Arc<String>>,
    },
}

// Signals live for the whole session. Move the cell out of its signal while
// detached so discarding a history branch also frees its source and outputs.
pub(super) struct Detached {
    row: Row,
    cell: Cell,
}

impl Detached {
    fn attach(self) -> Row {
        let row = Row {
            id: self.cell.id,
            ..self.row
        };
        row.cell.set(self.cell);
        row
    }
}

impl Session {
    // The signal follows the row through moves and delete/undo, even when its
    // execution ID changes. A kind change remains reversible after a new run.
    pub fn invalidate_output_history(self, row: Row) {
        self.history.with(|history| {
            history.retain_mut(|edit| {
                if let Edit::State {
                    cell,
                    kind,
                    outputs,
                    count,
                    output_source,
                } = edit
                    && *cell == row.cell
                {
                    outputs.clear();
                    *count = None;
                    *output_source = None;
                    return kind.is_some();
                }
                true
            });
        });
    }

    fn new_id(self) -> CellId {
        self.next_id.with(|id| {
            let next = CellId(*id);
            *id += 1;
            next
        })
    }

    fn detach(self, row: Row) -> Box<Detached> {
        self.runtime.forget_displays(row.id);
        row.set_last_run(None);
        row.diagnostics.set(Vec::new());
        // Reactivating a removed cell must not accept a pending kernel
        // response for its old session ID. Keep its on-disk ID intact.
        let mut cell = Cell::new(row.id, String::new(), Kind::Code);
        row.cell.update(|live| std::mem::swap(live, &mut cell));
        cell.id = self.new_id();
        Box::new(Detached { row, cell })
    }

    fn insert_row(self, index: usize, row: Row) {
        self.rows.update(|rows| {
            rows.shift_insert(index, row.id, row);
        });
    }

    // Positions are valid in both directions because every structural change
    // passes through this history, regardless of the current selection.
    fn apply(self, edit: Edit) -> Edit {
        match edit {
            Edit::Insert(index, cell) => {
                self.insert_row(index, cell.attach());
                Edit::Remove(index)
            }
            Edit::Remove(index) => {
                let row = self.rows.with_untracked(|rows| rows[index]);
                self.rows.update(|rows| {
                    rows.shift_remove_index(index);
                });
                Edit::Insert(index, self.detach(row))
            }
            Edit::ReplaceOnly(cell) => {
                let old = self.current();
                let row = cell.attach();
                self.rows.set(indexmap::IndexMap::from([(row.id, row)]));
                Edit::ReplaceOnly(self.detach(old))
            }
            Edit::Move { from, to } => {
                self.rows.update(|rows| rows.move_index(from, to));
                Edit::Move { from: to, to: from }
            }
            Edit::State {
                cell,
                mut kind,
                mut outputs,
                mut count,
                mut output_source,
            } => {
                let id = cell.with_untracked(|c| c.id);
                let row = self.rows.with_untracked(|rows| rows[&id]);
                self.runtime.forget_displays(id);
                row.reset_output_view();
                cell.update(|cell| {
                    if let Some(kind) = &mut kind {
                        std::mem::swap(kind, &mut cell.kind);
                    }
                    std::mem::swap(&mut outputs, &mut cell.outputs);
                    std::mem::swap(&mut count, &mut cell.count);
                    // A clear during a run can still be followed by more
                    // output from the same submission.
                    if self.runtime.running() != Some(id) {
                        std::mem::swap(&mut output_source, &mut cell.output_source);
                    }
                });
                if let Some(previous) = kind {
                    let current = cell.with_untracked(|c| c.kind);
                    if [previous, current].contains(&Kind::Code) {
                        self.invalidate_diagnostics(row);
                    }
                    if [previous, current].contains(&Kind::Markdown) {
                        self.outline.markdown_changed();
                    }
                }
                Edit::State {
                    cell,
                    kind,
                    outputs,
                    count,
                    output_source,
                }
            }
        }
    }

    fn record(self, inverse: Edit, after: usize, preserve: Option<CellId>) {
        let retained = preserve.and_then(|id| self.index_of(id));
        let after = retained.unwrap_or(after);
        let before = self.selected.get_untracked();
        self.history
            .with(|history| history.record(inverse, before, after));
        if retained.is_some() {
            self.selected.set(after);
        } else {
            self.reveal(after);
        }
        self.document_changed(None);
    }

    fn can_replay(self, redo: bool) -> bool {
        self.history
            .with(|history| match history.next_operation(redo) {
                Some(Edit::State {
                    cell,
                    kind: Some(_),
                    ..
                }) => !self.runtime.dispatched(cell.with_untracked(|c| c.id)),
                Some(_) => true,
                None => false,
            })
    }

    pub fn can_undo_cell(self) -> bool {
        self.can_replay(false)
    }

    pub fn can_redo_cell(self) -> bool {
        self.can_replay(true)
    }

    pub fn undo_cell(self) {
        self.replay(false);
    }

    pub fn redo_cell(self) {
        self.replay(true);
    }

    fn replay(self, redo: bool) {
        if !self.can_replay(redo) {
            return;
        }
        batch(|| {
            let index = self.history.with(|history| {
                if redo {
                    history.redo(|edit| self.apply(edit))
                } else {
                    history.undo(|edit| self.apply(edit))
                }
            });
            if let Some(index) = index {
                self.reveal(index);
                self.document_changed(None);
            }
        });
    }

    pub fn index_of(self, id: CellId) -> Option<usize> {
        self.rows.with_untracked(|rows| rows.get_index_of(&id))
    }

    pub fn replace_source(self, row: Row, source: &str) {
        if row.cell.with_untracked(|cell| cell.source() != source) {
            row.selections.set(vec![]);
            row.cell.update(|cell| cell.edit(source));
            self.source_changed(row);
        }
    }

    // Background operations keep the user's selection and editor in place.
    pub fn insert_source(self, index: usize, kind: Kind, source: String, focus: bool) -> CellId {
        let id = self.new_id();
        self.add_cell(index, Cell::new(id, source, kind), focus.then_some(true));
        id
    }

    fn add_cell(self, index: usize, cell: Cell, focus: Option<bool>) {
        let preserve = focus.is_none().then(|| self.current().id);
        batch(|| {
            let row = self.owner.run(|| Row::new(cell));
            self.insert_row(index, row);
            self.record(Edit::Remove(index), index, preserve);
            if let Some(edit) = focus {
                self.editing.set(edit);
            }
        });
    }

    pub(super) fn insert_at(self, index: usize, kind: Kind) {
        self.insert_source(index, kind, String::new(), true);
    }

    pub fn copy_cell(self) {
        self.clipboard
            .set(Some(self.current().cell.with_untracked(Cell::snapshot)));
    }

    pub fn cut_cell(self) {
        self.copy_cell();
        self.delete();
    }

    pub fn can_paste_cell(self) -> bool {
        self.clipboard.with(Option::is_some)
    }

    pub fn paste_cell(self, above: bool) {
        if let Some(cell) = self
            .clipboard
            .with_untracked(|clip| clip.as_ref().map(|c| c.duplicate(self.new_id())))
        {
            self.add_cell(
                self.selected.get_untracked() + usize::from(!above),
                cell,
                Some(false),
            );
        }
    }

    pub fn duplicate_cell(self) {
        let cell = self
            .current()
            .cell
            .with_untracked(|c| c.duplicate(self.new_id()));
        self.add_cell(self.selected.get_untracked() + 1, cell, Some(false));
    }

    pub fn move_cell(self, delta: isize) {
        let from = self.selected.get_untracked();
        let to = from.saturating_add_signed(delta).min(self.len() - 1);
        self.move_row(from, to, false);
    }

    pub fn move_row(self, from: usize, to: usize, keep_selection: bool) {
        if from != to {
            let preserve = keep_selection.then(|| self.current().id);
            batch(|| self.record(self.apply(Edit::Move { from, to }), to, preserve));
        }
    }

    pub fn delete(self) {
        self.remove_row(self.selected.get_untracked());
    }

    pub fn remove_row(self, index: usize) {
        let selected = self.current().id;
        batch(|| {
            let inverse = if self.len() == 1 {
                let old = self.current();
                let blank = self
                    .owner
                    .run(|| Row::new(Cell::new(self.new_id(), String::new(), Kind::Code)));
                self.rows.set(indexmap::IndexMap::from([(blank.id, blank)]));
                Edit::ReplaceOnly(self.detach(old))
            } else {
                self.apply(Edit::Remove(index))
            };
            self.record(inverse, index.min(self.len() - 1), Some(selected));
        });
    }

    pub fn change_kind(self, kind: Kind) {
        let row = self.current();
        if self.runtime.dispatched(row.id) || row.cell.with_untracked(|cell| cell.kind == kind) {
            return;
        }
        if kind == Kind::Code
            && row
                .cell
                .with_untracked(|cell| cell.fields.contains_key("attachments"))
        {
            crate::ui::files::message("This cell has attachments. Keep it as Markdown or Raw.");
            return;
        }
        self.reset_cell(Some(kind));
    }

    pub fn clear(self) {
        let row = self.current();
        if row
            .cell
            .with_untracked(|cell| !cell.outputs.is_empty() || cell.count.is_some())
        {
            self.reset_cell(None);
        } else {
            row.set_last_run(None);
        }
    }

    fn reset_cell(self, kind: Option<Kind>) {
        let index = self.selected.get_untracked();
        batch(|| {
            let inverse = self.apply(Edit::State {
                cell: self.current().cell,
                kind,
                outputs: vec![],
                count: None,
                output_source: None,
            });
            self.record(inverse, index, None);
        });
    }
}
