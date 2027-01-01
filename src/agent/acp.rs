use super::{Command, Event, Events, Models, ToolState};
use agent_client_protocol::{
    self as acp, ByteStreams, Client, schema::ProtocolVersion, v1::schema::*,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::timeout,
};
use tokio_util::{
    compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt},
    sync::CancellationToken,
};

fn models(options: Vec<SessionConfigOption>) -> Models {
    for option in options {
        if matches!(option.category, Some(SessionConfigOptionCategory::Model))
            && let SessionConfigKind::Select(select) = option.kind
        {
            let entries = match select.options {
                SessionConfigSelectOptions::Ungrouped(items) => items,
                SessionConfigSelectOptions::Grouped(groups) => {
                    groups.into_iter().flat_map(|g| g.options).collect()
                }
                _ => continue,
            };
            return Models {
                id: option.id.0.to_string(),
                current: select.current_value.0.to_string(),
                options: entries
                    .into_iter()
                    .map(|e| (e.value.0.to_string(), e.name))
                    .collect(),
            };
        }
    }
    Models::default()
}

// ACP permission requests are partial updates. Codex can send just the call ID.
#[derive(Default)]
struct Session {
    id: Option<SessionId>,
    calls: HashMap<ToolCallId, Call>,
}

#[derive(Default, Clone)]
struct Call {
    title: String,
    name: Option<String>,
    input: Option<serde_json::Value>,
    mcp: bool,
    status: ToolCallStatus,
    output: Option<serde_json::Value>,
}

fn notebook_tool(name: &str) -> bool {
    matches!(
        name,
        "get_notebook"
            | "list_cells"
            | "read_cell"
            | "read_output"
            | "get_diagnostics"
            | "insert_cell"
            | "edit_cell"
            | "delete_cell"
            | "move_cell"
            | "run_cell"
            | "get_execution_status"
    )
}

// Bound chat history independently of the full inputs used for permission checks.
fn bounded(data: &serde_json::Value) -> serde_json::Value {
    let mut buf = [0u8; 16384];
    if serde_json::to_writer(&mut buf[..], data).is_ok() {
        data.clone()
    } else {
        serde_json::Value::String("Large payload omitted".into())
    }
}

fn tool_result(
    raw: Option<serde_json::Value>,
    content: Vec<ToolCallContent>,
) -> Option<serde_json::Value> {
    if let Some(value) = raw {
        return Some(bounded(&value));
    }
    let mut text = String::new();
    for block in content {
        if let ToolCallContent::Content(item) = block
            && let ContentBlock::Text(part) = item.content
        {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&part.text);
            if text.len() > 16384 {
                break;
            }
        }
    }
    (!text.is_empty()).then(|| bounded(&serde_json::Value::String(text)))
}

impl Call {
    fn activity(&self, id: &ToolCallId) -> Event {
        let state = match self.status {
            ToolCallStatus::Pending => ToolState::Queued,
            ToolCallStatus::Completed => ToolState::Completed,
            ToolCallStatus::Failed => ToolState::Failed,
            _ => ToolState::Running,
        };
        let notebook = self.notebook();
        Event::Activity {
            id: id.0.to_string(),
            title: self.title.chars().take(256).collect(),
            state,
            notebook,
            input: if notebook {
                None
            } else {
                self.input.as_ref().map(bounded)
            },
            output: if notebook { None } else { self.output.clone() },
        }
    }
    // Never use the human-readable title alone to grant permission.
    fn notebook(&self) -> bool {
        if self.mcp
            && let Some(input) = &self.input
        {
            return input["server"] == "marius"
                && input["tool"].as_str().is_some_and(notebook_tool);
        }
        self.name.as_deref().is_some_and(|name| {
            self.title == name && name.strip_prefix("marius_").is_some_and(notebook_tool)
        })
    }
    fn matches_request(&self, fields: &ToolCallUpdateFields) -> bool {
        self.notebook()
            && (self.mcp
                || (fields.name.is_some()
                    && fields.raw_input.is_some()
                    && fields.kind == Some(ToolKind::Other)))
            && fields
                .name
                .as_ref()
                .is_none_or(|name| Some(name) == self.name.as_ref())
            && fields.title.as_ref().is_none_or(|t| t == &self.title)
            && fields
                .raw_input
                .as_ref()
                .is_none_or(|v| Some(v) == self.input.as_ref())
    }
}

