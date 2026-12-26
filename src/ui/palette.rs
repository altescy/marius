use marius::notebook::CellId;
use nsh_base::{
    Command, CommandApi, CommandEntry, CommandGroup, CommandItem, EditorDiagnosticSeverity,
    EditorPosition, EditorSelection, command,
};
use nsh_core::{
    keymap::{OverFocused, When},
    prelude::*,
};

use super::{icons::Icon, session::Session, shortcuts, theme};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Palette {
    Commands,
    Shortcuts,
    Diagnostics,
}

impl Session {
    fn remember_command(self, id: &SharedString) {
        if id == "commands" || id == "shortcuts" {
            return;
        }
        self.recent_commands.with(|recent| {
            recent.retain(|other| other != id);
            recent.insert(0, id.clone());
            recent.truncate(3);
        });
    }

    pub fn show_diagnostics(self) {
        self.palette.set(Some(Palette::Diagnostics));
    }

    pub fn show_palette(self) {
        if !self.server_open.get_untracked() {
            if self.outline.floating() {
                self.outline.open.set(false);
            }
            self.palette
                .update(|open| *open = open.is_none().then_some(Palette::Commands));
        }
    }
}

fn commands(s: Session) -> Vec<(CommandItem, fn(Session))> {
    let mut entries = shortcuts::actions(s);
    if s.palette.get() == Some(Palette::Shortcuts) {
        entries.retain(|(item, _)| item.shortcut.is_some() && item.id != "shortcuts");
        entries.push((
            CommandItem::new("commands", "Search all commands")
                .group("Help")
                .shortcut(shortcuts::PALETTE),
            Session::show_palette,
        ));
    }
    entries
}

// Prefer literal matches and word initials ("rca" for Run Cell and Advance)
// over a loose subsequence. Keep commands within each rank in menu order.
fn rank(item: &CommandItem, query: &str, mode: Palette) -> Option<u8> {
    let label = item.label.to_lowercase();
    if label.contains(query)
        || item
            .keywords
            .iter()
            .any(|k| k.to_lowercase().contains(query))
    {
        return Some(0);
    }
    if mode == Palette::Diagnostics || query.len() < 2 {
        return None;
    }
    let matches = |mut chars: std::str::Chars<'_>| query.chars().all(|c| chars.any(|v| v == c));
    let initials: String = label
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .collect();
    if matches(initials.chars()) {
        Some(1)
    } else {
        matches(label.chars()).then_some(2)
    }
}

fn visible_items<T>(
    entries: &[(CommandItem, T)],
    mode: Palette,
    query: &str,
    recent: &[SharedString],
) -> Vec<CommandItem> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        let mut items = Vec::with_capacity(entries.len());
        if mode == Palette::Commands {
            for id in recent {
                if let Some((item, _)) = entries.iter().find(|(item, _)| item.id == *id) {
                    items.push(item.clone().group("Recent"));
                }
            }
        }
        items.extend(
            entries
                .iter()
                .filter(|(item, _)| mode != Palette::Commands || !recent.contains(&item.id))
                .map(|(item, _)| item.clone()),
        );
        return items;
    }
    let mut matches: Vec<_> = entries
        .iter()
        .filter_map(|(item, _)| Some((rank(item, &query, mode)?, item)))
        .collect();
    matches.sort_by_key(|(rank, _)| *rank);
    matches.into_iter().map(|(_, item)| item.clone()).collect()
}

const ITEM_HEIGHT: f32 = 36.0;
const DIAGNOSTIC_HEIGHT: f32 = 54.0;

fn group_header(group: &CommandGroup) -> View {
    view()
        .h(px(30.0))
        .flex_row()
        .items_center()
        .px(px(12.0))
        .gap(px(10.0))
        .child(
            text(group.heading.clone())
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::ACCENT),
        )
        .child(view().flex_1().h(px(1.0)).bg(theme::BORDER))
}

