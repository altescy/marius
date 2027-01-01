use marius::{
    kernel::Outcome,
    notebook::{CellId, Kind},
};
use nsh_base::{MarkdownOptions, text_view};
use nsh_core::prelude::*;

use super::{
    diagnostics,
    icons::Icon,
    session::{Row, Session},
    theme, toolbar,
};

pub(super) const MAX_WIDTH: f32 = 1200.0;
pub(super) const GUTTER: f32 = 76.0;
pub(super) const RIGHT_MARGIN: f32 = 30.0;
pub(super) const SOURCE_PADDING: f32 = 13.0;
pub(super) const SOURCE_SIZE: f32 = 14.0;
pub(super) const SOURCE_HEIGHT: f32 = 21.0;
const CELL_RADIUS: f32 = 9.0;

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
    let previous = computed(move || {
        at.index().checked_sub(1).and_then(|i| {
            session
                .rows
                .with(|rows| rows.get_index(i).map(|(id, _)| *id))
        })
    });
    let body = view()
        .w_full()
        .flex_row()
        .child(
            view()
                .w(px(GUTTER))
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
                .child(when(
                    move || selected.get() && !session.editing.get(),
                    || {
                        view()
                            .test_id("cell-selection")
                            .absolute()
                            .left(px(-8.0))
                            .top(px(CELL_RADIUS))
                            .bottom(px(CELL_RADIUS))
                            .w(px(3.0))
                            .rounded_full()
                            .bg(theme::ACCENT)
                    },
                ))
                .child(
                    view()
                        .test_id(&format!("cell-{}", row.id.0))
                        .rounded(px(CELL_RADIUS))
                        .border_1()
                        .border_color(move || {
                            if session.agent.pending.get() == Some(row.id) {
                                theme::WARNING
                            } else if selected.get() && session.editing.get() {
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
                            when(
                                move || {
                                    selected.get()
                                        && session.editing.get()
                                        && session.palette.get().is_none()
                                        && !session.outline.floating()
                                        && !session.server_open.get()
                                },
                                move || super::editor::render(session, row, click.replace(None)),
                            )
                            .otherwise(move || preview(session, row, at, click)),
                        ),
                )
                .into_element()
        }));
    view().w_full().items_center().child(
        view()
            .w_full()
            .max_w(px(MAX_WIDTH))
            .pr(px(RIGHT_MARGIN))
            // Keep the toolbar in the same list item as its source, even after recycling.
            .child(
                view()
                    .child(dynamic(move || gap(session, previous.get())))
                    .child(when(
                        move || selected.get(),
                        move || {
                            view()
                                .absolute()
                                .right(px(0.0))
                                .top(px(3.0))
                                .pl(px(8.0))
                                .bg(theme::SURFACE)
                                .child(toolbar::cell_controls(session))
                        },
                    )),
            )
            .child(body)
            .child(dynamic(move || {
                current.get().map(|row| super::output::render(session, row))
            }))
            .child(when(
                move || at.index() + 1 == session.len(),
                move || dynamic(move || current.get().map(|row| gap(session, Some(row.id)))),
            ))
            .child(when(
                move || at.index() == 0 && session.is_blank() && !session.editing.get(),
                move || open_notebook(session),
            )),
    )
}

