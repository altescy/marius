//! Cell diagnostics never contribute to the height of a notebook row.
use nsh_base::{Editor, EditorApi, EditorDiagnostic, EditorDiagnosticSeverity, EditorPosition};
use nsh_core::{
    element::{reduce_motion, watch_measure},
    prelude::*,
};

use super::{
    assistance::Counts,
    cell,
    icons::Icon,
    session::{Row, Session},
    theme, toolbar,
};

const HEIGHT: f32 = 58.0;
const GAP: f32 = 10.0;
pub(super) const INSET: f32 = HEIGHT + GAP * 2.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Anchor {
    editor: ComponentRef<Editor>,
    near_footer: bool,
}

fn marker(error: bool) -> (Icon, AdaptiveColor) {
    if error {
        (Icon::Error, theme::ERROR)
    } else {
        (Icon::Warning, theme::WARNING)
    }
}

pub(super) fn indicator(row: Row, busy: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    dynamic(move || {
        let mut counts = Counts::default();
        row.diagnostics.with(|items| counts.add(items));
        if counts == Counts::default() {
            return None;
        }
        let (icon, color) = marker(counts.errors > 0);
        Some(
            view()
                .absolute()
                .top(move || px(if busy() { 16.0 } else { 0.0 }))
                .size(px(15.0))
                .test_id(&format!("issues-{}", row.id.0))
                .label(counts.label())
                .tooltip(toolbar::hint(counts.label()))
                .child(icon.draw(15.0, color)),
        )
    })
}

// Follow the editor through scrolling as well as caret movement, including wrapped lines.
pub(super) fn watch_caret(
    session: Session,
    row: Row,
    handle: ComponentRef<Editor>,
    frame: ElementRef,
) {
    let space = signal(px(0.0));
    watch_measure(
        move || frame.node(),
        move |m, root| {
            space.set(root.height - m.page.y - px(toolbar::STATUS_HEIGHT + cell::SOURCE_PADDING));
        },
    );
    effect(move || {
        if row.diagnostics.with(Vec::is_empty) {
            session.diagnostic_anchor.set(None);
            return;
        }
        row.selections.with(|_| ());
        let available = space.get();
        let caret = handle.api::<EditorApi>().and_then(|api| api.caret_bounds());
        let near_footer = caret.is_some_and(|c| {
            let y = c.bounds.origin.y;
            y < available && y + c.bounds.size.height > available - px(INSET)
        });
        session.diagnostic_anchor.set(Some(Anchor {
            editor: handle,
            near_footer,
        }));
    });
    cleanup(move || {
        if session
            .diagnostic_anchor
            .get_untracked()
            .is_some_and(|a| a.editor == handle)
        {
            session.diagnostic_anchor.set(None);
        }
    });
}

fn nearest(items: &[EditorDiagnostic], caret: EditorPosition) -> usize {
    items
        .iter()
        .enumerate()
        .min_by_key(|(_, d)| {
            let range = d.range;
            let edge = caret.clamp(range.start, range.end.max(range.start));
            (
                caret.line.abs_diff(edge.line),
                caret.column.abs_diff(edge.column),
                caret != range.start && caret == range.end,
            )
        })
        .map_or(0, |(i, _)| i)
}

impl Session {
    pub fn page_diagnostic(self, forward: bool) {
        let total = self.current().diagnostics.with_untracked(Vec::len);
        if total > 1 {
            self.diagnostic_index.update(|i| {
                let offset = if forward { 1 } else { total - 1 };
                *i = (*i + offset) % total;
            });
        }
    }
}

