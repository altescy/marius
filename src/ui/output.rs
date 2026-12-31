mod audio;
mod document;
mod json;
mod preview;
mod video;
mod web_media;

use super::{
    icons::Icon,
    session::{Row, Session},
    theme,
    toolbar::{button, control},
};
use marius::notebook::{Output, Presentation};
use nsh_core::{
    element::{self, ClipboardWrite},
    prelude::*,
};

const PAGE: usize = 24;

pub(super) fn render(session: Session, row: Row) -> impl IntoElement {
    let count = computed(move || row.cell.with(|cell| cell.outputs.len()));
    when(
        move || count.get() > 0,
        move || {
            let page = signal(None::<usize>);
            view()
                .test_id(&format!("output-{}", row.id.0))
                .flex_row()
                .pt(px(4.0))
                .child(
                    view()
                        .w(px(super::cell::GUTTER))
                        .items_center()
                        .child(dynamic(move || {
                            let icon = if row.collapsed() {
                                Icon::Right
                            } else {
                                Icon::Chevron
                            };
                            control(
                                &format!("toggle-output-{}", row.id.0),
                                row.output_toggle_label(),
                                move || row.toggle_output(),
                            )
                            .size(px(26.0))
                            .child(icon.draw(15.0, theme::TEXT_SECONDARY))
                        })),
                )
                .child(
                    view().flex_1().min_w(px(0.0)).child(
                        when(
                            move || row.collapsed(),
                            move || {
                                view().flex_row().child(button(
                                    "show-output",
                                    move || {
                                        SharedString::from(match count.get() {
                                            1 => "Output hidden".to_string(),
                                            n => format!("{n} outputs hidden"),
                                        })
                                    },
                                    move || row.toggle_output(),
                                ))
                            },
                        )
                        .otherwise(move || expanded(session, row, count, page)),
                    ),
                )
        },
    )
}

fn expanded(
    session: Session,
    row: Row,
    count: Memo<usize>,
    page: Signal<Option<usize>>,
) -> impl IntoElement {
    // Follow new results until the reader chooses an earlier page.
    let latest = move || count.get().saturating_sub(1) / PAGE;
    let start = move || page.get().unwrap_or_else(latest).min(latest()) * PAGE;

    view()
        // Release the source editor before it can handle Copy for an output selection.
        .on_touch(move |event: &nsh_core::TouchEvent| {
            if event.phase == nsh_core::TouchPhase::Start
                && let Some(index) = session
                    .rows
                    .with_untracked(|rows| rows.get_index_of(&row.id))
            {
                session.select(index, false);
            }
        })
        .px(px(12.0))
        .py(px(4.0))
        .gap(px(4.0))
        .child(when(
            move || count.get() > PAGE,
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .child(button("earlier-results", "Earlier", move || {
                        page.set(Some((start() / PAGE).saturating_sub(1)))
                    }))
                    .child(
                        text(move || {
                            format!(
                                "{}–{} of {}",
                                start() + 1,
                                (start() + PAGE).min(count.get()),
                                count.get()
                            )
                        })
                        .text_color(theme::TEXT_SECONDARY),
                    )
                    .child(button("later-results", "Later", move || {
                        let next = start() / PAGE + 1;
                        page.set((next < latest()).then_some(next));
                    }))
                    .child(button("latest-results", "Latest", move || page.set(None)))
            },
        ))
        .child(each(
            move || {
                row.cell.with(|cell| {
                    cell.outputs
                        .iter()
                        .enumerate()
                        .skip(start())
                        .take(PAGE)
                        .map(|(index, out)| (index, out.clone()))
                        .collect::<Vec<_>>()
                })
            },
            // Immutable records retain their views across appends. Updating a
            // shared stream creates a new allocation for just that record.
            |(index, out)| (*index, std::sync::Arc::as_ptr(&out.0) as usize),
            move |item, _| {
                let (index, output) = item.get_untracked();
                render_output(session, row, index, &output)
            },
        ))
}

fn render_output(session: Session, row: Row, index: usize, output: &Output) -> AnyElement {
    if !output.needs_table_check() {
        return mount(session, row, index, output, output.presentation());
    }
    let source = output.clone();
    let output = output.clone();
    let ready = signal(false);
    let result = stored(None);
    spawn(async move {
        result.replace(blocking(move || source.presentation()).await.ok());
        ready.set(true);
    });
    when(
        move || ready.get(),
        move || {
            result.replace(None).map_or_else(
                || fallback(&output),
                |presentation| mount(session, row, index, &output, presentation),
            )
        },
    )
    .otherwise(|| view().h(px(32.0)))
    .into_element()
}

fn mount(
    session: Session,
    row: Row,
    index: usize,
    output: &Output,
    presentation: Presentation,
) -> AnyElement {
    match presentation {
        Presentation::Widget(id) => super::widgets::render(session, id, output.clone()),
        Presentation::Table(data) => {
            super::table::inline(row, index, output.clone(), data).into_element()
        }
        Presentation::TableViewer(candidates) => view()
            .child(
                view()
                    .flex_row()
                    .child(super::table::explore(output.clone())),
            )
            .child(preview::render(candidates))
            .into_element(),
        Presentation::Plotly(candidates) => {
            let plot = output.clone();
            view()
                .gap(px(4.0))
                .child(view().flex_row().child(button(
                    "view-plot",
                    "Open interactive Plotly chart ↗",
                    move || super::plot::open(plot.clone()),
                )))
                .child(candidates.map(preview::render))
                .into_element()
        }
        Presentation::PlotlyHtml(figures, rest) => {
            let count = figures.charts.len();
            view()
                .gap(px(4.0))
                .children(figures.charts.into_iter().enumerate().map(|(i, plot)| {
                    let label = match count {
                        1 => "Open interactive Plotly chart ↗".to_owned(),
                        _ => format!("Open interactive Plotly chart {} ↗", i + 1),
                    };
                    view().flex_row().child(button(
                        "view-plot",
                        SharedString::from(label),
                        move || super::plot::open(plot.clone()),
                    ))
                }))
                .child(figures.truncated.then(|| {
                    text(format!(
                        "Only the first {count} charts in this output are available."
                    ))
                    .test_id("plots-truncated")
                    .text_color(theme::TEXT_SECONDARY)
                }))
                .child(rest.map(|rest| mount(session, row, index, output, *rest)))
                .into_element()
        }
        Presentation::Preview(candidates) => preview::render(candidates),
    }
}

pub(super) fn fallback(output: &Output) -> AnyElement {
    preview::render(output.display_candidates())
}

pub(super) fn with_copy(
    content: impl IntoElement,
    label: &'static str,
    copy: impl Fn() + 'static,
) -> View {
    // Keep the button in the right margin so it never covers selectable text.
    view()
        .group()
        .mr(px(-28.0))
        .pr(px(28.0))
        .child(content)
        .child(
            control("copy-output", label, copy)
                .absolute()
                .right(px(0.0))
                .top(px(0.0))
                .size(px(21.0))
                .opacity(0.0)
                .group_hover(|s| s.opacity(1.0))
                .child(Icon::Copy.draw(15.0, theme::TEXT_SECONDARY)),
        )
}

pub(super) fn copy_text(prepare: impl FnOnce() -> String + Send + 'static) {
    spawn(async move {
        if let Ok(text) = blocking(prepare).await
            && element::set_clipboard_text(text).await != ClipboardWrite::Failed
        {
            return;
        }
        super::files::message("Could not copy the output to the clipboard.");
    });
}
