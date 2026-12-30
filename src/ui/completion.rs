//! Keep the editor's completion triggers, but own the popup so both
//! columns can scroll independently without taking focus from the cell.
use super::{cell, theme};
use marius::python::Completion;
use nsh_base::{
    Editor, EditorApi, EditorPosition, EditorRange,
    editor::{EditorCompletionRequest, EditorCompletionTrigger, EditorEdit},
};
use nsh_core::{
    element::{SignalEquals, signal_with, watch_measure},
    keymap::{OverFocused, When},
    prelude::*,
};
use std::rc::Rc;

const LIST_WIDTH: f32 = 360.0;
const GAP: f32 = 4.0;
const ROW: f32 = cell::SOURCE_HEIGHT;
const VISIBLE: usize = 9;
const PAGE: isize = (VISIBLE - 1) as isize;

#[derive(Clone, Copy)]
pub(super) struct Menu {
    handle: ComponentRef<Editor>,
    request: Stored<Option<EditorCompletionRequest>>,
    items: Stored<Vec<Rc<Completion>>>,
    hits: Signal<Vec<Hit>>,
    selected: Signal<usize>,
    anchor: Signal<Bounds<Points>>,
    list: ElementRef,
    offset: Stored<Points>,
}

#[derive(Clone)]
struct Hit {
    item: Rc<Completion>,
    matched: Vec<usize>,
}

impl Menu {
    pub fn new(handle: ComponentRef<Editor>) -> Self {
        Self {
            handle,
            request: stored(None),
            items: stored(vec![]),
            hits: signal_with(vec![], SignalEquals::Never),
            selected: signal(0),
            anchor: signal(Bounds::default()),
            list: element_ref(),
            offset: stored(px(0.0)),
        }
    }

    pub fn begin(self, request: &EditorCompletionRequest) {
        self.request.replace(Some(request.clone()));
        self.items.replace(vec![]);
        self.hits.set(vec![]);
    }

    pub fn active(self, id: u32) -> bool {
        self.request
            .with(|req| req.as_ref().is_some_and(|r| r.id == id))
    }

    // While the language server was busy the query may have grown.
    // Let the editor coalesce typing and reissue the member request.
    pub fn retry_if_edited(self, id: u32, position: EditorPosition) -> bool {
        let Some(api) = self.handle.api::<EditorApi>() else {
            return true;
        };
        if api.selections().last().is_some_and(|s| s.head != position) {
            api.present_completions(id, vec![], Some(true));
            return true;
        }
        false
    }

    pub fn present(self, id: u32, items: Vec<Completion>) {
        if !self.active(id) {
            return;
        }
        if items.is_empty() {
            self.close();
            return;
        }
        self.items.replace(items.into_iter().map(Rc::new).collect());
        self.refresh();
    }

    // AppKit can blur the editor before dispatching a press to the
    // popup. Let that press finish before dismissing this request.
    pub fn blur(self) {
        if let Some(request) = self.request.get() {
            spawn(async move {
                let _ = nsh_core::element::next_frame().await;
                if self.active(request.id) {
                    self.close();
                }
            });
        }
    }

    fn dismiss(self) {
        self.request.replace(None);
        self.items.replace(vec![]);
        self.hits.set(vec![]);
    }

    fn close(self) {
        self.dismiss();
        if let Some(api) = self.handle.api::<EditorApi>() {
            api.hide_completions();
        }
    }

    pub fn refresh(self) {
        let Some(request) = self.request.get() else {
            return;
        };
        let Some(api) = self.handle.api::<EditorApi>() else {
            return;
        };
        let Some(sel) = api.selections().pop() else {
            return self.close();
        };
        let source = api.value();
        // Selection changes arrive before the next completion request. On a
        // new dot, NSH may already have started the next member session.
        let Some(start) = query_start(&api, &request, &source) else {
            return self.dismiss();
        };
        let query = prefix(&source, start, sel.head);
        let Some(query) = query.filter(|q| {
            sel.anchor == sel.head
                && (!q.is_empty() || request.trigger != EditorCompletionTrigger::Typing)
                && q.chars().all(|c| c.is_alphanumeric() || c == '_')
        }) else {
            return self.dismiss();
        };
        // A server response for an already filtered member prefix may
        // omit candidates which become relevant again on backspace.
        // A refresh via show_completions is Invoked, even when the
        // original request was triggered by a dot.
        if request.trigger != EditorCompletionTrigger::Typing && !query.starts_with(&request.query)
        {
            self.close();
            api.show_completions();
            return;
        }
        if self.items.with(|items| items.is_empty()) {
            return;
        }
        if !self.update_anchor(&api, start) {
            // The first result can arrive before NSH measures the editor.
            spawn(async move {
                let _ = nsh_core::element::next_frame().await;
                if self.active(request.id) && api.caret_bounds().is_some() {
                    self.refresh();
                }
            });
            return;
        }
        self.hits
            .set(self.items.with(|items| ranked(items, &query)));
        self.selected.set(0);
        if self.offset.replace(px(0.0)) != px(0.0) {
            self.list.scroll_to_offset(px(0.0), false);
        }
    }

