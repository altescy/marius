use super::{Decision, Mode, Panel, Progress, Review, Session};
use crate::ui::{kernels, session::Row};
use anyhow::{Context, Result, bail, ensure};
use marius::{
    agent::tools::*,
    kernel::Outcome,
    notebook::{CellId, Kind, Output},
};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{collections::VecDeque, time::Duration};
use tokio_util::sync::CancellationToken;

const CELL_LIMIT: usize = 128 * 1024;
const PREVIEW_CHARS: usize = 160;

// A grant belongs to one agent connection and one running kernel. Capture the
// generation after dispatch, since starting an idle notebook creates a kernel.
#[derive(Clone, PartialEq)]
pub(super) struct RunScope {
    agent: u64,
    kernel: u64,
    selection: u64,
    directory: std::path::PathBuf,
}

impl RunScope {
    fn current(s: Session) -> Self {
        Self {
            agent: s.agent.generation.get(),
            kernel: s.runtime.generation(),
            selection: s.kernels.selection.get(),
            directory: s.file.directory(),
        }
    }
}

impl Session {
    fn agent_target(self) -> Option<marius::kernel::Target> {
        let mut target = self.target()?;
        if let Some(dir) = self.runtime.directory.get_untracked() {
            match &mut target {
                marius::kernel::Target::Python(p) => p.directory = dir,
                marius::kernel::Target::Installed(_, d) => *d = dir,
                _ => {}
            }
        }
        Some(target)
    }

    pub(super) fn request_auto_run(self) {
        let a = self.agent;
        if a.mode.get_untracked() == Mode::ReadOnly {
            return;
        }
        let Some(target) = self.agent_target() else {
            self.environment_menu();
            return;
        };
        let scope = RunScope::current(self);
        let settings = a.settings.get_untracked();
        let description = format!(
            "{}\n\n{} can run any code cell on this kernel without further prompts, including cells it edits. Permission ends when you disconnect or change kernels.",
            kernels::confirmation(&target).1,
            settings.selected.name()
        );
        self.owner.run(|| {
            spawn(async move {
                let answer = nsh_base::alert_dialog()
                    .title("Allow auto-run for this session?")
                    .description(description)
                    .cancel("cancel", "Cancel")
                    .action("allow", "Allow auto-run")
                    .show()
                    .await;
                if matches!(answer, Ok(r) if r.action.as_deref() == Some("allow"))
                    && a.mode.get_untracked() != Mode::ReadOnly
                    && settings == a.settings.get_untracked()
                    && scope == RunScope::current(self)
                {
                    a.auto_run.set(Some(scope));
                }
            })
        });
    }

    pub(in crate::ui) fn auto_run_allowed(self) -> bool {
        self.agent.mode.get_untracked() != Mode::ReadOnly
            && self.agent.auto_run.with_untracked(|grant| {
                grant
                    .as_ref()
                    .is_some_and(|scope| *scope == RunScope::current(self))
            })
    }

    pub(in crate::ui) fn bind_auto_run(self) {
        self.agent.auto_run.set(Some(RunScope::current(self)));
    }
}

enum Policy {
    Edit,
    Delete,
    Run,
}

#[derive(Clone)]
pub(super) struct Run {
    id: u64,
    cell: CellId,
    revision: u64,
    state: tokio::sync::watch::Sender<&'static str>,
}

impl Run {
    fn status(&self) -> Value {
        let state = *self.state.borrow();
        json!({
            "execution_id": self.id,
            "cell_id": self.cell.0,
            "revision": self.revision,
            "status": state,
            "poll_required": state == "running",
        })
    }

