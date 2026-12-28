//! Inspect a JSON result directly in the immutable output, one page per open branch.
use super::{Icon, control, copy_text, theme, with_copy};
use marius::notebook::Output;
use nsh_core::{element::Cursor, prelude::*};
use serde_json::Value;

const PAGE: usize = 20;

pub(super) fn render(output: &Output) -> View {
    let data = &output.0["data"]["application/json"];
    let metadata = &output.0["metadata"]["application/json"];
    let name = metadata["root"].as_str().unwrap_or("JSON");
    let budget = if metadata["expanded"] == true { 128 } else { 0 };
    let tree = node(output, data, short(name), vec![], budget);
    let output = output.clone();
    with_copy(tree, "Copy JSON", move || {
        let output = output.clone();
        copy_text(move || format!("{:#}", output.0["data"]["application/json"]));
    })
}

fn short(s: &str) -> String {
    if s.len() > 512 {
        format!("{}…", &s[..s.floor_char_boundary(512)])
    } else {
        s.to_owned()
    }
}

fn quoted(s: &str) -> String {
    Value::String(short(s)).to_string()
}

fn node(output: &Output, value: &Value, name: String, path: Vec<usize>, budget: usize) -> View {
    let (count, summary, color) = match value {
        Value::Object(map) if !map.is_empty() => (
            map.len(),
            format!(
                "{{…}}  {} {}",
                map.len(),
                if map.len() == 1 { "key" } else { "keys" }
            ),
            theme::TEXT_SECONDARY,
        ),
        Value::Array(items) if !items.is_empty() => (
            items.len(),
            format!(
                "[…]  {} {}",
                items.len(),
                if items.len() == 1 { "item" } else { "items" }
            ),
            theme::TEXT_SECONDARY,
        ),
        Value::String(s) => (0, quoted(s), theme::ACCENT),
        Value::Number(_) | Value::Bool(_) => (0, value.to_string(), theme::INFO),
        _ => (0, value.to_string(), theme::TEXT_SECONDARY),
    };
    let prefix = if name.is_empty() {
        name
    } else {
        format!("{name}: ")
    };
    let line = text(prefix)
        .font_family("monospace")
        .text_size(px(13.0))
        .line_height(px(21.0))
        .text_color(theme::TEXT)
        .child(text(summary).text_color(color));
    if count == 0 {
        return view()
            .pl(px(18.0))
            .selectable(true)
            .cursor(Cursor::Text)
            .child(line);
    }

    // Limit automatic expansion even if a notebook asks to open a very large tree.
    let open = signal(path.is_empty() || (budget > 0 && path.len() < 8));
    let child_budget = budget.saturating_sub(1) / count;
    let output = output.clone();
    let header = view()
        .test_id(&format!("json-branch-{path:?}"))
        .role(AccessibilityRole::Button)
        .accessibility_state(move || nsh_core::AccessibilityState {
            expanded: Some(open.get()),
            ..Default::default()
        })
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .cursor_pointer()
        .rounded(px(4.0))
        .hover(|s| s.bg(theme::CONTROL_HOVER))
        .on_press(move || open.update(|v| *v = !*v))
        .child(dynamic(move || {
            let icon = if open.get() {
                Icon::Chevron
            } else {
                Icon::Right
            };
            icon.draw(14.0, theme::TEXT_SECONDARY)
        }))
        .child(line);
    let start = signal(0usize);
    view().child(header).child(when(
        move || open.get(),
        move || {
            let output = output.clone();
            let path = path.clone();
            view()
                .pl(px(if path.len() < 12 { 18.0 } else { 0.0 }))
                .child((count > PAGE).then(|| pager(start, count)))
                .child(dynamic(move || {
                    children(&output, &path, start.get(), child_budget)
                }))
        },
    ))
}

fn pager(start: Signal<usize>, count: usize) -> View {
    let first = move || start.get() == 0;
    let last = move || start.get() + PAGE >= count;
    view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .child(
            control("json-prev", "Previous JSON page", move || {
                start.update(|n| *n -= PAGE)
            })
            .size(px(24.0))
            .disabled(first)
            .opacity(move || if first() { 0.35_f32 } else { 1.0 })
            .child(Icon::Left.draw(15.0, theme::TEXT)),
        )
        .child(
            text(move || {
                format!(
                    "{}–{} of {count}",
                    start.get() + 1,
                    (start.get() + PAGE).min(count)
                )
            })
            .text_size(px(12.0))
            .text_color(theme::TEXT_SECONDARY),
        )
        .child(
            control("json-next", "Next JSON page", move || {
                start.update(|n| *n += PAGE)
            })
            .size(px(24.0))
            .disabled(last)
            .opacity(move || if last() { 0.35_f32 } else { 1.0 })
            .child(Icon::Right.draw(15.0, theme::TEXT)),
        )
}

fn children(output: &Output, path: &[usize], first: usize, budget: usize) -> View {
    // Positions are stable within this immutable output, including for keys containing '/'.
    let mut parent = &output.0["data"]["application/json"];
    for &index in path {
        parent = match parent {
            Value::Object(map) => map.values().nth(index).expect("existing JSON field"),
            _ => &parent[index],
        };
    }
    let child = |index, label, value: &Value| {
        let mut next = path.to_vec();
        next.push(index);
        node(output, value, label, next, budget)
    };
    match parent {
        Value::Object(map) => view().children(
            map.iter()
                .enumerate()
                .skip(first)
                .take(PAGE)
                .map(|(i, (key, value))| child(i, quoted(key), value)),
        ),
        Value::Array(items) => view().children(
            items
                .iter()
                .enumerate()
                .skip(first)
                .take(PAGE)
                .map(|(i, value)| child(i, i.to_string(), value)),
        ),
        _ => unreachable!("only containers have children"),
    }
}
