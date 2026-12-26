use super::{
    files::message,
    session::{Row, Session},
};
use futures_util::FutureExt;
use marius::{
    notebook::{CellId, Kind},
    python::{self, Server, ToolPreference, Tools},
};
use nsh_base::{
    Editor, EditorApi, EditorDiagnostic, EditorDiagnosticSeverity, EditorPosition, EditorRange,
    alert_dialog,
    editor::{EditorCompletionItem, EditorCompletionRequest, EditorCompletionTrigger},
};
use nsh_core::{
    element::desktop::{self, MenuItem},
    prelude::*,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};
use tokio::sync::Mutex;

#[derive(Clone, Copy)]
pub(super) struct Assistance {
    tools: Signal<Option<Tools>>,
    discovery: Signal<Option<python::Discovery>>,
    preference: Signal<ToolPreference>,
    server: Stored<Arc<Mutex<Server>>>,
    setup_error: Signal<Option<String>>,
    error: Signal<Option<String>>,
    completion_error: Signal<Option<String>>,
    latest: Stored<u64>,
    source_revision: Signal<u64>,
}

impl Assistance {
    pub fn new() -> Self {
        Self {
            tools: signal(None),
            discovery: signal(None),
            preference: signal(ToolPreference::Auto),
            server: stored(Arc::default()),
            setup_error: signal(None),
            error: signal(None),
            completion_error: signal(None),
            latest: stored(0),
            source_revision: signal(0),
        }
    }

    fn set(self, tools: Option<Tools>) {
        self.server.replace(Arc::default());
        self.error.set(None);
        self.completion_error.set(None);
        self.tools.set(tools);
    }

    pub fn reset(self) {
        self.set(None);
        self.discovery.set(None);
        self.setup_error.set(None);
    }

    pub fn enabled(self) -> bool {
        self.tools.with(Option::is_some)
    }

    pub fn status(self) -> String {
        let label = self
            .tools
            .with(|t| t.as_ref().map(Tools::label))
            .unwrap_or_else(|| "Python tools off".into());
        if self.has_errors() {
            format!("{label} ⚠")
        } else {
            label
        }
    }

    pub fn has_errors(self) -> bool {
        self.preference.get() != ToolPreference::Off
            && (self.setup_error.with(Option::is_some)
                || self.error.with(Option::is_some)
                || self.completion_error.with(Option::is_some))
    }

    fn using_project(self) -> bool {
        self.tools
            .with_untracked(|tools| tools.as_ref().is_some_and(Tools::is_project))
    }

    fn defaults(self) -> Option<Tools> {
        self.discovery
            .with_untracked(|d| d.as_ref()?.bundled.clone())
    }
}

impl Session {
    pub fn refresh_tools(self) {
        let assist = self.assist;
        assist.reset();
        if self.kernels.language.get_untracked() != "python" {
            return;
        }
        let token = assist.server.get();
        let python = self.kernels.python();
        let directory = self.file.directory();
        let saved = self.file.path.with_untracked(Option::is_some);
        self.owner.run(|| {
            spawn(async move {
                let result = blocking(move || python::Discovery::scan(&directory, python)).await;
                if !Arc::ptr_eq(&token, &assist.server.get()) {
                    return;
                }
                let discovery = match result {
                    Ok(discovery) => discovery,
                    Err(e) => {
                        assist
                            .setup_error
                            .set(Some(format!("Python tool discovery failed. {e}")));
                        return;
                    }
                };
                let (tools, ask) = discovery.resolve(assist.preference.get_untracked(), saved);
                assist.setup_error.set(discovery.setup_error.clone());
                assist.set(tools);
                assist.discovery.set(Some(discovery));
                if ask {
                    self.confirm_tools(true).await;
                }
            })
        });
    }

    fn consent_changed(self, error: &anyhow::Error) -> bool {
        if !error.is::<python::ConsentChanged>() {
            return false;
        }
        self.refresh_tools();
        true
    }

