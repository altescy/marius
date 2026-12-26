use super::{
    files::message,
    icons::Icon,
    session::Row,
    theme,
    toolbar::{button, control},
};
use marius::notebook::{Output, Table, TablePreview};
use nsh_core::element::{Cursor, input};
use nsh_core::{ListViewport, element::desktop, prelude::*};
use std::sync::Arc;

const COLUMNS_PER_PAGE: usize = 6;

pub(super) fn open(output: Output) {
    spawn(async move {
        let Ok(Some(table)) = blocking(move || output.table()).await else {
            return message(
                "This table has unsupported or merged columns. Try a flat DataFrame index.",
            );
        };
        let table = Arc::new(table);
        desktop::open_window(
            desktop::window()
                .title("DataFrame · Marius")
                .default_size(Size::new(px(900.0), px(540.0)))
                .content(move || render(table.clone())),
        );
    });
}

fn truncation_notice(shape: Option<(usize, usize)>) -> Option<impl IntoElement> {
    shape.map(|(rows, columns)| {
        text(format!(
            "Partial output · Original shape {rows} × {columns}"
        ))
        .text_color(theme::TEXT_SECONDARY)
        .text_size(px(12.0))
    })
}

pub(super) fn render(table: Arc<Table>) -> impl IntoElement {
    on_key("mod+w", |_| desktop::current_window().close());
    let table = stored(table);
    let columns = table.with(|t| t.columns.len());
    let query = signal(String::new());
    let sort = signal(None::<(usize, bool)>);
    let page = signal(0_usize);
    let indices = signal((0..table.with(|t| t.rows.len())).collect::<Vec<_>>());
    let revision = stored(0_u64);
    effect(move || {
        let filter = query.get();
        let order = sort.get();
        let version = revision.with(|v| {
            *v += 1;
            *v
        });
        let data = table.get();
        spawn(async move {
            if !filter.is_empty() {
                timer(std::time::Duration::from_millis(120)).await;
                if revision.get() != version {
                    return;
                }
            }
            if let Ok(index) = blocking(move || data.indices(&filter, order)).await
                && revision.get() == version
            {
                indices.set(index);
            }
        });
    });
    let range = move || page.get()..(page.get() + COLUMNS_PER_PAGE).min(columns);
    view()
        .flex_1()
        .bg(theme::SURFACE)
        .p(px(16.0))
        .child(truncation_notice(table.with(|t| t.original_shape)))
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    view()
                        .flex_1()
                        .border_1()
                        .border_color(theme::BORDER)
                        .rounded(px(6.0))
                        .p(px(7.0))
                        .child(
                            input()
                                .test_id("filter")
                                .placeholder("Filter rows…")
                                .text_color(theme::TEXT)
                                .on_change(move |value: &str| query.set(value.to_owned())),
                        ),
                )
                .child(
                    text(move || {
                        format!(
                            "{} / {} rows",
                            indices.with(Vec::len),
                            table.with(|t| t.rows.len())
                        )
                    })
                    .text_color(theme::TEXT_SECONDARY),
                )
                .child(button("previous", "‹", move || {
                    page.update(|p| *p = p.saturating_sub(COLUMNS_PER_PAGE))
                }))
                .child(
                    text(move || {
                        format!("Columns {}–{} of {}", page.get() + 1, range().end, columns)
                    })
                    .text_color(theme::TEXT_SECONDARY),
                )
                .child(button("next", "›", move || {
                    page.update(|p| {
                        if *p + COLUMNS_PER_PAGE < columns {
                            *p += COLUMNS_PER_PAGE
                        }
                    })
                })),
        )
        .child(dynamic(move || {
            view()
                .flex_row()
                .bg(theme::SURFACE_SUBTLE)
                .children(range().map(move |col| {
                    view()
                        .flex_1()
                        .p(px(8.0))
                        .cursor_pointer()
                        .test_id(&format!("sort-{col}"))
                        .on_press(move || {
                            sort.update(|s| {
                                *s = match *s {
                                    Some((c, false)) if c == col => Some((col, true)),
                                    Some((c, true)) if c == col => None,
                                    _ => Some((col, false)),
                                }
                            })
                        })
                        .child(
                            text(move || {
                                let arrow = match sort.get() {
                                    Some((c, desc)) if c == col => {
                                        if desc {
                                            " ↓"
                                        } else {
                                            " ↑"
                                        }
                                    }
                                    _ => "",
                                };
                                table.with(|t| format!("{}{arrow}", t.columns[col]))
                            })
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .text_color(theme::TEXT),
                        )
                }))
        }))
        .child(
            list(
                move || indices.with(Vec::len),
                move |pos| {
                    dynamic(move || {
                        let row = indices.with(|v| v.get(pos.index()).copied());
                        row.map(|r| {
                            view()
                                .flex_row()
                                .w_full()
                                .border_b_1()
                                .border_color(theme::BORDER)
                                .children(range().map(move |c| {
                                    let value = table.with(|t| t.rows[r][c].clone());
                                    view()
                                        .selectable(true)
                                        .cursor(Cursor::Text)
                                        .flex_1()
                                        .p(px(8.0))
                                        .child(
                                            text(value)
                                                .text_color(theme::TEXT)
                                                .text_size(px(13.0))
                                                .truncate(),
                                        )
                                }))
                        })
                    })
                },
            )
            .estimated_item_size(px(34.0))
            .w_full()
            .flex_1(),
        )
}

