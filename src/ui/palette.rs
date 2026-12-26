use marius::notebook::{CellId, Kind};
use nsh_base::{
    CommandEntry, CommandItem, EditorDiagnosticSeverity, EditorPosition, EditorSelection, command,
};
use nsh_core::{element::set_color_scheme, platform::Appearance, prelude::*};

use super::{execution::AfterRun, files::Open, icons::Icon, session::Session, theme};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Palette {
    Commands,
    Diagnostics,
}

impl Session {
    pub fn show_diagnostics(self) {
        self.palette.set(Some(Palette::Diagnostics));
    }

    pub fn show_palette(self) {
        if !self.server_open.get_untracked() {
            self.palette
                .update(|open| *open = open.is_none().then_some(Palette::Commands));
        }
    }
}

type Action = (CommandItem, fn(Session));

fn actions(s: Session) -> Vec<Action> {
    let group = |name: &'static str| {
        move |id: &'static str, label: &'static str| CommandItem::new(id, label).group(name)
    };
    let run = group("Execution");
    let cell = group("Cell");
    let file = group("Notebook");
    let tools = group("Editing");
    let kernel = group("Kernel");
    let index = s.selected.get();
    let row = s.current();
    let (no_output, no_count) = row
        .cell
        .with(|cell| (cell.outputs.is_empty(), cell.count.is_none()));
    let appearance = group("Appearance");
    let theme = |id, label| appearance(id, label).keywords(["theme", "appearance"]);
    vec![
        (run("run", "Run cell").shortcut("mod+enter"), |s| {
            s.run(AfterRun::Stay)
        }),
        (
            run("next", "Run cell and advance").shortcut("shift+enter"),
            |s| s.run(AfterRun::Advance),
        ),
        (
            run("insert-next", "Run cell and insert below").shortcut("alt+enter"),
            |s| s.run(AfterRun::Insert),
        ),
        (
            run("interrupt", "Interrupt execution")
                .keywords(["stop", "kernel"])
                .disabled(!s.can_interrupt()),
            Session::interrupt,
        ),
        (
            run("restart", "Restart kernel").disabled(!s.runtime.connected()),
            Session::restart,
        ),
        (
            cell("above", "Insert code cell above").shortcut("a"),
            Session::insert_above,
        ),
        (cell("code", "Insert code cell below").shortcut("b"), |s| {
            s.insert(Kind::Code)
        }),
        (cell("markdown", "Insert Markdown cell"), |s| {
            s.insert(Kind::Markdown)
        }),
        (cell("raw", "Insert raw cell"), |s| s.insert(Kind::Raw)),
        (cell("as-code", "Change cell to code").shortcut("y"), |s| {
            s.change_kind(Kind::Code)
        }),
        (
            cell("as-markdown", "Change cell to Markdown").shortcut("m"),
            |s| s.change_kind(Kind::Markdown),
        ),
        (cell("as-raw", "Change cell to raw"), |s| {
            s.change_kind(Kind::Raw)
        }),
        (
            cell("up", "Move cell up")
                .shortcut("alt+up")
                .disabled(index == 0),
            |s| s.move_cell(-1),
        ),
        (
            cell("down", "Move cell down")
                .shortcut("alt+down")
                .disabled(index + 1 == s.len()),
            |s| s.move_cell(1),
        ),
        (
            cell("toggle-output", row.output_toggle_label())
                .keywords(["fold", "hide", "expand"])
                .disabled(no_output),
            |s| s.current().toggle_output(),
        ),
        (
            cell("clear", "Clear cell output").disabled(no_output && no_count),
            Session::clear,
        ),
        (
            cell("delete", "Delete cell").shortcut("delete"),
            Session::delete,
        ),
        (file("new", "New notebook").shortcut("mod+n"), |s| {
            s.open(Open::Blank)
        }),
        (file("open", "Open notebook").shortcut("mod+o"), |s| {
            s.open(Open::Choose)
        }),
        (file("save", "Save notebook").shortcut("mod+s"), |s| {
            s.save(false)
        }),
        (
            file("save-as", "Save notebook as…").shortcut("mod+shift+s"),
            |s| s.save(true),
        ),
        (file("first", "Go to first cell").shortcut("mod+up"), |s| {
            s.jump(0)
        }),
        (file("last", "Go to last cell").shortcut("mod+down"), |s| {
            s.jump(s.len() - 1)
        }),
        (
            tools("format", "Format cell with Ruff").shortcut("mod+shift+f"),
            Session::format_cell,
        ),
        (
            tools(
                "tools",
                if s.assist.enabled() {
                    "Disable Python tools"
                } else {
                    "Enable Python tools"
                },
            )
            .keywords(["LSP", "completion", "diagnostics"]),
            Session::toggle_tools,
        ),
        (
            tools("tool-errors", "Show Python tool errors")
                .keywords(["setup", "linter", "LSP"])
                .disabled(!s.assist.has_errors()),
            Session::show_tool_errors,
        ),
        (
            tools(
                "numbers",
                if s.line_numbers.get() {
                    "Hide editor line numbers"
                } else {
                    "Show editor line numbers"
                },
            )
            .shortcut("l"),
            Session::toggle_line_numbers,
        ),
        (
            kernel("python", "Choose kernel or Python interpreter"),
            Session::environment_menu,
        ),
        (
            kernel("uv", "Create Python environment with uv"),
            Session::create_environment,
        ),
        (kernel("remote", "Connect to Jupyter Server…"), |s| {
            s.server_open.set(true)
        }),
        (
            kernel("disconnect", "Disconnect from Jupyter Server").disabled(!s.kernels.remote()),
            Session::disconnect,
        ),
        (
            kernel("spec", "Open local kernel.json…").keywords(["Julia", "R", "kernelspec"]),
            Session::open_spec,
        ),
        (theme("dark", "Dark mode"), |_| {
            set_color_scheme(Appearance::Dark)
        }),
        (theme("light", "Light mode"), |_| {
            set_color_scheme(Appearance::Light)
        }),
        (theme("system", "Use system appearance"), |_| {
            set_color_scheme(Appearance::System)
        }),
    ]
}