    pub fn show_tool_errors(self) {
        let assist = self.assist;
        let errors = [
            assist.setup_error.get_untracked(),
            assist.error.get_untracked(),
            assist.completion_error.get_untracked(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n");
        let dialog = alert_dialog()
            .title("Python tool errors")
            .description(if errors.is_empty() {
                "No current errors.".into()
            } else {
                errors
            })
            .action("ok", "OK")
            .show();
        spawn(async move {
            let _ = dialog.await;
        });
    }

    pub fn tools_menu(self) {
        let assist = self.assist;
        let enabled = assist.enabled();
        let project_active = assist.using_project();
        let mut items = Vec::new();
        if assist.has_errors() {
            items.push(
                MenuItem::new("Show tool errors…").on_select(move || self.show_tool_errors()),
            );
            items.push(MenuItem::new("Retry setup").on_select(move || self.refresh_tools()));
            items.push(MenuItem::separator());
        }
        let discovery = assist.discovery.get_untracked();
        if let Some((project, result)) = discovery.as_ref().and_then(|d| d.project.as_ref()) {
            let label = result
                .as_ref()
                .map_or_else(|_| project.names.join(" + "), Tools::label);
            items.push(
                MenuItem::new(format!("Project · {label}"))
                    .checked(project_active)
                    .on_select(move || self.select_project_tools()),
            );
        }
        items.push(
            MenuItem::new("Default · ty + Ruff")
                .checked(enabled && !project_active)
                .on_select(move || self.select_default_tools()),
        );
        items.push(MenuItem::new("Off").checked(!enabled).on_select(move || {
            self.assist.preference.set(ToolPreference::Off);
            self.assist.set(None);
        }));
        if discovery.is_some_and(|d| d.automatic && d.approval.is_some()) {
            items.push(MenuItem::separator());
            items.push(
                MenuItem::new("Forget project approval").on_select(move || self.forget_approval()),
            );
        }
        drop(desktop::popup_menu(items));
    }

    pub fn toggle_tools(self) {
        if self.assist.enabled() {
            self.assist.preference.set(ToolPreference::Off);
            self.assist.set(None);
        } else if self
            .assist
            .discovery
            .with_untracked(|d| d.as_ref().is_some_and(|d| d.automatic))
        {
            self.select_project_tools();
        } else {
            self.select_default_tools();
        }
    }

    fn select_default_tools(self) {
        if self.kernels.language.get_untracked() != "python" {
            message("Choose Python to use Python editing tools.");
        } else if let Some(tools) = self.assist.defaults() {
            self.assist.preference.set(ToolPreference::Default);
            self.assist.set(Some(tools));
        } else {
            self.owner.run(|| spawn(self.confirm_tools(false)));
        }
    }

    fn select_project_tools(self) {
        let Some(discovery) = self.assist.discovery.get_untracked() else {
            return;
        };
        if discovery.automatic
            && let Some((_, Ok(tools))) = discovery.project
        {
            self.assist.preference.set(ToolPreference::Project);
            self.assist.set(Some(tools));
        } else if !self.assist.using_project() {
            self.owner.run(|| spawn(self.confirm_tools(true)));
        }
    }

    fn forget_approval(self) {
        let Some(approval) = self
            .assist
            .discovery
            .with_untracked(|d| d.as_ref()?.approval.clone())
        else {
            return;
        };
        if self.assist.using_project() {
            self.assist.preference.set(ToolPreference::Default);
            self.assist.set(self.assist.defaults());
        }
        self.assist.discovery.update(|d| {
            if let Some(d) = d {
                d.automatic = false;
            }
        });
        self.owner.run(|| {
            spawn(async move {
                if !matches!(blocking(move || approval.forget()).await, Ok(Ok(()))) {
                    message("Could not clear the saved Python tool approval.");
                }
            })
        });
    }

    async fn confirm_tools(self, use_project: bool) {
        let token = self.assist.server.get();
        let Some(discovery) = self.assist.discovery.get_untracked() else {
            return;
        };
        let (dir, result) = if use_project {
            let Some((project, configured)) = discovery.project else {
                return;
            };
            (project.directory.display().to_string(), configured)
        } else {
            ("Isolated".to_owned(), discovery.local)
        };
        let tools = match result {
            Ok(t) => t,
            Err(e) => return message(e),
        };
        let interpreter = self
            .kernels
            .python()
            .as_ref()
            .map_or_else(|| "None".into(), |p| p.display().to_string());
        let remember = discovery.approval.filter(|_| use_project);
        let scope = if remember.is_some() {
            "Remembering approval lets all notebooks in this project use these tools with this interpreter."
        } else {
            "Approval applies to this session."
        };
        let description = format!(
            "Use {}? {scope} Project configuration and plugins can run code. \
             Only use tools and folders you trust.\n\nPython: {interpreter}\nFolder: {dir}\n{}",
            tools.label(),
            tools.programs()
        );
        let mut dialog = alert_dialog()
            .title("Use these Python tools?")
            .description(description)
            .cancel("cancel", "Cancel")
            .action("enable", "Use once");
        if remember.is_some() {
            dialog = dialog.action("remember", "Always use for this project");
        }
        let Ok(reply) = dialog.show().await else {
            return;
        };
        if !Arc::ptr_eq(&token, &self.assist.server.get()) {
            return;
        }
        if reply.action.as_deref() == Some("remember")
            && let Some(approval) = remember
        {
            let saved = blocking(move || approval.remember()).await;
            if !Arc::ptr_eq(&token, &self.assist.server.get()) {
                return;
            }
            if matches!(saved, Ok(Ok(()))) {
                self.assist.discovery.update(|d| {
                    if let Some(d) = d {
                        d.automatic = true;
                    }
                });
            } else {
                message(
                    "Could not save the tool approval. Using these tools for this session only.",
                );
            }
        }
        if matches!(reply.action.as_deref(), Some("enable" | "remember")) {
            self.assist.preference.set(if use_project {
                ToolPreference::Project
            } else {
                ToolPreference::Default
            });
            self.assist.set(Some(tools));
        }
    }

    pub fn format_cell(self) {
        let row = self.current();
        if row.cell.with_untracked(|c| c.kind != Kind::Code) {
            return;
        }
        let Some(tools) = self.assist.tools.get_untracked() else {
            message("Enable Python tools before formatting a Python cell.");
            return;
        };
        let token = self.assist.server.get();
        let source = row.cell.with_untracked(|c| c.shared_source());
        let input = source.clone();
        self.owner.run(|| {
            spawn(async move {
                let formatted = background(async move { python::format(&tools, &input).await });
                let formatted = formatted
                    .await
                    .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")));
                if self.current().id != row.id
                    || !Arc::ptr_eq(&token, &self.assist.server.get())
                    || row
                        .cell
                        .with_untracked(|c| c.kind != Kind::Code || c.source() != source.as_str())
                {
                    return;
                }
                match formatted {
                    Ok(value) if value != *source => {
                        row.selections.set(vec![]);
                        row.cell.update(|c| c.edit(&value));
                        self.source_changed(row);
                    }
                    Err(e) if self.consent_changed(&e) => {}
                    Err(e) => message(format!("{e:#}")),
                    _ => {}
                }
            })
        });
    }

    fn context(self) -> python::Source {
        python::Source(self.rows.with_untracked(|rows| {
            rows.values()
                .filter_map(|row| {
                    row.cell.with_untracked(|c| {
                        (c.kind == Kind::Code).then(|| (row.id, c.shared_source()))
                    })
                })
                .collect()
        }))
    }

    pub fn source_changed(self, row: Row) {
        self.file.changed();
        if row
            .cell
            .with_untracked(|c| c.kind != Kind::Code || c.source().is_empty())
        {
            row.diagnostics.set(vec![]);
        }
        self.assist.source_revision.update(|n| *n += 1);
    }

    pub fn watch_diagnostics(self) {
        let first_pass = stored(true);
        let generation = stored(0_u64);
        let cancel = stored(None::<tokio::sync::oneshot::Sender<()>>);
        effect(move || {
            let version = generation.with(|n| {
                *n += 1;
                *n
            });
            let _ = cancel.replace(None);
            let tools = self.assist.tools.get();
            let Some(tools) = tools else {
                self.rows.with_untracked(|rows| {
                    for row in rows.values() {
                        row.diagnostics.set(vec![]);
                    }
                });
                return;
            };
            // Track structural changes and committed source edits. Collect
            // the full snapshot only once typing has paused.
            self.rows.with(|_| ());
            let revision = self.assist.source_revision.get();
            let token = self.assist.server.get();
            // A newly opened document is ready to check. Debounce typing
            // and subsequent changes, including edits during tool discovery.
            let debounce =
                !first_pass.replace(false) || revision != 0 || self.editing.get_untracked();
            spawn(async move {
                let bundled = tools.uses_bundled_checkers();
                if debounce {
                    timer(Duration::from_millis(if bundled { 150 } else { 350 })).await;
                }
                let stale = || {
                    generation.get() != version || !Arc::ptr_eq(&token, &self.assist.server.get())
                };
                if stale() {
                    return;
                }
                let context = self.context();
                if context.0.iter().all(|(_, s)| s.is_empty()) {
                    return;
                }
                let server = token.clone();
                let (tx, rx) = tokio::sync::oneshot::channel();
                let _ = cancel.replace(Some(tx));
                let checker = tools.checker_name();
                let linter = tools.linter_name();
                let answer = background(async move {
                    let cancelled = rx.shared();
                    let types = async {
                        if bundled {
                            // Cancel queued work, but finish reading an in-flight ty reply.
                            // Dropping a partial frame loses the server and its import cache.
                            let mut connection = tokio::select! {
                                biased;
                                _ = cancelled.clone() => return None,
                                guard = server.lock() => guard,
                            };
                            return Some(connection.diagnostics(&tools, &context).await);
                        }
                        let check = async {
                            if let Some(result) = python::mypy(&tools, &context).await? {
                                return Ok(result);
                            }
                            server.lock().await.diagnostics(&tools, &context).await
                        };
                        tokio::select! {
                            _ = cancelled.clone() => None,
                            result = check => Some(result),
                        }
                    };
                    let lint = async {
                        tokio::select! {
                            _ = cancelled.clone() => None,
                            result = python::lint(&tools, &context) => Some(result),
                        }
                    };
                    let (types, lint) = tokio::join!(types, lint);
                    types.zip(lint)
                })
                .await;
                if stale() {
                    return;
                }
                let Ok(Some((types, lint))) = answer else {
                    self.assist
                        .error
                        .set(Some("Python analysis stopped unexpectedly.".into()));
                    return;
                };
                if [types.as_ref().err(), lint.as_ref().err()]
                    .into_iter()
                    .flatten()
                    .any(|error| self.consent_changed(error))
                {
                    return;
                }
                let failures = [
                    (checker, types.as_ref().err()),
                    (linter, lint.as_ref().err()),
                ]
                .into_iter()
                .filter_map(|(name, error)| error.map(|e| format!("{name}  {e:#}")))
                .collect::<Vec<_>>();
                self.assist
                    .error
                    .set((!failures.is_empty()).then(|| failures.join("\n\n")));
                let mut reports =
                    group_diagnostics(types.unwrap_or_default(), lint.unwrap_or_default());
                self.rows.with_untracked(|rows| {
                    for row in rows.values() {
                        row.diagnostics
                            .set(reports.remove(&row.id).unwrap_or_default());
                    }
                });
            });
        });
    }

    pub fn complete(
        self,
        row: Row,
        handle: ComponentRef<Editor>,
        request: &EditorCompletionRequest,
    ) {
        let Some(tools) = self.assist.tools.get_untracked() else {
            return;
        };
        let name = tools.server_name();
        let server = self.assist.server.get();
        let id = request.id;
        let pos = request.position;
        let member = request.trigger == EditorCompletionTrigger::Character;
        let filtered = member && !request.query.is_empty();
        let latest = self.assist.latest;
        let ticket = latest.with(|n| {
            *n += 1;
            *n
        });
        spawn(async move {
            let mut connection = server.clone().lock_owned().await;
            let stale =
                || ticket != latest.get() || !Arc::ptr_eq(&self.assist.server.get(), &server);
            if stale() {
                return;
            }
            // The editor can coalesce a dot and several more keystrokes while
            // waiting for the server. Ask NSH for the updated query before
            // requesting every attribute and its documentation.
            if member {
                let Some(api) = handle.api::<EditorApi>() else {
                    return;
                };
                if api.selections().last().is_some_and(|s| s.head != pos) {
                    drop(connection);
                    api.present_completions(id, vec![], Some(true));
                    return;
                }
            }
            let context = self.context();
            let (tx, rx) = tokio::sync::oneshot::channel();
            let answer = background(async move {
                connection
                    .complete_with_preview(
                        &tools,
                        &context,
                        row.id,
                        pos.line,
                        pos.column,
                        member.then_some(tx),
                    )
                    .await
            });
            tokio::pin!(answer);
            let answer = tokio::select! {
                biased;
                result = &mut answer => result,
                Ok(label) = rx => {
                    if !stale() && let Some(api) = handle.api::<EditorApi>() {
                        let mut item = EditorCompletionItem::new(label);
                        item.detail = Some("Used above".into());
                        api.present_completions(id, vec![item], Some(false));
                    }
                    answer.await
                }
            };
            if stale() {
                return;
            }
            if let Ok(Err(error)) = &answer
                && self.consent_changed(error)
            {
                return;
            }
            let answer = answer
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| format!("{e:#}")));
            self.assist.completion_error.set(
                answer
                    .as_ref()
                    .err()
                    .map(|e| format!("{name} completions  {e}")),
            );
            let items = answer
                .unwrap_or_default()
                .into_iter()
                .map(|item| {
                    let mut entry = EditorCompletionItem::new(item.label);
                    entry.detail = item.detail.map(Into::into);
                    entry.documentation = item.documentation.map(Into::into);
                    entry.sort_text = item.sort_text.map(Into::into);
                    entry
                })
                .collect();
            if let Some(api) = handle.api::<EditorApi>() {
                // A prefix-filtered result needs a new query on backspace.
                // NSH can refine a full member list locally.
                api.present_completions(id, items, Some(filtered));
            }
        });
    }
}

