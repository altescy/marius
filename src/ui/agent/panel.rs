use super::*;
use crate::ui::{
    cell,
    icons::Icon,
    theme,
    toolbar::{button, control},
};
use nsh_core::element::{
    ResponderEvent, TouchClaim,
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
    fn agents(self) {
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
                            self.configure(program.clone());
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

    fn permissions(self) {
        let mut items = [Mode::ReadOnly, Mode::Ask, Mode::AutoEdit]
            .into_iter()
            .map(|mode| {
                MenuItem::new(mode.name())
                    .checked(mode == self.mode.get_untracked())
                    .on_select(move || self.mode.set(mode))
            })
            .collect::<Vec<_>>();
        if self.phase.get_untracked() != Phase::Offline {
            items.push(MenuItem::separator());
            items.push(
                MenuItem::new("Share output previews")
                    .checked(self.share_outputs.get_untracked())
                    .on_select(move || self.share_outputs.update(|v| *v = !*v)),
            );
        }
        drop(desktop::popup_menu(items));
    }

    fn select_model(self) {
        let models = self.models.get_untracked();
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
        if is_custom {
            let path = std::path::PathBuf::from(path.get_untracked().trim());
            if !path.is_absolute() {
                error.set("Enter the full executable path.".into());
                return;
            }
            let program = Program::Custom {
                path,
                args: options.args.clone(),
            };
            if a.settings.get_untracked().selected != program {
                a.configure(program);
            }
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

fn welcome(s: Session) -> View {
    let shortcut =
        |id: &str, title: &'static str, icon: Icon, output: bool, prompt: &'static str| {
            control(id, title, move || s.ask_agent(prompt, output))
                .w(auto())
                .gap(px(5.))
                .px(px(9.))
                .border_1()
                .border_color(theme::BORDER)
                .child(icon.draw(14., theme::TEXT_SECONDARY))
                .child(text(title).text_size(px(12.)).text_color(theme::TEXT))
        };
    view()
        .flex_row()
        .items_center()
        .gap(px(7.))
        .child(shortcut(
            "agent-explain",
            "Explain cell",
            Icon::Notebook,
            false,
            "Explain this cell.",
        ))
        .child(shortcut(
            "agent-fix",
            "Fix error",
            Icon::Error,
            true,
            "Fix the error in this cell.",
        ))
}

fn message(s: Session, m: Message) -> View {
    match m.role {
        Role::User => view()
            .bg(theme::SURFACE_SUBTLE)
            .p(px(10.))
            .rounded(px(9.))
            .child(text(m.text).text_size(px(14.)).selectable(true)),
        Role::Agent => view()
            .test_id("agent-answer")
            .child(cell::document_view(cell::parse_markdown(&m.text))),
        Role::Activity(card) => review(s, card),
        Role::Notice => view().child(
            text(m.text)
                .text_color(theme::WARNING)
                .text_size(px(13.))
                .selectable(true),
        ),
    }
}

fn messages(s: Session) -> impl IntoElement {
    let a = s.agent;
    let entries = each(
        move || a.messages.with(|m| (0..m.len()).collect::<Vec<_>>()),
        |i| *i,
        move |index, _| {
            let msg = computed(move || a.messages.with(|m| m.get(index.get()).cloned()));
            dynamic(move || msg.get().map(|m| message(s, m)))
        },
    );
    let content = view().p(px(12.)).gap(px(8.)).child(entries);
    scroll()
        .test_id("agent-chat")
        .flex_1()
        .min_h(px(0.))
        .element_ref(&a.scroll)
        .child(content)
}

fn review(s: Session, card: Arc<Review>) -> View {
    let a = s.agent;
    let id = card.id;
    let pending = card.decision == Decision::Pending;
    let expanded = signal(pending);
    let (status, icon, mut tint) = match card.decision {
        Decision::Pending => ("", Icon::Waiting, theme::WARNING),
        Decision::Approved => ("Approved", Icon::Complete, theme::ACCENT),
        Decision::Automatic => ("Auto", Icon::Complete, theme::ACCENT),
        Decision::Rejected => ("Rejected", Icon::Close, theme::TEXT_SECONDARY),
        Decision::Cancelled => ("Cancelled", Icon::Interrupted, theme::TEXT_SECONDARY),
        Decision::Completed => ("", Icon::Notebook, theme::TEXT_SECONDARY),
        Decision::Invoked => ("", Icon::Kernel, theme::TEXT_SECONDARY),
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
        expanded.update(|v| *v = !*v)
    })
    .w_full()
    .gap(px(6.))
    .px(px(7.))
    .h(px(30.))
    .child(icon.draw(14., tint))
    .child(
        text(card.title.clone())
            .flex_1()
            .truncate()
            .text_color(theme::TEXT)
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM),
    )
    .child(text(label).text_color(tint).text_size(px(11.)))
    .child(dynamic(move || {
        if expanded.get() {
            Icon::Chevron
        } else {
            Icon::Right
        }
        .draw(13., theme::TEXT_SECONDARY)
    }));
    let details = card.clone();
    let body = when(
        move || expanded.get(),
        move || {
            let mut content = view().px(px(9.)).py(px(6.)).gap(px(6.));
            if let Some(error) = &details.error {
                content = content.child(
                    text(error.clone())
                        .text_size(px(12.))
                        .text_color(theme::ERROR),
                );
            }
            if !details.body.is_empty() {
                content = content.child(
                    text(details.body.clone())
                        .text_color(theme::TEXT)
                        .font_family("monospace")
                        .text_size(px(12.))
                        .selectable(true),
                );
            }
            scroll()
                .test_id("agent-detail-body")
                .max_h(px(190.))
                .child(content)
        },
    );
    let mut item = view()
        .test_id(if pending {
            "agent-review"
        } else {
            "agent-history"
        })
        .bg(theme::SURFACE_SUBTLE)
        .rounded(px(8.))
        .border_1()
        .border_color(if pending {
            theme::ACCENT
        } else {
            theme::BORDER
        })
        .child(summary)
        .child(body);
    if pending {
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
            control("agent-reject", "Reject", move || a.decide(id, false))
                .child(Icon::Close.draw(17., theme::TEXT)),
        );
        if !card.action.is_empty() {
            actions = actions.child(primary("agent-accept", card.action, move || {
                a.decide(id, true)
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
            control("agent-connect", "Connect", move || s.start_agent(false))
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

fn model(a: Panel) -> impl IntoElement {
    when(
        move || a.models.with(|m| !m.options.is_empty()),
        move || {
            let name = move || {
                a.models.with(|m| {
                    m.options
                        .iter()
                        .find(|(id, _)| *id == m.current)
                        .map_or_else(|| "Model".into(), |(_, label)| label.clone())
                })
            };
            control("agent-model", "Choose model", move || a.select_model())
                .w(auto())
                .flex_shrink(1.)
                .min_w(px(0.))
                .gap(px(3.))
                .child(
                    text(name)
                        .flex_shrink(1.)
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::TEXT_SECONDARY),
                )
                .child(Icon::Chevron.draw(12., theme::TEXT_SECONDARY))
        },
    )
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

fn composer(s: Session) -> impl IntoElement {
    let a = s.agent;
    view()
        .p(px(10.0))
        .gap(px(7.0))
        .child(when(
            move || a.messages.with(Vec::is_empty),
            move || welcome(s),
        ))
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
                .bg(theme::SURFACE)
                .border_1()
                .rounded(px(10.0))
                .p(px(8.0))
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
                        .min_h(px(48.0))
                        .max_h(px(108.0))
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
                            control("agent-attach", "Attach current cell", move || {
                                s.ask_agent("", false)
                            })
                            .child(Icon::Attach.draw(17.0, theme::TEXT)),
                        )
                        .child(
                            control("agent-mode", "Notebook permissions", move || {
                                a.permissions()
                            })
                            .gap(px(4.))
                            .w(auto())
                            .px(px(4.))
                            .child(Icon::Shield.draw(15., theme::TEXT_SECONDARY))
                            .child(
                                text(move || a.mode.get().name())
                                    .text_size(px(12.))
                                    .text_color(theme::TEXT),
                            ),
                        )
                        .child(view().flex_1())
                        .child(model(a))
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
                    control("agent-select", "Select agent", move || a.agents())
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
                    control("agent-new", "New conversation", move || a.reset())
                        .child(Icon::Plus.draw(18.0, theme::TEXT)),
                )
                .child(
                    control("agent-close", "Hide agent", move || s.toggle_agent())
                        .child(Icon::Close.draw(18.0, theme::TEXT)),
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
