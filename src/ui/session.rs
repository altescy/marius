mod edits;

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

// Output controls share a lifetime. Keep one signal per cell and allocate
// table pagination state only when a table is expanded.
#[derive(Clone, Default, PartialEq)]
pub(super) struct OutputView {
    pub collapsed: bool,
    pub last_run: Option<marius::kernel::Outcome>,
    pub table_rows: std::collections::HashMap<usize, usize>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Row {
    pub id: CellId,
    pub cell: Signal<Cell>,
    pub output_view: Signal<OutputView>,
    pub selections: Signal<Vec<EditorSelection>>,
    pub diagnostics: Signal<Vec<EditorDiagnostic>>,
}

impl Row {
    pub fn collapsed(self) -> bool {
        self.output_view.with(|view| view.collapsed)
    }

    pub fn output_toggle_label(self) -> &'static str {
        if self.collapsed() {
            "Show output"
        } else {
            "Collapse output"
        }
    }

    pub fn reset_output_view(self) {
        self.output_view.set(OutputView::default());
    }

    pub fn set_last_run(self, outcome: Option<marius::kernel::Outcome>) {
        if self
            .output_view
            .with_untracked(|view| view.last_run != outcome)
        {
            self.output_view.update(|view| view.last_run = outcome);
        }
    }

    pub fn toggle_output(self) {
        if self.cell.with_untracked(|cell| !cell.outputs.is_empty()) {
            self.output_view
                .update(|view| view.collapsed = !view.collapsed);
        }
    }

    fn new(cell: Cell) -> Self {
        Self {
            id: cell.id,
            cell: signal(cell),
            output_view: signal(OutputView::default()),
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
    clipboard: Signal<Option<Cell>>,
    history: Stored<marius::notebook::CellHistory<edits::Edit>>,
    pub selected: Signal<usize>,
    pub editing: Signal<bool>,
    pub diagnostic_index: Signal<usize>,
    pub diagnostic_anchor: Signal<Option<super::diagnostics::Anchor>>,
    pub line_numbers: Signal<bool>,
    pub visible: Signal<Option<(usize, usize)>>,
    pub list: ElementRef,
    pub markdown: Stored<super::markdown::Cache>,
    pub outline: super::outline::Outline,
    pub file: FileState,
    pub runtime: Runtime,
    pub kernels: super::kernels::Kernels,
    pub palette: Signal<Option<super::palette::Palette>>,
    pub recent_commands: Stored<Vec<SharedString>>,
    pub server_open: Signal<bool>,
    pub widgets: super::widgets::Widgets,
    pub agent: super::agent::Panel,
    pub assist: super::assistance::Assistance,
}

impl Session {
    pub fn new(workspace: Workspace, mut document: Document) -> Self {
        if document.cells.is_empty() {
            document
                .cells
                .push(Cell::new(CellId(1), String::new(), Kind::Code));
        }
        let file = FileState::new(workspace, &document);
        let rows = document
            .cells
            .into_iter()
            .map(|cell| (cell.id, Row::new(cell)))
            .collect::<IndexMap<_, _>>();
        let session = Self {
            owner: Owner::current(),
            next_id: stored(rows.len() as u64 + 1),
            rows: signal(rows),
            clipboard: workspace.cell_clipboard(),
            history: stored(Default::default()),
            selected: signal(0),
            editing: signal(false),
            diagnostic_index: signal(0),
            diagnostic_anchor: signal(None),
            line_numbers: signal(false),
            visible: signal(None),
            list: element_ref(),
            markdown: stored(Default::default()),
            outline: super::outline::Outline::new(),
            file,
            runtime: Runtime::new(),
            kernels: super::kernels::Kernels::new(),
            palette: signal(None),
            recent_commands: stored(Vec::new()),
            server_open: signal(false),
            widgets: super::widgets::Widgets::new(),
            agent: super::agent::Panel::new(),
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

    pub fn begin_edit(self) {
        self.reveal(self.selected.get_untracked());
        self.editing.set(true);
    }

    pub fn insert(self, kind: Kind) {
        self.insert_at(self.selected.get_untracked() + 1, kind);
    }

    pub fn insert_above(self, kind: Kind) {
        self.insert_at(self.selected.get_untracked(), kind);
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
}