fn group_diagnostics(
    types: Vec<python::Diagnostic>,
    lint: Vec<python::Diagnostic>,
) -> HashMap<CellId, Vec<EditorDiagnostic>> {
    let mut reports = HashMap::<CellId, Vec<EditorDiagnostic>>::new();
    let known: HashSet<_> = types.iter().map(|d| (d.cell, d.start, d.end)).collect();
    for d in
        types.into_iter().chain(lint.into_iter().filter(|d| {
            !d.message.starts_with("F821 ") || !known.contains(&(d.cell, d.start, d.end))
        }))
    {
        let mut diagnostic = EditorDiagnostic::default();
        diagnostic.range = EditorRange::new(
            EditorPosition::new(d.start.0, d.start.1),
            EditorPosition::new(d.end.0, d.end.1),
        );
        diagnostic.message = d.message.into();
        diagnostic.severity = if d.error {
            EditorDiagnosticSeverity::Error
        } else {
            EditorDiagnosticSeverity::Warning
        };
        diagnostic.source = Some(d.source.into());
        reports.entry(d.cell).or_default().push(diagnostic);
    }
    for items in reports.values_mut() {
        items.sort_by_key(|d| {
            (
                d.severity != EditorDiagnosticSeverity::Error,
                d.range.start.line,
                d.range.start.column,
            )
        });
    }
    reports
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) struct Counts {
    pub errors: usize,
    pub warnings: usize,
}

impl Counts {
    pub fn add(&mut self, items: &[EditorDiagnostic]) {
        for d in items {
            if d.severity == EditorDiagnosticSeverity::Error {
                self.errors += 1;
            } else {
                self.warnings += 1;
            }
        }
    }
    pub fn label(self) -> String {
        [(self.errors, "error"), (self.warnings, "warning")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, word)| format!("{n} {word}{}", if n == 1 { "" } else { "s" }))
            .collect::<Vec<_>>()
            .join(" · ")
    }
}