    fn update_anchor(self, api: &EditorApi, start: EditorPosition) -> bool {
        let Some(caret) = api.caret_bounds() else {
            return false;
        };
        let mut anchor = caret.bounds;
        // The cell expands to fit all visual rows. NSH can still report a
        // scroll offset from revealing the caret before the editor grew.
        anchor.origin.y += api.scroll_offset().y;
        if let Some(first) = api.range_bounds(EditorRange::new(start, start)).first() {
            anchor.origin.x = first.bounds.origin.x;
        }
        self.anchor.set(anchor);
        true
    }

    fn accept(self, index: usize) {
        let Some(api) = self.handle.api::<EditorApi>() else {
            return;
        };
        let Some(request) = self.request.get() else {
            return;
        };
        let Some(item) = self
            .hits
            .with_untracked(|hits| hits.get(index).map(|h| h.item.clone()))
        else {
            return;
        };
        let source = api.value();
        let selections = api.selections();
        let Some(primary) = selections.last() else {
            return;
        };
        let Some(start) = query_start(&api, &request, &source) else {
            return self.close();
        };
        let Some(query) = prefix(&source, start, primary.head) else {
            return;
        };
        let len = primary.head.column - start.column;
        let edits = selections
            .iter()
            .filter_map(|sel| {
                let from = EditorPosition::new(sel.head.line, sel.head.column.checked_sub(len)?);
                (sel.anchor == sel.head && prefix(&source, from, sel.head)? == query)
                    .then(|| EditorEdit::new(EditorRange::new(from, sel.head), item.label.clone()))
            })
            .collect();
        self.close();
        api.edit(edits);
        api.focus();
    }

    fn navigate(self, delta: isize) {
        let n = self.hits.with_untracked(Vec::len) as isize;
        if n == 0 {
            return;
        }
        let next = self.selected.get_untracked() as isize + delta;
        let next = if delta.abs() == 1 {
            next.rem_euclid(n)
        } else {
            next.clamp(0, n - 1)
        } as usize;
        self.selected.set(next);
        let top = px(next as f32 * ROW);
        let offset = self
            .offset
            .get()
            .clamp(top - px((VISIBLE - 1) as f32 * ROW), top);
        self.list.scroll_to_offset(offset, false);
    }

    pub fn render(self) -> impl IntoElement {
        let open = computed(move || self.hits.with(|hits| !hits.is_empty()));
        let anchor = element_ref();
        effect(move || {
            if !open.get() {
                return;
            }
            for (key, delta) in [
                ("up", -1),
                ("down", 1),
                ("ctrl+p", -1),
                ("ctrl+n", 1),
                ("pageup", -PAGE),
                ("pagedown", PAGE),
                ("escape", 0),
                ("enter", 0),
                ("tab", 0),
            ] {
                let options = KeyOptions {
                    when: When::Always,
                    over_focused: OverFocused::Always,
                    repeat: delta != 0,
                    ..Default::default()
                };
                on_key_with(key, options, move |_| {
                    if delta != 0 {
                        self.navigate(delta)
                    } else if key == "escape" {
                        self.close()
                    } else {
                        self.accept(self.selected.get_untracked())
                    }
                });
            }
        });
        view()
            .absolute()
            .inset_0()
            .element_ref(&anchor)
            .pointer_events(PointerEvents::BoxNone)
            .child(when(move || open.get(), move || self.popup(anchor)))
    }

