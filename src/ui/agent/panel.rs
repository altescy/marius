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
        items.push(MenuItem::new("Custom agent…").on_select(move || self.custom.set(true)));
        drop(desktop::popup_menu(items));
    }

    fn permissions(self) {
        let items = [Mode::ReadOnly, Mode::Ask, Mode::AutoEdit]
            .into_iter()
            .map(|mode| {
                MenuItem::new(mode.name())
                    .checked(mode == self.mode.get_untracked())
                    .on_select(move || {
                        self.mode.set(mode);
                        if mode==Mode::AutoEdit{
                            self.push(Role::Notice,"Auto edit allows edits, insertions and moves without review. Deleting, running and sharing outputs still require confirmation.");
                        }
                    })
            })
            .collect::<Vec<_>>();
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

fn custom(a: Panel) -> impl IntoElement {
    let (path, args) = match a.settings.get_untracked().custom {
        Some(Program::Custom { path, args }) => (path.display().to_string(), args.join("\n")),
        _ => Default::default(),
    };
    let path = signal(path);
    let args = signal(args);
    let field = |v: Signal<String>, hint: &'static str, multi: bool| {
        view()
            .border_1()
            .border_color(theme::BORDER)
            .bg(theme::SURFACE)
            .rounded(px(6.0))
            .p(px(10.0))
            .child(
                input()
                    .auto_focus(!multi)
                    .multiline(multi)
                    .text_color(theme::TEXT)
                    .value(move || v.get())
                    .on_change(move |t: &str| v.set(t.to_owned()))
                    .placeholder(hint)
                    .min_h(px(if multi { 65.0 } else { 20.0 })),
            )
    };
    let select = move || {
        a.configure(Program::Custom {
            path: path.get_untracked().trim().into(),
            args: args.get_untracked().lines().map(str::to_owned).collect(),
        });
        a.custom.set(false);
    };
    let note = "Use a trusted executable. Arguments are saved on this computer after connection approval. Keep secrets out of them.";
    let actions = view()
        .flex_row()
        .justify_end()
        .child(button("custom-cancel", "Cancel", move || {
            a.custom.set(false)
        }))
        .child(primary("custom-save", "Select", select));
    let form = view()
        .p(px(16.0))
        .gap(px(10.0))
        .child(text("Custom ACP agent").font_weight(FontWeight::SEMIBOLD))
        .child(
            text(note)
                .text_color(theme::TEXT_SECONDARY)
                .text_size(px(13.0)),
        )
        .child(field(path, "Full executable path", false))
        .child(field(args, "One argument per line", true))
        .child(actions);
    scroll().flex_1().child(form)
}

fn welcome(s: Session) -> View {
    let explain = button("agent-explain", "Explain current cell", move || {
        s.ask_agent("Explain this cell.", false)
    });
    let fix = button("agent-fix", "Fix error with output", move || {
        s.ask_agent("Fix the error in this cell.", true)
    });
    let tip = "Ask about a cell, review changes or run code. You choose which outputs to share.";
    view()
        .gap(px(8.0))
        .py(px(10.0))
        .child(
            text("Work with this notebook")
                .text_size(px(17.0))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(tip)
                .text_size(px(14.0))
                .text_color(theme::TEXT_SECONDARY),
        )
        .child(view().items_start().child(explain).child(fix))
}

fn message(m: Message, show: Signal<bool>) -> Option<View> {
    Some(match m.role {
        Role::User => view()
            .bg(theme::SURFACE_SUBTLE)
            .p(px(10.0))
            .rounded(px(9.0))
            .child(text(m.text).text_size(px(14.0)).selectable(true)),
        Role::Agent => view()
            .test_id("agent-answer")
            .child(cell::document_view(cell::parse_markdown(&m.text))),
        Role::Activity if !show.get() => return None,
        Role::Activity => view().child(
            text(m.text)
                .text_color(theme::TEXT_SECONDARY)
                .text_size(px(12.0)),
        ),
        Role::Notice => view().child(
            text(m.text)
                .text_color(theme::WARNING)
                .text_size(px(13.0))
                .selectable(true),
        ),
    })
}

fn messages(s: Session) -> impl IntoElement {
    let a = s.agent;
    let show = signal(true);
    let activity = when(
        move || {
            a.messages
                .with(|m| m.iter().any(|v| v.role == Role::Activity))
        },
        move || {
            button(
                "agent-activity",
                move || {
                    if show.get() {
                        "Hide tool activity"
                    } else {
                        "Show tool activity"
                    }
                },
                move || show.update(|v| *v = !*v),
            )
        },
    );
    let entries = each(
        move || a.messages.with(|m| (0..m.len()).collect::<Vec<_>>()),
        |i| *i,
        move |index, _| {
            let msg = computed(move || a.messages.with(|m| m.get(index.get()).cloned()));
            dynamic(move || message(msg.get()?, show))
        },
    );
    let content = view()
        .p(px(15.0))
        .gap(px(11.0))
        .child(when(
            move || a.messages.with(Vec::is_empty),
            move || welcome(s),
        ))
        .child(activity)
        .child(entries);
    scroll()
        .test_id("agent-chat")
        .flex_1()
        .min_h(px(0.0))
        .element_ref(&a.scroll)
        .child(content)
}

