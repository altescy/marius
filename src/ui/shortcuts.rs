//! Keep notebook commands out of unrelated text fields and transient panels.
use marius::notebook::{Cell, Kind};
use nsh_base::{Editor, EditorApi};
use nsh_core::{
    element::apple_keys,
    keymap::{OverFocused, When},
    prelude::*,
};

use super::{execution::AfterRun, session::Session};

impl Session {
    pub fn bind_keys(self) {
        // Focused controls handle Escape first (completion, snippets and selections).
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                ..Default::default()
            },
            move |_| {
                if self.server_open.get_untracked() {
                    self.server_open.set(false);
                } else if self.palette.get_untracked().is_some() {
                    self.palette.set(None);
                } else {
                    self.editing.set(false);
                }
            },
        );

        effect(move || {
            if self.server_open.get() {
                return;
            }
            on_key_with(
                "mod+shift+p",
                KeyOptions {
                    when: When::Always,
                    ..Default::default()
                },
                move |_| self.show_palette(),
            );
            if self.palette.get().is_some() {
                return;
            }
            let navigation = KeyOptions {
                when: When::NotEditing,
                ..Default::default()
            };
            self.bind_cell_actions(navigation, None);
            for (key, direction) in [("up", -1), ("down", 1), ("k", -1), ("j", 1)] {
                on_key_with(
                    key,
                    KeyOptions {
                        repeat: true,
                        ..navigation
                    },
                    move |_| self.step(direction),
                );
            }
            on_key_with("mod+up", navigation, move |_| self.jump(0));
            on_key_with("mod+down", navigation, move |_| self.jump(self.len() - 1));
            on_key_with("alt+up", navigation, move |_| self.move_cell(-1));
            on_key_with("alt+down", navigation, move |_| self.move_cell(1));
            on_key_with("enter", navigation, move |_| self.begin_edit());
            on_key_with("a", navigation, move |_| self.insert_above());
            on_key_with("b", navigation, move |_| self.insert(Kind::Code));
            on_key_with("m", navigation, move |_| self.change_kind(Kind::Markdown));
            on_key_with("y", navigation, move |_| self.change_kind(Kind::Code));
            on_key_with("l", navigation, move |_| self.toggle_line_numbers());
            on_key_with("delete", navigation, move |_| self.delete());
        });
    }

    pub fn bind_editor_keys(self, focused: Signal<bool>, handle: ComponentRef<Editor>) {
        effect(move || {
            if focused.get() {
                let options = KeyOptions {
                    when: When::Always,
                    over_focused: OverFocused::Always,
                    ..Default::default()
                };
                self.bind_cell_actions(options, Some(handle));
                on_key_with("ctrl+space", options, move |_| {
                    if let Some(api) = handle.api::<EditorApi>() {
                        api.show_completions();
                    }
                });
            }
        });
    }

    fn bind_cell_actions(self, options: KeyOptions, editor: Option<ComponentRef<Editor>>) {
        on_key_with("mod+shift+f", options, move |_| self.format_cell());
        on_key_with("shift+enter", options, move |_| self.run(AfterRun::Advance));
        on_key_with("mod+enter", options, move |_| self.run(AfterRun::Stay));
        on_key_with("alt+enter", options, move |_| self.run(AfterRun::Insert));
        on_key_with("mod+z", options, move |_| {
            self.history(Cell::undo_with_offset, editor)
        });
        on_key_with("mod+shift+z", options, move |_| {
            self.history(Cell::redo_with_offset, editor)
        });
        if apple_keys() {
            on_key_with("ctrl+enter", options, move |_| self.run(AfterRun::Stay));
        } else {
            on_key_with("ctrl+y", options, move |_| {
                self.history(Cell::redo_with_offset, editor)
            });
        }
    }
}
