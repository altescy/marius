use super::{CellId, Decision, Message, Review, Role, Session, ToolState};
use crate::ui::icons::Icon;
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, PartialEq)]
pub(super) enum Detail {
    Fact(Icon, String),
    Cell {
        id: CellId,
        label: String,
        source: String,
        code: bool,
    },
    Diagnostic {
        id: CellId,
        location: String,
        message: String,
    },
    Block {
        label: String,
        text: String,
    },
}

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

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn kind(data: &Value) -> String {
    let kind = match data["kind"].as_str() {
        Some("markdown") => "Markdown",
        Some("raw") => "Raw",
        _ => "Code",
    };
    let state = if data["output_stale"] == true {
        " · Stale output"
    } else if data["has_output"] == true {
        " · Output"
    } else {
        ""
    };
    format!("{kind}{state}")
}

pub(super) fn result(s: Session, card: &mut Review, data: &Value) {
    card.raw = Some(Arc::from(preview(&format!("{data:#}"), 16384)));
    let rows = &mut card.rows;
    if let Some(cells) = data["cells"].as_array() {
        let total = data["total"].as_u64().unwrap_or_default() as usize;
        card.summary = Some(if cells.len() == total {
            count(total, "cell")
        } else {
            format!("{} of {total}", cells.len())
        });
        if cells.is_empty() {
            rows.push(Detail::Fact(
                Icon::Contents,
                "No cells in this range".into(),
            ));
        }
        for c in cells {
            let index = c["index"].as_u64().unwrap_or_default() + 1;
            let source = c["preview"].as_str().unwrap_or_default();
            rows.push(Detail::Cell {
                id: CellId(c["cell_id"].as_u64().unwrap_or_default()),
                label: format!("{index} · {}", kind(c)),
                source: if source.trim().is_empty() {
                    "Empty cell".into()
                } else {
                    source.into()
                },
                code: c["kind"] == "code",
            });
        }
    } else if let Some(n) = data["cells"].as_u64() {
        card.summary = Some(count(n as usize, "cell"));
        let language = data["language"].as_str().unwrap_or_default();
        rows.push(Detail::Fact(
            Icon::Kernel,
            format!(
                "{} · {}",
                if language == "python" {
                    "Python"
                } else {
                    language
                },
                data["kernel_status"].as_str().unwrap_or_default()
            ),
        ));
        rows.push(Detail::Fact(
            Icon::Locate,
            format!("{} selected", cell(s, &data["selected_cell_id"])),
        ));
    } else if let Some(source) = data["source"].as_str() {
        card.summary = Some(count(source.lines().count(), "line"));
        rows.push(Detail::Fact(
            if data["kind"] == "code" {
                Icon::Code
            } else {
                Icon::Notebook
            },
            kind(data),
        ));
        card.body = if source.is_empty() {
            "Empty cell".into()
        } else {
            preview(source, 8192)
        };
    } else if let Some(entries) = data["diagnostics"].as_array() {
        card.summary = Some(count(entries.len(), "issue"));
        if entries.is_empty() {
            rows.push(Detail::Fact(Icon::Complete, "No diagnostics".into()));
        }
        for entry in entries {
            rows.push(Detail::Diagnostic {
                id: CellId(entry["cell_id"].as_u64().unwrap_or_default()),
                location: format!("{} · Line {}", cell(s, &entry["cell_id"]), entry["line"]),
                message: entry["message"].as_str().unwrap_or_default().into(),
            });
        }
    } else if let Some(blocks) = data["blocks"].as_array() {
        if data["output_stale"] == true {
            rows.push(Detail::Fact(
                Icon::Warning,
                "Output predates the latest edit".into(),
            ));
        }
        if blocks.is_empty() {
            rows.push(Detail::Fact(
                Icon::Notebook,
                "No output in this range".into(),
            ));
        }
        let offset = data["offset"].as_u64().unwrap_or_default();
        card.body.clear();
        for (i, block) in blocks.iter().enumerate() {
            rows.push(Detail::Block {
                label: format!("Output {} of {}", offset + i as u64 + 1, data["total"]),
                text: block.as_str().unwrap_or_default().into(),
            });
        }
    } else if data["execution_id"].is_number() && card.execution.is_none() {
        let name = cell(s, &data["cell_id"]);
        let status = data["status"].as_str().unwrap_or_default();
        card.summary = Some(name.clone());
        rows.push(Detail::Fact(Icon::Play, format!("{name} · {status}")));
    } else if data["status"] == "unchanged" {
        card.body = "No changes".into();
    }
}

// Some agents wrap MCP calls in a second ACP "execute" call. Only collapse
// successful wrappers when the notebook has actually recorded each tool.
// This is presentation logic and must never participate in granting permission.
fn redundant(messages: &[Message], request: u64, output: &Value) -> bool {
    let Some(calls) = output
        .pointer("/metadata/toolCalls")
        .and_then(Value::as_array)
    else {
        return false;
    };
    let mut observed = messages.iter().filter_map(|m| match &m.role {
        Role::Activity(c) if c.id > request => c.tool,
        _ => None,
    });
    !calls.is_empty()
        && calls.iter().all(|call| {
            call["status"] == "completed"
                && call["tool"]
                    .as_str()
                    .and_then(|t| t.strip_prefix("marius."))
                    .is_some_and(|tool| observed.any(|name| name == tool))
        })
}

