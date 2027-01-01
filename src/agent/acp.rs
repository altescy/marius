use super::{Command, Event, Events, Models};
use agent_client_protocol::{
    self as acp, ByteStreams, Client, schema::ProtocolVersion, v1::schema::*,
};
use std::{path::Path, process::Stdio, time::Duration};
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

async fn permission(events: &Events, req: RequestPermissionRequest) -> RequestPermissionResponse {
    let cancel = RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled);
    let Some(turn) = events.active() else {
        return cancel;
    };
    let fields = req.tool_call.fields;
    let title = fields
        .title
        .or(fields.name)
        .unwrap_or_else(|| "External tool".into());
    let details = fields.raw_input.map(|v| v.to_string()).unwrap_or_default();
    let allow = req
        .options
        .iter()
        .find(|o| o.kind == PermissionOptionKind::AllowOnce);
    let (reply, rx) = oneshot::channel();
    let allow_once = allow.is_some() && (!details.is_empty() || title != "External tool");
    let description = format!("{}\n{}", title, details);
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
    mut commands: mpsc::Receiver<Command>,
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
    let updates = events.clone();
    let prompts = events.clone();
    let client = Client
        .v1()
        .on_receive_notification(
            async move |event: SessionNotification, _| {
                match event.update {
                    SessionUpdate::AgentMessageChunk(chunk) if updates.active().is_some() => {
                        if let ContentBlock::Text(block) = chunk.content {
                            updates.send(Event::Text(block.text)).await;
                        }
                    }
                    SessionUpdate::ToolCall(call) if updates.active().is_some() => {
                        updates.send(Event::Activity(call.title)).await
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
                responder.respond(permission(&prompts, req).await)
            },
            acp::on_receive_request!(),
        );
    let connection=client.connect_with(io,async move |cx| {
        let init=cx.send_request(InitializeRequest::new(ProtocolVersion::V1)).block_task().await?;
        if init.protocol_version!=ProtocolVersion::V1 || !init.agent_capabilities.mcp_capabilities.http {
            return Err(acp::Error::new(-32600,"This agent needs ACP v1 and HTTP MCP support."));
        }
        let session=cx.send_request(NewSessionRequest::new(cwd).mcp_servers(vec![McpServer::Http(mcp)])).block_task().await?;
        let id=session.session_id;
        events.send(Event::Models(models(session.config_options.unwrap_or_default()))).await;
        events.send(Event::Ready).await;
        while let Some(command)=commands.recv().await {
            let failed=match command {
                Command::Model(key,value) => {
                    let request=SetSessionConfigOptionRequest::new(id.clone(),key,SessionConfigValueId::new(value));
                    match cx.send_request(request).block_task().await {
                        Ok(result)=>{events.send(Event::Models(models(result.config_options))).await; None}
                        Err(e)=>Some(message(&e)),
                    }
                }
                Command::Prompt(text,cancel) => {
                    turn.send_replace(Some(cancel.clone()));
                    let response=cx.send_request(PromptRequest::new(id.clone(),vec![text.into()])).block_task();
                    tokio::pin!(response);
                    let result=tokio::select! {
                        r=&mut response=>r,
                        _=cancel.cancelled()=>{
                            cx.send_notification(CancelNotification::new(id.clone()))?;
                            timeout(Duration::from_secs(5),response).await.map_err(|_|acp::Error::new(-32603,"Agent did not stop. Reconnect to continue."))?
                        }
                    };
                    turn.send_replace(None);
                    match result {
                        Ok(result) if result.stop_reason==StopReason::EndTurn=>None,
                        Ok(result)=>Some(format!("Turn ended: {:?}",result.stop_reason)),
                        Err(e)=>Some(message(&e)),
                    }
                }
            };
            events.send(Event::Finished(failed)).await;
        }
        Ok(())
    });
    let result = tokio::select! {
        _=stop.cancelled()=>Ok(()),
        result=connection=>result.map_err(|e|anyhow::anyhow!("{}",message(&e))),
    };
    if timeout(Duration::from_secs(2), child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
    result
}
