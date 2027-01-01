//! Notebook actions shared by the keymap and the searchable command list.
use marius::notebook::{Cell, Kind};
use nsh_base::{CommandItem, Editor, EditorApi};
use nsh_core::{
    element::{apple_keys, key_label, set_color_scheme},
    keymap::{OverFocused, When},
    platform::Appearance,
    prelude::*,
};

use super::{
    execution::{AfterRun, RunRange},
    files,
    palette::Palette,
    session::Session,
    toolbar,
};

pub(super) const PALETTE: &str = "mod+k";
const PALETTE_COMMAND: &str = "p";
const DIAGNOSTICS: &str = "mod+shift+m";
const DIAGNOSTICS_COMMAND: &str = "w";

#[derive(Clone, Copy)]
enum Keys {
    Both(&'static [&'static str]),
    Command(&'static [&'static str]),
    PaletteOnly,
}

impl Keys {
    fn bindings(self) -> &'static [&'static str] {
        match self {
            Self::Both(keys) | Self::Command(keys) => keys,
            Self::PaletteOnly => &[],
        }
    }
}

use Keys::{Both, Command, PaletteOnly};

type Action = (Keys, fn(Session) -> CommandItem, fn(Session));

fn run(id: &'static str, label: &'static str) -> CommandItem {
    CommandItem::new(id, label).group("Execution")
}

fn cell(id: &'static str, label: &'static str) -> CommandItem {
    CommandItem::new(id, label).group("Cell")
}

fn navigation(id: &'static str, label: &'static str) -> CommandItem {
    CommandItem::new(id, label).group("Navigation")
}

fn tools(id: &'static str, label: &'static str) -> CommandItem {
    CommandItem::new(id, label).group("Editing")
}

fn kernel(id: &'static str, label: &'static str) -> CommandItem {
    CommandItem::new(id, label).group("Kernel")
}

fn theme(id: &'static str, label: &'static str) -> CommandItem {
    CommandItem::new(id, label)
        .group("Appearance")
        .keywords(["theme", "appearance"])
}