    fn popup(self, anchor: ElementRef) -> impl IntoElement {
        // Keep both scroll views in the notebook window. On macOS an
        // anchored overlay lives in a separate floating panel.
        let origin = signal(Point::default());
        watch_measure(
            move || anchor.node(),
            move |m: &nsh_core::Measurement, _| {
                origin.set(m.page);
                // Soft wrapping can move the caret without a selection change.
                if let Some(api) = self.handle.api::<EditorApi>()
                    && let Some(request) = self.request.get()
                {
                    self.update_anchor(&api, api.offset_to_position(request.query_start));
                }
            },
        );
        let docs = computed(move || {
            self.hits
                .with(|hits| hits.iter().any(|h| documentation(&h.item).is_some()))
        });
        let width =
            move || (nsh_core::element::window().width - px(580.0)).clamp(px(240.0), px(360.0));

        let list_height = move || {
            self.hits
                .with(|hits| px(ROW * hits.len().min(VISIBLE) as f32))
        };
        let position = computed(move || {
            let window = nsh_core::element::window();
            let margin = px(6.0);
            let caret = self.anchor.get();
            let pad = px(cell::SOURCE_PADDING);
            let start = origin.get() + caret.origin + Point::new(pad, pad);
            let below = start.y + caret.size.height + px(2.0);
            let mut w = px(LIST_WIDTH);
            let mut h = list_height() + px(2.0);
            if docs.get() {
                w += width() + px(GAP);
                h = h.max(doc_height());
            }
            let above = below + h + margin > window.height && start.y > window.height - below;
            let top = if above { start.y - h - px(2.0) } else { below };
            let fit = |x: Points, max: Points| x.clamp(margin, (max - margin).max(margin));
            (
                fit(start.x, window.width - w),
                fit(top, window.height - h),
                above,
            )
        });
        overlay()
            .pointer_events(PointerEvents::BoxNone)
            .absolute()
            .left(move || position.get().0)
            .top(move || position.get().1)
            .on_press_outside(move |_: &Point<Points>| self.close())
            .flex_row()
            .style_with(move |s| {
                if position.get().2 {
                    s.items_end()
                } else {
                    s.items_start()
                }
            })
            .gap(px(GAP))
            .child(
                panel().w(px(LIST_WIDTH)).child(
                    list(
                        move || self.hits.with(Vec::len),
                        move |pos| {
                            dynamic(move || {
                                let i = pos.index();
                                self.hits
                                    .with(|hits| hits.get(i).map(|hit| self.row(i, hit)))
                            })
                        },
                    )
                    .test_id("completion-list")
                    .element_ref(&self.list)
                    .estimated_item_size(px(ROW))
                    .h(list_height)
                    .on_scroll(move |e: &ScrollEvent| {
                        self.offset.replace(e.offset.y);
                    }),
                ),
            )
            // Reserve the same column for every selection so the list stays put.
            .child(when(
                move || docs.get(),
                move || {
                    view()
                        .pointer_events(PointerEvents::BoxNone)
                        .w(width)
                        .h(doc_height)
                        .style_with(move |s| {
                            if position.get().2 {
                                s.justify_end()
                            } else {
                                s.justify_start()
                            }
                        })
                        .child(dynamic(move || {
                            let i = self.selected.get();
                            self.hits.with(|hits| {
                                let doc = documentation(&hits.get(i)?.item)?;
                                Some(doc_panel(i, doc))
                            })
                        }))
                },
            ))
    }

    fn row(self, i: usize, hit: &Hit) -> impl IntoElement + use<> {
        let mut label = text("").number_of_lines(1).flex_shrink(1.0);
        let mut start = 0;
        for &at in &hit.matched {
            if start < at {
                label = label.child(text(hit.item.label[start..at].to_owned()));
            }
            let ch = hit.item.label[at..].chars().next().unwrap();
            label = label.child(
                text(ch.to_string())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::ACCENT),
            );
            start = at + ch.len_utf8();
        }
        label = label.child(text(hit.item.label[start..].to_owned()));
        view()
            .flex_row()
            .items_center()
            .h(px(ROW))
            .px(px(8.0))
            .gap(px(6.0))
            .font_family("monospace")
            .text_size(px(cell::SOURCE_SIZE))
            .text_color(theme::TEXT)
            .bg(move || {
                if self.selected.get() == i {
                    theme::SELECTION
                } else {
                    theme::POPOVER
                }
            })
            .focusable(false)
            .on_mouse_enter(move |_: &MouseEvent| self.selected.set(i))
            // Accept before a desktop click can blur the editing surface.
            .on_press_down(move || self.accept(i))
            .on_press(move || self.accept(i))
            .child(label)
            .child(
                text(hit.item.detail.clone().unwrap_or_default())
                    .flex_1()
                    .min_w(px(0.0))
                    .text_right()
                    .number_of_lines(1)
                    .text_color(theme::TEXT_SECONDARY),
            )
    }
}

