use marius::notebook::{Cell, Kind};
use nsh_base::{
    Editor, EditorApi, EditorPosition, EditorRange, EditorSelection, EditorStyles, editor,
};
use nsh_core::{
    element::{Style, StyleRefinement},
    prelude::*,
};

use super::{
    cell,
    session::{Row, Session},
    theme,
};

impl Session {
    pub fn history(
        self,
        action: fn(&mut Cell) -> Option<usize>,
        editor: Option<ComponentRef<Editor>>,
    ) {
        let row = self.current();
        let mut restored = None;
        row.cell.update(|cell| {
            if let Some(offset) = action(cell) {
                let prefix = &cell.source()[..offset];
                let line = prefix.bytes().filter(|&b| b == b'\n').count();
                let column = prefix
                    .rsplit('\n')
                    .next()
                    .unwrap_or_default()
                    .encode_utf16()
                    .count();
                let caret = EditorSelection::caret(EditorPosition::new(line as u32, column as u32));
                restored = Some((cell.source_revision(), caret));
            }
        });
        let Some((revision, caret)) = restored else {
            return;
        };
        row.selections.set(vec![caret]);
        self.source_changed(row);
        if let Some(handle) = editor {
            // Applying the controlled value resets NSH's selection. Place the
            // caret after it receives that value and before the next paint.
            nsh_core::element::after_answer(move || {
                if row.cell.with_untracked(|c| c.source_revision() == revision)
                    && let Some(api) = handle.api::<EditorApi>()
                {
                    api.set_selections(vec![caret]);
                }
            });
        }
    }
}

fn styles() -> EditorStyles {
    let mut styles = EditorStyles::default();
    styles.content = Some(Style::from(StyleRefinement::default().pl(px(0.0))).into());
    let composition = StyleRefinement::default()
        .text_color(theme::ACCENT)
        .underline();
    styles.composition = Some(Style::from(composition).into());
    styles
}

pub(super) fn source_editor(handle: ComponentRef<Editor>) -> nsh_base::EditorElement {
    editor()
        .test_id("editor")
        .component_ref(&handle)
        .styles(styles())
        .auto_focus(true)
        .folding(false)
        .soft_wrap(true)
        .min_rows(1_u32)
        .font_size(px(cell::SOURCE_SIZE))
        .line_height(px(cell::SOURCE_HEIGHT))
        .w_full()
}

pub(super) fn render(session: Session, row: Row, click: Option<Point<Points>>) -> impl IntoElement {
    let focused = signal(false);
    let handle = component_ref::<Editor>();
    let menu = super::completion::Menu::new(handle);
    session.bind_editor_keys(focused, handle);
    let revision = computed(move || row.cell.with(|c| c.source_revision()));
    let code = row.cell.with_untracked(|c| c.kind == Kind::Code);
    let saved = row.selections.get_untracked();
    let restored = stored(false);
    let frame = element_ref();
    super::diagnostics::watch_caret(session, row, handle, frame);
    view()
        .element_ref(&frame)
        .p(px(cell::SOURCE_PADDING))
        .on_layout(move |_: &Bounds<Points>| {
            if restored.get() {
                return;
            }
            let Some(api) = handle.api::<EditorApi>() else {
                return;
            };
            restored.replace(true);
            if let Some(point) = click {
                // The editor measures its text origin asynchronously after layout.
                let initial = api.selections();
                let version = row.cell.with_untracked(|cell| cell.source_revision());
                spawn(async move {
                    let _ = nsh_core::element::next_frame().await;
                    if let Some(api) = handle.api::<EditorApi>()
                        && row.cell.with_untracked(|cell| cell.source_revision()) == version
                        && api.selections() == initial
                        && let Some(origin) = api.range_bounds(EditorRange::default()).first()
                        && let Some(offset) = api.offset_at(origin.page_bounds.origin + point)
                    {
                        api.set_selections(vec![EditorSelection::caret(
                            api.offset_to_position(offset),
                        )]);
                    }
                });
            } else if !saved.is_empty() {
                api.set_selections(saved.clone());
            }
        })
        .child(
            source_editor(handle)
                .language(move || {
                    SharedString::from(cell::language(session, row.cell.with(|c| c.kind)))
                })
                .diagnostics(move || row.diagnostics.get())
                .completion(move || code && session.assist.enabled())
                .completion_trigger_characters(vec![".".into()])
                .on_completion_request(
                    move |request: &nsh_base::editor::EditorCompletionRequest| {
                        session.complete(row, menu, request)
                    },
                )
                .line_numbers(move || session.line_numbers.get())
                .on_focus(move || focused.set(true))
                .on_blur(move || {
                    menu.blur();
                    focused.set(false)
                })
                .value(move || {
                    revision.get();
                    row.cell
                        .with_untracked(|cell| SharedString::from(cell.source().to_owned()))
                })
                .on_change(move |value: &SharedString| {
                    if row.cell.with_untracked(|c| c.source() != value.as_ref()) {
                        row.cell.update(|cell| cell.edit(value));
                        session.source_changed(row);
                    }
                })
                .on_selection_change(move |selections: &Vec<EditorSelection>| {
                    row.selections.set(selections.clone());
                    menu.refresh();
                }),
        )
        .child(menu.render())
}