// Build the reactive labels and availability only while the palette is open.
const ACTIONS: &[Action] = &[
    (
        Both(&["mod+enter"]),
        |_| run("run", "Run cell"),
        |s| s.run(AfterRun::Stay),
    ),
    (
        Both(&["shift+enter"]),
        |_| run("next", "Run cell and advance"),
        |s| s.run(AfterRun::Advance),
    ),
    (
        Both(&["alt+enter"]),
        |_| run("insert-next", "Run cell and insert below"),
        |s| s.run(AfterRun::Insert),
    ),
    (
        PaletteOnly,
        |s| run("run-all", "Run all cells").disabled(!s.can_run_range(RunRange::All)),
        |s| s.run_range(RunRange::All),
    ),
    (
        PaletteOnly,
        |s| run("run-above", "Run above").disabled(!s.can_run_range(RunRange::Above)),
        |s| s.run_range(RunRange::Above),
    ),
    (
        PaletteOnly,
        |s| run("run-below", "Run below").disabled(!s.can_run_range(RunRange::Below)),
        |s| s.run_range(RunRange::Below),
    ),
    (
        Both(&["mod+."]),
        |s| {
            run("interrupt", "Interrupt execution")
                .keywords(["stop", "kernel"])
                .disabled(!s.can_interrupt())
        },
        Session::interrupt,
    ),
    (
        Both(&["mod+shift+r"]),
        |s| run("restart", "Restart kernel").disabled(!s.runtime.connected()),
        |s| {
            if s.runtime.connected() {
                s.restart()
            }
        },
    ),
    (
        Command(&["enter"]),
        |_| cell("edit", "Edit cell"),
        Session::begin_edit,
    ),
    (
        Command(&["c"]),
        |_| cell("copy", "Copy cell"),
        Session::copy_cell,
    ),
    (
        Command(&["x"]),
        |_| cell("cut", "Cut cell"),
        Session::cut_cell,
    ),
    (
        Command(&["v"]),
        |s| cell("paste", "Paste cell below").disabled(!s.can_paste_cell()),
        |s| s.paste_cell(false),
    ),
    (
        Command(&["shift+v"]),
        |s| cell("paste-above", "Paste cell above").disabled(!s.can_paste_cell()),
        |s| s.paste_cell(true),
    ),
    (
        Command(&["d"]),
        |_| cell("duplicate", "Duplicate cell"),
        Session::duplicate_cell,
    ),
    (
        Command(&["z"]),
        |s| cell("undo-cell", "Undo cell operation").disabled(!s.can_undo_cell()),
        Session::undo_cell,
    ),
    (
        Command(&["shift+z"]),
        |s| cell("redo-cell", "Redo cell operation").disabled(!s.can_redo_cell()),
        Session::redo_cell,
    ),
    (
        Command(&["a"]),
        |_| cell("above", "Insert code cell above"),
        |s| s.insert_above(Kind::Code),
    ),
    (
        Command(&["b"]),
        |_| cell("code", "Insert code cell below"),
        |s| s.insert(Kind::Code),
    ),
    (
        Command(&["shift+a"]),
        |_| cell("markdown-above", "Insert Markdown cell above"),
        |s| s.insert_above(Kind::Markdown),
    ),
    (
        Command(&["shift+b"]),
        |_| cell("markdown", "Insert Markdown cell below"),
        |s| s.insert(Kind::Markdown),
    ),
    (
        PaletteOnly,
        |_| cell("raw-above", "Insert raw cell above"),
        |s| s.insert_above(Kind::Raw),
    ),
    (
        PaletteOnly,
        |_| cell("raw", "Insert raw cell below"),
        |s| s.insert(Kind::Raw),
    ),
    (
        Command(&["y"]),
        |s| cell("as-code", "Change cell to code").disabled(s.runtime.dispatched(s.current().id)),
        |s| s.change_kind(Kind::Code),
    ),
    (
        Command(&["m"]),
        |s| {
            cell("as-markdown", "Change cell to Markdown")
                .disabled(s.runtime.dispatched(s.current().id))
        },
        |s| s.change_kind(Kind::Markdown),
    ),
    (
        Command(&["r"]),
        |s| cell("as-raw", "Change cell to raw").disabled(s.runtime.dispatched(s.current().id)),
        |s| s.change_kind(Kind::Raw),
    ),
    (
        Command(&["alt+up", "alt+k"]),
        |s| cell("up", "Move cell up").disabled(s.selected.get() == 0),
        |s| s.move_cell(-1),
    ),
    (
        Command(&["alt+down", "alt+j"]),
        |s| cell("down", "Move cell down").disabled(s.selected.get() + 1 == s.len()),
        |s| s.move_cell(1),
    ),
    (
        Command(&["o"]),
        |s| {
            cell("toggle-output", s.current().output_toggle_label())
                .keywords(["fold", "hide", "expand", "toggle"])
                .disabled(s.current().cell.with(|c| c.outputs.is_empty()))
        },
        |s| s.current().toggle_output(),
    ),
    (
        Command(&["mod+backspace"]),
        |s| {
            cell("clear", "Clear cell output").disabled(
                s.current()
                    .cell
                    .with(|c| c.outputs.is_empty() && c.count.is_none()),
            )
        },
        Session::clear,
    ),
    (
        Command(&["backspace", "delete"]),
        |_| cell("delete", "Delete cell"),
        Session::delete,
    ),
    (
        Command(&["."]),
        |_| cell("actions", "Cell actions…"),
        toolbar::cell_menu,
    ),
    (
        PaletteOnly,
        |_| navigation("contents", "Table of contents").keywords(["toc", "outline", "headings"]),
        Session::toggle_outline,
    ),
    (
        Command(&["up", "k"]),
        |s| navigation("previous", "Select previous cell").disabled(s.selected.get() == 0),
        |s| s.step(-1),
    ),
    (
        Command(&["down", "j"]),
        |s| navigation("following", "Select next cell").disabled(s.selected.get() + 1 == s.len()),
        |s| s.step(1),
    ),
    (
        Command(&["g", "mod+up"]),
        |_| navigation("first", "Go to first cell"),
        |s| s.jump(0),
    ),
    (
        Command(&["shift+g", "mod+down"]),
        |_| navigation("last", "Go to last cell"),
        |s| s.jump(s.len() - 1),
    ),
    (
        Both(&["mod+shift+f"]),
        |s| {
            tools("format", "Format cell with Ruff")
                .disabled(s.current().cell.with(|c| c.kind != Kind::Code))
        },
        Session::format_cell,
    ),
    (
        Both(&[DIAGNOSTICS]),
        |_| {
            tools("diagnostics", "Show notebook diagnostics")
                .keywords(["problems", "warnings", "errors"])
        },
        Session::show_diagnostics,
    ),
    (
        Both(&["f8"]),
        |s| {
            tools("next-issue", "Next diagnostic in cell")
                .disabled(s.current().diagnostics.with(|items| items.len() < 2))
        },
        |s| s.page_diagnostic(true),
    ),
    (
        Both(&["shift+f8"]),
        |s| {
            tools("previous-issue", "Previous diagnostic in cell")
                .disabled(s.current().diagnostics.with(|items| items.len() < 2))
        },
        |s| s.page_diagnostic(false),
    ),
    (
        Command(&["t"]),
        |_| tools("settings", "Python tool settings…").keywords(["configure", "linter", "project"]),
        Session::tools_menu,
    ),
    (
        PaletteOnly,
        |s| {
            tools(
                "tools",
                if s.assist.enabled() {
                    "Disable Python tools"
                } else {
                    "Enable Python tools"
                },
            )
            .keywords(["LSP", "completion", "diagnostics"])
        },
        Session::toggle_tools,
    ),
    (
        PaletteOnly,
        |s| {
            tools("tool-errors", "Show Python tool errors")
                .keywords(["setup", "linter", "LSP"])
                .disabled(!s.assist.has_errors())
        },
        Session::show_tool_errors,
    ),
    (
        Command(&["l"]),
        |s| {
            tools(
                "numbers",
                if s.line_numbers.get() {
                    "Hide editor line numbers"
                } else {
                    "Show editor line numbers"
                },
            )
        },
        Session::toggle_line_numbers,
    ),
    (
        Command(&["e"]),
        |_| {
            kernel("python", "Choose kernel or Python interpreter").keywords(["environment", "env"])
        },
        Session::environment_menu,
    ),
    (
        PaletteOnly,
        |_| kernel("uv", "Create Python environment with uv"),
        Session::create_environment,
    ),
    (
        PaletteOnly,
        |_| kernel("remote", "Connect to Jupyter Server…"),
        |s| s.server_open.set(true),
    ),
    (
        PaletteOnly,
        |s| kernel("disconnect", "Disconnect from Jupyter Server").disabled(!s.kernels.remote()),
        Session::disconnect,
    ),
    (
        PaletteOnly,
        |_| kernel("spec", "Open local kernel.json…").keywords(["Julia", "R", "kernelspec"]),
        Session::open_spec,
    ),
    (
        PaletteOnly,
        |_| theme("dark", "Dark mode"),
        |_| set_color_scheme(Appearance::Dark),
    ),
    (
        PaletteOnly,
        |_| theme("light", "Light mode"),
        |_| set_color_scheme(Appearance::Light),
    ),
    (
        PaletteOnly,
        |_| theme("system", "Use system appearance"),
        |_| set_color_scheme(Appearance::System),
    ),
    (
        Both(&["mod+shift+a"]),
        |_| CommandItem::new("agent", "Toggle agent panel").group("Agent"),
        Session::toggle_agent,
    ),
    (
        PaletteOnly,
        |_| CommandItem::new("ask-cell", "Ask agent about cell").group("Agent"),
        |s| s.ask_agent("", false),
    ),
    (
        PaletteOnly,
        |_| CommandItem::new("fix-error", "Fix error with agent").group("Agent"),
        |s| s.ask_agent("Fix the error in this cell.", true),
    ),
    (
        Command(&["shift+/"]),
        |_| {
            CommandItem::new("shortcuts", "Keyboard shortcuts")
                .group("Help")
                .keywords(["help", "keys"])
        },
        |s| s.palette.set(Some(Palette::Shortcuts)),
    ),
];