fn panel() -> View {
    view()
        .bg(theme::POPOVER)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(px(8.0))
        .shadow_md()
        .overflow_hidden()
}

fn doc_height() -> Points {
    (nsh_core::element::window().height * 0.4).clamp(px(190.0), px(300.0))
}

fn doc_panel(index: usize, doc: &str) -> impl IntoElement + use<> {
    // A new selection gets a fresh native scroll view at offset zero.
    panel()
        .key(index.to_string())
        .w_full()
        .max_h(doc_height)
        .child(
            scroll()
                .test_id("completion-docs")
                .max_h(|| doc_height() - px(2.0))
                .child(
                    view().p(px(9.0)).child(
                        text(doc.to_owned())
                            .test_id("completion-doc-text")
                            .font_family("monospace")
                            .text_size(px(13.0))
                            .line_height(px(19.0))
                            .text_color(theme::TEXT)
                            .w_full(),
                    ),
                ),
        )
}

fn documentation(item: &Completion) -> Option<&str> {
    item.documentation
        .as_deref()
        .filter(|doc| !doc.trim().is_empty())
}

fn query_start(
    api: &EditorApi,
    request: &EditorCompletionRequest,
    source: &str,
) -> Option<EditorPosition> {
    // NSH clamps offsets past EOF. Deleting the trigger at EOF must end the
    // request, even though the clamped start still equals the caret.
    let start = api.offset_to_position(request.query_start);
    if api.position_to_offset(start) != request.query_start {
        return None;
    }
    if let Some(trigger) = &request.character {
        let offset = request
            .query_start
            .checked_sub(trigger.encode_utf16().count() as u32)?;
        if prefix(source, api.offset_to_position(offset), start)? != *trigger {
            return None;
        }
    }
    Some(start)
}

fn prefix(source: &str, start: EditorPosition, end: EditorPosition) -> Option<String> {
    if start.line != end.line || start.column > end.column {
        return None;
    }
    let line = source.split('\n').nth(start.line as usize)?;
    let units = line
        .encode_utf16()
        .skip(start.column as usize)
        .take((end.column - start.column) as usize)
        .collect::<Vec<_>>();
    if units.len() != (end.column - start.column) as usize {
        return None;
    }
    String::from_utf16(&units).ok()
}

// Prefer prefixes, then compact subsequences, preserving the server's
// sort order among equally good matches.
fn ranked(items: &[Rc<Completion>], query: &str) -> Vec<Hit> {
    let mut hits = items
        .iter()
        .filter_map(|item| {
            let (gaps, first, misses, matched) = best_match(&item.label, query)?;
            let key = item.sort_text.as_ref().unwrap_or(&item.label);
            Some((
                (
                    first != 0 || gaps != 0,
                    gaps,
                    first,
                    misses,
                    key.to_lowercase(),
                    key,
                ),
                Hit {
                    item: item.clone(),
                    matched,
                },
            ))
        })
        .collect::<Vec<_>>();
    hits.sort_by(|a, b| a.0.cmp(&b.0));
    hits.into_iter().map(|(_, hit)| hit).collect()
}

// Look beyond the first match for a tighter run, e.g. "ab" in "axxbab".
// Limit the search to the same number of characters as the editor.
fn best_match(label: &str, query: &str) -> Option<(usize, usize, usize, Vec<usize>)> {
    if query.is_empty() {
        return Some((0, 0, 0, vec![]));
    }
    let mut best = None;
    let mut chars = label.char_indices().take(256).enumerate();
    loop {
        let mut start = 0;
        let mut rest = chars.clone();
        let mut matched = Vec::new();
        let mut misses = 0;
        let mut gaps = 0;
        for c in query.chars() {
            let Some((pos, (at, actual))) = rest.find(|(_, (_, x))| {
                x.eq_ignore_ascii_case(&c) || x.to_lowercase().eq(c.to_lowercase())
            }) else {
                return best;
            };
            if matched.is_empty() {
                start = pos;
                chars = rest.clone();
            }
            gaps = pos - start - matched.len();
            misses += usize::from(c != actual);
            matched.push(at);
        }
        if best.as_ref().is_none_or(|b| gaps < b.0) {
            best = Some((gaps, start, misses, matched));
        }
        if gaps == 0 {
            break;
        }
    }
    best
}