    // A client may immediately ask again while the kernel is busy. Wake all
    // waiters on completion, even if the run finishes before they subscribe.
    async fn wait(
        &self,
        limit: Duration,
        reply: &mut Reply,
        token: &CancellationToken,
    ) -> Result<Value> {
        let mut state = self.state.subscribe();
        if *state.borrow_and_update() == "running" {
            tokio::select! {
                biased;
                _ = token.cancelled() => bail!("Stopped waiting for kernel"),
                _ = reply.closed() => bail!("Stopped waiting for kernel"),
                _ = state.changed() => {},
                _ = timer(limit) => {},
            }
        }
        Ok(self.status())
    }
}

impl Panel {
    pub(in crate::ui) fn finish_run(self, id: u64, outcome: Option<Outcome>) {
        self.update_card(id, |card| {
            card.execution = Some(match outcome {
                Some(Outcome::Completed) => "Completed",
                Some(Outcome::Failed) => "Failed",
                Some(Outcome::Interrupted) => "Interrupted",
                None => "Disconnected",
            });
        });
        self.runs.with(|runs| {
            if let Some(run) = runs.iter().find(|r| r.id == id) {
                run.state.send_replace(match outcome {
                    Some(Outcome::Completed) => "completed",
                    Some(Outcome::Failed) => "failed",
                    Some(Outcome::Interrupted) => "interrupted",
                    None => "disconnected",
                });
            }
        });
    }

    fn run(self, id: u64) -> Result<Run> {
        self.runs
            .with(|runs| runs.iter().find(|r| r.id == id).cloned())
            .context("Unknown execution ID")
    }
}

fn row(s: Session, id: u64) -> Result<Row> {
    s.rows
        .with_untracked(|rows| rows.get(&CellId(id)).copied())
        .context("Cell not found. List cells again.")
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Code => "code",
        Kind::Markdown => "markdown",
        Kind::Raw => "raw",
    }
}

fn source_preview(source: &str) -> (&str, bool) {
    match source.char_indices().nth(PREVIEW_CHARS) {
        Some((end, _)) => (&source[..end], false),
        None => (source, true),
    }
}

fn describe(s: Session, row: Row, full: bool) -> Result<Value> {
    row.cell.with_untracked(|c| {
        let mut value = json!({
            "cell_id": row.id.0,
            "kind": kind_name(c.kind),
            "revision": c.source_revision(),
            "index": s.index_of(row.id),
            "execution_count": c.count,
            "has_output": !c.outputs.is_empty(),
            "output_stale": c.output_is_stale()
        });
        if full {
            ensure!(c.source().len() <= CELL_LIMIT, "Cell is too large to share");
            value["source"] = json!(c.source());
        } else {
            let (preview, complete) = source_preview(c.source());
            value["preview_complete"] = json!(complete);
            value["preview"] = json!(preview);
        }
        Ok(value)
    })
}

fn output_text(output: &Output) -> String {
    if let Some(table) = output.table_preview() {
        let (rows, cols) = table.dimensions();
        let mut lines = Vec::new();
        for i in 0..=rows.min(10) {
            let cells = (0..cols.min(12))
                .map(|col| {
                    let text = if i == 0 {
                        std::borrow::Cow::Borrowed(table.heading(col))
                    } else {
                        table.value(i - 1, col)
                    };
                    text.chars().take(64).collect::<String>()
                })
                .collect::<Vec<_>>();
            lines.push(cells.join("\t"));
        }
        if rows > 10 || cols > 12 {
            lines.push("… Table preview truncated".into());
        }
        return lines.join("\n");
    }
    output
        .plain_preview(8192)
        .unwrap_or_else(|| "[Rich output omitted]".into())
}

async fn outputs(s: Session, query: OutputPage) -> Result<Value> {
    let row = row(s, query.cell_id)?;
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(3).min(5);
    let (outputs, stale, total) = row.cell.with_untracked(|c| {
        (
            c.outputs
                .iter()
                .skip(offset)
                .take(limit)
                .cloned()
                .collect::<Vec<_>>(),
            c.output_is_stale(),
            c.outputs.len(),
        )
    });
    let blocks = blocking(move || outputs.iter().map(output_text).collect::<Vec<_>>()).await?;
    Ok(
        json!({"cell_id":row.id.0,"output_stale":stale,"total":total,"offset":offset,"blocks":blocks}),
    )
}

