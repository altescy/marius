//! Real ACP processes, a synthetic notebook and a scripted loopback model.
mod model;
mod server;

use agent_client_protocol::{
    ByteStreams, Client,
    schema::ProtocolVersion,
    v1::schema::{
        CancelNotification, ContentBlock, HttpHeader, InitializeRequest, McpServer, McpServerHttp,
        NewSessionRequest, PermissionOptionKind, PromptRequest, RequestPermissionOutcome,
        RequestPermissionRequest, RequestPermissionResponse, SelectedPermissionOutcome,
        SessionNotification, SessionUpdate, StopReason,
    },
};
use anyhow::{Context, Result, ensure};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Command, sync::mpsc, time::timeout};
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Read,
    CancelPermission,
    CancelPendingTool,
}

impl Case {
    fn tool(self) -> &'static str {
        match self {
            Self::Read | Self::CancelPendingTool => "read_cell",
            Self::CancelPermission => "edit_cell",
        }
    }
}

#[tokio::test]
#[ignore = "requires opencode on PATH"]
async fn opencode_read() -> Result<()> {
    probe("opencode", Case::Read).await
}

#[tokio::test]
#[ignore = "requires opencode on PATH"]
async fn opencode_cancel_permission() -> Result<()> {
    probe("opencode", Case::CancelPermission).await
}

#[tokio::test]
#[ignore = "requires opencode on PATH"]
async fn opencode_cancel_tool() -> Result<()> {
    probe("opencode", Case::CancelPendingTool).await
}

#[tokio::test]
#[ignore = "requires codex-acp on PATH"]
async fn codex_read() -> Result<()> {
    probe("codex-acp", Case::Read).await
}

#[tokio::test]
#[ignore = "requires codex-acp on PATH"]
async fn codex_cancel_tool() -> Result<()> {
    probe("codex-acp", Case::CancelPendingTool).await
}

#[tokio::test]
#[ignore = "requires codex-acp on PATH"]
async fn codex_cancel_permission() -> Result<()> {
    probe("codex-acp", Case::CancelPermission).await
}

async fn probe(program: &str, case: Case) -> Result<()> {
    let tool = case.tool();
    let delay = match std::env::var("MARIUS_PROBE_DELAY_SECS") {
        Ok(seconds) => Duration::from_secs(seconds.parse::<u32>()?.into()),
        Err(_) => Duration::ZERO,
    };
    let home = tempfile::tempdir()?;
    let cwd = home.path().join("work");
    std::fs::create_dir(&cwd)?;
    let model = server::serve(model::router(tool)).await?;
    let secret = format!("Bearer {}", Uuid::new_v4());
    let (send, calls) = mpsc::channel(1);
    let endpoint = server::serve(server::notebook(secret.clone(), send)).await?;
    let mcp = McpServerHttp::new("marius", format!("{endpoint}/mcp"))
        .headers(vec![HttpHeader::new("Authorization", secret)]);
    let mut child = agent(program, home.path(), &model)?
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("starting {program}"))?;
    let transport = ByteStreams::new(
        child.stdin.take().unwrap().compat_write(),
        child.stdout.take().unwrap().compat(),
    );
    let cell = format!("marius_{}", Uuid::new_v4().simple());
    let source = cell.clone();
    let (text, mut chunks) = mpsc::unbounded_channel();
    let (permission, mut permissions) = mpsc::unbounded_channel();
    let client = Client
        .v1()
        .on_receive_notification(
            async move |event: SessionNotification, _| {
                if let SessionUpdate::AgentMessageChunk(chunk) = event.update
                    && let ContentBlock::Text(block) = chunk.content
                {
                    let _ = text.send(block.text);
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |req: RequestPermissionRequest, responder, _| {
                let name = req.tool_call.fields.name;
                let option = req
                    .options
                    .iter()
                    .find(|o| o.kind == PermissionOptionKind::AllowOnce);
                let outcome = if case != Case::CancelPermission
                    && name.as_deref() == Some("marius_read_cell")
                    && let Some(option) = option
                {
                    RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                        option.option_id.clone(),
                    ))
                } else {
                    RequestPermissionOutcome::Cancelled
                };
                let _ = permission.send(name);
                responder.respond(RequestPermissionResponse::new(outcome))
            },
            agent_client_protocol::on_receive_request!(),
        );
    let connection = client.connect_with(transport, async move |cx| {
        turn(cx, &cwd, mcp, case, calls, source, delay).await
    });
    let result = timeout(Duration::from_secs(45) + delay, connection).await;
    let exit = timeout(Duration::from_secs(3), child.wait()).await;
    if exit.is_err() {
        child.kill().await?;
    }
    result.context("ACP turn timed out")??;
    ensure!(
        exit.context("agent did not exit after EOF")??.success(),
        "agent failed on shutdown"
    );
    if program == "opencode" {
        assert_eq!(permissions.try_recv()?, Some(format!("marius_{tool}")));
    } else if case == Case::CancelPermission {
        // Codex can request permission without including a tool name.
        let _ = permissions
            .try_recv()
            .context("missing edit permission request")?;
    }
    ensure!(
        permissions.try_recv().is_err(),
        "unexpected permission request"
    );
    if case == Case::Read {
        let mut reply = String::new();
        while let Ok(chunk) = chunks.try_recv() {
            reply.push_str(&chunk);
        }
        ensure!(reply.contains(&cell), "missing cell in ACP reply");
    }
    Ok(())
}

