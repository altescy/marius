use marius::{
    kernel::Outcome,
    notebook::{CellId, Kind},
};
use nsh_base::{EditorDiagnosticSeverity, MarkdownOptions, text_view};
use nsh_core::prelude::*;

use super::{
    files::Open,
    icons::Icon,
    session::{Row, Session},
    theme, toolbar,
};

pub(super) const SOURCE_PADDING: f32 = 13.0;
pub(super) const SOURCE_SIZE: f32 = 14.0;
pub(super) const SOURCE_HEIGHT: f32 = 21.0;

pub(super) fn language(session: Session, kind: Kind) -> String {
    match kind {
        Kind::Code => session.kernels.language.get(),
        Kind::Markdown => "markdown".into(),
        Kind::Raw => "text".into(),
    }
}

pub(super) fn render(session: Session, at: Position) -> impl IntoElement {
    // A list position can be rebound. Keep each row-specific action tied to its cell ID.
    let current = computed(move || {
        session
            .rows
            .with(|rows| rows.get_index(at.index()).map(|(_, row)| *row))
    });
    let selected = computed(move || session.selected.get() == at.index());
    let body = view()
        .w_full()
        .flex_row()
        .child(
            view()
                .w(px(62.0))
                .items_end()
                .pr(px(13.0))
                .pt(px(16.0))
                .cursor_pointer()
                .on_press(move || session.select(at.index(), false))
                .child(dynamic(move || {
                    current.get().map(|row| gutter(session, row, selected))
                })),
        )
        .child(dynamic(move || {
            let Some(row) = current.get() else {
                return view().into_element();
            };
            let click = stored(None);
            view()
                .flex_1()
                .child(
                    view()
                        .test_id(&format!("cell-{}", row.id.0))
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(move || {
                            if selected.get() && session.editing.get() {
                                theme::ACCENT
                            } else {
                                AdaptiveColor::TRANSPARENT
                            }
                        })
                        .bg(move || {
                            if row.cell.with(|cell| cell.kind == Kind::Code) {
                                theme::SURFACE_SUBTLE
                            } else {
                                theme::SURFACE
                            }
                        })
                        .child(
                            view()
                                .absolute()
                                .left(px(-6.0))
                                .top(px(3.0))
                                .bottom(px(3.0))
                                .w(px(3.0))
                                .rounded(px(2.0))
                                .bg(move || {
                                    if selected.get() {
                                        theme::ACCENT
                                    } else {
                                        AdaptiveColor::TRANSPARENT
                                    }
                                }),
                        )
                        .child(
                            when(
                                move || {
                                    selected.get()
                                        && session.editing.get()
                                        && session.palette.get().is_none()
                                        && !session.server_open.get()
                                },
                                move || super::editor::render(session, row, click.replace(None)),
                            )
                            .otherwise(move || preview(session, row, at, click)),
                        )
                        .child(issues(row)),
                )
                .into_element()
        }));
    view().w_full().items_center().child(
        view()
            .w_full()
            .max_w(px(1200.0))
            .pl(px(14.0))
            .pr(px(30.0))
            .child(when(move || at.index() == 0, move || gap(session, None)))
            .child(body)
            .child(dynamic(move || {
                current.get().map(|row| super::output::render(session, row))
            }))
            .child(dynamic(move || {
                current.get().map(|row| gap(session, Some(row.id)))
            }))
            .child(when(
                move || at.index() == 0 && session.is_blank() && !session.editing.get(),
                move || open_notebook(session),
            )),
    )
}