const ITEM_HEIGHT: f32 = 36.0;
const DIAGNOSTIC_HEIGHT: f32 = 54.0;

fn row(entry: &CommandEntry) -> View {
    // The renderer has its own slot inside the highlighted option.
    view()
        .h(px(ITEM_HEIGHT))
        .flex_row()
        .items_center()
        .px(px(12.0))
        .child(
            text(entry.label.clone())
                .test_id(&format!("command-label-{}", entry.id))
                .flex_1()
                .text_size(px(14.0))
                .text_color(if entry.disabled {
                    theme::TEXT_SECONDARY
                } else {
                    theme::TEXT
                }),
        )
        .child(entry.shortcut_label.clone().map(|keys| {
            text(keys)
                .test_id(&format!("command-keys-{}", entry.id))
                .text_color(theme::TEXT_SECONDARY)
                .text_size(px(12.0))
        }))
}

fn diagnostics(s: Session) -> Vec<(CommandItem, (CellId, EditorPosition))> {
    let mut entries = vec![];
    s.rows.with(|rows| {
        for (index, row) in rows.values().enumerate() {
            row.diagnostics.with(|items| {
                for (i, item) in items.iter().enumerate() {
                    let pos = item.range.start;
                    let level = if item.severity == EditorDiagnosticSeverity::Error {
                        "Error"
                    } else {
                        "Warning"
                    };
                    let label = format!(
                        "{level}    Cell {}    Ln {}, Col {}    {}\n{}",
                        index + 1,
                        pos.line + 1,
                        pos.column + 1,
                        item.source.as_deref().unwrap_or_default(),
                        item.message
                    );
                    let id = format!("diagnostic-{}-{i}", row.id.0);
                    entries.push((CommandItem::new(id, label), (row.id, pos)));
                }
            });
        }
    });
    entries
}

fn diagnostic_row(entry: &CommandEntry) -> View {
    let (location, message) = entry.label.split_once('\n').unwrap_or_default();
    view()
        .h(px(DIAGNOSTIC_HEIGHT))
        .px(px(12.0))
        .justify_center()
        .gap(px(3.0))
        .tooltip(super::toolbar::hint(message.to_owned()).max_w(px(520.0)))
        .child(
            text(location.to_owned())
                .test_id(&entry.id)
                .text_size(px(12.0))
                .text_color(if location.starts_with("Error") {
                    theme::ERROR
                } else {
                    theme::TEXT_SECONDARY
                }),
        )
        .child(
            text(message.replace('\n', " "))
                .truncate()
                .text_size(px(14.0))
                .text_color(theme::TEXT),
        )
}