pub(in crate::ui) fn activity(
    s: Session,
    id: String,
    title: String,
    state: ToolState,
    input: Option<&Value>,
    output: Option<&Value>,
) {
    let a = s.agent;
    let request = a.external.with(|calls| {
        let n = *calls.entry(id.clone()).or_insert_with(|| a.next_id());
        if matches!(state, ToolState::Completed | ToolState::Failed) {
            calls.remove(&id);
        }
        n
    });
    if title == "execute"
        && state == ToolState::Completed
        && output.is_some_and(|v| {
            a.messages
                .with_untracked(|items| redundant(items, request, v))
        })
    {
        a.messages.update(|items| {
            items.retain(|m| !matches!(&m.role, Role::Activity(c) if c.id == request))
        });
        return;
    }
    let mut card = Review::new(s, request, None, &title, "", String::new());
    external(&mut card, input, output);
    let status = match state {
        ToolState::Queued => Decision::Queued,
        ToolState::Running => Decision::Running,
        ToolState::Failed => {
            card.error = Some("Tool failed".into());
            Decision::Completed
        }
        ToolState::Completed => Decision::Completed,
    };
    a.record(card, status);
}

fn result_text(data: &Value) -> Option<String> {
    if let Some(text) = data.as_str() {
        // Some ACP tools encode a structured response as a string.
        if text.trim_start().starts_with(['{', '['])
            && let Ok(value) = serde_json::from_str::<Value>(text)
        {
            return readable_content(&value);
        }
        return Some(preview(text, 4096));
    }
    readable_content(data)
}

fn readable_content(data: &Value) -> Option<String> {
    if let Some(items) = data.as_array().or_else(|| data["content"].as_array()) {
        let lines = items
            .iter()
            .take(16)
            .filter_map(|v| v.as_str().or_else(|| v["text"].as_str()))
            .collect::<Vec<_>>();
        if !lines.is_empty() {
            return Some(preview(&lines.join("\n"), 4096));
        }
    }
    ["error", "output", "text", "message", "result"]
        .iter()
        .find_map(|key| data[*key].as_str())
        .map(|text| preview(text, 4096))
}

fn external(card: &mut Review, input: Option<&Value>, output: Option<&Value>) {
    if input.is_none() && output.is_none() {
        return;
    }
    card.raw = Some(Arc::from(preview(
        &format!("{:#}", serde_json::json!({"input":input,"output":output})),
        16384,
    )));
    if let Some(data) = input {
        for (key, label) in [
            ("command", "Command"),
            ("query", "Search"),
            ("url", "URL"),
            ("filePath", "File"),
            ("path", "Path"),
            ("code", "Code"),
        ] {
            if let Some(text) = data[key].as_str() {
                if card.title == "execute" && key == "code" {
                    card.title = if text.contains("tools.marius.") {
                        "Notebook tools"
                    } else {
                        "Execute code"
                    }
                    .into();
                }
                card.rows.push(Detail::Block {
                    label: label.into(),
                    text: preview(text, 2048),
                });
            }
        }
    }
    if let Some(data) = output {
        let value = data.get("output").unwrap_or(data);
        if let Some(text) = result_text(value).filter(|text| !text.trim().is_empty()) {
            card.rows.push(Detail::Block {
                label: "Result".into(),
                text,
            });
        } else if let Some(calls) = data
            .pointer("/metadata/toolCalls")
            .and_then(Value::as_array)
        {
            for call in calls.iter().take(16) {
                if let Some(tool) = call["tool"].as_str() {
                    let status = call["status"].as_str().unwrap_or_default();
                    let name = tool
                        .strip_prefix("marius.")
                        .unwrap_or(tool)
                        .replace('_', " ");
                    let icon = match status {
                        "completed" => Icon::Complete,
                        "failed" => Icon::Warning,
                        _ => Icon::Code,
                    };
                    let label = if status.is_empty() || status == "completed" {
                        name
                    } else {
                        format!("{name} · {status}")
                    };
                    card.rows.push(Detail::Fact(icon, label));
                }
            }
        }
    }
    if card.rows.is_empty() {
        card.rows
            .push(Detail::Fact(Icon::Code, "Details available in JSON".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn external_result_prefers_readable_text_over_serialized_metadata() {
        let encoded=json!({"metadata":{"truncated":false},"content":[{"type":"text","text":"Found two cells"}]}).to_string();
        assert_eq!(
            result_text(&json!(encoded)).as_deref(),
            Some("Found two cells")
        );
        assert_eq!(
            result_text(&json!(r#"{"metadata":{"truncated":false}}"#)),
            None
        );
        assert_eq!(
            result_text(&json!("plain text")).as_deref(),
            Some("plain text")
        );
    }
}