const PREVIEW_ROWS: usize = 8;
const MORE_ROWS: usize = 16;
const ROW_HEIGHT: f32 = 27.0;
const INDEX_WIDTH: f32 = 68.0;
const COLUMN_WIDTH: f32 = 148.0;

pub(super) fn inline(row: Row, index: usize, output: Output) -> impl IntoElement {
    let source = output.clone();
    let ready = signal(false);
    let preview = stored(None);
    spawn(async move {
        let table = blocking(move || source.table_preview())
            .await
            .ok()
            .flatten();
        preview.replace(table);
        ready.set(true);
    });
    when(
        move || ready.get(),
        move || {
            let inspect = output.clone();
            let explore = button("view-table", "Explore DataFrame ↗", move || {
                open(inspect.clone())
            });
            let Some(data) = preview.replace(None) else {
                return view()
                    .child(view().flex_row().child(explore))
                    .child(super::output::fallback(&output));
            };
            let (rows, columns) = data.dimensions();
            let table = stored(Arc::new(data));
            let initial = rows.min(PREVIEW_ROWS);
            let shown = computed(move || {
                row.table_rows
                    .with(|tables| tables.get(&index).copied())
                    .unwrap_or(initial)
                    .min(rows)
            });
            let resize = move |count: usize| {
                row.table_rows.update(|tables| {
                    if count == initial {
                        tables.remove(&index);
                    } else {
                        tables.insert(index, count);
                    }
                });
            };
            let (table_view, arrows) = grid(table, shown);
            view()
                .gap(px(3.0))
                .child(truncation_notice(table.with(|t| t.original_shape())))
                .child(super::output::with_copy(
                    table_view,
                    "Copy table",
                    move || {
                        let data = table.get();
                        super::output::copy_text(move || tab_separated(&data));
                    },
                ))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.0))
                        .child(arrows)
                        .child(
                            text(move || {
                                let n = shown.get();
                                let prefix = if n < rows {
                                    format!("{n} of ")
                                } else {
                                    String::new()
                                };
                                let r = if rows == 1 { "row" } else { "rows" };
                                let c = if columns == 1 { "column" } else { "columns" };
                                format!("{prefix}{rows} {r}  ×  {columns} {c}")
                            })
                            .text_size(px(12.0))
                            .text_color(theme::TEXT_SECONDARY),
                        )
                        .child(when(
                            move || shown.get() < rows,
                            move || {
                                button("table-more", "Show more", move || {
                                    resize((shown.get_untracked() + MORE_ROWS).min(rows))
                                })
                            },
                        ))
                        .child(when(
                            move || shown.get() > initial,
                            move || button("table-less", "Show less", move || resize(initial)),
                        ))
                        .child(explore),
                )
        },
    )
    .otherwise(|| view().h(px(32.0)))
}

