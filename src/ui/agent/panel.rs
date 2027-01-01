use super::*;
use crate::ui::{
    cell,
    icons::Icon,
    theme,
    toolbar::{button, control},
};
use nsh_core::element::{
    Cursor, ResponderEvent, TouchClaim,
    desktop::{self, MenuItem},
    input, scroll,
};

fn primary(id: &str, label: &'static str, action: impl Fn() + 'static) -> View {
    view()
        .test_id(id)
        .role(AccessibilityRole::Button)
        .label(label)
        .cursor_pointer()
        .bg(theme::PRIMARY)
        .rounded(px(7.0))
        .px(px(12.0))
        .py(px(7.0))
        .hover(|v| v.opacity(0.87))
        .on_press(action)
        .child(
            text(label)
                .text_color(theme::ON_PRIMARY)
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD),
        )
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::ReadOnly => "Read only",
            Self::AutoEdit => "Auto edit",
        }
    }
}

impl Panel {
    fn agents(self, s: Session) {
        self.custom.set(false);
        let settings = self.settings.get_untracked();
        let mut items = Vec::new();
        for program in [
            Some(Program::OpenCode),
            Some(Program::Codex),
            settings.custom,
        ]
        .into_iter()
        .flatten()
        {
            items.push(
                MenuItem::new(program.name().to_string())
                    .checked(program == settings.selected)
                    .on_select(move || {
                        if self.settings.get_untracked().selected != program {
                            let next = program.clone();
                            self.confirm_clear(s, true, move || self.configure(next));
                        }
                    }),
            );
        }
        items.push(MenuItem::separator());
        if self.phase.get_untracked() != Phase::Offline {
            items.push(MenuItem::new("Disconnect").on_select(move || self.disconnect()));
        }
        items.push(MenuItem::new("Custom agent…").on_select(move || {
            self.edit_custom.replace(true);
            self.custom.set(true)
        }));
        drop(desktop::popup_menu(items));
    }

    fn permissions(self, s: Session) {
        let mut items = [Mode::ReadOnly, Mode::Ask, Mode::AutoEdit]
            .into_iter()
            .map(|mode| {
                MenuItem::new(mode.name())
                    .checked(mode == self.mode.get_untracked())
                    .on_select(move || {
                        if mode == Mode::ReadOnly {
                            self.revoke_auto_run();
                        }
                        self.mode.set(mode);
                    })
            })
            .collect::<Vec<_>>();
        items.push(MenuItem::separator());
        if self.auto_run.get_untracked().is_some() {
            items.push(MenuItem::new("Stop auto-run").on_select(move || self.revoke_auto_run()));
        } else {
            items.push(
                MenuItem::new("Allow auto-run…")
                    .disabled(self.mode.get_untracked() == Mode::ReadOnly)
                    .on_select(move || s.request_auto_run()),
            );
        }
        if self.phase.get_untracked() != Phase::Offline {
            items.push(
                MenuItem::new("Share output previews")
                    .checked(self.share_outputs.get_untracked())
                    .on_select(move || self.share_outputs.update(|v| *v = !*v)),
            );
        }
        drop(desktop::popup_menu(items));
    }

    pub(super) fn select_model(self) {
        let models = self.models.get_untracked();
        if models.options.is_empty() {
            self.push(
                Role::Notice,
                "This agent uses its default model and did not provide a model list.",
            );
            return;
        }
        let items = models
            .options
            .into_iter()
            .map(|(value, label)| {
                let key = models.id.clone();
                MenuItem::new(label)
                    .checked(value == models.current)
                    .on_select(move || {
                        if self.phase.get_untracked() == Phase::Ready
                            && self.command(Command::Model(key.clone(), value.clone()))
                        {
                            self.phase.set(Phase::Configuring);
                        }
                    })
            })
            .collect::<Vec<_>>();
        drop(desktop::popup_menu(items));
    }
}

