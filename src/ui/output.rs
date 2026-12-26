use super::{
    icons::Icon,
    session::{Row, Session},
    theme,
    toolbar::{button, control},
};
use marius::notebook::{Display, Output};
use nsh_core::prelude::*;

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
                            let icon = if row.collapsed.get() {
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
                            move || row.collapsed.get(),
                            move || {
                                view().flex_row().child(button(
                                    "show-output",
                                    move || {
                                        SharedString::from(match count.get() {
                                            1 => "Output hidden".to_string(),
                                            n => format!("{n} outputs hidden"),
                                        })
                                    },
                                    move || row.collapsed.set(false),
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
    let data = &output.0["data"];
    if let Some(id) = data["application/vnd.jupyter.widget-view+json"]["model_id"].as_str() {
        return super::widgets::render(session, id.to_owned(), output.clone());
    }
    if !data[super::plot::MIME]["data"].is_array() {
        return if output.has_table() {
            super::table::inline(row, index, output.clone()).into_element()
        } else {
            fallback(output)
        };
    }
    let plot = output.clone();
    let mut content = view().gap(px(4.0)).child(view().flex_row().child(button(
        "view-plot",
        "Open interactive Plotly chart ↗",
        move || super::plot::open(plot.clone()),
    )));
    if !data["text/plain"].is_null()
        || !data["image/png"].is_null()
        || !data["image/jpeg"].is_null()
    {
        content = content.child(fallback(output));
    }
    content.into_element()
}

pub(super) fn fallback(output: &Output) -> AnyElement {
    let data = &output.0["data"];
    if !data["image/png"].is_null() || !data["image/jpeg"].is_null() {
        let output = output.clone();
        let preview = signal(None);
        spawn(async move {
            let content = blocking(move || Preview::new(&output))
                .await
                .unwrap_or_else(|_| {
                    Preview::Text("Could not load the image.".into(), theme::ERROR)
                });
            preview.set(Some(content));
        });
        return dynamic(move || match preview.get() {
            Some(content) => content.render(),
            None => view().h(px(48.0)).into_element(),
        })
        .into_element();
    }
    Preview::new(output).render()
}

#[derive(Clone, PartialEq)]
enum Preview {
    Image(SharedString, Size<DevicePixels>),
    Text(SharedString, AdaptiveColor),
}

impl Preview {
    fn new(output: &Output) -> Self {
        let mut dimensions = None;
        let display = output.display_with_image_check(|bytes| {
            dimensions =
                nsh_core::picker::image_size(bytes).filter(|s| s.width.0 > 0 && s.height.0 > 0);
            dimensions.is_some()
        });
        match display {
            Display::Image(src) => Self::Image(src.into(), dimensions.expect("accepted image")),
            Display::Text(text) => Self::Text(text.into(), theme::TEXT),
            Display::Error(text) => Self::Text(text.into(), theme::ERROR),
        }
    }

    fn render(self) -> AnyElement {
        match self {
            Self::Image(src, size) => super::image_view::preview(src, size).into_element(),
            Self::Text(value, color) => super::lines::render(value, color, 13.0, 19.0),
        }
    }
}
