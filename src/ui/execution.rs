use marius::{
    kernel::{self, Client, Event, Request, Target},
    notebook::{CellId, Kind, Output},
};
use nsh_base::alert_dialog;
use nsh_core::prelude::*;
use std::collections::{HashMap, VecDeque};

use super::{files::message, session::Session};

#[derive(Clone, Copy)]
pub(super) enum AfterRun {
    Stay,
    Advance,
    Insert,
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

#[derive(Clone, Copy)]
pub(super) struct Runtime {
    client: Stored<Option<Client>>,
    generation: Stored<u64>,
    choosing: Stored<bool>,
    displays: Stored<HashMap<String, Vec<(CellId, usize)>>>,
    // Keep source revisions in the same FIFO order as the kernel's requests.
    submitted: Signal<VecDeque<(CellId, u64)>>,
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
            choosing: stored(false),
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

    pub fn queued(self, id: CellId) -> bool {
        self.submitted
            .with(|requests| requests.iter().any(|&(cell, _)| cell == id))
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
        if self.connected.get() && !self.ready.get() {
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
        self.runtime.running.get().is_some()
    }

    pub fn interrupt(self) {
        if self.runtime.running.get_untracked().is_none() {
            return;
        }
        self.runtime.client.with(|client| {
            if let Some(client) = client {
                client.interrupt();
            }
        });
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
        let Some((code, revision)) = row.cell.with_untracked(|cell| {
            (cell.kind == Kind::Code && !cell.source().trim().is_empty())
                .then(|| (cell.source().to_owned(), cell.source_revision()))
        }) else {
            self.editing.set(false);
            self.after_run(action);
            return;
        };
        let rt = self.runtime;
        let Some(target) = self.target() else {
            self.environment_menu();
            return;
        };
        if rt.choosing.replace(true) {
            return;
        }
        self.owner.run(|| {
            spawn(async move {
                if !rt.connected.get_untracked() {
                    let (title, description) = super::kernels::confirmation(&target);
                    let choice = alert_dialog()
                        .title(title)
                        .description(description)
                        .cancel("cancel", "Cancel")
                        .action("run", "Run")
                        .show()
                        .await;
                    if !matches!(choice, Ok(answer) if answer.action.as_deref() == Some("run")) {
                        rt.choosing.replace(false);
                        return;
                    }
                    self.connect(target);
                }
                rt.choosing.replace(false);
                let request = Request { cell: row.id, code };
                let sent = rt
                    .client
                    .with(|c| c.as_ref().is_some_and(|client| client.execute(request)));
                if sent {
                    rt.submitted
                        .update(|requests| requests.push_back((row.id, revision)));
                    if self.current().id == row.id {
                        self.after_run(action);
                    }
                } else {
                    self.reset_kernel();
                    message("Kernel disconnected. Run the cell again to reconnect.");
                }
            })
        });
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
                id
            }
            Event::Output(id, _) | Event::Display(id, ..) | Event::Clear(id) => id,
            Event::Finished(id, _, outcome) => {
                rt.running.set(None);
                rt.submitted.update(|requests| {
                    if let Some((cell, revision)) = requests.pop_front() {
                        debug_assert_eq!(cell, id);
                        completed = Some((revision, outcome));
                    }
                });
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
