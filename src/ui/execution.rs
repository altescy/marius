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
    progress: Option<(usize, usize)>,
    agent_run: Option<u64>,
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
                progress: None,
                agent_run: None,
            })
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Disconnected,
    Confirming,
    Starting,
    Idle,
    Running(CellId),
    // None while the next request is in flight, before Started.
    Interrupting(Option<CellId>),
    Closing,
}

#[derive(Clone, Copy)]
pub(super) struct Runtime {
    client: Stored<Option<Client>>,
    generation: Stored<u64>,
    phase: Signal<Phase>,
    displays: Stored<HashMap<String, Vec<(CellId, usize)>>>,
    // Only the front request reaches the kernel. The rest remain cancellable here.
    submitted: Signal<VecDeque<Submission>>,
    pub pending: Memo<usize>,
    pub directory: Signal<Option<std::path::PathBuf>>,
}

impl Runtime {
    pub fn new() -> Self {
        let submitted = signal(VecDeque::new());
        Self {
            client: stored(None),
            generation: stored(0),
            phase: signal(Phase::Disconnected),
            displays: stored(HashMap::new()),
            submitted,
            pending: computed(move || submitted.with(VecDeque::len)),
            directory: signal(None),
        }
    }

    pub fn generation(self) -> u64 {
        self.generation.get()
    }
    pub fn changing_connection(self) -> bool {
        matches!(self.phase.get(), Phase::Confirming | Phase::Closing)
    }

    pub fn connected(self) -> bool {
        matches!(
            self.phase.get(),
            Phase::Starting | Phase::Idle | Phase::Running(_) | Phase::Interrupting(_)
        )
    }

    pub fn running(self) -> Option<CellId> {
        match self.phase.get() {
            Phase::Running(id) | Phase::Interrupting(Some(id)) => Some(id),
            _ => None,
        }
    }

    pub fn progress(self) -> Option<(usize, usize)> {
        self.submitted
            .with(|queue| queue.front().and_then(|entry| entry.progress))
    }

    fn starting(self) -> bool {
        self.phase.get() == Phase::Starting
    }

    pub fn stopping(self) -> bool {
        matches!(self.phase.get(), Phase::Interrupting(_) | Phase::Closing)
    }

    fn interrupt_active(self) {
        self.client.with(|client| {
            if let Some(client) = client {
                client.interrupt();
            }
        });
    }

    // The head is already dispatched, even before Started arrives.
    pub fn dispatched(self, id: CellId) -> bool {
        self.submitted
            .with(|q| q.front().is_some_and(|s| s.cell == id))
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
        match self.phase.get() {
            Phase::Disconnected => "Disconnected".into(),
            Phase::Confirming => "Confirming…".into(),
            Phase::Starting => "Starting kernel…".into(),
            Phase::Closing | Phase::Interrupting(_) => "Stopping…".into(),
            Phase::Running(_) => match self.pending.get().saturating_sub(1) {
                0 => "Running".into(),
                queued => format!("Running · {queued} queued"),
            },
            Phase::Idle if self.pending.get() > 0 => "Queued".into(),
            Phase::Idle => "Idle".into(),
        }
    }
}

impl Session {
    pub fn agent_run_available(self) -> bool {
        matches!(
            self.runtime.phase.get_untracked(),
            Phase::Disconnected | Phase::Idle
        ) && self.runtime.submitted.with(VecDeque::is_empty)
            && !self.kernels.creating.get_untracked()
    }

    // Only submit an approved snapshot to an empty queue. Never move the caret or
    // grant the agent a way to run code outside the notebook.
    pub fn run_approved(self, row: Row, run: u64) -> bool {
        if !self.agent_run_available() {
            return false;
        }
        let Some(mut entry) = Submission::snapshot(row) else {
            return false;
        };
        if !self.runtime.connected() {
            let Some(target) = self.target() else {
                return false;
            };
            self.connect(target);
        }
        entry.agent_run = Some(run);
        self.runtime.submitted.update(|q| q.push_back(entry));
        self.dispatch_next()
    }

    pub fn reset_kernel(self) {
        self.agent.revoke_auto_run();
        if let Some(id) = self
            .runtime
            .submitted
            .with_untracked(|q| q.front().and_then(|e| e.agent_run))
        {
            self.agent.finish_run(id, None);
        }
        let rt = self.runtime;
        rt.generation.with(|n| *n += 1);
        rt.client.replace(None);
        rt.displays.with(HashMap::clear);
        self.widgets.clear();
        self.rows.with_untracked(|rows| {
            for row in rows.values() {
                row.set_last_run(None);
            }
        });
        rt.submitted.update(VecDeque::clear);
        rt.phase.set(Phase::Disconnected);
        rt.directory.set(None);
    }

