//! Minimal scripted Responses endpoint. Ask for the advertised tool, then echo its
//! output. The random cell value is known only to the test driving the MCP server.
use anyhow::{Context, Result};
use axum::{Json, Router, http::header, routing::post};
use marius::agent::Program;
use serde_json::{Value, json};
use std::path::Path;
use tokio::process::Command;

pub fn router(tool: &'static str) -> Router {
    Router::new().route(
        "/v1/responses",
        post(async move |Json(request): Json<Value>| {
            let item = next_item(&request, tool);
            ([(header::CONTENT_TYPE, "text/event-stream")], stream(item))
        }),
    )
}

fn message(text: &str) -> Value {
    json!({
        "type": "message", "id": "msg_1", "role": "assistant", "status": "completed",
        "content": [{"type": "output_text", "text": text, "annotations": []}]
    })
}

fn next_item(request: &Value, tool: &str) -> Value {
    let results = request["input"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["type"] == "function_call_output")
        .collect::<Vec<_>>();
    let step = results.len();
    let (tool, args) = match (tool, step) {
        ("notebook", 0) => {
            if !request["input"]
                .to_string()
                .contains("Permissions at send time: Ask")
            {
                return message("Missing permissions");
            }
            ("list_cells", json!({}))
        }
        ("notebook", 1)
            if !results[0]["output"]
                .to_string()
                .contains("preview_complete") =>
        {
            return message("Missing preview completeness");
        }
        ("notebook", 1) => (
            "edit_cell",
            json!({"cell_id":1,"revision":0,"source":"value = 6 * 7"}),
        ),
        ("notebook", 2) => ("run_cell", json!({"cell_id":1,"revision":1})),
        ("notebook", 3 | 4)
            if !results[step - 1]["output"]
                .to_string()
                .contains("poll_required") =>
        {
            return message("Missing execution polling hint");
        }
        ("notebook", 3) => ("run_cell", json!({"cell_id":2,"revision":0})),
        ("notebook", 4) => ("read_output", json!({"cell_id":2})),
        (_, 0) => (tool, json!({})),
        _ => return message(&results.last().unwrap()["output"].to_string()),
    };
    let mut call = json!({
        "type": "function_call", "id": format!("fc_{step}"), "call_id": format!("call_{step}"),
        "arguments": args.to_string(), "status": "completed"
    });
    let flat = format!("marius_{tool}");
    for entry in request["tools"].as_array().into_iter().flatten() {
        // OpenCode prefixes tool names. Codex groups tools by server.
        if entry["name"] == flat {
            call["name"] = json!(flat);
            return call;
        }
        if entry["name"] == "mcp__marius"
            && entry["tools"]
                .as_array()
                .is_some_and(|tools| tools.iter().any(|t| t["name"] == tool))
        {
            call["namespace"] = json!("mcp__marius");
            call["name"] = json!(tool);
            return call;
        }
    }
    // Auxiliary requests such as title generation don't advertise any tools.
    message("Marius probe")
}

fn stream(item: Value) -> String {
    let mut response = json!({
        "id": "resp_1", "object": "response", "status": "in_progress",
        "created_at": 1, "model": "gpt-5.4", "output": []
    });
    let mut events = vec![
        json!({"type": "response.created", "response": response}),
        json!({"type": "response.output_item.added", "output_index": 0, "item": item}),
    ];
    if item["type"] == "message" {
        events.push(json!({
            "type": "response.output_text.delta", "output_index": 0,
            "content_index": 0, "item_id": "msg_1", "delta": item["content"][0]["text"]
        }));
    }
    events.push(json!({"type": "response.output_item.done", "output_index": 0, "item": item}));
    response["status"] = json!("completed");
    response["output"] = json!([item]);
    response["usage"] = json!({"input_tokens": 1, "output_tokens": 1, "total_tokens": 2});
    events.push(json!({"type": "response.completed", "response": response}));
    let mut body = String::new();
    for (index, mut event) in events.into_iter().enumerate() {
        event["sequence_number"] = json!(index);
        body.push_str(&format!(
            "event: {}\ndata: {event}\n\n",
            event["type"].as_str().unwrap()
        ));
    }
    body
}

pub fn agent(program: &str, home: &Path, model: &str) -> Result<Command> {
    let mut cmd = match program {
        "opencode" => Program::OpenCode,
        "codex-acp" => Program::Codex,
        _ => anyhow::bail!("Unknown test agent"),
    }
    .command()?;
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").context("missing PATH")?)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"));
    if program == "opencode" {
        cmd.env("OPENCODE_DISABLE_MODELS_FETCH", "1")
            .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
            .env("OPENCODE_CONFIG_CONTENT", serde_json::json!({
                "model": "openai/gpt-5.4",
                "enabled_providers": ["openai"],
                "provider": {
                    "openai": {"options": {"baseURL": format!("{model}/v1"), "apiKey": "fixture"}}
                },
                "permission": {
                    "*": "deny", "marius_read_cell": "ask", "marius_list_cells": "ask", "marius_edit_cell": "ask",
                    "marius_run_cell":"ask", "marius_read_output":"ask"
                }
            }).to_string());
    } else {
        std::fs::write(
            home.join("config.toml"),
            format!(
                r#"
model = "gpt-5.4"
model_provider = "fixture"
[model_providers.fixture]
name = "Local probe"
base_url = "{model}/v1"
wire_api = "responses"
"#
            ),
        )?;
        cmd.env("CODEX_HOME", home)
            .env("MODEL_PROVIDER", "fixture")
            .env("INITIAL_AGENT_MODE", "read-only");
    }
    Ok(cmd)
}
