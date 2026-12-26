use marius::notebook::Kind;
use nsh_core::{
    element::desktop::{self, MenuItem},
    prelude::*,
};

use super::{execution::AfterRun, icons::Icon, session::Session, theme};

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

fn insert_menu(s: Session) {
    let mut items = kind_items(None, move |kind| s.insert(kind));
    items.push(MenuItem::separator());
    items.push(MenuItem::new("Insert code cell above").on_select(move || s.insert_above()));
    drop(desktop::popup_menu(items));
}

fn change_kind_menu(s: Session) {
    let current = s.current().cell.with_untracked(|c| c.kind);
    drop(desktop::popup_menu(kind_items(
        Some(current),
        move |kind| s.change_kind(kind),
    )));
}

fn cell_menu(s: Session) {
    let index = s.selected.get_untracked();
    let row = s.current();
    let (no_output, no_count) = row
        .cell
        .with_untracked(|cell| (cell.outputs.is_empty(), cell.count.is_none()));
    drop(desktop::popup_menu(vec![
        MenuItem::new("Move cell up")
            .disabled(index == 0)
            .on_select(move || s.move_cell(-1)),
        MenuItem::new("Move cell down")
            .disabled(index + 1 == s.len())
            .on_select(move || s.move_cell(1)),
        MenuItem::separator(),
        MenuItem::new(row.output_toggle_label())
            .disabled(no_output)
            .on_select(move || row.toggle_output()),
        MenuItem::new("Clear cell output")
            .disabled(no_output && no_count)
            .on_select(move || s.clear()),
        MenuItem::new("Delete cell").on_select(move || s.delete()),
    ]));
}

pub(super) fn header(s: Session) -> impl IntoElement {
    let apple = nsh_core::element::apple_keys();
    view()
        .test_id("toolbar")
        .window_drag(true)
        .flex_row()
        .items_center()
        .h(move || desktop::title_bar().top.max(px(HEIGHT)))
        .pl(move || desktop::title_bar().left + px(16.0))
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
        .child(
            view()
                .flex_row()
                .rounded(px(8.0))
                .bg(theme::SURFACE_SUBTLE)
                .items_center()
                .child(
                    control("add-code", "Insert code cell below", move || {
                        s.insert(Kind::Code)
                    })
                    .child(Icon::Plus.draw(19.0, theme::TEXT)),
                )
                .child(view().w(px(1.0)).h(px(14.0)).bg(theme::BORDER))
                .child(
                    control("insert", "Insert cell below…", move || insert_menu(s))
                        .w(px(25.0))
                        .child(Icon::Chevron.draw(15.0, theme::TEXT)),
                ),
        )
        .child(
            control("kind", "Change cell type", move || change_kind_menu(s))
                .w(px(112.0))
                .px(px(10.0))
                .child(
                    text(move || s.current().cell.with(|c| kind_name(c.kind)))
                        .flex_1()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::TEXT),
                )
                .child(Icon::Chevron.draw(15.0, theme::TEXT_SECONDARY)),
        )
        .child(
            control("cell-actions", "Cell actions", move || cell_menu(s))
                .child(Icon::More.draw(19.0, theme::TEXT)),
        )
        .child(divider())
        .child(
            control(
                "run",
                if apple {
                    "Run cell (⌘↩)"
                } else {
                    "Run cell (Ctrl+Enter)"
                },
                move || s.run(AfterRun::Stay),
            )
            .w(px(76.0))
            .gap(px(5.0))
            .bg(theme::PRIMARY)
            .hover(|style| style.bg(theme::PRIMARY_HOVER))
            .active(|style| style.bg(theme::PRIMARY_PRESSED))
            .child(Icon::Play.draw(15.0, theme::ON_PRIMARY))
            .child(
                text("Run")
                    .text_color(theme::ON_PRIMARY)
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD),
            ),
        )
        .child(
            control("interrupt", "Interrupt execution", move || s.interrupt())
                .disabled(move || !s.can_interrupt())
                .opacity(move || if s.can_interrupt() { 1.0 } else { 0.38_f32 })
                .child(Icon::Stop.draw(18.0, theme::TEXT)),
        )
        .child(
            control("restart", "Restart kernel", move || s.restart())
                .disabled(move || !s.runtime.connected())
                .opacity(move || if s.runtime.connected() { 1.0 } else { 0.38_f32 })
                .child(Icon::Restart.draw(19.0, theme::TEXT)),
        )
        .child(divider())
        .child(
            control(
                "commands",
                if apple {
                    "Search commands (⇧⌘P)"
                } else {
                    "Search commands (Ctrl+Shift+P)"
                },
                move || s.show_palette(),
            )
            .child(Icon::Search.draw(21.0, theme::TEXT)),
        )
}

pub(super) fn status(s: Session) -> impl IntoElement {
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
        .px(px(16.0))
        .h(px(34.0))
        .gap(px(12.0))
        .border_t_1()
        .border_color(theme::BORDER)
        .child(
            text(move || format!("Cell {} of {}", s.selected.get() + 1, s.len()))
                .text_color(theme::TEXT_SECONDARY)
                .text_size(px(12.0)),
        )
        .child(
            text(move || {
                if s.editing.get() {
                    s.current().selections.with(|selections| {
                        let caret = selections.last().map(|s| s.head).unwrap_or_default();
                        format!("Edit   ·   Ln {}, Col {}", caret.line + 1, caret.column + 1)
                    })
                } else {
                    "Command".to_owned()
                }
            })
            .flex_1()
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
                .w(auto())
                .px(px(5.0))
                .child(
                    text(move || counts.get().label())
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
            .max_w(px(225.0))
            .gap(px(6.0))
            .px(px(6.0))
            .child(Icon::Kernel.draw(16.0, theme::TEXT_SECONDARY))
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