async fn permission(
    events: &Events,
    session: &Mutex<Session>,
    req: RequestPermissionRequest,
) -> RequestPermissionResponse {
    let cancel = RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled);
    let Some(turn) = events.active() else {
        return cancel;
    };
    let previous = {
        let session = session.lock().unwrap();
        if session.id.as_ref() != Some(&req.session_id) {
            return cancel;
        }
        session
            .calls
            .get(&req.tool_call.tool_call_id)
            .cloned()
            .unwrap_or_default()
    };
    let fields = req.tool_call.fields;
    // Dispatch to our MCP endpoint, which independently checks every operation.
    // Never persist an agent-side approval, even for a trusted notebook tool.
    let mcp_approval = req.meta.as_ref().is_some_and(|meta| {
        meta.get("is_mcp_tool_approval").and_then(|v| v.as_bool()) == Some(true)
    });
    let notebook = previous.mcp == mcp_approval && previous.matches_request(&fields);
    let title = fields.title.or(fields.name).unwrap_or(previous.title);
    let details = fields
        .raw_input
        .or(previous.input)
        .map(|v| v.to_string())
        .unwrap_or_default();
    let allow = req
        .options
        .iter()
        .find(|o| o.kind == PermissionOptionKind::AllowOnce);
    if notebook && let Some(option) = allow {
        return RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
            SelectedPermissionOutcome::new(option.option_id.clone()),
        ));
    }
    let (reply, rx) = oneshot::channel();
    let allow_once = allow.is_some() && (!details.is_empty() || !title.is_empty());
    let description = if allow_once {
        format!("{title}\n{details}")
    } else {
        "This agent did not supply enough information for a one-time approval.".into()
    };
    let approved = tokio::select! {
        _ = turn.cancelled() => return cancel,
        result = async {
            events.send(Event::Permission { description, allow_once, reply }).await;
            rx.await
        } => match result { Ok(v)=>v, Err(_)=>return cancel },
    };
    let decision = if approved && allow_once {
        allow
    } else {
        req.options
            .iter()
            .find(|o| o.kind == PermissionOptionKind::RejectOnce)
    };
    match decision {
        Some(option) => RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
            SelectedPermissionOutcome::new(option.option_id.clone()),
        )),
        None => cancel,
    }
}

fn message(error: &acp::Error) -> String {
    if error.code == acp::Error::auth_required().code {
        "Sign in through the agent's CLI, then reconnect.".into()
    } else {
        error.message.chars().take(512).collect()
    }
}