fn review(s: Session, card: Review) -> impl IntoElement {
    let a = s.agent;
    let id = card.id;
    let mut actions = view().flex_row().gap(px(6.0)).items_center().justify_end();
    if let Some(cell) = card.cell {
        actions = actions.child(button("agent-locate", "Show cell", move || {
            if let Some(i) = s.index_of(cell) {
                s.jump(i);
            }
        }));
    }
    actions = actions.child(button("agent-reject", "Reject", move || {
        a.decide(id, false)
    }));
    if !card.action.is_empty() {
        actions = actions.child(primary("agent-accept", card.action, move || {
            a.decide(id, true)
        }));
    }
    view()
        .test_id("agent-review")
        .flex_1()
        .min_h(px(0.0))
        .p(px(13.0))
        .gap(px(9.0))
        .child(
            text(card.title)
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .p(px(10.0))
                    .bg(theme::SURFACE_SUBTLE)
                    .rounded(px(7.0))
                    .child(
                        text(card.body)
                            .text_size(px(13.0))
                            .font_family("monospace")
                            .selectable(true),
                    ),
            ),
        )
        .child(actions)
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
                            .child(Icon::Plus.draw(17.0, theme::TEXT)),
                        )
                        .child(button(
                            "agent-mode",
                            move || format!("{} ▾", a.mode.get().name()),
                            move || a.permissions(),
                        ))
                        .child(view().flex_1())
                        .child(dynamic(move || match a.phase.get() {
                            Phase::Connecting => {
                                button("agent-cancel", "Cancel", move || a.disconnect())
                                    .into_element()
                            }
                            Phase::Preparing | Phase::Working => {
                                button("agent-stop", "Stop", move || a.stop()).into_element()
                            }
                            Phase::Stopping | Phase::Configuring => {
                                button("agent-disconnect", "Disconnect", move || a.disconnect())
                                    .into_element()
                            }
                            Phase::Offline if a.draft.with(|v| v.trim().is_empty()) => {
                                primary("agent-connect", "Connect", move || s.start_agent(false))
                                    .into_element()
                            }
                            _ => {
                                primary("agent-send", "Send", move || s.send_agent()).into_element()
                            }
                        })),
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
                    control("agent-new", "New conversation", move || a.reset())
                        .child(Icon::Plus.draw(18.0, theme::TEXT)),
                )
                .child(
                    control("agent-close", "Hide agent", move || s.toggle_agent())
                        .child(Icon::Close.draw(18.0, theme::TEXT)),
                ),
        )
        .child(
            when(move || a.custom.get(), move || custom(a)).otherwise(move || {
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .px(px(15.0))
                            .py(px(6.0))
                            .child(
                                text(move || {
                                    if a.waiting.get() {
                                        "Review needed"
                                    } else {
                                        match a.phase.get() {
                                            Phase::Offline => "Disconnected",
                                            Phase::Ready => "Connected",
                                            Phase::Connecting => "Connecting…",
                                            Phase::Preparing => "Preparing…",
                                            Phase::Working => "Working…",
                                            Phase::Stopping => "Stopping…",
                                            Phase::Configuring => "Switching model…",
                                        }
                                    }
                                })
                                .text_size(px(12.0))
                                .text_color(theme::TEXT_SECONDARY),
                            )
                            .child(view().flex_1())
                            .child(when(
                                move || a.models.with(|m| !m.options.is_empty()),
                                move || {
                                    control("agent-model", "Choose model", move || a.select_model())
                                        .w(auto())
                                        .max_w(px(160.0))
                                        .h(px(24.0))
                                        .child(
                                            text(move || {
                                                a.models.with(|m| {
                                                    format!(
                                                        "{} ▾",
                                                        m.options
                                                            .iter()
                                                            .find(|(id, _)| *id == m.current)
                                                            .map_or("Model", |(_, label)| label)
                                                    )
                                                })
                                            })
                                            .truncate()
                                            .text_size(px(12.0))
                                            .text_color(theme::ACCENT),
                                        )
                                },
                            )),
                    )
                    .child(
                        when(move || !a.waiting.get(), move || messages(s)).otherwise(move || {
                            dynamic(move || a.visible_review.get().map(|r| review(s, r)))
                        }),
                    )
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
