//! The notebook outline uses the same Markdown blocks as cell previews.
use std::{collections::HashMap, sync::Arc};

use marius::notebook::{CellId, Kind};
use nsh_base::text_view::Block;
use nsh_core::{element::watch_measure, prelude::*};

use super::{icons::Icon, session::Session, theme, toolbar};

const ROW: f32 = 34.0;

#[derive(Clone, PartialEq)]
struct Heading {
    cell: CellId,
    revision: u64,
    block: usize,
    level: u8,
    title: String,
}

fn headings(cell: CellId, revision: u64, doc: &nsh_base::text_view::Document) -> Vec<Heading> {
    let mut out = Vec::new();
    for (index, block) in doc.blocks.iter().enumerate() {
        let Block::Heading { level, .. } = block else {
            continue;
        };
        let title = block
            .plain_text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !title.is_empty() {
            out.push(Heading {
                cell,
                revision,
                block: index,
                level: *level,
                title,
            });
        }
    }
    out
}

#[derive(Clone, Copy)]
pub(super) struct Outline {
    pub open: Signal<bool>,
    pinned: Signal<bool>,
    revision: Signal<u64>,
    items: Signal<Vec<Heading>>,
    cursor: Signal<Option<usize>>,
    chosen: Signal<Option<(CellId, usize)>>,
    pub pending: Signal<Option<(CellId, usize)>>,
    reading: Signal<Option<(CellId, usize)>>,
    at_end: Signal<bool>,
}

impl Outline {
    pub fn new() -> Self {
        Self {
            open: signal(false),
            pinned: signal(false),
            revision: signal(0),
            items: signal(vec![]),
            cursor: signal(None),
            chosen: signal(None),
            pending: signal(None),
            reading: signal(None),
            at_end: signal(false),
        }
    }

    pub fn markdown_changed(self) {
        self.revision.update(|v| *v += 1);
    }

    pub fn floating(self) -> bool {
        self.open.get() && !self.pinned.get()
    }

    pub fn on_scroll(self, event: &ScrollEvent) {
        let end = event.offset.y > px(0.0)
            && event.offset.y + event.size.height >= event.content_size.height - px(1.0);
        self.at_end.set(end);
        if !end && self.open.get_untracked() && self.pinned.get_untracked() {
            self.chosen.set(None);
        }
    }
}

impl Session {
    // Only the first visible cell can straddle the reading position. Track
    // its preview once, even when it contains hundreds of headings.
    pub fn track_sections(
        self,
        id: CellId,
        frame: ElementRef,
        offsets: Signal<Vec<(usize, Points)>>,
    ) {
        let outline = self.outline;
        let tracking = computed(move || {
            outline.open.get()
                && outline.pinned.get()
                && self.visible.get().is_some_and(|(first, _)| {
                    self.rows.with(|rows| rows.get_index_of(&id) == Some(first))
                })
        });
        effect(move || {
            if !tracking.get() {
                return;
            }
            let top = signal(None);
            let origin = signal(None);
            watch_measure(
                move || self.list.node(),
                move |m, _| top.set(Some(m.page.y)),
            );
            watch_measure(move || frame.node(), move |m, _| origin.set(Some(m.page.y)));
            effect(move || {
                if let (Some(top), Some(origin)) = (top.get(), origin.get()) {
                    // Match the top spacing left by a jump to a heading.
                    let y = top + px(64.0) - origin;
                    let block = offsets.with(|sections| {
                        let end = sections.partition_point(|(_, offset)| *offset <= y);
                        sections[..end].last().map_or(0, |(block, _)| *block)
                    });
                    outline.reading.set(Some((id, block)));
                }
            });
            cleanup(move || {
                if outline
                    .reading
                    .get_untracked()
                    .is_some_and(|(cell, _)| cell == id)
                {
                    outline.reading.set(None);
                }
            });
        });
    }

    pub fn toggle_outline(self) {
        self.outline.cursor.set(None);
        self.outline.open.update(|open| *open = !*open);
    }