// The hit area is present even when the indicator is hidden. Hover never resizes a row.
fn gap(session: Session, after: Option<CellId>) -> impl IntoElement {
    let rule = || view().flex_1().h(px(1.0)).bg(theme::ACCENT.opacity(0.4));
    view()
        .test_id(&format!("insert-after-{}", after.map_or(0, |id| id.0)))
        .role(AccessibilityRole::Button)
        .label(if after.is_some() {
            "Insert cell below"
        } else {
            "Insert cell at start"
        })
        .cursor_pointer()
        .ml(px(62.0))
        .h(px(22.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .opacity(0.0)
        .hover(|style| style.opacity(1.0))
        .on_press(move || {
            let items = toolbar::kind_items(None, move |kind| session.insert_after(after, kind));
            drop(nsh_core::element::desktop::popup_menu(items));
        })
        .child(rule())
        .child(Icon::Insert.draw(18.0, theme::ACCENT))
        .child(rule())
}

fn open_notebook(session: Session) -> impl IntoElement {
    view().items_center().mt(px(12.0)).child(
        toolbar::control("open-notebook", "Open notebook", move || {
            session.open(Open::Choose)
        })
        .w(auto())
        .px(px(10.0))
        .gap(px(8.0))
        .child(Icon::Folder.draw(17.0, theme::ACCENT))
        .child(
            text("Open Notebook…")
                .text_size(px(13.0))
                .text_color(theme::TEXT),
        )
        .child(
            text(if nsh_core::element::apple_keys() {
                "⌘O"
            } else {
                "Ctrl+O"
            })
            .text_size(px(12.0))
            .text_color(theme::TEXT_SECONDARY),
        ),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Activity {
    Queued,
    Running,
    Finished(Outcome),
}

fn gutter(session: Session, row: Row, selected: Memo<bool>) -> impl IntoElement {
    let activity = computed(move || {
        if session.runtime.running.get() == Some(row.id) {
            return Some(Activity::Running);
        }
        if session.runtime.queued(row.id) {
            return Some(Activity::Queued);
        }
        let (revision, outcome) = row.last_run.get()?;
        row.cell.with(|cell| {
            (cell.source_revision() == revision).then_some(Activity::Finished(outcome))
        })
    });
    view()
        .flex_row()
        .gap(px(4.0))
        .items_center()
        .child(dynamic(move || {
            activity.get().map(|state| indicator(row.id, state))
        }))
        .child(
            text(move || {
                row.cell.with(|cell| match cell.kind {
                    Kind::Code => cell
                        .count
                        .map_or_else(|| "[ ]".into(), |n| format!("[{n}]")),
                    Kind::Markdown => "MD".into(),
                    Kind::Raw => "Raw".into(),
                })
            })
            .test_id(&format!("gutter-{}", row.id.0))
            .font_family("monospace")
            .text_size(px(12.0))
            .text_color(move || {
                if selected.get() {
                    theme::ACCENT
                } else {
                    theme::TEXT_SECONDARY
                }
            }),
        )
}

fn indicator(id: CellId, state: Activity) -> impl IntoElement {
    let (name, icon, color) = match state {
        Activity::Queued => ("Queued", Icon::Waiting, theme::TEXT_SECONDARY),
        Activity::Running => ("Running", Icon::Running, theme::ACCENT),
        Activity::Finished(Outcome::Completed) => ("Completed", Icon::Complete, theme::ACCENT),
        Activity::Finished(Outcome::Failed) => ("Error", Icon::Error, theme::ERROR),
        Activity::Finished(Outcome::Interrupted) => {
            ("Interrupted", Icon::Interrupted, theme::TEXT_SECONDARY)
        }
    };
    view()
        .test_id(&format!("{}-{}", name.to_lowercase(), id.0))
        .label(name)
        .tooltip(toolbar::hint(name))
        .size(px(15.0))
        .when(
            state == Activity::Running && !nsh_core::element::reduce_motion(),
            |v| v.animate_spin(),
        )
        .child(icon.draw(15.0, color))
}

fn preview(
    session: Session,
    row: Row,
    at: Position,
    click: Stored<Option<Point<Points>>>,
) -> impl IntoElement {
    let padding = px(SOURCE_PADDING);
    let content = computed(move || row.cell.with(|cell| (cell.kind, cell.shared_source())));
    view()
        .test_id(&format!("source-{}", row.id.0))
        .p(padding)
        .cursor_pointer()
        .on_press(move |event: &nsh_core::PressEvent| {
            // Rendered Markdown has no direct mapping to source coordinates.
            if event.clicks > 0 && row.cell.with_untracked(|c| c.kind != Kind::Markdown) {
                click.replace(Some(event.position - Point::new(padding, padding)));
            }
            session.select(at.index(), true);
        })
        .child(dynamic(move || {
            let (kind, source) = content.get();
            if source.is_empty() {
                return text(match kind {
                    Kind::Code => "Write code…",
                    Kind::Markdown => "Write Markdown…",
                    Kind::Raw => "Enter raw text…",
                })
                .text_size(px(SOURCE_SIZE))
                .line_height(px(SOURCE_HEIGHT))
                .text_color(theme::TEXT_SECONDARY)
                .into_element();
            }
            if kind == Kind::Code {
                return super::lines::code(source.as_str(), language(session, kind));
            }
            let value = SharedString::from(std::sync::Arc::<str>::from(source.as_str()));
            if kind == Kind::Markdown {
                text_view()
                    .markdown(value)
                    .options(MarkdownOptions {
                        html: false,
                        images: false,
                        links: false,
                        ..Default::default()
                    })
                    .text_color(theme::TEXT)
                    .into_element()
            } else {
                super::lines::render(value, theme::TEXT, SOURCE_SIZE, SOURCE_HEIGHT)
            }
        }))
}

fn issues(row: Row) -> impl IntoElement {
    let expanded = signal(false);
    dynamic(move || {
        let items = row.diagnostics.get();
        let first = items.first()?;
        let mut counts = super::assistance::Counts::default();
        counts.add(&items);
        let color = if counts.errors > 0 {
            theme::ERROR
        } else {
            theme::TEXT_SECONDARY
        };
        let open = expanded.get();
        let summary = format!(
            "Ln {}   {}   {}",
            first.range.start.line + 1,
            first.source.as_deref().unwrap_or_default(),
            first.message
        );
        Some(
            view()
                .border_t_1()
                .border_color(theme::BORDER)
                .px(px(SOURCE_PADDING))
                .py(px(7.0))
                .gap(px(6.0))
                .role(AccessibilityRole::Button)
                .label(if open {
                    "Collapse diagnostics"
                } else {
                    "Show diagnostics"
                })
                .cursor_pointer()
                .on_press(move || expanded.update(|v| *v = !*v))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .child(Icon::Error.draw(14.0, color))
                        .child(
                            text(counts.label())
                                .test_id(&format!("issues-{}", row.id.0))
                                .text_color(color)
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM),
                        )
                        .child(
                            text(if open { String::new() } else { summary })
                                .flex_1()
                                .truncate()
                                .text_color(theme::TEXT_SECONDARY)
                                .text_size(px(12.0)),
                        )
                        .child(
                            text(if open { "Hide" } else { "Details" })
                                .text_color(theme::ACCENT)
                                .text_size(px(12.0)),
                        ),
                )
                .children(
                    items
                        .into_iter()
                        .take(if open { usize::MAX } else { 0 })
                        .map(|item| {
                            let (name, color) = if item.severity == EditorDiagnosticSeverity::Error
                            {
                                ("Error", theme::ERROR)
                            } else {
                                ("Warning", theme::TEXT_SECONDARY)
                            };
                            let pos = item.range.start;
                            let label = format!(
                                "{name}   Ln {}, Col {}   {}",
                                pos.line + 1,
                                pos.column + 1,
                                item.source.as_deref().unwrap_or_default()
                            );
                            view()
                                .gap(px(2.0))
                                .child(text(label).text_size(px(12.0)).text_color(color))
                                .child(
                                    text(item.message)
                                        .text_size(px(13.0))
                                        .text_color(theme::TEXT),
                                )
                        }),
                ),
        )
    })
}
