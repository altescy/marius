use marius::notebook::Kind;
use nsh_core::{
    element::desktop::{self, MenuItem},
    prelude::*,
};

use super::{
    execution::{AfterRun, RunRange},
    icons::Icon,
    session::Session,
    theme,
};

pub(super) fn button(
    id: &str,
    label: impl IntoReactive<SharedString>,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .window_drag(false)
        .test_id(id)
        .cursor_pointer()
        .rounded(px(6.0))
        .px(px(9.0))
        .py(px(6.0))
        .hover(|style| style.bg(theme::CONTROL_HOVER))
        .active(|style| style.bg(theme::CONTROL_PRESSED))
        .on_press(action)
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::TEXT),
        )
}

pub(super) const HEIGHT: f32 = 54.0;
pub(super) const STATUS_HEIGHT: f32 = 34.0;

fn divider() -> View {
    view().w(px(1.0)).h(px(18.0)).mx(px(7.0)).bg(theme::BORDER)
}

pub(super) fn hint(label: impl IntoReactive<SharedString>) -> View {
    view()
        .px(px(9.0))
        .py(px(5.0))
        .bg(theme::POPOVER)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(px(6.0))
        .child(text(label).text_color(theme::TEXT).text_size(px(12.0)))
}

pub(super) fn control(id: &str, label: &'static str, action: impl Fn() + 'static) -> View {
    view()
        .test_id(id)
        .role(AccessibilityRole::Button)
        .label(label)
        .tooltip(hint(label))
        .window_drag(false)
        .cursor_pointer()
        .flex_row()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded(px(7.0))
        .hover(|style| style.bg(theme::CONTROL_HOVER))
        .active(|style| style.bg(theme::CONTROL_PRESSED))
        .on_press(action)
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Code => "Code",
        Kind::Markdown => "Markdown",
        Kind::Raw => "Raw",
    }
}

pub(super) fn kind_items(
    current: Option<Kind>,
    choose: impl Fn(Kind) + Copy + 'static,
) -> Vec<MenuItem> {
    [Kind::Code, Kind::Markdown, Kind::Raw]
        .into_iter()
        .map(|kind| {
            let item = MenuItem::new(kind_name(kind)).on_select(move || choose(kind));
            match current {
                Some(selected) => item.checked(selected == kind),
                None => item,
            }
        })
        .collect()
}

fn change_kind_menu(s: Session) {
    let current = s.current().cell.with_untracked(|c| c.kind);
    drop(desktop::popup_menu(kind_items(
        Some(current),
        move |kind| s.change_kind(kind),
    )));
}

// Only rebuild the native menu when a label or an item's availability changes.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct CellMenu {
    run_above: bool,
    run_below: bool,
    paste: bool,
    up: bool,
    down: bool,
    output: &'static str,
    toggle: bool,
    clear: bool,
    undo: bool,
    redo: bool,
}

impl CellMenu {
    pub fn new(s: Session) -> Self {
        let index = s.selected.get();
        let row = s.current();
        let (toggle, clear) = row.cell.with(|cell| {
            let output = !cell.outputs.is_empty();
            (output, output || cell.count.is_some())
        });
        Self {
            run_above: s.can_run_range(RunRange::Above),
            run_below: s.can_run_range(RunRange::Below),
            paste: s.can_paste_cell(),
            up: index > 0,
            down: index + 1 < s.len(),
            output: row.output_toggle_label(),
            toggle,
            clear,
            undo: s.can_undo_cell(),
            redo: s.can_redo_cell(),
        }
    }

    pub fn items(self, session: impl Fn() -> Option<Session> + Copy + 'static) -> Vec<MenuItem> {
        let item = move |label: &'static str, run: fn(Session)| {
            MenuItem::new(label).on_select(move || {
                if let Some(s) = session() {
                    run(s);
                }
            })
        };
        vec![
            MenuItem::submenu(
                "Agent",
                [
                    item("Ask about cell…", |s| s.ask_agent("", false)),
                    item("Explain cell", |s| s.ask_agent("Explain this cell.", false)),
                    item("Edit cell…", |s| s.ask_agent("Edit this cell to ", false)),
                    item("Fix error", |s| {
                        s.ask_agent("Fix the error in this cell.", true)
                    }),
                    item("Add output to agent", |s| s.ask_agent("", true)),
                ],
            ),
            item("Run above", |s| s.run_range(RunRange::Above)).disabled(!self.run_above),
            item("Run below", |s| s.run_range(RunRange::Below)).disabled(!self.run_below),
            MenuItem::separator(),
            item("Copy cell", Session::copy_cell),
            item("Cut cell", Session::cut_cell),
            item("Paste cell below", |s| s.paste_cell(false)).disabled(!self.paste),
            item("Paste cell above", |s| s.paste_cell(true)).disabled(!self.paste),
            item("Duplicate cell", Session::duplicate_cell),
            MenuItem::separator(),
            item("Move cell up", |s| s.move_cell(-1)).disabled(!self.up),
            item("Move cell down", |s| s.move_cell(1)).disabled(!self.down),
            MenuItem::separator(),
            item(self.output, |s| s.current().toggle_output()).disabled(!self.toggle),
            item("Clear cell output", Session::clear).disabled(!self.clear),
            item("Delete cell", Session::delete),
            MenuItem::separator(),
            item("Undo cell operation", Session::undo_cell).disabled(!self.undo),
            item("Redo cell operation", Session::redo_cell).disabled(!self.redo),
        ]
    }
}