    pub fn watch_outline(self) {
        let outline = self.outline;
        let cache = stored(HashMap::<(CellId, u64), Arc<Vec<Heading>>>::new());
        let generation = stored(0_u64);
        effect(move || {
            let version = generation.get() + 1;
            generation.replace(version);
            if !outline.open.get() {
                return;
            }
            // Track structure and Markdown changes only. Code edits and
            // streaming outputs should never rescan the entire notebook.
            outline.revision.get();
            let sources = self.rows.with(|rows| {
                rows.values()
                    .filter_map(|row| {
                        row.cell.with_untracked(|cell| {
                            (cell.kind == Kind::Markdown)
                                .then(|| (row.id, cell.source_revision(), cell.shared_source()))
                        })
                    })
                    .collect::<Vec<_>>()
            });
            let mut parsed = cache.get();
            let markdown = self.markdown.get();
            spawn(async move {
                let result = blocking(move || {
                    let mut next = HashMap::new();
                    let mut items = Vec::new();
                    for (id, revision, source) in sources {
                        let key = (id, revision);
                        let group = parsed.remove(&key).unwrap_or_else(|| {
                            let doc = markdown.parse(id, revision, &source);
                            Arc::new(headings(id, revision, &doc))
                        });
                        items.extend(group.iter().cloned());
                        next.insert(key, group);
                    }
                    (next, items)
                })
                .await;
                if generation.get() == version
                    && let Ok((next, items)) = result
                {
                    cache.replace(next);
                    outline.items.set(items);
                    if outline
                        .cursor
                        .get_untracked()
                        .is_some_and(|i| i >= outline.items.with_untracked(Vec::len))
                    {
                        outline.cursor.set(None);
                    }
                }
            });
        });
    }

    fn outline_index(self) -> Option<usize> {
        if let Some(cursor) = self.outline.cursor.get() {
            return Some(cursor);
        }
        self.rows.with(|rows| {
            self.outline.items.with(|items| {
                let selected = self.selected.get();
                let (first, last) = self.visible.get().unwrap_or((selected, selected));
                let pinned = self.outline.pinned.get();
                let chosen = self.outline.chosen.get().filter(|(id, _)| {
                    (first..=last).contains(&selected) && rows.get_index_of(id) == Some(selected)
                });
                // Near the end several headings can share the same clamped
                // scroll position. Keep an explicit jump distinguishable there.
                let end = last + 1 == rows.len() && self.outline.at_end.get();
                let follow = pinned
                    && !(chosen.is_some() && (end || (first == 0 && last + 1 == rows.len())));
                if follow && end {
                    return items.len().checked_sub(1);
                }
                let index = if follow || !(first..=last).contains(&selected) {
                    first
                } else {
                    selected
                };
                let id = rows.get_index(index)?.0;
                let target = if follow {
                    self.outline.reading.get()
                } else {
                    chosen
                };
                let block = target
                    .filter(|(cell, _)| cell == id)
                    .map_or(0, |(_, block)| block);
                let count = items.partition_point(|h| {
                    rows.get_index_of(&h.cell)
                        .is_some_and(|i| (i, h.block) <= (index, block))
                });
                if !follow
                    && items.get(count).is_some_and(|h| h.cell == *id)
                    && !items[..count].last().is_some_and(|h| h.cell == *id)
                {
                    return Some(count);
                }
                count.checked_sub(1)
            })
        })
    }

    fn go_to_heading(self, i: usize) {
        let Some(h) = self
            .outline
            .items
            .with_untracked(|items| items.get(i).cloned())
        else {
            return;
        };
        let Some(index) = self.rows.with_untracked(|rows| {
            let (index, _, row) = rows.get_full(&h.cell)?;
            row.cell.with_untracked(|c| {
                (c.kind == Kind::Markdown && c.source_revision() == h.revision).then_some(index)
            })
        }) else {
            return;
        };
        if self.outline.floating() {
            self.outline.open.set(false);
        }
        self.outline.cursor.set(None);
        self.select(index, false);
        self.list
            .scroll_to_index(index as u32, Percentage(0.0), px(0.0), false);
        self.outline.chosen.set(Some((h.cell, h.block)));
        self.outline
            .pending
            .set((h.block > 0).then_some((h.cell, h.block)));
    }

    pub fn bind_outline_keys(self) {
        for (key, delta) in [("up", -1), ("ctrl+p", -1), ("down", 1), ("ctrl+n", 1)] {
            on_key_with(
                key,
                KeyOptions {
                    repeat: true,
                    ..Default::default()
                },
                move |_| {
                    let len = self.outline.items.with_untracked(Vec::len);
                    if len > 0 {
                        let next = self
                            .outline_index()
                            .map_or(0, |i| i.saturating_add_signed(delta).min(len - 1));
                        self.outline.cursor.set(Some(next));
                    }
                },
            );
        }
        on_key("enter", move |_| {
            self.go_to_heading(self.outline_index().unwrap_or(0))
        });
    }
}

pub(super) fn sidebar(s: Session) -> impl IntoElement {
    when(
        move || s.outline.open.get() && s.outline.pinned.get(),
        move || {
            panel(s, true)
                .test_id("contents-sidebar")
                .w(px(226.0))
                .border_r_1()
                .bg(theme::SURFACE)
        },
    )
}

