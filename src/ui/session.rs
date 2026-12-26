use indexmap::IndexMap;
use marius::{
    ipynb::Document,
    notebook::{Cell, CellId, Kind},
};
use nsh_base::{EditorDiagnostic, EditorSelection};
use nsh_core::prelude::*;

use super::{
    execution::Runtime,
    files::{FileState, Workspace},
};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Row {
    pub id: CellId,
    pub cell: Signal<Cell>,
    pub collapsed: Signal<bool>,
    pub table_rows: Signal<std::collections::HashMap<usize, usize>>,
    pub last_run: Signal<Option<(u64, marius::kernel::Outcome)>>,
    pub selections: Signal<Vec<EditorSelection>>,
    pub diagnostics: Signal<Vec<EditorDiagnostic>>,
}

impl Row {
    pub fn output_toggle_label(self) -> &'static str {
        if self.collapsed.get() {
            "Show output"
        } else {
            "Collapse output"
        }
    }

    pub fn reset_output_view(self) {
        self.collapsed.set(false);
        self.table_rows.update(|tables| tables.clear());
    }

    pub fn toggle_output(self) {
        if self.cell.with_untracked(|cell| !cell.outputs.is_empty()) {
            self.collapsed.update(|value| *value = !*value);
        }
    }

    fn new(cell: Cell) -> Self {
        Self {
            id: cell.id,
            cell: signal(cell),
            collapsed: signal(false),
            table_rows: signal(Default::default()),
            last_run: signal(None),
            selections: signal(vec![]),
            diagnostics: signal(vec![]),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Session {
    pub owner: Owner,
    pub rows: Signal<IndexMap<CellId, Row>>,
    next_id: Stored<u64>,
    pub selected: Signal<usize>,
    pub editing: Signal<bool>,
    pub line_numbers: Signal<bool>,
    pub visible: Signal<Option<(usize, usize)>>,
    pub list: ElementRef,
    pub file: FileState,
    pub runtime: Runtime,
    pub kernels: super::kernels::Kernels,
    pub palette: Signal<Option<super::palette::Palette>>,
    pub server_open: Signal<bool>,
    pub widgets: super::widgets::Widgets,
    pub assist: super::assistance::Assistance,
}

impl Session {
    pub fn new(workspace: Workspace, mut document: Document) -> Self {
        if document.cells.is_empty() {
            document
                .cells
                .push(Cell::new(CellId(1), String::new(), Kind::Code));
        }
        let rows = document
            .cells
            .into_iter()
            .map(|cell| (cell.id, Row::new(cell)))
            .collect::<IndexMap<_, _>>();
        let file = FileState::new(workspace, document.origin, document.fields);
        let session = Self {
            owner: Owner::current(),
            next_id: stored(rows.len() as u64 + 1),
            rows: signal(rows),
            selected: signal(0),
            editing: signal(false),
            line_numbers: signal(false),
            visible: signal(None),
            list: element_ref(),
            file,
            runtime: Runtime::new(),
            kernels: super::kernels::Kernels::new(),
            palette: signal(None),
            server_open: signal(false),
            widgets: super::widgets::Widgets::new(),
            assist: super::assistance::Assistance::new(),
        };
        session.bind_keys();
        session.bind_files();
        session.watch_diagnostics();
        session.discover();
        session
    }

    pub fn len(self) -> usize {
        self.rows.with(IndexMap::len)
    }

    pub fn is_blank(self) -> bool {
        self.len() == 1
            && self.file.path.with(Option::is_none)
            && self.current().cell.with(|cell| {
                cell.kind == Kind::Code
                    && cell.source().is_empty()
                    && cell.count.is_none()
                    && cell.outputs.is_empty()
            })
    }

    pub fn current(self) -> Row {
        self.rows
            .with(|rows| rows[self.selected.get().min(rows.len() - 1)])
    }

    pub fn select(self, index: usize, editing: bool) {
        self.selected.set(index);
        self.editing.set(editing);
    }

    pub fn jump(self, index: usize) {
        self.select(index, false);
        self.list
            .scroll_to_index(index as u32, Percentage(0.25), px(0.0), false);
    }

    fn reveal(self, index: usize) {
        if self
            .visible
            .get_untracked()
            .is_some_and(|(start, end)| index > start && index < end)
        {
            self.select(index, false);
        } else {
            self.jump(index);
        }
    }

    pub fn step(self, delta: isize) {
        self.reveal(
            self.selected
                .get_untracked()
                .saturating_add_signed(delta)
                .min(self.len() - 1),
        );
    }

    fn blank(self, kind: Kind) -> Row {
        let id = self.next_id.with(|id| {
            *id += 1;
            CellId(*id - 1)
        });
        self.owner
            .run(|| Row::new(Cell::new(id, String::new(), kind)))
    }

    pub fn begin_edit(self) {
        self.reveal(self.selected.get_untracked());
        self.editing.set(true);
    }

    pub fn insert(self, kind: Kind) {
        self.insert_at(self.selected.get_untracked() + 1, kind);
    }

    pub fn insert_above(self) {
        self.insert_at(self.selected.get_untracked(), Kind::Code);
    }

    pub fn insert_after(self, anchor: Option<CellId>, kind: Kind) {
        let index = match anchor {
            None => 0,
            Some(id) => {
                let Some(index) = self.rows.with_untracked(|rows| rows.get_index_of(&id)) else {
                    return;
                };
                index + 1
            }
        };
        self.insert_at(index, kind);
    }

    fn insert_at(self, index: usize, kind: Kind) {
        let row = self.blank(kind);
        self.rows.update(|rows| {
            rows.shift_insert(index, row.id, row);
        });
        self.file.changed();
        self.reveal(index);
        self.editing.set(true);
    }

    pub fn move_cell(self, delta: isize) {
        let from = self.selected.get_untracked();
        let to = from.saturating_add_signed(delta).min(self.len() - 1);
        if from == to {
            return;
        }
        batch(|| {
            self.rows.update(|rows| rows.move_index(from, to));
            self.reveal(to);
        });
        self.file.changed();
    }

    pub fn toggle_line_numbers(self) {
        self.line_numbers.update(|show| *show = !*show);
    }

    pub fn advance(self) {
        if self.selected.get_untracked() + 1 == self.len() {
            self.insert(Kind::Code);
        } else {
            self.step(1);
        }
    }

    pub fn delete(self) {
        let row = self.current();
        if row.cell.with_untracked(|cell| {
            cell.source().is_empty()
                && cell.outputs.is_empty()
                && !cell.fields.contains_key("attachments")
        }) {
            self.remove_selected();
            return;
        }
        self.owner.run(|| {
            spawn(async move {
                let answer = nsh_base::alert_dialog()
                    .title("Delete this cell?")
                    .description(
                        "This removes the cell and its outputs. You cannot undo this action.",
                    )
                    .cancel("cancel", "Cancel")
                    .destructive("delete", "Delete")
                    .show()
                    .await;
                if self.current().id == row.id
                    && matches!(answer, Ok(reply) if reply.action.as_deref() == Some("delete"))
                {
                    self.remove_selected();
                }
            })
        });
    }

    fn remove_selected(self) {
        let index = self.selected.get_untracked();
        let removed = self.current();
        self.runtime.forget_displays(removed.id);
        self.editing.set(false);
        if self.len() == 1 {
            let blank = self.blank(Kind::Code);
            self.rows.set(IndexMap::from([(blank.id, blank)]));
        } else {
            self.selected.set(index.min(self.len() - 2));
            self.rows.update(|rows| {
                rows.shift_remove_index(index);
            });
        }
        // Release the deleted source, history and image buffers immediately.
        removed
            .cell
            .set(Cell::new(removed.id, String::new(), Kind::Code));
        removed.selections.set(vec![]);
        self.file.changed();
    }

    pub fn change_kind(self, kind: Kind) {
        let row = self.current();
        if row.cell.with(|cell| cell.kind == kind) {
            return;
        }
        if row
            .cell
            .with(|cell| cell.fields.contains_key("attachments"))
            && kind == Kind::Code
        {
            super::files::message("This cell has attachments. Keep it as Markdown or Raw.");
            return;
        }
        self.editing.set(false);
        self.runtime.forget_displays(row.id);
        row.reset_output_view();
        row.last_run.set(None);
        row.cell.update(|cell| {
            cell.kind = kind;
            cell.outputs.clear();
            cell.count = None;
        });
        self.source_changed(row);
    }

    pub fn clear(self) {
        let row = self.current();
        self.runtime.forget_displays(row.id);
        row.reset_output_view();
        row.last_run.set(None);
        if row
            .cell
            .with(|cell| cell.outputs.is_empty() && cell.count.is_none())
        {
            return;
        }
        row.cell.update(|cell| {
            cell.outputs.clear();
            cell.count = None;
        });
        self.file.changed();
    }
}
