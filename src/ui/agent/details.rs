use super::{CellId, Review, Session};
use serde_json::Value;
use std::sync::Arc;

fn preview(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        text.into()
    } else {
        format!("{}…", &text[..text.floor_char_boundary(limit)])
    }
}

fn cell(s: Session, id: &Value) -> String {
    id.as_u64()
        .and_then(|id| s.index_of(CellId(id)))
        .map_or_else(|| "Cell".into(), |i| format!("Cell {}", i + 1))
}

fn kind(data: &Value) -> &'static str {
    match data["kind"].as_str() {
        Some("markdown") => "Markdown",
        Some("raw") => "Raw",
        _ => "Code",
    }
}

fn output_state(data: &Value) -> &'static str {
    if data["output_stale"] == true {
        " · Stale output"
    } else if data["has_output"] == true {
        " · Output"
    } else {
        ""
    }
}

pub(super) fn result(s: Session, card: &mut Review, data: &Value) {
    card.raw = Some(Arc::from(preview(&format!("{data:#}"), 16384)));
    let rows = &mut card.rows;
    if let Some(cells) = data["cells"].as_array() {
        rows.push((
            "Cells".into(),
            format!("{} of {}", cells.len(), data["total"]),
        ));
        for c in cells {
            let index = c["index"].as_u64().unwrap_or_default() + 1;
            rows.push((
                format!("{index} · {}{}", kind(c), output_state(c)),
                c["preview"].as_str().unwrap_or_default().into(),
            ));
        }
    } else if let Some(count) = data["cells"].as_u64() {
        rows.push((
            "Cells".into(),
            format!("{count} · {} selected", cell(s, &data["selected_cell_id"])),
        ));
        rows.push((
            "Kernel".into(),
            format!(
                "{} · {}",
                data["language"].as_str().unwrap_or_default(),
                data["kernel_status"].as_str().unwrap_or_default()
            ),
        ));
    } else if let Some(source) = data["source"].as_str() {
        rows.push((
            format!("{}{}", kind(data), output_state(data)),
            format!("Revision {}", data["revision"]),
        ));
        card.body = preview(source, 8192);
    } else if let Some(entries) = data["diagnostics"].as_array() {
        if entries.is_empty() {
            card.body = "No diagnostics".into();
        }
        for entry in entries {
            rows.push((
                format!("{} · Line {}", cell(s, &entry["cell_id"]), entry["line"]),
                entry["message"].as_str().unwrap_or_default().into(),
            ));
        }
    } else if let Some(blocks) = data["blocks"].as_array() {
        rows.push((
            format!("Outputs{}", output_state(data)),
            format!("{} of {}", blocks.len(), data["total"]),
        ));
    } else if data["execution_id"].is_number() {
        if card.execution.is_none() {
            rows.push((
                cell(s, &data["cell_id"]),
                data["status"].as_str().unwrap_or_default().into(),
            ));
        }
    } else if data["status"] == "unchanged" {
        card.body = "No changes".into();
    } else if data["status"] == "applied" {
        rows.push(("Edit".into(), "Applied".into()));
    }
}

fn fields(rows: &mut Vec<(String, String)>, label: &str, data: &Value, depth: usize) {
    if rows.len() >= 24 {
        return;
    }
    match data {
        Value::Object(map) if depth < 4 => {
            for (key, value) in map.iter().take(24) {
                if rows.len() >= 24 {
                    break;
                }
                fields(
                    rows,
                    &format!("{label} · {}", preview(key, 64)),
                    value,
                    depth + 1,
                );
            }
        }
        Value::Array(values) if depth < 4 => {
            for value in values.iter().take(10) {
                fields(rows, label, value, depth + 1);
            }
        }
        Value::Array(_) | Value::Object(_) => rows.push((label.into(), "See JSON".into())),
        Value::Null => {}
        Value::String(text) => rows.push((label.into(), preview(text, 2048))),
        other => rows.push((label.into(), other.to_string())),
    }
}

pub(super) fn external(card: &mut Review, input: Option<&Value>, output: Option<&Value>) {
    if input.is_none() && output.is_none() {
        return;
    }
    for (label, value) in [("Input", input), ("Result", output)] {
        if let Some(data) = value {
            fields(&mut card.rows, label, data, 0);
        }
    }
    card.raw = Some(Arc::from(preview(
        &format!("{:#}", serde_json::json!({"input":input,"output":output})),
        16384,
    )));
}