const UNDO: &str = "mod+z";
const REDO: &str = "mod+shift+z";

pub(super) fn actions(s: Session) -> Vec<(CommandItem, fn(Session))> {
    let mut entries: Vec<_> = ACTIONS
        .iter()
        .map(|(keys, describe, run)| {
            let mut item = describe(s);
            if let Some(&key) = keys.bindings().first() {
                item = item.shortcut(key);
            }
            (item, *run)
        })
        .collect();

    entries.push((
        CommandItem::new("undo", "Undo text edit")
            .group("History")
            .shortcut(UNDO),
        |s| s.history(Cell::undo_with_offset, None),
    ));
    entries.push((
        CommandItem::new("redo", "Redo text edit")
            .group("History")
            .shortcut(REDO),
        |s| s.history(Cell::redo_with_offset, None),
    ));
    entries.extend(files::file_commands());
    entries
}

pub(super) fn hint(key: &str, editing: bool) -> String {
    if let Some(alias) = match key {
        PALETTE => Some(PALETTE_COMMAND),
        DIAGNOSTICS => Some(DIAGNOSTICS_COMMAND),
        _ => None,
    } {
        return format!(
            "{} / {}{}",
            key_label(key),
            if editing { "Esc → " } else { "" },
            key_label(alias)
        );
    }
    let Some((keys, _, _)) = ACTIONS
        .iter()
        .find(|(keys, _, _)| keys.bindings().first() == Some(&key))
    else {
        return key_label(key);
    };
    let labels = keys
        .bindings()
        .iter()
        .map(|key| key_label(key))
        .collect::<Vec<_>>()
        .join(" / ");
    if editing && matches!(keys, Command(_)) {
        format!("Esc → {labels}")
    } else {
        labels
    }
}