fn row(entry: &CommandEntry, editing: bool) -> View {
    // The renderer has its own slot inside the highlighted option.
    view()
        .h(px(ITEM_HEIGHT))
        .flex_row()
        .items_center()
        .pl(px(24.0))
        .pr(px(12.0))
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
        .child(entry.shortcut.as_deref().map(|keys| {
            text(shortcuts::hint(keys, editing))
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
        mode @ (Palette::Commands | Palette::Shortcuts) => {
            Some(panel(s, mode, commands, move |act| act(s)).into_element())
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

fn footer() -> View {
    view()
        .border_t_1()
        .border_color(theme::BORDER)
        .pt(px(8.0))
        .px(px(12.0))
        .flex_row()
        .justify_between()
        .children(
            [
                "↑ ↓  or  Ctrl+P / Ctrl+N    Navigate",
                "Enter    Select",
                "Esc    Clear / close",
            ]
            .into_iter()
            .map(|label| {
                text(label)
                    .text_size(px(12.0))
                    .text_color(theme::TEXT_SECONDARY)
                    .into_element()
            }),
        )
}

fn panel<T: PartialEq + Copy + 'static>(
    s: Session,
    mode: Palette,
    choices: fn(Session) -> Vec<(CommandItem, T)>,
    select: impl Fn(T) + 'static,
) -> impl IntoElement {
    let entries = computed(move || choices(s));
    let query = signal(SharedString::default());
    let items = computed(move || {
        entries.with(|entries| {
            s.recent_commands
                .with(|recent| visible_items(entries, mode, &query.get(), recent))
        })
    });
    let handle = component_ref::<Command>();
    let highlighted = stored(None::<SharedString>);
    // Use the same filtered, enabled rows and highlight as the built-in arrow keys.
    for (key, forward) in [("ctrl+n", true), ("ctrl+p", false)] {
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                over_focused: OverFocused::Always,
                repeat: true,
                ..Default::default()
            },
            move |_| {
                let current = highlighted.get();
                let next = items.with_untracked(|items| {
                    let pos = items
                        .iter()
                        .position(|item| Some(&item.id) == current.as_ref());
                    let split = pos.map_or(0, |i| i + usize::from(forward));
                    let (before, after) = items.split_at(split);
                    let mut enabled = after.iter().chain(before).filter(|item| !item.disabled);
                    if forward {
                        enabled.next()
                    } else {
                        enabled.next_back()
                    }
                    .map(|item| item.id.to_string())
                });
                if let Some(id) = next
                    && let Some(api) = handle.api::<CommandApi>()
                {
                    api.highlight(id);
                }
            },
        );
    }
    let editing = s.editing.get_untracked();
    let (id, title, close, placeholder, empty, height, width) = match mode {
        Palette::Commands => (
            "palette",
            "Commands",
            "Close commands",
            "Search commands…",
            "No matching commands",
            ITEM_HEIGHT,
            530.0,
        ),
        Palette::Shortcuts => (
            "shortcuts",
            "Keyboard shortcuts",
            "Close shortcuts",
            "Search keyboard shortcuts…",
            "No matching shortcuts",
            ITEM_HEIGHT,
            530.0,
        ),
        Palette::Diagnostics => (
            "diagnostic-list",
            "Notebook diagnostics",
            "Close diagnostics",
            "Filter diagnostics…",
            "No matching diagnostics",
            DIAGNOSTIC_HEIGHT,
            660.0,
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
                        .component_ref(&handle)
                        .items(move || items.get())
                        .searchable(true)
                        .filterable(false)
                        .query(move || Some(query.get()))
                        .on_query_change(move |value: &SharedString| query.set(value.clone()))
                        .on_highlight_change(move |id: &Option<SharedString>| {
                            highlighted.replace(id.clone());
                        })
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
                        .render_group(group_header)
                        .item_class("focus:bg-accent")
                        .item_style(move |item| {
                            item.h(px(height)).justify_center().rounded(px(7.0))
                        })
                        .render_item(move |entry: &CommandEntry| match mode {
                            Palette::Diagnostics => diagnostic_row(entry),
                            _ => row(entry, editing),
                        })
                        .footer(footer())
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
                                    .find(|(item, _)| item.id == *id && !item.disabled)
                                    .map(|(_, action)| *action)
                            });
                            if let Some(action) = action {
                                if mode != Palette::Diagnostics {
                                    s.remember_command(id);
                                }
                                s.palette.set(None);
                                select(action);
                            }
                        })
                        .flex_shrink(1.0)
                        .w_full(),
                ),
        )
}
