use marius::{
    kernel::{self, Client, Event, Outcome, Request, Target},
    notebook::{Cell, CellId, Kind, Output},
};
use nsh_base::alert_dialog;
use nsh_core::prelude::*;
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use super::{
    files::message,
    session::{Row, Session},
};

#[derive(Clone, Copy)]
pub(super) enum AfterRun {
    Stay,
    Advance,
    Insert,
}

#[derive(Clone, Copy)]
pub(super) enum RunRange {
    All,
    Above,
    Below,
}

impl RunRange {
    fn indices(self, s: Session) -> std::ops::Range<usize> {
        let len = s.len();
        match self {
            Self::All => 0..len,
            Self::Above => 0..s.selected.get().min(len),
            Self::Below => (s.selected.get() + 1).min(len)..len,
        }
    }

    fn confirmation(self) -> &'static str {
        match self {
            Self::All => "Run all nonempty code cells in this notebook?",
            Self::Above => "Run all nonempty code cells above the selected cell?",
            Self::Below => "Run all nonempty code cells below the selected cell?",
        }
    }
}

impl Session {
    fn after_run(self, action: AfterRun) {
        match action {
            AfterRun::Stay => {}
            AfterRun::Advance => self.advance(),
            AfterRun::Insert => self.insert(Kind::Code),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Submission {
    cell: CellId,
    code: Arc<String>,
    revision: u64,
    progress: Option<(usize, usize)>,
}

fn executable(cell: &Cell) -> bool {
    cell.kind == Kind::Code && !cell.source().trim().is_empty()
}

impl Submission {
    fn snapshot(row: Row) -> Option<Self> {
        row.cell.with_untracked(|cell| {
            executable(cell).then(|| Self {
                cell: row.id,
                code: cell.shared_source(),
                revision: cell.source_revision(),
                progress: None,
            })
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Runtime {
    client: Stored<Option<Client>>,
    generation: Stored<u64>,
    choosing: Signal<bool>,
    stopping: Signal<bool>,
    displays: Stored<HashMap<String, Vec<(CellId, usize)>>>,
    // Only the front request reaches the kernel. The rest remain cancellable here.
    submitted: Signal<VecDeque<Submission>>,
    pub pending: Memo<usize>,
    pub running: Signal<Option<CellId>>,
    connected: Signal<bool>,
    ready: Signal<bool>,
}

impl Runtime {
    pub fn new() -> Self {
        let submitted = signal(VecDeque::new());
        Self {
            client: stored(None),
            generation: stored(0),
            choosing: signal(false),
            stopping: signal(false),
            displays: stored(HashMap::new()),
            submitted,
            pending: computed(move || submitted.with(VecDeque::len)),
            running: signal(None),
            connected: signal(false),
            ready: signal(false),
        }
    }

    pub fn generation(self) -> u64 {
        self.generation.get()
    }
    pub fn choosing(self) -> bool {
        self.choosing.get()
    }
    pub fn connected(self) -> bool {
        self.connected.get()
    }

    pub fn progress(self) -> Option<(usize, usize)> {
        self.submitted
            .with(|queue| queue.front().and_then(|entry| entry.progress))
    }

    fn starting(self) -> bool {
        self.connected.get() && !self.ready.get()
    }

    pub fn stopping(self) -> bool {
        self.stopping.get()
    }

    fn interrupt_active(self) {
        self.client.with(|client| {
            if let Some(client) = client {
                client.interrupt();
            }
        });
    }

    pub fn queued(self, id: CellId) -> bool {
        self.submitted
            .with(|requests| requests.iter().any(|entry| entry.cell == id))
    }

    pub fn forget_displays(self, cell: CellId) {
        self.displays.with(|displays| {
            displays.retain(|_, targets| {
                targets.retain(|&(id, _)| id != cell);
                !targets.is_empty()
            });
        });
    }

    pub fn status(self) -> String {
        if self.stopping.get() {
            "Stopping…".into()
        } else if self.starting() {
            "Starting kernel…".into()
        } else if self.running.get().is_some() {
            match self.pending.get().saturating_sub(1) {
                0 => "Running".into(),
                queued => format!("Running · {queued} queued"),
            }
        } else if self.pending.get() > 0 {
            "Queued".into()
        } else if self.connected.get() {
            "Idle".into()
        } else {
            "Disconnected".into()
        }
    }
}

impl Session {
    pub fn reset_kernel(self) {
        let rt = self.runtime;
        rt.generation.with(|n| *n += 1);
        rt.client.replace(None);
        rt.displays.with(HashMap::clear);
        self.widgets.clear();
        self.rows.with_untracked(|rows| {
            for row in rows.values() {
                row.last_run.set(None);
            }
        });
        rt.submitted.update(VecDeque::clear);
        rt.running.set(None);
        rt.stopping.set(false);
        rt.ready.set(false);
        rt.connected.set(false);
    }

    pub async fn close_connection(self) {
        let client = self.runtime.client.replace(None);
        self.reset_kernel();
        if let Some(client) = client
            && let Err(error) = client.close().await
        {
            message(format!("Could not shut down the kernel cleanly. {error:#}"));
        }
    }
    pub fn send_widget(self, msg: jupyter_protocol::CommMsg) {
        self.runtime.client.with(|client| {
            if let Some(client) = client {
                client.communicate(msg);
            }
        });
    }
    pub fn can_interrupt(self) -> bool {
        let rt = self.runtime;
        rt.ready.get() && rt.pending.get() > 0 && !rt.stopping()
    }

    pub fn interrupt(self) {
        if !self.can_interrupt() {
            return;
        }
        self.runtime.stopping.set(true);
        self.runtime.submitted.update(|queue| queue.truncate(1));
        // Between cells the next request may be in flight. The kernel ignores
        // interrupts while idle, so wait for Started in that case.
        if self.runtime.running.get_untracked().is_some() {
            self.runtime.interrupt_active();
        }
    }

    pub fn restart(self) {
        let rt = self.runtime;
        if !rt.connected.get_untracked() {
            message("Run a code cell to start a kernel.");
            return;
        }
        let generation = rt.generation();
        let Some(target) = self.target() else {
            return;
        };
        let title = if self.kernels.python().is_some() {
            "Restart Python?"
        } else {
            "Restart kernel?"
        };
        // Save As may have changed the working directory since the first run.
        // Launch exactly the target shown here, even if the path changes again.
        let (_, details) = super::kernels::confirmation(&target);
        let description = format!(
            "This stops running code, drops queued cells and clears kernel variables. Notebook outputs stay visible.\n\n{details}"
        );
        self.owner.run(|| {
            spawn(async move {
                let choice = alert_dialog()
                    .title(title)
                    .description(description)
                    .cancel("cancel", "Cancel")
                    .action("restart", "Restart")
                    .show()
                    .await;
                if matches!(choice, Ok(answer) if answer.action.as_deref() == Some("restart"))
                    && generation == rt.generation()
                {
                    self.reset_kernel();
                    self.connect(target);
                }
            })
        });
    }

    pub fn run(self, action: AfterRun) {
        if self.palette.get_untracked().is_some() || self.server_open.get_untracked() {
            return;
        }
        let row = self.current();
        let Some(entry) = Submission::snapshot(row) else {
            self.editing.set(false);
            self.after_run(action);
            return;
        };
        self.submit(VecDeque::from([entry]), action, None);
    }

    pub fn can_run_range(self, range: RunRange) -> bool {
        let rt = self.runtime;
        if rt.choosing() || rt.starting() || rt.pending.get() != 0 {
            return false;
        }
        let indices = range.indices(self);
        self.rows
            .with(|rows| rows[indices].values().any(|row| row.cell.with(executable)))
    }

    pub fn run_range(self, range: RunRange) {
        if self.palette.get_untracked().is_some()
            || self.server_open.get_untracked()
            || !self.can_run_range(range)
        {
            return;
        }
        let indices = range.indices(self);
        let mut queue: VecDeque<_> = self.rows.with_untracked(|rows| {
            rows[indices]
                .values()
                .copied()
                .filter_map(Submission::snapshot)
                .collect()
        });
        let total = queue.len();
        for (index, entry) in queue.iter_mut().enumerate() {
            entry.progress = Some((index + 1, total));
        }
        self.submit(queue, AfterRun::Stay, Some(range));
    }

    fn submit(self, entries: VecDeque<Submission>, action: AfterRun, range: Option<RunRange>) {
        let rt = self.runtime;
        if rt.choosing() || rt.stopping.get_untracked() {
            return;
        }
        if rt.connected.get_untracked() {
            self.enqueue(entries, action);
            return;
        }
        let Some(target) = self.target() else {
            self.environment_menu();
            return;
        };
        let generation = rt.generation();
        rt.choosing.set(true);
        self.owner.run(|| {
            spawn(async move {
                let (title, mut description) = super::kernels::confirmation(&target);
                if let Some(range) = range {
                    description = format!("{}\n\n{description}", range.confirmation());
                }
                let choice = alert_dialog()
                    .title(title)
                    .description(description)
                    .cancel("cancel", "Cancel")
                    .action("run", "Run")
                    .show()
                    .await;
                rt.choosing.set(false);
                if generation == rt.generation()
                    && matches!(choice, Ok(answer) if answer.action.as_deref() == Some("run"))
                {
                    self.connect(target);
                    self.enqueue(entries, action);
                }
            })
        });
    }

    fn enqueue(self, mut entries: VecDeque<Submission>, action: AfterRun) {
        let rt = self.runtime;
        let first = entries[0].cell;
        let idle = rt.pending.get_untracked() == 0;
        rt.submitted.update(|queue| queue.append(&mut entries));
        if idle && !self.dispatch_next() {
            return;
        }
        if self.current().id == first {
            self.after_run(action);
        }
    }

    fn dispatch_next(self) -> bool {
        let rt = self.runtime;
        // Editing does not change a submitted snapshot. A deleted or converted
        // cell, however, no longer has a destination for execution results.
        rt.submitted.update(|queue| {
            while let Some(entry) = queue.front() {
                if self.rows.with_untracked(|rows| {
                    rows.get(&entry.cell)
                        .is_some_and(|row| row.cell.with_untracked(|c| c.kind == Kind::Code))
                }) {
                    break;
                }
                queue.pop_front();
            }
        });
        let request = rt.submitted.with_untracked(|queue| {
            queue.front().map(|entry| Request {
                cell: entry.cell,
                code: entry.code.as_ref().clone(),
            })
        });
        let Some(request) = request else { return false };
        if rt
            .client
            .with(|c| c.as_ref().is_some_and(|client| client.execute(request)))
        {
            return true;
        }
        self.reset_kernel();
        message("Kernel disconnected. Run the cell again to reconnect.");
        false
    }

    fn connect(self, launch: Target) {
        let rt = self.runtime;
        rt.generation.with(|n| *n += 1);
        let generation = rt.generation.get();
        let (client, mut events, worker) = kernel::session(launch);
        rt.client.replace(Some(client));
        rt.connected.set(true);
        spawn(async move {
            let task = background(worker);
            // Coalesce bursts into one reactive update without delaying isolated events.
            const BATCH: usize = 64;
            let mut buffer = Vec::with_capacity(BATCH);
            while events.recv_many(&mut buffer, BATCH).await != 0 {
                if rt.generation.get() != generation {
                    return;
                }
                let full = buffer.len() == BATCH;
                batch(|| {
                    for event in buffer.drain(..) {
                        self.handle(event);
                    }
                });
                if full {
                    timer(std::time::Duration::from_millis(1)).await;
                }
            }
            if rt.generation.get() == generation {
                let result = task.await;
                if rt.generation.get() != generation {
                    return;
                }
                if let Err(error) = result {
                    message(format!("Kernel worker failed. {error}"));
                }
                self.reset_kernel();
            }
        });
    }

    fn update_display(self, id: &str, output: Output) {
        self.widgets.update_display(id, &output);
        let targets = self
            .runtime
            .displays
            .with(|displays| displays.get(id).cloned());
        let Some(targets) = targets else { return };
        for (cell, index) in targets {
            let Some(row) = self.rows.with_untracked(|rows| rows.get(&cell).copied()) else {
                continue;
            };
            self.invalidate_output_history(row);
            row.cell.update(|cell| {
                if let Some(previous) = cell.outputs.get_mut(index) {
                    previous.update_display(&output);
                }
            });
            row.table_rows.update(|tables| {
                tables.remove(&index);
            });
        }
        self.file.changed();
    }

    fn handle(self, event: Event) {
        let rt = self.runtime;
        let mut completed = None;
        let cell = match event {
            Event::UpdateDisplay(id, output) => {
                self.update_display(&id, output);
                return;
            }
            Event::Widget(change) => {
                self.widgets.apply(change);
                return;
            }
            Event::Ready => {
                rt.ready.set(true);
                return;
            }
            Event::Started(id) => {
                rt.running.set(Some(id));
                if rt.stopping.get_untracked() {
                    rt.interrupt_active();
                }
                id
            }
            Event::Output(id, _) | Event::Display(id, ..) | Event::Clear(id) => id,
            Event::Finished(id, _, outcome) => {
                rt.running.set(None);
                rt.stopping.set(false);
                rt.submitted.update(|queue| {
                    if let Some(entry) = queue.pop_front() {
                        debug_assert_eq!(entry.cell, id);
                        completed = Some((entry.revision, outcome));
                        if entry.progress.is_some() && outcome != Outcome::Completed {
                            // Keep any individual runs queued after the batch.
                            queue.retain(|next| next.progress.is_none());
                        }
                    }
                });
                if rt.pending.get_untracked() > 0 {
                    self.dispatch_next();
                }
                id
            }
            Event::Failed(reason) => {
                self.reset_kernel();
                message(reason);
                return;
            }
        };
        let Some(row) = self.rows.with_untracked(|rows| rows.get(&cell).copied()) else {
            return;
        };
        if row.cell.with_untracked(|c| c.kind != Kind::Code) {
            return;
        }
        self.invalidate_output_history(row);
        if matches!(event, Event::Started(_) | Event::Clear(_)) {
            rt.forget_displays(cell);
        }
        if matches!(event, Event::Started(_)) {
            row.reset_output_view();
        }
        if matches!(event, Event::Started(_) | Event::Finished(..)) {
            row.last_run.set(completed);
        }
        row.cell.update(|cell| match event {
            Event::Started(_) => {
                cell.outputs.clear();
                cell.count = None;
            }
            Event::Clear(_) => {
                row.table_rows.update(|tables| tables.clear());
                cell.outputs.clear();
            }
            Event::Output(_, output) => cell.append_output(output),
            Event::Display(_, id, output) => {
                rt.displays.with(|displays| {
                    displays
                        .entry(id)
                        .or_default()
                        .push((cell.id, cell.outputs.len()))
                });
                cell.append_output(output);
            }
            Event::Finished(_, count, _) => cell.count = Some(count),
            _ => {}
        });
        self.file.changed();
    }
}