pub(super) fn cell_menu(s: Session) {
    drop(desktop::popup_menu(CellMenu::new(s).items(move || Some(s))));
}

pub(super) fn cell_controls(s: Session) -> impl IntoElement {
    let kind = computed(move || s.current().cell.with(|cell| cell.kind));
    view()
        .flex_row()
        .items_center()
        .bg(theme::SURFACE)
        .rounded(px(8.0))
        .border_1()
        .border_color(theme::BORDER)
        .child(
            control("kind", "Change cell type", move || change_kind_menu(s))
                .disabled(move || s.runtime.dispatched(s.current().id))
                .opacity(move || {
                    if s.runtime.dispatched(s.current().id) {
                        0.45_f32
                    } else {
                        1.0
                    }
                })
                .w(auto())
                .h(px(26.0))
                .px(px(8.0))
                .gap(px(4.0))
                .child(
                    text(move || kind_name(kind.get()))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::TEXT),
                )
                .child(Icon::Chevron.draw(14.0, theme::TEXT_SECONDARY)),
        )
        .child(when(
            move || kind.get() == Kind::Code,
            move || {
                let label = if nsh_core::element::apple_keys() {
                    "Run cell (⌘↩)"
                } else {
                    "Run cell (Ctrl+Enter)"
                };
                control("run", label, move || s.run(AfterRun::Stay))
                    .h(px(26.0))
                    .disabled(move || s.runtime.stopping())
                    .opacity(move || if s.runtime.stopping() { 0.38_f32 } else { 1.0 })
                    .child(Icon::Play.draw(16.0, theme::ACCENT))
            },
        ))
        .child(
            control("cell-actions", "Cell actions", move || cell_menu(s))
                .h(px(26.0))
                .child(Icon::More.draw(18.0, theme::TEXT)),
        )
}