pub(super) async fn context(s: Session, attachments: Vec<(CellId, bool)>) -> Result<String> {
    let mut text = String::new();
    for (id, output) in attachments {
        let value = if output {
            outputs(
                s,
                OutputPage {
                    cell_id: id.0,
                    offset: None,
                    limit: None,
                },
            )
            .await?
        } else {
            describe(s, row(s, id.0)?, true)?
        };
        text.push_str(&format!("\n{value}"));
        ensure!(text.len() <= 256 * 1024, "Attachments exceed 256 KiB");
    }
    Ok(text)
}

fn diagnostics(s: Session, query: Diagnostics) -> Result<Value> {
    let mut entries = Vec::new();
    if let Some(id) = query.cell_id {
        row(s, id)?;
    }
    s.rows.with_untracked(|rows| {
        for r in rows
            .values()
            .filter(|r| query.cell_id.is_none_or(|id| r.id.0 == id))
        {
            r.diagnostics.with_untracked(|items| {
                for d in items.iter().take(100 - entries.len()) {
                    entries.push(json!({"cell_id":r.id.0,"line":d.range.start.line+1,
                        "message":d.message.chars().take(512).collect::<String>()}));
                }
            });
            if entries.len() == 100 {
                break;
            }
        }
    });
    Ok(json!({"diagnostics":entries}))
}

fn destination(s: Session, after: Option<u64>) -> Result<usize> {
    after.map_or(Ok(0), |id| {
        s.index_of(CellId(id))
            .map(|i| i + 1)
            .context("Anchor cell removed")
    })
}

fn validate(s: Session, id: u64, revision: u64) -> Result<Row> {
    let row = row(s, id)?;
    ensure!(
        row.cell.with_untracked(|c| c.source_revision() == revision),
        "Cell changed. Read it again before continuing."
    );
    ensure!(!s.runtime.queued(row.id), "Cell is queued or running");
    Ok(row)
}

fn diff(old: String, new: String) -> String {
    similar::TextDiff::configure()
        .timeout(Duration::from_millis(150))
        .diff_lines(&old, &new)
        .unified_diff()
        .context_radius(3)
        .to_string()
}

async fn review(
    s: Session,
    mut card: Review,
    policy: Policy,
    reply: &mut Reply,
    token: &CancellationToken,
) -> Result<Decision> {
    let version = s.file.revision.get_untracked();
    let guard = card
        .cell
        .map(|id| row(s, id.0).map(|r| r.cell.with_untracked(|c| (c.kind, c.source_revision()))))
        .transpose()?;
    let structural = card.structural;
    let id = card.cell;
    if let Some((old, new)) = card.changes.take() {
        card.body = blocking(move || diff(old, new)).await?;
    }
    ensure!(
        !token.is_cancelled() && !reply.is_closed(),
        "Request expired"
    );
    let mode = s.agent.mode.get_untracked();
    ensure!(
        mode != Mode::ReadOnly,
        PermissionDenied("Notebook switched to read only")
    );
    let automatic = match policy {
        Policy::Delete => false,
        Policy::Edit => mode == Mode::AutoEdit,
        Policy::Run => {
            card.offer_auto_run = true;
            s.auto_run_allowed()
        }
    };
    let decision = if automatic {
        s.agent.record(card, Decision::Automatic);
        Decision::Automatic
    } else {
        let decision = s.agent.confirm(card, token, reply).await;
        ensure!(decision != Decision::Cancelled, "Request expired");
        ensure!(
            decision == Decision::Approved
                || (matches!(policy, Policy::Run) && decision == Decision::AllowSession),
            PermissionDenied("User declined the request")
        );
        decision
    };
    ensure!(
        !token.is_cancelled() && !reply.is_closed() && !s.file.busy.get_untracked(),
        "Request expired"
    );
    ensure!(
        s.agent.mode.get_untracked() != Mode::ReadOnly,
        PermissionDenied("Notebook switched to read only")
    );
    if structural {
        ensure!(
            version == s.file.revision.get_untracked(),
            "Notebook changed. Review again."
        );
    }
    if let (Some(id), Some(guard)) = (id, guard) {
        let r = validate(s, id.0, guard.1)?;
        ensure!(
            r.cell.with_untracked(|c| c.kind == guard.0),
            "Cell type changed"
        );
    }
    Ok(decision)
}