fn tab_separated(table: &TablePreview) -> String {
    let (rows, columns) = table.dimensions();
    let mut text = String::new();
    for row in 0..=rows {
        if row > 0 {
            text.push('\n');
        }
        for col in 0..columns {
            if col > 0 {
                text.push('\t');
            }
            let field = if row == 0 {
                table.heading(col).into()
            } else {
                table.value(row - 1, col)
            };
            if field.contains(['\t', '\n', '\r', '"']) {
                text.push('"');
                text.push_str(&field.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(&field);
            }
        }
    }
    text
}

fn numeric(table: &TablePreview, column: usize) -> bool {
    let sample = table.dimensions().0.min(PREVIEW_ROWS);
    sample > 0 && (0..sample).all(|r| table.value(r, column).parse::<f64>().is_ok())
}

#[test]
fn table_copy_quotes_embedded_tabs_newlines_and_quotes() {
    let output = Output::new(serde_json::json!({
        "data": {"application/vnd.dataresource+json": {
            "schema": {"fields": [{"name": "name"}, {"name": "note"}]},
            "data": [{"name": "a\tb", "note": "line\n\"two\""}, {"name": "c"}]
        }}
    }));
    assert_eq!(
        tab_separated(&output.table_preview().unwrap()),
        "name\tnote\n\"a\tb\"\t\"line\n\"\"two\"\"\"\nc\t"
    );
}

fn grid(table: Stored<Arc<TablePreview>>, shown: Memo<usize>) -> (View, impl IntoElement) {
    let (_, columns) = table.with(|t| t.dimensions());
    let named_index = table.with(|t| t.has_named_index());
    let pinned = columns > 1
        && (named_index
            || table.with(|t| t.heading(0).eq_ignore_ascii_case("index") && numeric(t, 0)));
    let index_width = if named_index {
        COLUMN_WIDTH
    } else if pinned {
        INDEX_WIDTH
    } else {
        0.0
    };
    let start = usize::from(pinned);
    let width = if columns == 1 {
        320.0
    } else if columns <= 4 {
        180.0
    } else {
        COLUMN_WIDTH
    };
    let max_width = width * (columns - start) as f32 + index_width;
    let surface = element_ref();
    let overflow = signal(0.0_f32);
    let offset = signal(0.0_f32);
    let viewport = view()
        .flex_row()
        .w_full()
        .max_w(px(max_width + 2.0))
        .on_layout(move |bounds: &Bounds<Points>| {
            overflow.set((max_width + 2.0 - bounds.size.width.0).max(0.0))
        })
        .h(move || px((shown.get() + 1) as f32 * ROW_HEIGHT + 2.0))
        .border_1()
        .border_color(theme::BORDER)
        .rounded(px(6.0))
        .overflow_hidden()
        .child(pinned.then(|| {
            column(table, shown, 0, index_width)
                .border_r_1()
                .border_color(theme::BORDER)
        }))
        .child(
            list(columns - start, move |pos| {
                dynamic(move || column(table, shown, start + pos.index(), width))
            })
            .test_id("inline-table")
            .element_ref(&surface)
            .on_scroll(move |e: &ScrollEvent| offset.set(e.offset.x.0))
            .horizontal()
            .estimated_item_size(px(width))
            .flex_1()
            .min_w(px(0.0))
            .h_full(),
        );
    let arrows = when(
        move || overflow.get() > 1.0,
        move || {
            let shift = move |direction: f32| {
                let limit = overflow.get_untracked();
                let visible = ((max_width - limit - index_width) / width).floor();
                let step = (visible - 1.0).max(1.0) * width;
                let target = (offset.get_untracked() + direction * step).clamp(0.0, limit);
                surface.scroll_to_offset(px(target), !nsh_core::element::reduce_motion());
            };
            view()
                .flex_row()
                .child(
                    control("table-left", "Previous columns", move || shift(-1.0))
                        .size(px(25.0))
                        .opacity(move || if offset.get() <= 0.5 { 0.35_f32 } else { 1.0 })
                        .child(Icon::Left.draw(15.0, theme::TEXT)),
                )
                .child(
                    control("table-right", "Next columns", move || shift(1.0))
                        .size(px(25.0))
                        .opacity(move || {
                            if offset.get() >= overflow.get() - 0.5 {
                                0.35_f32
                            } else {
                                1.0
                            }
                        })
                        .child(Icon::Right.draw(15.0, theme::TEXT)),
                )
        },
    );
    (viewport, arrows)
}

// Each horizontal item owns its heading and values. The notebook supplies
// the vertical viewport, so tall tables never capture vertical scrolling.
fn column(table: Stored<Arc<TablePreview>>, shown: Memo<usize>, col: usize, width: f32) -> View {
    let right = table.with(|t| numeric(t, col));
    view()
        .w(px(width))
        .child(table.with(|t| cell(t.heading(col), true, right)))
        .child(
            list(
                move || shown.get(),
                move |pos| {
                    dynamic(move || table.with(|t| cell(&t.value(pos.index(), col), false, right)))
                },
            )
            .estimated_item_size(px(ROW_HEIGHT))
            .viewport(ListViewport::Parent)
            .w_full(),
        )
}

fn cell(value: &str, header: bool, number: bool) -> View {
    let label = if value.len() > 512 {
        format!("{}…", &value[..value.floor_char_boundary(512)])
    } else {
        value.to_owned()
    };
    view()
        .selectable(true)
        .cursor(Cursor::Text)
        .w_full()
        .h(px(ROW_HEIGHT))
        .justify_center()
        .px(px(9.0))
        .when(header, |v| v.bg(theme::SURFACE_SUBTLE))
        .when(!header, |v| v.border_t_1().border_color(theme::BORDER))
        .child(
            text(label)
                .text_color(theme::TEXT)
                .text_size(px(12.0))
                .when(header, |t| t.font_weight(FontWeight::SEMIBOLD))
                .when(number, |t| t.text_right())
                .truncate(),
        )
}
