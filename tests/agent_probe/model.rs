//! Minimal scripted Responses endpoint. Ask for the advertised tool, then echo its
//! output. The random cell value is known only to the test driving the MCP server.
use axum::{Json, Router, http::header, routing::post};
use serde_json::{Value, json};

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
    let mut input = request["input"].as_array().into_iter().flatten();
    if let Some(result) = input.rfind(|v| v["type"] == "function_call_output") {
        return message(&result["output"].to_string());
    }

    let mut call = json!({
        "type": "function_call", "id": "fc_1", "call_id": "call_1",
        "arguments": "{}", "status": "completed"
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