async fn perform(
    s: Session,
    request: u64,
    op: Operation,
    reply: &mut Reply,
    token: &CancellationToken,
) -> Result<Value> {
    let a = s.agent;
    ensure!(
        !token.is_cancelled() && !reply.is_closed(),
        "Request cancelled"
    );
    match op {
        Operation::Notebook => {
            return Ok(json!({
                "language": s.kernels.language.get_untracked(),
                "cells": s.len(),
                "selected_cell_id": s.current().id.0,
                "kernel_status": s.runtime.status(),
                "permissions": s.agent_permissions(),
            }));
        }
        Operation::List(page) => {
            let cells = s.rows.with_untracked(|rows| {
                rows.values()
                    .skip(page.offset.unwrap_or(0))
                    .take(page.limit.unwrap_or(30).min(100))
                    .map(|r| describe(s, *r, false))
                    .collect::<Result<Vec<_>>>()
            })?;
            return Ok(json!({"total":s.len(),"cells":cells}));
        }
        Operation::Read(query) => return describe(s, row(s, query.cell_id)?, true),
        Operation::Diagnostics(query) => return diagnostics(s, query),
        Operation::Output(query) => {
            let id = CellId(query.cell_id);
            let data = outputs(s, query).await?;
            let card = Review::new(
                s,
                request,
                Some(id),
                "Share output from",
                "Share",
                data["blocks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            ensure!(
                !token.is_cancelled() && !reply.is_closed(),
                "Request expired"
            );
            if a.share_outputs.get_untracked() {
                a.record(card, Decision::Automatic);
            } else {
                let decision = a.confirm(card, token, reply).await;
                ensure!(decision != Decision::Cancelled, "Request expired");
                ensure!(
                    decision == Decision::Approved,
                    PermissionDenied("Output sharing declined")
                );
            }
            ensure!(s.index_of(id).is_some(), "Cell removed");
            return Ok(data);
        }
        Operation::Status(id) => {
            return a.run(id)?.wait(Duration::from_secs(3), reply, token).await;
        }
        // Check permissions before revisions or kernel availability to avoid
        // suggesting a retry for an operation that is not allowed.
        _ if a.mode.get_untracked() == Mode::ReadOnly => {
            bail!(PermissionDenied("Notebook is read only"));
        }
        Operation::Edit(edit) => {
            let r = validate(s, edit.cell_id, edit.revision)?;
            let old = r.cell.with_untracked(|c| c.shared_source());
            ensure!(
                old.len().max(edit.source.len()) <= CELL_LIMIT,
                "Cell too large"
            );
            if *old == edit.source {
                return Ok(json!({"status":"unchanged","revision":edit.revision}));
            }
            let mut card = Review::new(s, request, Some(r.id), "Edit", "Accept", String::new());
            card.changes = Some((old.as_ref().clone(), edit.source.clone()));
            review(s, card, Policy::Edit, reply, token).await?;
            s.replace_source(r, &edit.source);
            return Ok(
                json!({"status":"applied","cell_id":r.id.0,"revision":r.cell.with_untracked(|c|c.source_revision())}),
            );
        }
        Operation::Insert(insert) => {
            ensure!(insert.source.len() <= CELL_LIMIT, "Cell too large");
            let index = destination(s, insert.after)?;
            let kind = match insert.kind {
                CellKind::Code => Kind::Code,
                CellKind::Markdown => Kind::Markdown,
                CellKind::Raw => Kind::Raw,
            };
            let mut card = Review::new(
                s,
                request,
                None,
                &format!("Insert {} cell at {}", kind_name(kind), index + 1),
                "Insert",
                insert.source.clone(),
            );
            card.structural = true;
            review(s, card, Policy::Edit, reply, token).await?;
            let id = s.insert_source(index, kind, insert.source, false);
            return Ok(json!({"status":"applied","cell_id":id.0,"revision":0}));
        }
        Operation::Delete(cell) => {
            let r = validate(s, cell.cell_id, cell.revision)?;
            let mut card = Review::new(
                s,
                request,
                Some(r.id),
                "Delete",
                "Delete",
                r.cell.with_untracked(|c| c.source().to_owned()),
            );
            card.structural = true;
            review(s, card, Policy::Delete, reply, token).await?;
            s.remove_row(s.index_of(r.id).context("Cell removed")?);
        }
        Operation::Move(change) => {
            let r = row(s, change.cell_id)?;
            let from = s.index_of(r.id).context("Cell removed")?;
            let dest = destination(s, change.after)?;
            let to = dest - usize::from(dest > from);
            let mut card = Review::new(
                s,
                request,
                Some(r.id),
                "Move",
                "Move",
                format!("Move to position {}", to + 1),
            );
            card.structural = true;
            review(s, card, Policy::Edit, reply, token).await?;
            s.move_row(from, to, true);
        }
        Operation::Run(cell) => {
            let r = validate(s, cell.cell_id, cell.revision)?;
            ensure!(s.agent_run_available(), "Kernel is busy");
            let scope = RunScope::current(s);
            let target = s
                .agent_target()
                .context("Choose a kernel in Marius first")?;
            let source = r
                .cell
                .with_untracked(|c| (c.kind == Kind::Code).then(|| c.shared_source()))
                .context("Only code cells can run")?;
            ensure!(
                !source.trim().is_empty() && source.len() <= CELL_LIMIT,
                "Empty or oversized cell"
            );
            let body = format!("{}\n\n{}", kernels::confirmation(&target).1, source);
            let decision = review(
                s,
                Review::new(s, request, Some(r.id), "Run", "Run once", body),
                Policy::Run,
                reply,
                token,
            )
            .await?;
            ensure!(scope == RunScope::current(s), "Kernel changed");
            let id = request;
            if !s.run_approved(r, id) {
                bail!("Kernel unavailable");
            }
            if decision == Decision::AllowSession {
                s.bind_auto_run();
            }
            a.update_card(id, |card| card.execution = Some("Running"));
            a.runs.with(|runs: &mut VecDeque<Run>| {
                runs.push_back(Run {
                    id,
                    cell: r.id,
                    revision: cell.revision,
                    state: tokio::sync::watch::Sender::new("running"),
                });
                if runs.len() > 32 {
                    runs.pop_front();
                }
            });
            return a.run(id)?.wait(Duration::from_secs(4), reply, token).await;
        }
    }
    Ok(json!({"status":"applied"}))
}

pub(in crate::ui) async fn handle(
    s: Session,
    op: Operation,
    mut reply: Reply,
    token: CancellationToken,
) {
    let a = s.agent;
    let request = a.next_id();
    let (tool, title, cell) = match &op {
        Operation::Notebook => ("get_notebook", "Inspect notebook", None),
        Operation::Read(q) => ("read_cell", "Read", Some(q.cell_id)),
        Operation::List(_) => ("list_cells", "List cells", None),
        Operation::Diagnostics(q) => ("get_diagnostics", "Diagnostics", q.cell_id),
        Operation::Output(q) => ("read_output", "Read output", Some(q.cell_id)),
        Operation::Edit(q) => ("edit_cell", "Edit", Some(q.cell_id)),
        Operation::Move(q) => ("move_cell", "Move", Some(q.cell_id)),
        Operation::Insert(_) => ("insert_cell", "Insert cell", None),
        Operation::Delete(q) => ("delete_cell", "Delete", Some(q.cell_id)),
        Operation::Run(q) => ("run_cell", "Run", Some(q.cell_id)),
        Operation::Status(_) => ("get_execution_status", "Execution status", None),
    };
    if token.is_cancelled() || reply.is_closed() {
        return;
    }
    a.progress.set(Progress::Tools);
    let mut card = Review::new(s, request, cell.map(CellId), title, "", String::new());
    if let Operation::Status(id) = &op {
        card.poll_for = Some(*id);
    }
    a.record(card, Decision::Running);
    let result = perform(s, request, op, &mut reply, &token).await;
    a.update_card(request, |card| {
        card.tool = Some(tool);
        if card.decision == Decision::Running {
            card.decision = if token.is_cancelled() {
                Decision::Cancelled
            } else {
                Decision::Completed
            };
        }
        if !token.is_cancelled() {
            match &result {
                Ok(data) => super::details::result(s, card, data),
                Err(error)
                    if !matches!(card.decision, Decision::Rejected | Decision::Cancelled) =>
                {
                    card.error = Some(error.to_string())
                }
                _ => {}
            }
        }
    });
    if !token.is_cancelled() {
        a.progress.set(Progress::Waiting);
        let _ = reply.send(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Run {
        Run {
            id: 2,
            cell: CellId(4),
            revision: 5,
            state: tokio::sync::watch::Sender::new("running"),
        }
    }

    #[tokio::test]
    async fn status_wait_is_bounded_and_wakes_on_completion() {
        let run = running();
        let (mut reply, _rx) = tokio::sync::oneshot::channel();
        let token = CancellationToken::new();
        let status = run.wait(Duration::ZERO, &mut reply, &token).await.unwrap();
        assert_eq!(status["poll_required"], true);
        let limit = Duration::from_secs(3);
        {
            let mut wait = std::pin::pin!(run.wait(limit, &mut reply, &token));
            assert!(futures_util::poll!(&mut wait).is_pending());
            run.state.send_replace("completed");
            assert!(futures_util::poll!(&mut wait).is_ready());
        }
        let mut finished = std::pin::pin!(run.wait(limit, &mut reply, &token));
        assert!(futures_util::poll!(&mut finished).is_ready());
    }

    #[tokio::test]
    async fn stopping_a_status_wait_leaves_the_kernel_run_alone() {
        let run = running();
        for close in [true, false] {
            let (mut reply, rx) = tokio::sync::oneshot::channel();
            let token = CancellationToken::new();
            let mut wait = std::pin::pin!(run.wait(Duration::from_secs(3), &mut reply, &token));
            assert!(futures_util::poll!(&mut wait).is_pending());
            if close {
                drop(rx);
            } else {
                token.cancel();
            }
            assert!(matches!(
                futures_util::poll!(&mut wait),
                std::task::Poll::Ready(Err(_))
            ));
            assert_eq!(run.status()["status"], "running");
        }
    }

    #[test]
    fn complete_previews_preserve_source_at_the_unicode_limit() {
        let exact = "日🦀".repeat(80);
        for source in ["", "print(42)\n", &exact] {
            assert_eq!(source_preview(source), (source, true));
        }
        assert_eq!(
            source_preview(&format!("{exact}字")),
            (exact.as_str(), false)
        );
    }

    #[test]
    fn only_running_executions_need_polling() {
        for state in [
            "running",
            "completed",
            "failed",
            "interrupted",
            "disconnected",
        ] {
            let run = running();
            run.state.send_replace(state);
            let status = run.status();
            assert_eq!(status["execution_id"], 2);
            assert_eq!(status["status"], state);
            assert_eq!(status["poll_required"], state == "running");
        }
    }
}