fn custom(s: Session) -> impl IntoElement {
    let a = s.agent;
    let mut settings = a.settings.get_untracked();
    if a.edit_custom.get() {
        settings.selected = settings.custom.clone().unwrap_or(Program::Custom {
            path: Default::default(),
            args: vec![],
        });
    }
    let is_custom = matches!(settings.selected, Program::Custom { .. });
    let path = signal(match &settings.selected {
        Program::Custom { path, .. } => path.display().to_string(),
        _ => String::new(),
    });
    let options = settings.options();
    let args = signal(options.args.join("\n"));
    let vars = signal(
        options
            .env
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let error = signal(String::new());
    let title = if is_custom {
        "Custom agent".to_owned()
    } else {
        format!("{} options", settings.selected.name())
    };
    let field =
        |id: &str, label: &'static str, v: Signal<String>, hint: &'static str, multi: bool| {
            let editor = input()
                .test_id(id)
                .multiline(multi)
                .text_color(theme::TEXT)
                .value(move || v.get())
                .on_change(move |t: &str| v.set(t.to_owned()))
                .placeholder(hint)
                .min_h(px(if multi { 54. } else { 20. }));
            view()
                .gap(px(5.))
                .child(
                    text(label)
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    view()
                        .p(px(8.))
                        .rounded(px(6.))
                        .bg(theme::SURFACE_SUBTLE)
                        .border_1()
                        .border_color(theme::BORDER)
                        .child(editor),
                )
        };
    let apply = move || {
        let options =
            match agent::LaunchOptions::parse(&args.get_untracked(), &vars.get_untracked()) {
                Ok(options) => options,
                Err(e) => {
                    error.set(e.to_string());
                    return;
                }
            };
        let switch = if is_custom {
            let path = std::path::PathBuf::from(path.get_untracked().trim());
            if !path.is_absolute() {
                error.set("Enter the full executable path.".into());
                return;
            }
            let program = Program::Custom {
                path,
                args: options.args.clone(),
            };
            (a.settings.get_untracked().selected != program).then_some(program)
        } else {
            None
        };
        let switching = switch.is_some();
        let save = move || {
            if let Some(program) = switch {
                a.configure(program);
            }
            if a.phase.get_untracked() == Phase::Offline
                && options != a.settings.get_untracked().options()
            {
                a.revoke_auto_run();
            }
            a.settings.update(|settings| settings.set_options(options));
            let saved = a.settings.get_untracked();
            s.owner.run(|| {
                spawn(async move {
                    if !matches!(blocking(move || saved.save()).await, Ok(Ok(()))) {
                        a.push(Role::Notice, "Could not save agent settings.");
                    }
                })
            });
            a.custom.set(false);
        };
        if switching {
            a.confirm_clear(s, true, save);
        } else {
            save();
        }
    };
    let mut form = view()
        .gap(px(13.))
        .p(px(14.))
        .child(text(title).font_weight(FontWeight::SEMIBOLD));
    if is_custom {
        form = form.child(field("agent-path", "Executable", path, "Full path", false));
    }
    let note = "Used on next connection. Saved locally as plain text. Keep secrets out.";
    form = form
        .child(field(
            "agent-args",
            "Arguments",
            args,
            "One argument per line",
            true,
        ))
        .child(field("agent-env", "Environment", vars, "NAME=value", true))
        .child(
            text(note)
                .text_size(px(12.))
                .text_color(theme::TEXT_SECONDARY),
        )
        .child(
            text(move || error.get())
                .text_size(px(12.))
                .text_color(theme::ERROR),
        );
    let actions = view()
        .flex_row()
        .gap(px(6.))
        .items_center()
        .justify_end()
        .p(px(12.))
        .child(button("custom-cancel", "Cancel", move || {
            a.custom.set(false)
        }))
        .child(primary("custom-save", "Save", apply));
    view()
        .flex_1()
        .min_h(px(0.))
        .child(scroll().flex_1().child(form))
        .child(actions)
}

fn attachments(s: Session) {
    let items = vec![
        MenuItem::new("Attach cell").on_select(move || s.ask_agent("", false)),
        MenuItem::new("Attach cell and output").on_select(move || s.ask_agent("", true)),
        MenuItem::separator(),
        MenuItem::new("Explain cell").on_select(move || s.ask_agent("Explain this cell.", false)),
        MenuItem::new("Fix error")
            .on_select(move || s.ask_agent("Fix the error in this cell.", true)),
    ];
    drop(desktop::popup_menu(items));
}

fn message(s: Session, m: Message) -> View {
    let question = matches!(m.role, Role::User);
    let (content, id) = match m.role {
        Role::User => (
            view()
                .test_id("agent-question")
                .bg(theme::SURFACE_SUBTLE)
                .p(px(10.))
                .rounded(px(9.))
                .child(
                    text(m.text.clone())
                        .text_size(px(14.))
                        .selectable(true)
                        .cursor(Cursor::Text),
                ),
            "agent-copy-question",
        ),
        Role::Agent => (
            view().test_id("agent-answer").cursor(Cursor::Text).child(
                nsh_base::text_view()
                    .document(cell::parse_markdown(&m.text))
                    .options(cell::document_options())
                    .selectable(true)
                    .text_color(theme::TEXT),
            ),
            "agent-copy-answer",
        ),
        Role::Activity(card) => return review(s, card),
        Role::Notice => (
            view().child(
                text(m.text.clone())
                    .text_color(theme::WARNING)
                    .text_size(px(13.))
                    .cursor(Cursor::Text)
                    .selectable(true),
            ),
            "agent-copy-notice",
        ),
    };
    let copy = control(id, "Copy message", move || {
        let source = m.text.clone();
        spawn(async move {
            if nsh_core::element::set_clipboard_text(source).await
                == nsh_core::element::ClipboardWrite::Failed
            {
                crate::ui::files::message("Could not copy the message to the clipboard.");
            }
        });
    })
    .size(px(21.))
    .opacity(0.)
    .group_hover(|v| v.opacity(1.))
    .child(Icon::Copy.draw(14., theme::TEXT_SECONDARY));
    if question {
        view()
            .group()
            .items_end()
            .pl(px(24.))
            .mt(px(8.))
            .gap(px(3.))
            .child(content)
            .child(copy)
    } else {
        view()
            .group()
            .my(px(8.))
            .pr(px(23.))
            .child(content)
            .child(copy.absolute().right(px(0.)).top(px(0.)))
    }
}

impl Review {
    fn running(&self) -> bool {
        self.decision == Decision::Running || self.execution == Some("Running")
    }
}

fn spinner(size: f32) -> View {
    view()
        .test_id("agent-spinner")
        .size(px(size))
        .when(!nsh_core::element::reduce_motion(), |v| v.animate_spin())
        .child(Icon::Running.draw(size, theme::ACCENT))
}

fn progress(a: Panel) -> impl IntoElement {
    let label = computed(move || match a.phase.get() {
        Phase::Connecting => "Connecting…",
        Phase::Preparing => "Preparing message…",
        Phase::Configuring => "Switching model…",
        Phase::Stopping => "Stopping…",
        Phase::Working if !a.waiting.get() => match a.progress.get() {
            Progress::Waiting => "Waiting for reply…",
            Progress::Responding => "Responding…",
            Progress::Thinking => "Thinking…",
            Progress::Tools => {
                let spinning = a.messages.with(|m| {
                    matches!(m.last().map(|m| &m.role), Some(Role::Activity(card)) if card.running())
                });
                if spinning { "" } else { "Using tools…" }
            }
        },
        _ => "",
    });
    when(
        move || !label.get().is_empty(),
        move || {
            view()
                .flex_row()
                .items_center()
                .gap(px(7.))
                .p(px(4.))
                .child(spinner(14.))
                .child(
                    text(move || label.get())
                        .text_size(px(12.))
                        .text_color(theme::TEXT_SECONDARY),
                )
        },
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Batch {
    Inspect,
    Output,
    Run,
}

impl Review {
    fn batch(&self) -> Option<Batch> {
        if self.error.is_some() {
            return None;
        }
        match (self.tool?, self.decision) {
            (
                "get_notebook" | "list_cells" | "read_cell" | "get_diagnostics",
                Decision::Completed,
            ) => Some(Batch::Inspect),
            ("read_output", Decision::Automatic) => Some(Batch::Output),
            ("run_cell", Decision::Automatic) if self.execution == Some("Completed") => {
                Some(Batch::Run)
            }
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq)]
enum Entry {
    Message(usize),
    Batch(Batch, Vec<Arc<Review>>),
}

// Keep every original call in the transcript for ACP wrapper matching and
// inspection. Only collapse adjacent successes in the presentation.
fn history(messages: &[Message]) -> Vec<Entry> {
    let mut rows = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        if let Role::Activity(card) = &message.role {
            if card.poll_for.is_some()
                && card.error.is_none()
                && matches!(card.decision, Decision::Running | Decision::Completed)
            {
                continue;
            }
            if let Some(kind) = card.batch() {
                if let Some(Entry::Batch(previous, cards)) = rows.last_mut()
                    && *previous == kind
                {
                    cards.push(card.clone());
                } else {
                    rows.push(Entry::Batch(kind, vec![card.clone()]));
                }
                continue;
            }
        }
        rows.push(Entry::Message(index));
    }
    rows
}

fn history_card(expanded: Signal<bool>) -> View {
    view().test_id("agent-history").rounded(px(7.)).bg(move || {
        if expanded.get() {
            theme::SURFACE_SUBTLE
        } else {
            AdaptiveColor::TRANSPARENT
        }
    })
}

fn tool_header(header: View, expanded: Signal<bool>, pending: bool) -> View {
    header
        .h(px(if pending { 38. } else { 24. }))
        .gap(px(if pending { 8. } else { 6. }))
        .pl(px(if pending { 10. } else { 6. }))
        .pr(px(if pending { 8. } else { 6. }))
        .child(dynamic(move || {
            let icon = if expanded.get() {
                Icon::Chevron
            } else {
                Icon::Right
            };
            icon.draw(if pending { 14. } else { 12. }, theme::TEXT_SECONDARY)
        }))
}

fn batch(s: Session, kind: Batch, cards: impl Fn() -> Vec<Arc<Review>> + Copy + 'static) -> View {
    let expanded = signal(false);
    let icon = match kind {
        Batch::Inspect => Icon::Notebook,
        Batch::Output => Icon::Contents,
        Batch::Run => Icon::Play,
    };
    let count = computed(move || cards().len());
    let header = control("agent-group", "Toggle tool calls", move || {
        expanded.update(|v| *v = !*v)
    });
    let header = tool_header(header, expanded, false)
        .w_full()
        .child(icon.draw(12., theme::ACCENT))
        .child(
            text(move || match kind {
                Batch::Inspect => "Inspected notebook".into(),
                Batch::Output => format!("{} output reads", count.get()),
                Batch::Run => format!("{} cell runs", count.get()),
            })
            .flex_1()
            .truncate()
            .text_color(theme::TEXT)
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM),
        )
        .child(
            text(move || match kind {
                Batch::Inspect => format!("{} calls", count.get()),
                Batch::Output => "Auto".into(),
                Batch::Run => "Auto · Completed".into(),
            })
            .text_color(theme::TEXT_SECONDARY)
            .text_size(px(11.)),
        );
    history_card(expanded).child(header).child(when(
        move || expanded.get(),
        move || {
            view().px(px(6.)).pb(px(6.)).gap(px(4.)).child(each(
                cards,
                |card| card.id,
                move |card, _| dynamic(move || review(s, card.get())),
            ))
        },
    ))
}

fn messages(s: Session) -> impl IntoElement {
    let a = s.agent;
    let entries = each(
        move || a.messages.with(|m| history(m)),
        |entry| match entry {
            Entry::Message(index) => (None, *index as u64),
            Entry::Batch(_, cards) => (Some(cards.len() > 1), cards[0].id),
        },
        move |entry, _| match entry.get_untracked() {
            Entry::Message(index) => {
                let msg = computed(move || a.messages.with(|m| m.get(index).cloned()));
                dynamic(move || msg.get().map(|m| message(s, m))).into_element()
            }
            Entry::Batch(kind, initial) => {
                let cards = move || match entry.get() {
                    Entry::Batch(_, cards) => cards,
                    Entry::Message(_) => unreachable!(),
                };
                if initial.len() == 1 {
                    dynamic(move || review(s, cards()[0].clone())).into_element()
                } else {
                    batch(s, kind, cards).into_element()
                }
            }
        },
    );
    let content = view()
        .p(px(12.))
        .gap(px(4.))
        .on_touch(move |event: &nsh_core::TouchEvent| {
            // Let a message selection own Copy even when the composer or editor had focus.
            if event.phase == nsh_core::TouchPhase::Start {
                a.input.blur();
                s.editing.set(false);
            }
        })
        .child(entries)
        .child(progress(a));
    scroll()
        .test_id("agent-chat")
        .flex_1()
        .min_h(px(0.))
        .element_ref(&a.scroll)
        .child(content)
}

fn snippet(source: String) -> View {
    view().bg(theme::SURFACE).rounded(px(6.)).p(px(10.)).child(
        text(source)
            .text_size(px(12.))
            .line_height(px(18.))
            .font_family("monospace")
            .text_color(theme::TEXT)
            .cursor(Cursor::Text)
            .selectable(true),
    )
}

fn detail(s: Session, row: &details::Detail) -> View {
    use details::Detail;
    let caption = |value: String| {
        text(value)
            .text_size(px(11.))
            .text_color(theme::TEXT_SECONDARY)
            .font_weight(FontWeight::MEDIUM)
    };
    let mut item = view().gap(px(7.));
    match row {
        Detail::Fact(icon, value) => item
            .flex_row()
            .items_center()
            .gap(px(7.))
            .child(icon.draw(
                14.,
                if *icon == Icon::Warning {
                    theme::WARNING
                } else {
                    theme::ACCENT
                },
            ))
            .child(
                text(value.clone())
                    .flex_1()
                    .line_height(px(18.))
                    .text_size(px(12.))
                    .text_color(theme::TEXT)
                    .cursor(Cursor::Text)
                    .selectable(true),
            ),
        Detail::Block { label, text } => item
            .child(caption(label.clone()))
            .child(snippet(text.clone())),
        Detail::Cell {
            id, label, source, ..
        }
        | Detail::Diagnostic {
            id,
            location: label,
            message: source,
        } => {
            let (icon, tint) = match row {
                Detail::Diagnostic { .. } => (Icon::Warning, theme::WARNING),
                Detail::Cell { code: true, .. } => (Icon::Code, theme::ACCENT),
                _ => (Icon::Notebook, theme::ACCENT),
            };
            let id = *id;
            item = item
                .bg(theme::SURFACE)
                .rounded(px(6.))
                .px(px(10.))
                .pt(px(5.))
                .pb(px(10.));
            let mut header = view()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .h(px(24.))
                .child(icon.draw(14., tint))
                .child(caption(label.clone()))
                .child(view().flex_1());
            header = header.child(when(
                move || s.rows.with(|rows| rows.contains_key(&id)),
                move || {
                    control("agent-go-to-cell", "Show cell", move || {
                        if let Some(i) = s.index_of(id) {
                            s.jump(i)
                        }
                    })
                    .size(px(21.))
                    .child(Icon::Locate.draw(13., theme::TEXT_SECONDARY))
                },
            ));
            item.child(header).child(
                text(source.clone())
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(theme::TEXT)
                    .when(matches!(row, Detail::Cell { code: true, .. }), |v| {
                        v.font_family("monospace")
                    })
                    .cursor(Cursor::Text)
                    .selectable(true),
            )
        }
    }
}

fn status_checks(s: Session, id: u64, raw: bool) -> impl IntoElement {
    let checks = computed(move || {
        s.agent.messages.with(|messages| {
            messages
                .iter()
                .filter_map(|message| match &message.role {
                    Role::Activity(c)
                        if c.poll_for == Some(id)
                            && c.error.is_none()
                            && c.decision == Decision::Completed =>
                    {
                        Some(c.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    });
    dynamic(move || {
        let checks = checks.get();
        if checks.is_empty() {
            return None;
        }
        let n = checks.len();
        let label = if n == 1 {
            "1 status check".into()
        } else {
            format!("{n} status checks")
        };
        let mut rows = view().gap(px(6.)).child(
            text(label)
                .text_size(px(11.))
                .text_color(theme::TEXT_SECONDARY),
        );
        for check in checks {
            if raw {
                if let Some(data) = &check.raw {
                    rows = rows.child(snippet(data.to_string()));
                }
            } else {
                for row in &check.rows {
                    rows = rows.child(detail(s, row));
                }
            }
        }
        Some(rows)
    })
}

fn review(s: Session, card: Arc<Review>) -> View {
    let a = s.agent;
    let id = card.id;
    let pending = card.decision == Decision::Pending;
    let expanded = signal(pending);
    let raw = signal(false);
    let (status, icon, mut tint) = match card.decision {
        Decision::Pending => ("", Icon::Waiting, theme::WARNING),
        Decision::AllowSession => ("Session", Icon::Complete, theme::ACCENT),
        Decision::Approved => ("Approved", Icon::Complete, theme::ACCENT),
        Decision::Automatic => ("Auto", Icon::Complete, theme::ACCENT),
        Decision::Rejected => ("Rejected", Icon::Close, theme::TEXT_SECONDARY),
        Decision::Cancelled => ("Cancelled", Icon::Interrupted, theme::TEXT_SECONDARY),
        Decision::Queued => ("Queued", Icon::Waiting, theme::TEXT_SECONDARY),
        Decision::Running => ("Running", Icon::Running, theme::ACCENT),
        Decision::Completed => (
            if card.error.is_some() {
                ""
            } else {
                card.summary.as_deref().unwrap_or("Completed")
            },
            if card.error.is_some() {
                Icon::Error
            } else {
                Icon::Complete
            },
            theme::TEXT_SECONDARY,
        ),
        Decision::Invoked => ("Called", Icon::Kernel, theme::TEXT_SECONDARY),
    };
    let mut label = status.to_owned();
    if let Some(state) = card.execution {
        label.push_str(" · ");
        label.push_str(state);
        if matches!(state, "Failed" | "Disconnected" | "Interrupted") {
            tint = theme::ERROR;
        }
    }
    if card.error.is_some() {
        tint = theme::ERROR;
        if !label.is_empty() {
            label.push_str(" · ");
        }
        label.push_str("Failed");
    }
    let summary = control("agent-details", "Toggle details", move || {
        raw.set(false);
        expanded.update(|v| *v = !*v)
    });
    let summary = tool_header(summary, expanded, pending)
        .flex_1()
        .min_w(px(0.))
        .child(
            text(card.title.clone())
                .flex_1()
                .truncate()
                .text_color(theme::TEXT)
                .text_size(px(if pending { 13. } else { 12. }))
                .font_weight(FontWeight::MEDIUM),
        )
        .child(if card.running() {
            Some(spinner(12.))
        } else if icon != Icon::Complete {
            Some(view().child(icon.draw(if pending { 14. } else { 12. }, tint)))
        } else {
            None
        })
        .child(text(label).text_color(tint).text_size(px(11.)));
    let mut header = view().flex_row().items_center().child(summary);
    if card.raw.is_some() {
        header = header.child(dynamic(move || {
            let active = raw.get();
            let action = if active { "Show preview" } else { "Show JSON" };
            control("agent-raw", action, move || {
                raw.set(!active);
                expanded.set(true);
            })
            .size(px(22.))
            .mr(px(2.))
            .when(active, |v| v.bg(theme::SELECTION))
            .child(Icon::Braces.draw(
                12.,
                if active {
                    theme::ACCENT
                } else {
                    theme::TEXT_SECONDARY
                },
            ))
        }));
    }
    let details = card.clone();
    let body = when(
        move || expanded.get(),
        move || {
            let details = details.clone();
            dynamic(move || {
                let mut content = view().px(px(12.)).pt(px(4.)).pb(px(12.)).gap(px(12.));
                if let Some(error) = &details.error {
                    content = content.child(
                        text(error.clone())
                            .text_size(px(12.))
                            .text_color(theme::ERROR)
                            .cursor(Cursor::Text)
                            .selectable(true),
                    );
                }
                if raw.get() {
                    content =
                        content.child(snippet(details.raw.as_deref().unwrap_or_default().into()));
                } else {
                    for row in &details.rows {
                        content = content.child(detail(s, row));
                    }
                    if !details.body.is_empty() {
                        content = content.child(snippet(details.body.clone()));
                    }
                }
                if details.execution.is_some() {
                    content = content.child(status_checks(s, id, raw.get()));
                }
                scroll()
                    .test_id("agent-detail-body")
                    .max_h(px(230.))
                    .child(content)
            })
        },
    );
    let mut item = if pending {
        view()
            .test_id("agent-review")
            .my(px(2.))
            .bg(theme::SURFACE_SUBTLE)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::ACCENT)
    } else {
        history_card(expanded)
    }
    .child(header)
    .child(body);
    if pending {
        let allow = signal(false);
        if card.offer_auto_run {
            let choice = control(
                "agent-allow-session",
                "Allow future runs on this kernel until you disconnect",
                move || allow.update(|on| *on = !*on),
            )
            .w_full()
            .justify_start()
            .gap(px(7.))
            .px(px(9.))
            .child(
                view()
                    .size(px(15.))
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(move || {
                        if allow.get() {
                            theme::ACCENT
                        } else {
                            theme::TEXT_SECONDARY
                        }
                    })
                    .child(when(
                        move || allow.get(),
                        || Icon::Complete.draw(13., theme::ACCENT),
                    )),
            )
            .child(
                text("Auto-run cells this session")
                    .text_size(px(12.))
                    .text_color(theme::TEXT),
            );
            item = item.child(choice);
        }
        let mut actions = view().flex_row().items_center().gap(px(5.)).p(px(6.));
        if let Some(cell) = card.cell {
            actions = actions.child(
                control("agent-locate", "Show cell", move || {
                    if let Some(i) = s.index_of(cell) {
                        s.jump(i);
                    }
                })
                .child(Icon::Locate.draw(16., theme::TEXT_SECONDARY)),
            );
        }
        actions = actions.child(view().flex_1()).child(
            control("agent-reject", "Reject", move || {
                a.decide(id, Decision::Rejected)
            })
            .child(Icon::Close.draw(17., theme::TEXT)),
        );
        if !card.action.is_empty() {
            let action = card.action;
            actions = actions.child(dynamic(move || {
                let (label, decision) = if allow.get() {
                    ("Run & allow", Decision::AllowSession)
                } else {
                    (action, Decision::Approved)
                };
                primary("agent-accept", label, move || a.decide(id, decision))
            }));
        }
        item = item.child(actions);
    }
    item
}

fn submit(s: Session) -> View {
    let a = s.agent;
    let muted = |id: &str, label: &'static str, icon: Icon, action: fn(Panel)| {
        control(id, label, move || action(a)).child(icon.draw(16., theme::TEXT))
    };
    match a.phase.get() {
        Phase::Connecting => muted("agent-cancel", "Cancel", Icon::Close, Panel::disconnect),
        Phase::Preparing | Phase::Working => muted("agent-stop", "Stop", Icon::Stop, Panel::stop),
        Phase::Stopping | Phase::Configuring => muted(
            "agent-disconnect",
            "Disconnect",
            Icon::Connect,
            Panel::disconnect,
        ),
        Phase::Offline if a.draft.with(|d| d.trim().is_empty()) => {
            control("agent-connect", "Connect", move || {
                s.start_agent(OnConnect::Ready)
            })
            .bg(theme::SELECTION)
            .child(Icon::Connect.draw(17., theme::ACCENT))
        }
        _ => control("agent-send", "Send", move || s.send_agent())
            .rounded(px(16.))
            .bg(theme::PRIMARY)
            .opacity(move || {
                if a.draft.with(|d| d.trim().is_empty()) {
                    0.4_f32
                } else {
                    1.
                }
            })
            .hover(|v| v.bg(theme::PRIMARY).opacity(0.85))
            .child(Icon::Send.draw(17., theme::ON_PRIMARY)),
    }
}

fn model(s: Session) -> View {
    let a = s.agent;
    let name = move || match a.phase.get() {
        Phase::Offline => "Model".to_string(),
        Phase::Connecting => "Connecting…".to_string(),
        Phase::Configuring => "Switching…".to_string(),
        _ => a.models.with(|m| {
            m.options
                .iter()
                .find(|(id, _)| *id == m.current)
                .map_or_else(|| "Default".into(), |(_, label)| label.clone())
        }),
    };
    let available = move || {
        a.phase.get() == Phase::Offline
            || (a.phase.get() == Phase::Ready && a.models.with(|m| !m.options.is_empty()))
    };
    control("agent-model", "Choose model", move || {
        match a.phase.get_untracked() {
            Phase::Offline => s.start_agent(OnConnect::ChooseModel),
            Phase::Ready if a.models.with_untracked(|m| !m.options.is_empty()) => a.select_model(),
            _ => {}
        }
    })
    .tooltip(crate::ui::toolbar::hint(move || {
        if a.phase.get() == Phase::Offline {
            "Connect to choose a model".to_string()
        } else {
            format!("Choose model · {}", name())
        }
    }))
    .w(auto())
    .flex_shrink(1.)
    .min_w(px(0.))
    .gap(px(4.))
    .px(px(4.))
    .disabled(move || !available())
    .child(
        text(name)
            .flex_shrink(1.)
            .truncate()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::TEXT),
    )
    .child(when(available, || {
        Icon::Chevron.draw(12., theme::TEXT_SECONDARY)
    }))
}

fn status(a: Panel) -> impl IntoElement {
    dynamic(move || {
        let (id, name, tint) = if a.waiting.get() {
            ("agent-waiting", "Review needed", theme::WARNING)
        } else {
            match a.phase.get() {
                Phase::Offline => ("agent-offline", "Disconnected", theme::TEXT_SECONDARY),
                Phase::Ready => ("agent-ready", "Connected", theme::ACCENT),
                Phase::Connecting => ("agent-connecting", "Connecting…", theme::INFO),
                Phase::Preparing | Phase::Working => ("agent-working", "Working…", theme::INFO),
                Phase::Stopping => ("agent-stopping", "Stopping…", theme::WARNING),
                Phase::Configuring => ("agent-switching", "Switching model…", theme::INFO),
            }
        };
        view()
            .test_id(id)
            .label(name)
            .tooltip(crate::ui::toolbar::hint(name))
            .size(px(8.))
            .rounded(px(4.))
            .bg(tint)
    })
}

fn permission_menu(s: Session) -> View {
    let a = s.agent;
    let auto_run = move || a.auto_run.with(Option::is_some);
    let label = move || {
        if auto_run() {
            "Notebook permissions · Auto-run enabled"
        } else {
            "Notebook permissions"
        }
    };
    control("agent-mode", "Notebook permissions", move || {
        a.permissions(s)
    })
    .label(label)
    .tooltip(crate::ui::toolbar::hint(label))
    .gap(px(4.))
    .w(auto())
    .px(px(4.))
    .child(when(auto_run, || {
        view()
            .test_id("agent-auto-run")
            .child(Icon::Play.draw(12., theme::ACCENT))
    }))
    .child(
        text(move || a.mode.get().name())
            .text_size(px(12.))
            .text_color(theme::TEXT_SECONDARY),
    )
    .child(Icon::Chevron.draw(12., theme::TEXT_SECONDARY))
}

fn composer(s: Session) -> impl IntoElement {
    let a = s.agent;
    view()
        .p(px(10.0))
        .gap(px(7.0))
        .child(dynamic(move || {
            let chips = a.attachments.get();
            if chips.is_empty() {
                return None;
            }
            Some(
                scroll()
                    .max_h(px(64.0))
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .children(chips.into_iter().map(move |(id, output)| {
                                let n = s
                                    .rows
                                    .with(|rows| rows.get_index_of(&id))
                                    .map_or("removed".into(), |v| (v + 1).to_string());
                                let title = if output { "Output" } else { "Cell" };
                                button("agent-attachment", format!("{title} {n} ×"), move || {
                                    a.attachments
                                        .update(|v| v.retain(|item| *item != (id, output)))
                                })
                                .into_element()
                            })),
                    ),
            )
        }))
        .child(
            view()
                .bg(theme::SURFACE_SUBTLE)
                .border_1()
                .rounded(px(15.))
                .px(px(7.))
                .pt(px(11.))
                .pb(px(6.))
                .gap(px(6.))
                .border_color(move || {
                    if a.focused.get() {
                        theme::ACCENT
                    } else {
                        theme::BORDER
                    }
                })
                .child(
                    input()
                        .test_id("agent-input")
                        .element_ref(&a.input)
                        .multiline(true)
                        .auto_focus(true)
                        .mx(px(5.))
                        .min_h(px(32.0))
                        .max_h(px(144.0))
                        .placeholder("Ask about this notebook…")
                        .placeholder_color(|| nsh_core::element::color(theme::TEXT_SECONDARY))
                        .text_color(theme::TEXT)
                        .submit_behavior(SubmitBehavior::Submit)
                        .value(move || a.draft.get())
                        .on_change(move |t: &str| a.draft.set(t.into()))
                        .on_focus(move || {
                            s.editing.set(false);
                            a.focused.set(true);
                        })
                        .on_blur(move || a.focused.set(false))
                        .on_submit(move |_: &str| s.send_agent()),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(3.0))
                        .child(
                            control("agent-attach", "Attach or ask about a cell", move || {
                                attachments(s)
                            })
                            .child(Icon::Plus.draw(17.0, theme::TEXT)),
                        )
                        .child(permission_menu(s))
                        .child(view().flex_1())
                        .child(model(s))
                        .child(dynamic(move || submit(s))),
                ),
        )
}

fn panel(s: Session) -> View {
    let a = s.agent;
    let start = stored(0.0);
    view()
        .test_id("agent-panel")
        .h_full()
        .w(move || px(a.width.get()))
        .bg(theme::SURFACE)
        .border_l_1()
        .border_color(theme::BORDER)
        .child(
            view()
                .flex_row()
                .items_center()
                .px(px(9.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(theme::BORDER)
                .child(status(a))
                .child(
                    control("agent-select", "Select agent", move || a.agents(s))
                        .w(auto())
                        .max_w(px(170.0))
                        .px(px(6.0))
                        .child(
                            text(move || a.settings.with(|v| format!("{} ▾", v.selected.name())))
                                .truncate()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD),
                        ),
                )
                .child(view().flex_1())
                .child(
                    control("agent-options", "Launch options", move || {
                        a.edit_custom.replace(false);
                        a.custom.update(|v| *v = !*v);
                    })
                    .child(Icon::Settings.draw(17., theme::TEXT)),
                )
                .child(
                    control("agent-clear", "Clear conversation", move || {
                        a.confirm_clear(s, false, move || a.reset())
                    })
                    .child(Icon::Broom.draw(17.0, theme::TEXT_SECONDARY)),
                ),
        )
        .child(
            when(move || a.custom.get(), move || custom(s)).otherwise(move || {
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(messages(s))
                    .child(composer(s))
            }),
        )
        .child(
            view()
                .absolute()
                .test_id("agent-divider")
                .cursor(Cursor::ColResize)
                .left(px(-3.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .w(px(7.0))
                .hover(|v| v.bg(theme::SELECTION))
                .claim_touches(TouchClaim::on_start())
                .on_responder_grant(move |e: &ResponderEvent| {
                    start.replace(a.width.get_untracked() + e.page.x.0);
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    a.width.set((start.get() - e.page.x.0).clamp(325.0, 540.0))
                }),
        )
}

pub(in crate::ui) fn render(s: Session) -> impl IntoElement {
    when(
        move || s.agent.open.get(),
        move || {
            let overlay = computed(move || {
                let pinned = s.outline.open.get() && !s.outline.floating();
                s.agent.viewport.get() < if pinned { 1100.0 } else { 880.0 }
            });
            dynamic(move || {
                panel(s).when(overlay.get(), |v| {
                    v.absolute().right(px(0.0)).top(px(0.0)).bottom(px(0.0))
                })
            })
        },
    )
}