pub(super) fn render(s: Session) -> impl IntoElement {
    dynamic(move || match s.palette.get()? {
        Palette::Commands => {
            Some(panel(s, Palette::Commands, actions, move |act| act(s)).into_element())
        }
        Palette::Diagnostics => Some(
            panel(s, Palette::Diagnostics, diagnostics, move |(id, pos)| {
                if let Some(index) = s.rows.with_untracked(|rows| rows.get_index_of(&id)) {
                    s.jump(index);
                    s.current()
                        .selections
                        .set(vec![EditorSelection::caret(pos)]);
                    s.editing.set(true);
                }
            })
            .into_element(),
        ),
    })
}

fn panel<T: PartialEq + Copy + 'static>(
    s: Session,
    mode: Palette,
    choices: fn(Session) -> Vec<(CommandItem, T)>,
    select: impl Fn(T) + 'static,
) -> impl IntoElement {
    let entries = computed(move || choices(s));
    let (id, title, close, placeholder, empty, height, width, render) = match mode {
        Palette::Commands => (
            "palette",
            "Commands",
            "Close commands",
            "Search commands…",
            "No matching commands",
            ITEM_HEIGHT,
            530.0,
            row as fn(&CommandEntry) -> View,
        ),
        Palette::Diagnostics => (
            "diagnostic-list",
            "Notebook diagnostics",
            "Close diagnostics",
            "Filter diagnostics…",
            "No matching diagnostics",
            DIAGNOSTIC_HEIGHT,
            660.0,
            diagnostic_row as fn(&CommandEntry) -> View,
        ),
    };
    view()
        .absolute()
        .inset_0()
        .items_center()
        .pt(px(68.0))
        .pb(px(20.0))
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(theme::scrim())
                .on_press(move || s.palette.set(None)),
        )
        .child(
            view()
                .test_id("command-panel")
                .w(px(width))
                .max_h(px(434.0))
                .flex_shrink(1.0)
                .rounded(px(14.0))
                .border_1()
                .border_color(theme::BORDER)
                .bg(theme::POPOVER)
                .p(px(8.0))
                .child(
                    command()
                        .test_id(id)
                        .accessibility_label(title)
                        .items(move || {
                            entries.with(|items| {
                                items
                                    .iter()
                                    .map(|(item, _)| item.clone())
                                    .collect::<Vec<_>>()
                            })
                        })
                        .searchable(true)
                        .filterable(true)
                        .auto_focus(true)
                        .placeholder(placeholder)
                        .search_prefix(Icon::Search.draw(20.0, theme::TEXT_SECONDARY))
                        .search_suffix(
                            super::toolbar::control("close-commands", close, move || {
                                s.palette.set(None)
                            })
                            .child(Icon::Close.draw(16.0, theme::TEXT_SECONDARY)),
                        )
                        .search_bar_style(|bar| {
                            bar.flex_row()
                                .items_center()
                                .gap(px(10.0))
                                .h(px(46.0))
                                .pl(px(10.0))
                                .pr(px(3.0))
                                .border_b_1()
                                .border_color(theme::BORDER)
                        })
                        .search_style(|field| {
                            field
                                .flex_1()
                                .text_size(px(15.0))
                                .text_color(theme::TEXT)
                                .placeholder_color(theme::TEXT_SECONDARY)
                        })
                        .separator(false)
                        .group_style(|group| {
                            group
                                .h(px(34.0))
                                .px(px(12.0))
                                .justify_center()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::TEXT_SECONDARY)
                        })
                        .item_class("focus:bg-accent")
                        .item_style(move |item| {
                            item.h(px(height)).justify_center().rounded(px(7.0))
                        })
                        .render_item(render)
                        .empty(
                            text(empty)
                                .p(px(18.0))
                                .text_size(px(14.0))
                                .text_color(theme::TEXT_SECONDARY),
                        )
                        .on_cancel(move || s.palette.set(None))
                        .on_select(move |id: &SharedString| {
                            let action = entries.with_untracked(|items| {
                                items
                                    .iter()
                                    .find(|(item, _)| item.id == *id)
                                    .map(|(_, action)| *action)
                            });
                            s.palette.set(None);
                            if let Some(action) = action {
                                select(action);
                            }
                        })
                        .flex_shrink(1.0)
                        .w_full(),
                ),
        )
}