impl Session {
    pub fn bind_keys(self) {
        // Focused controls handle Escape first (completion, snippets and selections).
        let always = KeyOptions {
            when: When::Always,
            ..Default::default()
        };
        on_key_with("escape", always, move |_| {
            if self.server_open.get_untracked() {
                self.server_open.set(false);
            } else if self.palette.get_untracked().is_some() {
                self.palette.set(None);
            } else if self.agent.custom.get_untracked() {
                self.agent.custom.set(false);
            } else if self.agent.focused.get_untracked() {
                self.toggle_agent();
            } else if self.outline.floating()
                || (!self.editing.get_untracked() && self.outline.open.get_untracked())
            {
                self.outline.open.set(false);
            } else {
                self.editing.set(false);
            }
        });
        effect(move || {
            if self.server_open.get() || self.agent.custom.get() {
                return;
            }
            for key in [PALETTE, "mod+shift+p"] {
                on_key_with(key, always, move |_| self.show_palette());
            }
            if self.agent.focused.get() {
                on_key_with("mod+shift+a", always, move |_| self.toggle_agent());
                return;
            }
            if self.palette.get().is_some() {
                return;
            }
            if self.outline.floating() {
                self.bind_outline_keys();
                return;
            }
            let navigation = KeyOptions {
                when: When::NotEditing,
                ..Default::default()
            };
            self.bind_cell_actions(navigation, None);
            on_key_with(PALETTE_COMMAND, navigation, move |_| self.show_palette());
            on_key_with(DIAGNOSTICS_COMMAND, navigation, move |_| {
                self.show_diagnostics()
            });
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
        for &(keys, _, run) in ACTIONS {
            if editor.is_some() && matches!(keys, Command(_)) {
                continue;
            }
            for &key in keys.bindings() {
                let repeat = matches!(key, "up" | "down" | "j" | "k");
                on_key_with(key, KeyOptions { repeat, ..options }, move |_| run(self));
            }
        }
        on_key_with(UNDO, options, move |_| {
            self.history(Cell::undo_with_offset, editor)
        });
        on_key_with(REDO, options, move |_| {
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