// The hit area is present even when the indicator is hidden. Hover never resizes a row.
fn gap(session: Session, after: Option<CellId>) -> impl IntoElement {
    let rule = || view().flex_1().h(px(1.0)).bg(theme::ACCENT.opacity(0.4));
    let id = after.map_or(0, |id| id.0);
    let (add, choose) = if after.is_some() {
        ("Insert code cell below", "Insert cell below…")
    } else {
        ("Insert code cell at start", "Insert cell at start…")
    };
    view()
        .test_id(&format!("gap-after-{id}"))
        .ml(px(GUTTER))
        .h(px(34.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .opacity(move || {
            if after == Some(session.current().id) {
                1.0
            } else {
                0.0_f32
            }
        })
        .hover(|style| style.opacity(1.0))
        .child(rule())
        .child(
            view()
                .test_id(&format!("split-after-{id}"))
                .flex_row()
                .items_center()
                .rounded(px(8.0))
                .bg(theme::SELECTION)
                .child(
                    toolbar::control(&format!("add-code-after-{id}"), add, move || {
                        session.insert_after(after, Kind::Code)
                    })
                    .h(px(26.0))
                    .child(Icon::Plus.draw(17.0, theme::ACCENT)),
                )
                .child(view().w(px(1.0)).h(px(14.0)).bg(theme::ACCENT.opacity(0.3)))
                .child(
                    toolbar::control(&format!("insert-after-{id}"), choose, move || {
                        let items = toolbar::kind_items(None, move |kind| {
                            session.insert_after(after, kind)
                        });
                        drop(nsh_core::element::desktop::popup_menu(items));
                    })
                    .size(px(26.0))
                    .child(Icon::Chevron.draw(15.0, theme::ACCENT)),
                ),
        )
        .child(rule())
}

fn open_notebook(session: Session) -> impl IntoElement {
    view()
        .items_center()
        .mt(px(12.0))
        .gap(px(10.0))
        .child(
            text(format!(
                "{}  Run and advance     ·     {}  Commands",
                nsh_core::element::key_label("shift+enter"),
                nsh_core::element::key_label(super::shortcuts::PALETTE)
            ))
            .test_id("start-hints")
            .text_size(px(12.0))
            .text_color(theme::TEXT_SECONDARY),
        )
        .child(
            toolbar::control("open-notebook", "Open notebook", move || {
                session.choose_notebook()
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
    Stale,
    Finished(Outcome),
}

fn gutter(session: Session, row: Row, selected: Memo<bool>) -> impl IntoElement {
    let activity = computed(move || {
        if session.runtime.running() == Some(row.id) {
            return Some(Activity::Running);
        }
        if session.runtime.queued(row.id) {
            return Some(Activity::Queued);
        }
        if row.cell.with(marius::notebook::Cell::output_is_stale) {
            return Some(Activity::Stale);
        }
        row.output_view
            .with(|view| view.last_run)
            .map(Activity::Finished)
    });
    view()
        .flex_row()
        .gap(px(4.0))
        .items_center()
        .child(
            view()
                .size(px(15.0))
                .flex_shrink_0()
                .child(dynamic(move || {
                    activity.get().map(|state| indicator(row.id, state))
                }))
                .child(diagnostics::indicator(row, move || {
                    activity.get().is_some()
                })),
        )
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
        Activity::Stale => ("Stale", Icon::Edited, theme::WARNING),
        Activity::Queued => ("Queued", Icon::Waiting, theme::TEXT_SECONDARY),
        Activity::Running => ("Running", Icon::Running, theme::ACCENT),
        Activity::Finished(Outcome::Completed) => ("Completed", Icon::Complete, theme::ACCENT),
        Activity::Finished(Outcome::Failed) => ("Error", Icon::Error, theme::ERROR),
        Activity::Finished(Outcome::Interrupted) => {
            ("Interrupted", Icon::Interrupted, theme::TEXT_SECONDARY)
        }
    };
    let label = if state == Activity::Stale {
        "Code changed since this result. Run again to update it."
    } else {
        name
    };
    view()
        .test_id(&format!("{}-{}", name.to_lowercase(), id.0))
        .label(label)
        .tooltip(toolbar::hint(label))
        .size(px(15.0))
        .when(
            state == Activity::Running && !nsh_core::element::reduce_motion(),
            |v| v.animate_spin(),
        )
        .child(icon.draw(15.0, color))
}

pub(super) fn document_options() -> MarkdownOptions {
    MarkdownOptions {
        html: false,
        images: false,
        links: false,
        ..Default::default()
    }
}

pub(super) fn document_parser() -> text_view::Parser {
    text_view::Parser::new().options(document_options())
}

pub(super) fn parse_markdown(source: &str) -> text_view::Document {
    document_parser().markdown(source)
}

pub(super) fn document_view(doc: text_view::Document) -> impl IntoElement {
    text_view()
        .document(doc)
        .options(document_options())
        .text_color(theme::TEXT)
}

fn markdown(
    session: Session,
    id: CellId,
    at: Position,
    revision: u64,
    source: std::sync::Arc<String>,
) -> AnyElement {
    let large_markdown = source.len() > 8192;
    let cache = session.markdown.get();
    let prepare = move || std::sync::Arc::unwrap_or_clone(cache.parse(id, revision, &source));
    if !large_markdown {
        return sections(session, id, at, prepare()).into_element();
    }
    // The dynamic preview owns this task. Editing or recycling it drops
    // the receiver, so a late result cannot replace the current cell.
    let parsed = stored(None);
    let ready = signal(false);
    spawn(async move {
        parsed.replace(blocking(prepare).await.ok());
        ready.set(true);
    });
    when(
        move || ready.get(),
        move || match parsed.replace(None) {
            Some(doc) => sections(session, id, at, doc).into_element(),
            None => text("Could not preview Markdown. Click to edit.")
                .text_color(theme::ERROR)
                .into_element(),
        },
    )
    .otherwise(|| view().h(px(SOURCE_HEIGHT)))
    .into_element()
}

fn sections(session: Session, id: CellId, at: Position, doc: text_view::Document) -> View {
    // A virtual list scrolls by item and offset. Keep references and footnotes
    // resolved across the whole cell, then measure each section within the item.
    let mut sections = Vec::new();
    let mut start = 0;
    let mut section = text_view::Document::default();
    for (i, block) in doc.blocks.into_iter().enumerate() {
        if i > 0 && matches!(block, text_view::Block::Heading { .. }) {
            sections.push((start, std::mem::take(&mut section)));
            start = i;
        }
        section.blocks.push(block);
    }
    section.footnotes = doc.footnotes;
    sections.push((start, section));
    let frame = element_ref();
    let offsets = signal(vec![(0, px(0.0)); sections.len()]);
    if sections.len() > 1 {
        session.track_sections(id, frame, offsets);
        effect(move || {
            if let Some((cell, block)) = session.outline.pending.get()
                && cell == id
                && let Some(y) = offsets
                    .with(|sections| sections.iter().find(|(i, _)| *i == block).map(|(_, y)| *y))
            {
                session.outline.pending.set(None);
                session
                    .list
                    .scroll_to_index(at.index() as u32, Percentage(0.0), -y, false);
            }
        });
    }
    view()
        .element_ref(&frame)
        .gap(px(20.0))
        .children(
            sections
                .into_iter()
                .enumerate()
                .map(|(i, (block, section))| {
                    let preview = document_view(section);
                    if block == 0 {
                        return preview.into_element();
                    }
                    view()
                        .on_layout(move |bounds: &Bounds<Points>| {
                            offsets.update(|v| v[i] = (block, bounds.origin.y));
                        })
                        .child(preview)
                        .into_element()
                }),
        )
}

fn preview(
    session: Session,
    row: Row,
    at: Position,
    click: Stored<Option<Point<Points>>>,
) -> impl IntoElement {
    let padding = px(SOURCE_PADDING);
    let content = computed(move || {
        row.cell
            .with(|cell| (cell.kind, cell.source_revision(), cell.shared_source()))
    });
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
            let (kind, revision, source) = content.get();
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
                return super::lines::code(source, language(session, kind));
            }
            if kind == Kind::Markdown {
                markdown(session, row.id, at, revision, source)
            } else {
                let value = SharedString::from(std::sync::Arc::<str>::from(source.as_str()));
                super::lines::render(value, theme::TEXT, SOURCE_SIZE, SOURCE_HEIGHT)
            }
        }))
}
