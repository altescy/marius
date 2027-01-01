use super::{Command, Event, Events, Models};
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
    calls: HashMap<ToolCallId, (String, Option<serde_json::Value>)>,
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
    let (previous_title, previous_input) = {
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
    let title = fields.title.or(fields.name).unwrap_or(previous_title);
    let details = fields
        .raw_input
        .or(previous_input)
        .map(|v| v.to_string())
        .unwrap_or_default();
    let allow = req
        .options
        .iter()
        .find(|o| o.kind == PermissionOptionKind::AllowOnce);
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
                    SessionUpdate::ToolCall(call) if updates.active().is_some() => {
                        track
                            .lock()
                            .unwrap()
                            .calls
                            .insert(call.tool_call_id, (call.title.clone(), call.raw_input));
                        updates.send(Event::Activity(call.title)).await
                    }
                    SessionUpdate::ToolCallUpdate(change) => {
                        let mut session = track.lock().unwrap();
                        let fields = change.fields;
                        if matches!(
                            fields.status,
                            Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
                        ) {
                            session.calls.remove(&change.tool_call_id);
                        } else if let Some((title, input)) =
                            session.calls.get_mut(&change.tool_call_id)
                        {
                            if let Some(t) = fields.title {
                                *title = t;
                            }
                            if fields.raw_input.is_some() {
                                *input = fields.raw_input;
                            }
                        }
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