pub(super) fn header(s: Session) -> impl IntoElement {
    let keys = nsh_core::element::key_label(super::shortcuts::PALETTE);
    view()
        .test_id("toolbar")
        .window_drag(true)
        .flex_row()
        .items_center()
        .h(move || desktop::title_bar().top.max(px(HEIGHT)))
        .pl(move || {
            let left = desktop::title_bar().left;
            // The macOS inset already includes 8 points after the traffic lights.
            if nsh_core::element::os() == nsh_core::platform::Os::MacOs && left > px(0.0) {
                left + px(8.0)
            } else {
                left + px(16.0)
            }
        })
        .pr(move || desktop::title_bar().right + px(16.0))
        .gap(px(3.0))
        .border_b_1()
        .border_color(theme::BORDER)
        .when(
            nsh_core::element::os() == nsh_core::platform::Os::Linux,
            |bar| {
                bar.child(button("file", "File ▾", move || {
                    drop(desktop::popup_menu(s.file_menu()))
                }))
            },
        )
        .child(Icon::Notebook.draw(19.0, theme::ACCENT))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .pl(px(5.0))
                .pr(px(14.0))
                .child(
                    text(move || s.file.title())
                        .truncate()
                        .text_color(theme::TEXT)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(14.0)),
                ),
        )
        .child(dynamic(move || {
            s.runtime.progress().map(|(current, total)| {
                text(format!("{current}/{total}"))
                    .test_id("run-progress")
                    .text_size(px(12.0))
                    .text_color(theme::TEXT_SECONDARY)
            })
        }))
        .child(
            when(
                move || s.runtime.pending.get() > 0,
                move || {
                    let label = if nsh_core::element::apple_keys() {
                        "Interrupt execution (⌘.)"
                    } else {
                        "Interrupt execution (Ctrl+.)"
                    };
                    control("interrupt", label, move || s.interrupt())
                        .disabled(move || !s.can_interrupt())
                        .opacity(move || if s.can_interrupt() { 1.0 } else { 0.38_f32 })
                        .child(Icon::Stop.draw(18.0, theme::ERROR))
                },
            )
            .otherwise(move || {
                let enabled = computed(move || s.can_run_range(RunRange::All));
                control("run-all", "Run all cells", move || {
                    s.run_range(RunRange::All)
                })
                .disabled(move || !enabled.get())
                .opacity(move || if enabled.get() { 1.0 } else { 0.38_f32 })
                .child(Icon::RunAll.draw(20.0, theme::ACCENT))
            }),
        )
        .child(
            control("restart", "Restart kernel", move || s.restart())
                .disabled(move || !s.runtime.connected())
                .opacity(move || if s.runtime.connected() { 1.0 } else { 0.38_f32 })
                .child(Icon::Restart.draw(19.0, theme::TEXT)),
        )
        .child(divider())
        .child(
            control("agent", "Toggle agent panel", move || s.toggle_agent())
                .w(auto())
                .px(px(9.0))
                .bg(move || {
                    if s.agent.open.get() {
                        theme::SELECTION
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .child(
                    text(move || {
                        if s.agent.waiting.get() {
                            "Agent •"
                        } else {
                            "Agent"
                        }
                    })
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || {
                        if s.agent.waiting.get() {
                            theme::WARNING
                        } else {
                            theme::ACCENT
                        }
                    }),
                ),
        )
        .child(
            control("commands", "Search commands", move || s.show_palette())
                .w(auto())
                .px(px(9.0))
                .gap(px(7.0))
                .child(Icon::Search.draw(17.0, theme::TEXT))
                .child(
                    text(keys)
                        .text_size(px(12.0))
                        .text_color(theme::TEXT_SECONDARY),
                ),
        )
}

pub(super) fn status(s: Session) -> impl IntoElement {
    let compact = signal(false);
    let position = move || format!("Cell {} of {}", s.selected.get() + 1, s.len());
    let contents_color = move || {
        if s.outline.open.get() {
            theme::ACCENT
        } else {
            theme::TEXT_SECONDARY
        }
    };
    let counts = computed(move || {
        s.rows.with(|rows| {
            let mut counts = super::assistance::Counts::default();
            for row in rows.values() {
                row.diagnostics.with(|items| counts.add(items));
            }
            counts
        })
    });
    view()
        .flex_row()
        .items_center()
        .on_layout(move |bounds: &Bounds<Points>| compact.set(bounds.size.width < px(910.0)))
        .pl(px(9.0))
        .pr(px(16.0))
        .h(px(STATUS_HEIGHT))
        .gap(move || px(if compact.get() { 6.0 } else { 12.0 }))
        .border_t_1()
        .border_color(theme::BORDER)
        .child(
            control("contents", "Table of contents", move || s.toggle_outline())
                .label(move || format!("Table of contents, {}", position()))
                .w(auto())
                .h(px(27.0))
                .px(px(7.0))
                .gap(px(6.0))
                .bg(move || {
                    if s.outline.open.get() {
                        theme::SELECTION
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .text_color(contents_color)
                .child(dynamic(move || Icon::Contents.draw(16.0, contents_color())))
                .child(text(position).text_size(px(12.0))),
        )
        .child(
            text(move || {
                if s.editing.get() {
                    if compact.get() {
                        return "Edit".to_owned();
                    }
                    s.current().selections.with(|selections| {
                        let caret = selections.last().map(|s| s.head).unwrap_or_default();
                        format!("Edit   ·   Ln {}, Col {}", caret.line + 1, caret.column + 1)
                    })
                } else {
                    "Command".to_owned()
                }
            })
            .test_id("editor-mode")
            .flex_1()
            .min_w(px(68.0))
            .truncate()
            .text_color(theme::ACCENT)
            .text_size(px(12.0)),
        )
        .child(when(
            move || counts.get() != Default::default(),
            move || {
                control("diagnostics", "Show notebook diagnostics", move || {
                    s.show_diagnostics()
                })
                .label(move || format!("Show notebook diagnostics, {}", counts.get().label()))
                .tooltip(hint(move || counts.get().label()))
                .w(auto())
                .px(px(5.0))
                .child(
                    text(move || {
                        let c = counts.get();
                        if compact.get() {
                            format!("× {}  △ {}", c.errors, c.warnings)
                        } else {
                            c.label()
                        }
                    })
                    .text_size(px(12.0))
                    .text_color(move || {
                        if counts.get().errors > 0 {
                            theme::ERROR
                        } else {
                            theme::TEXT_SECONDARY
                        }
                    }),
                )
            },
        ))
        .child(button(
            "tools",
            move || SharedString::from(s.assist.status()),
            move || s.tools_menu(),
        ))
        .child(
            control("environment", "Choose kernel or interpreter", move || {
                s.environment_menu()
            })
            .w(auto())
            .tooltip(hint(move || s.kernel_description()))
            .flex_shrink(1.0)
            .max_w(move || px(if compact.get() { 155.0 } else { 225.0 }))
            .gap(px(6.0))
            .px(px(6.0))
            .child(dynamic(move || {
                if s.working_directory_changed() {
                    view()
                        .test_id("kernel-folder-changed")
                        .child(Icon::Warning.draw(16.0, theme::WARNING))
                        .into_element()
                } else {
                    Icon::Kernel
                        .draw(16.0, theme::TEXT_SECONDARY)
                        .into_element()
                }
            }))
            .child(
                text(move || s.kernels.label())
                    .flex_shrink(1.0)
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(theme::TEXT),
            )
            .child(Icon::Chevron.draw(14.0, theme::TEXT_SECONDARY)),
        )
        .child(
            text(move || s.runtime.status())
                .test_id("kernel-status")
                .text_color(move || {
                    if s.runtime.connected() {
                        theme::ACCENT
                    } else {
                        theme::TEXT_SECONDARY
                    }
                })
                .text_size(px(12.0)),
        )
}