pub(super) fn render(session: Session) -> impl IntoElement {
    let index = session.diagnostic_index;
    effect(move || {
        let row = session.current();
        let editing = session.editing.get();
        index.set(row.diagnostics.with(|items| {
            if editing && items.len() > 1 {
                row.selections
                    .with(|s| s.last().map_or(0, |s| nearest(items, s.head)))
            } else {
                0
            }
        }));
    });

    let active = computed(move || {
        if session.palette.get().is_some() || session.server_open.get() {
            return None;
        }
        let (start, end) = session.visible.get()?;
        if !(start..=end).contains(&session.selected.get()) {
            return None;
        }
        session.current().diagnostics.with(|items| {
            let i = index.get();
            Some((items.get(i)?.clone(), i, items.len()))
        })
    });
    // Hold both content and placement through the fade so clearing a diagnostic
    // near the footer never flashes the card over the caret.
    let lifted = signal(false);
    effect(move || {
        if active.with(Option::is_some) {
            lifted.set(
                session
                    .diagnostic_anchor
                    .get()
                    .is_some_and(|a| a.near_footer),
            );
        }
    });
    let shown = signal(None);
    let opacity = animated_value(0.0);
    effect(move || {
        if let Some(item) = active.get() {
            shown.set(Some(item));
            if reduce_motion() {
                opacity.set(1.0);
            } else {
                let _ = opacity.timing(1.0, 100.0, Easing::EaseOut);
            }
        } else if reduce_motion() {
            opacity.set(0.0);
            shown.set(None);
        } else if shown.with_untracked(Option::is_some) {
            let fade = opacity.timing(0.0, 100.0, Easing::EaseOut);
            spawn(async move {
                if fade.await && active.with_untracked(Option::is_none) {
                    shown.set(None);
                }
            });
        }
    });
    let page = move |forward| {
        if active.with_untracked(Option::is_none) {
            return;
        }
        session.page_diagnostic(forward);
        // AppKit can blur the editor before dispatching the button press.
        if let Some(anchor) = session.diagnostic_anchor.get_untracked()
            && let Some(api) = anchor.editor.api::<EditorApi>()
        {
            api.focus();
        }
    };
    view()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .bottom(move || {
            let lift = if lifted.get() {
                INSET + cell::SOURCE_HEIGHT
            } else {
                0.0
            };
            px(toolbar::STATUS_HEIGHT + GAP + lift)
        })
        .items_center()
        .pointer_events(PointerEvents::BoxNone)
        .bind_opacity(&opacity)
        .child(dynamic(move || {
            let (item, i, total) = shown.get()?;
            Some(
                view()
                    .w_full()
                    .max_w(px(cell::MAX_WIDTH))
                    .pl(px(cell::GUTTER))
                    .pr(px(cell::RIGHT_MARGIN))
                    .pointer_events(PointerEvents::BoxNone)
                    .child(card(item, i, total, page)),
            )
        }))
}

fn card(
    item: EditorDiagnostic,
    i: usize,
    total: usize,
    page: impl Fn(bool) + Copy + 'static,
) -> View {
    let error = item.severity == EditorDiagnosticSeverity::Error;
    let (icon, color) = marker(error);
    let pos = item.range.start;
    let label = format!(
        "{}   Ln {}, Col {}   {}",
        if error { "Error" } else { "Warning" },
        pos.line + 1,
        pos.column + 1,
        item.source.as_deref().unwrap_or_default()
    );
    view()
        .test_id("cell-diagnostic")
        .h(px(HEIGHT))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .px(px(12.0))
        .bg(theme::POPOVER)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(px(9.0))
        .shadow_md()
        .child(view().w(px(3.0)).h(px(34.0)).rounded(px(2.0)).bg(color))
        .child(icon.draw(17.0, color))
        .child(
            view()
                .flex_1()
                .gap(px(3.0))
                .tooltip(toolbar::hint(item.message.clone()).max_w(px(540.0)))
                .child(
                    text(item.message)
                        .truncate()
                        .text_size(px(13.0))
                        .text_color(theme::TEXT),
                )
                .child(
                    text(label)
                        .truncate()
                        .text_size(px(12.0))
                        .text_color(theme::TEXT_SECONDARY),
                ),
        )
        .when(total > 1, move |v| {
            v.child(
                toolbar::control("previous-issue", "Previous diagnostic", move || page(false))
                    .child(Icon::Left.draw(16.0, theme::TEXT)),
            )
            .child(
                text(format!("{} / {total}", i + 1))
                    .text_size(px(12.0))
                    .text_color(theme::TEXT_SECONDARY),
            )
            .child(
                toolbar::control("next-issue", "Next diagnostic", move || page(true))
                    .child(Icon::Right.draw(16.0, theme::TEXT)),
            )
        })
}