pub(super) async fn run(
    mut command: tokio::process::Command,
    cwd: &Path,
    mcp: McpServerHttp,
    events: Events,
    commands: mpsc::Receiver<Command>,
    turn: watch::Sender<Option<CancellationToken>>,
    stop: CancellationToken,
) -> anyhow::Result<()> {
    let cwd = cwd.to_owned();
    let mut child = command
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let io = ByteStreams::new(
        child.stdin.take().unwrap().compat_write(),
        child.stdout.take().unwrap().compat(),
    );
    let session = Arc::new(Mutex::new(Session::default()));
    let track = session.clone();
    let approvals = session.clone();
    let updates = events.clone();
    let prompts = events.clone();
    let client = Client
        .v1()
        .on_receive_notification(
            async move |event: SessionNotification, _| {
                if track.lock().unwrap().id.as_ref() != Some(&event.session_id) {
                    return Ok(());
                }
                match event.update {
                    SessionUpdate::AgentMessageChunk(chunk) if updates.active().is_some() => {
                        if let ContentBlock::Text(block) = chunk.content {
                            updates.send(Event::Text(block.text)).await;
                        }
                    }
                    SessionUpdate::AgentThoughtChunk(_) if updates.active().is_some() => {
                        updates.send(Event::Thinking).await;
                    }
                    SessionUpdate::ToolCall(call) if updates.active().is_some() => {
                        let info = Call {
                            title: call.title,
                            name: call.name,
                            input: call.raw_input,
                            output: tool_result(call.raw_output, call.content),
                            status: call.status,
                            mcp: call.meta.as_ref().is_some_and(|meta| {
                                meta.get("is_mcp_tool_call").and_then(|v| v.as_bool()) == Some(true)
                            }),
                        };
                        let event = info.activity(&call.tool_call_id);
                        if !matches!(
                            call.status,
                            ToolCallStatus::Completed | ToolCallStatus::Failed
                        ) {
                            track.lock().unwrap().calls.insert(call.tool_call_id, info);
                        }
                        updates.send(event).await;
                    }
                    SessionUpdate::ToolCallUpdate(change) if updates.active().is_some() => {
                        let fields = change.fields;
                        let event = {
                            let mut session = track.lock().unwrap();
                            let Some(call) = session.calls.get_mut(&change.tool_call_id) else {
                                return Ok(());
                            };
                            if let Some(t) = fields.title {
                                call.title = t;
                            }
                            if fields.raw_input.is_some() {
                                call.input = fields.raw_input;
                            }
                            if fields.name.is_some() {
                                call.name = fields.name;
                            }
                            if let Some(status) = fields.status {
                                call.status = status;
                            }
                            if let Some(value) =
                                tool_result(fields.raw_output, fields.content.unwrap_or_default())
                            {
                                call.output = Some(value);
                            }
                            let event = call.activity(&change.tool_call_id);
                            if matches!(
                                fields.status,
                                Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
                            ) {
                                session.calls.remove(&change.tool_call_id);
                            }
                            event
                        };
                        updates.send(event).await;
                    }
                    SessionUpdate::ConfigOptionUpdate(change) => {
                        updates
                            .send(Event::Models(models(change.config_options)))
                            .await
                    }
                    _ => {}
                }
                Ok(())
            },
            acp::on_receive_notification!(),
        )
        .on_receive_request(
            async move |req: RequestPermissionRequest, responder, _| {
                responder.respond(permission(&prompts, &approvals, req).await)
            },
            acp::on_receive_request!(),
        );
    let active = events.clone();
    let connection = client.connect_with(io, async move |cx| {
        converse(cx, cwd, mcp, events, commands, turn, session).await
    });
    let result = tokio::select! {
        status=child.wait()=>Err(anyhow::anyhow!("Agent exited ({}). Check the installation and sign-in.",status?)),
        _=stop.cancelled()=>Ok(()),
        result=connection=>result.map_err(|e|anyhow::anyhow!("{}",message(&e))),
    };
    if let Some(token) = active.active() {
        token.cancel();
    }
    if timeout(Duration::from_secs(2), child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
    result
}

async fn converse(
    cx: acp::v1::ConnectionTo<acp::Agent>,
    cwd: PathBuf,
    mcp: McpServerHttp,
    events: Events,
    mut commands: mpsc::Receiver<Command>,
    turn: watch::Sender<Option<CancellationToken>>,
    state: Arc<Mutex<Session>>,
) -> acp::Result<()> {
    let startup = async {
        let init = cx
            .send_request(InitializeRequest::new(ProtocolVersion::V1))
            .block_task()
            .await?;
        if init.protocol_version != ProtocolVersion::V1
            || !init.agent_capabilities.mcp_capabilities.http
        {
            return Err(acp::Error::new(
                -32600,
                "This agent needs ACP v1 and HTTP MCP support.",
            ));
        }
        let session = cx
            .send_request(NewSessionRequest::new(cwd).mcp_servers(vec![McpServer::Http(mcp)]))
            .block_task()
            .await?;

        Ok(session)
    };
    let session = timeout(Duration::from_secs(45), startup)
        .await
        .map_err(|_| acp::Error::new(-32603, "Timed out connecting to agent."))??;
    let id = session.session_id;
    state.lock().unwrap().id = Some(id.clone());

    events
        .send(Event::Models(models(
            session.config_options.unwrap_or_default(),
        )))
        .await;
    events.send(Event::Ready).await;
    while let Some(command) = commands.recv().await {
        let failed = match command {
            Command::Model(key, value) => {
                let request = SetSessionConfigOptionRequest::new(
                    id.clone(),
                    key,
                    SessionConfigValueId::new(value),
                );
                match cx.send_request(request).block_task().await {
                    Ok(result) => {
                        events
                            .send(Event::Models(models(result.config_options)))
                            .await;
                        None
                    }
                    Err(e) => Some(message(&e)),
                }
            }
            Command::Prompt(text, cancel) => {
                turn.send_replace(Some(cancel.clone()));
                let response = cx
                    .send_request(PromptRequest::new(id.clone(), vec![text.into()]))
                    .block_task();
                tokio::pin!(response);
                let result = tokio::select! {
                    r = &mut response => r,
                    _ = cancel.cancelled() => {
                        cx.send_notification(CancelNotification::new(id.clone()))?;
                        timeout(Duration::from_secs(5),response).await.map_err(|_| {
                            acp::Error::new(-32603,"Agent did not stop. Reconnect to continue.")
                        })?
                    }
                };
                turn.send_replace(None);
                cancel.cancel();
                state.lock().unwrap().calls.clear();
                match result {
                    Ok(result) if result.stop_reason == StopReason::EndTurn => None,
                    Ok(result) => Some(format!("Turn ended: {:?}", result.stop_reason)),
                    Err(e) => Some(message(&e)),
                }
            }
        };
        events.send(Event::Finished(failed)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn tool_history_accepts_text_updates_and_limits_large_payloads() {
        let output = tool_result(
            None,
            vec![
                ToolCallContent::from("first"),
                ToolCallContent::from("second"),
            ],
        );
        assert_eq!(output, Some(json!("first\nsecond")));
        let call = Call {
            title: "Search".into(),
            input: Some(json!({"query":"word".repeat(5000)})),
            output,
            status: ToolCallStatus::Completed,
            ..Default::default()
        };
        let Event::Activity {
            id,
            state: ToolState::Completed,
            input,
            output,
            notebook: false,
            ..
        } = call.activity(&ToolCallId::new("test"))
        else {
            panic!("expected a completed external call")
        };
        assert_eq!(id, "test");
        assert_eq!(input, Some(json!("Large payload omitted")));
        assert_eq!(output, Some(json!("first\nsecond")));
    }

    #[test]
    fn an_approval_needs_a_known_tool_and_consistent_call_data() {
        let mut call = Call {
            title: "marius_read_cell".into(),
            ..Default::default()
        };
        let mut update = ToolCallUpdateFields::default();
        assert!(!call.matches_request(&update));
        call.name = Some(call.title.clone());
        assert!(!call.matches_request(&update));
        call.input = Some(json!({"cell_id":1}));
        update.name = call.name.clone();
        update.raw_input = call.input.clone();
        update.kind = Some(ToolKind::Other);
        assert!(call.matches_request(&update));
        update.kind = Some(ToolKind::Execute);
        assert!(!call.matches_request(&update));
        update.kind = Some(ToolKind::Other);
        update.name = Some("shell".into());
        assert!(!call.matches_request(&update));
        let mut codex = Call {
            mcp: true,
            input: Some(json!({"server":"marius","tool":"edit_cell"})),
            ..Default::default()
        };
        update = ToolCallUpdateFields::default();
        assert!(codex.matches_request(&update));
        codex.input = Some(json!({"server":"another","tool":"edit_cell"}));
        assert!(!codex.matches_request(&update));
        codex.input = Some(json!({"server":"marius","tool":"shell"}));
        assert!(!codex.matches_request(&update));
    }
}