async fn turn(
    cx: agent_client_protocol::v1::ConnectionTo<agent_client_protocol::Agent>,
    cwd: &Path,
    mcp: McpServerHttp,
    case: Case,
    mut calls: mpsc::Receiver<server::Call>,
    source: String,
    delay: Duration,
) -> agent_client_protocol::Result<()> {
    let tool = case.tool();
    let init = cx
        .send_request(InitializeRequest::new(ProtocolVersion::V1))
        .block_task()
        .await?;
    if let Some(info) = init.agent_info {
        eprintln!("{} {}", info.name, info.version);
    }
    assert_eq!(init.protocol_version, ProtocolVersion::V1);
    assert!(init.agent_capabilities.mcp_capabilities.http);
    let session = cx
        .send_request(NewSessionRequest::new(cwd).mcp_servers(vec![McpServer::Http(mcp)]))
        .block_task()
        .await?;
    let prompt = cx
        .send_request(PromptRequest::new(
            session.session_id.clone(),
            vec![format!("Call the marius {tool} tool and return its result.").into()],
        ))
        .block_task();
    tokio::pin!(prompt);
    if case == Case::CancelPermission {
        let outcome = tokio::select! {
            result = &mut prompt => result?,
            _ = calls.recv() => panic!("cancelled edit reached MCP"),
        };
        // OpenCode cancels the turn. Codex reports the failure to the model.
        assert!(matches!(
            outcome.stop_reason,
            StopReason::Cancelled | StopReason::EndTurn
        ));
    } else {
        let call = tokio::select! {
            outcome = &mut prompt => panic!("turn ended before read_cell: {:?}", outcome?.stop_reason),
            call = calls.recv() => call.expect("MCP server stopped"),
        };
        let server::Call::Read(response) = call else {
            panic!("unexpected edit")
        };
        if case == Case::CancelPendingTool {
            cx.send_notification(CancelNotification::new(session.session_id))?;
            assert_eq!(prompt.await?.stop_reason, StopReason::Cancelled);
        } else {
            tokio::time::sleep(delay).await;
            response.send(source).expect("read_cell was abandoned");
            assert_eq!(prompt.await?.stop_reason, StopReason::EndTurn);
        }
    }
    assert!(calls.try_recv().is_err(), "unexpected MCP call");
    Ok(())
}

fn agent(program: &str, home: &Path, model: &str) -> Result<Command> {
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").context("missing PATH")?)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"));
    if program == "opencode" {
        cmd.arg("acp")
            .env("OPENCODE_DISABLE_MODELS_FETCH", "1")
            .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
            .env("OPENCODE_CONFIG_CONTENT", serde_json::json!({
                "model": "openai/gpt-5.4",
                "enabled_providers": ["openai"],
                "provider": {
                    "openai": {"options": {"baseURL": format!("{model}/v1"), "apiKey": "fixture"}}
                },
                "permission": {"*": "deny", "marius_read_cell": "ask", "marius_edit_cell": "ask"}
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