pub(super) fn popup(s: Session) -> impl IntoElement {
    when(
        move || s.outline.floating(),
        move || {
            view()
                .absolute()
                .inset_0()
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .on_press(move || s.outline.open.set(false)),
                )
                .child(
                    panel(s, false)
                        .test_id("contents-popup")
                        .absolute()
                        .left(px(9.0))
                        .bottom(px(toolbar::STATUS_HEIGHT + 5.0))
                        .w(px(264.0))
                        .border_1()
                        .rounded(px(12.0))
                        .bg(theme::POPOVER)
                        .shadow_md(),
                )
        },
    )
}

fn panel(s: Session, pinned: bool) -> View {
    let outline = s.outline;
    let current = computed(move || s.outline_index());
    let list_ref = element_ref();
    let visible = stored(None);
    effect(move || {
        if let Some(i) = current.get()
            && !visible
                .get()
                .is_some_and(|(first, last)| i > first && i < last)
        {
            nsh_core::element::after_answer(move || {
                list_ref.scroll_to_index(i as u32, Percentage(0.5), px(0.0), false);
            });
        }
    });
    let (label, icon, color) = if pinned {
        ("Unpin from sidebar", Icon::Pinned, theme::ACCENT)
    } else {
        ("Pin to sidebar", Icon::Pin, theme::TEXT_SECONDARY)
    };
    view()
        .label("Table of contents")
        .border_color(theme::BORDER)
        .px(px(8.0))
        .pt(px(6.0))
        .pb(px(10.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(34.0))
                .pl(px(10.0))
                .child(Icon::Contents.draw(16.0, theme::TEXT_SECONDARY))
                .child(view().flex_1())
                .child(
                    toolbar::control("contents-pin", label, move || {
                        outline.cursor.set(None);
                        outline.pinned.set(!pinned);
                    })
                    .size(px(28.0))
                    .when(pinned, |v| v.bg(theme::SELECTION))
                    .child(icon.draw(16.0, color)),
                )
                .child(
                    toolbar::control("contents-close", "Close table of contents", move || {
                        outline.open.set(false)
                    })
                    .size(px(28.0))
                    .child(Icon::Close.draw(16.0, theme::TEXT_SECONDARY)),
                ),
        )
        .child(
            when(
                move || outline.items.with(Vec::is_empty),
                || {
                    text("Add a heading to a Markdown cell to see it here.")
                        .p(px(10.0))
                        .text_size(px(13.0))
                        .text_color(theme::TEXT_SECONDARY)
                },
            )
            .otherwise(move || {
                list(
                    move || outline.items.with(Vec::len),
                    move |pos| {
                        dynamic(move || {
                            let i = pos.index();
                            outline
                                .items
                                .with(|items| items.get(i).map(|h| entry(s, i, h, current)))
                        })
                    },
                )
                .element_ref(&list_ref)
                .on_viewable_items_change(move |items: &ViewableItems| {
                    visible.replace(items.viewable);
                })
                .test_id("contents-list")
                .estimated_item_size(px(ROW))
                .when(pinned, |list| list.flex_1())
                .when(!pinned, |list| {
                    list.h(move || px(ROW * outline.items.with(Vec::len).min(9) as f32))
                })
            }),
        )
}

fn entry(s: Session, i: usize, h: &Heading, current: Memo<Option<usize>>) -> View {
    let selected = move || current.get() == Some(i);
    view()
        .test_id(&format!("heading-{i}"))
        .role(AccessibilityRole::Button)
        .label(h.title.clone())
        .tooltip(toolbar::hint(h.title.clone()).max_w(px(480.0)))
        .cursor_pointer()
        .flex_row()
        .items_center()
        .h(px(ROW))
        .pl(px(10.0 + 15.0 * f32::from(h.level - 1)))
        .pr(px(10.0))
        .gap(px(7.0))
        .rounded(px(7.0))
        .bg(move || {
            if selected() {
                theme::SELECTION
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(|style| style.bg(theme::CONTROL_HOVER))
        .on_press(move || s.go_to_heading(i))
        .child(
            text(h.title.clone())
                .flex_1()
                .truncate()
                .text_size(px(13.0))
                .when(h.level == 1, |t| t.font_weight(FontWeight::SEMIBOLD))
                .text_color(move || {
                    if selected() {
                        theme::ACCENT
                    } else {
                        theme::TEXT
                    }
                }),
        )
        .child(when(selected, move || {
            view()
                .test_id(&format!("current-heading-{i}"))
                .size(px(6.0))
                .rounded_full()
                .bg(theme::ACCENT)
        }))
}