    pub async fn close_connection(self) {
        let client = self.runtime.client.replace(None);
        self.reset_kernel();
        if let Some(client) = client {
            let rt = self.runtime;
            let generation = rt.generation();
            rt.phase.set(Phase::Closing);
            if let Err(error) = client.close().await {
                message(format!("Could not shut down the kernel cleanly. {error:#}"));
            }
            if rt.generation() == generation {
                rt.phase.set(Phase::Disconnected);
            }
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
        matches!(rt.phase.get(), Phase::Idle | Phase::Running(_)) && rt.pending.get() > 0
    }

    pub fn interrupt(self) {
        if !self.can_interrupt() {
            return;
        }
        self.runtime
            .phase
            .set(Phase::Interrupting(self.runtime.running()));
        self.runtime.submitted.update(|queue| queue.truncate(1));
        // Between cells the next request may be in flight. The kernel ignores
        // interrupts while idle, so wait for Started in that case.
        if self.runtime.running().is_some() {
            self.runtime.interrupt_active();
        }
    }

    pub(super) fn confirm_reset(
        self,
        title: &'static str,
        action: &'static str,
        description: String,
        on_confirm: impl FnOnce() + 'static,
    ) {
        let generation = self.runtime.generation();
        self.owner.run(|| {
            spawn(async move {
                let choice = alert_dialog()
                    .title(title)
                    .description(description)
                    .cancel("cancel", "Cancel")
                    .action("confirm", action)
                    .show()
                    .await;
                if generation == self.runtime.generation()
                    && matches!(choice, Ok(answer) if answer.action.as_deref() == Some("confirm"))
                {
                    on_confirm();
                }
            })
        });
    }

    pub fn restart(self) {
        let rt = self.runtime;
        if !rt.connected() {
            message("Run a code cell to start a kernel.");
            return;
        }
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
        self.confirm_reset(title, "Restart", description, move || {
            self.reset_kernel();
            self.connect(target);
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
        if rt.changing_connection() || rt.starting() || rt.pending.get() != 0 {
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
        if rt.changing_connection() || rt.stopping() {
            return;
        }
        if rt.connected() {
            self.enqueue(entries, action);
            return;
        }
        let Some(target) = self.target() else {
            self.environment_menu();
            return;
        };
        let generation = rt.generation();
        rt.phase.set(Phase::Confirming);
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
                if generation != rt.generation() {
                    return;
                }
                if matches!(choice, Ok(answer) if answer.action.as_deref() == Some("run")) {
                    self.connect(target);
                    self.enqueue(entries, action);
                } else {
                    rt.phase.set(Phase::Disconnected);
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
        // An initial launch binds a pre-approved target to its new kernel generation.
        // reset_kernel revokes the grant before any subsequent restart.
        let approved = self.auto_run_allowed();
        let rt = self.runtime;
        rt.generation.with(|n| *n += 1);
        if approved {
            self.bind_auto_run();
        } else {
            self.agent.revoke_auto_run();
        }
        let generation = rt.generation.get();
        rt.directory.set(match &launch {
            Target::Python(python) => Some(python.directory.clone()),
            Target::Installed(_, directory) => Some(directory.clone()),
            Target::Remote(_) => None,
        });
        let (client, mut events, worker) = kernel::session(launch);
        rt.client.replace(Some(client));
        rt.phase.set(Phase::Starting);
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
            row.output_view.update(|view| {
                view.table_rows.remove(&index);
            });
            self.document_changed(Some(row));
        }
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
                rt.phase.set(Phase::Idle);
                return;
            }
            Event::Started(id) => {
                if rt.stopping() {
                    rt.phase.set(Phase::Interrupting(Some(id)));
                    rt.interrupt_active();
                } else {
                    rt.phase.set(Phase::Running(id));
                }
                id
            }
            Event::Output(id, _) | Event::Display(id, ..) | Event::Clear(id) => id,
            Event::Finished(id, _, outcome) => {
                rt.phase.set(Phase::Idle);
                rt.submitted.update(|queue| {
                    if let Some(entry) = queue.pop_front() {
                        debug_assert_eq!(entry.cell, id);
                        completed = Some(outcome);
                        if let Some(id) = entry.agent_run {
                            self.agent.finish_run(id, Some(outcome));
                        }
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
        } else if matches!(event, Event::Finished(..)) {
            row.set_last_run(completed);
        }
        row.cell.update(|cell| match event {
            Event::Started(_) => {
                cell.output_source = rt
                    .submitted
                    .with_untracked(|q| q.front().map(|s| s.code.clone()));
                cell.outputs.clear();
                cell.count = None;
            }
            Event::Clear(_) => {
                row.output_view.update(|view| view.table_rows.clear());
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
        self.document_changed(Some(row));
    }
}
