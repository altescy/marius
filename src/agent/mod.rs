//! One ACP child and one authenticated loopback MCP listener per conversation.
mod acp;
mod program;
pub mod tools;
use anyhow::Result;
use axum::{
    Router,
    extract::Request,
    http::{StatusCode, header},
    middleware::{self, Next},
};
pub use program::{Program, Settings};
use rmcp::transport::{
    StreamableHttpServerConfig,
    streamable_http_server::{session::local::LocalSessionManager, tower::StreamableHttpService},
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot, watch},
};
use tokio_util::sync::CancellationToken;
use tools::{Operation, Reply};

#[derive(Clone, Default, PartialEq)]
pub struct Models {
    pub id: String,
    pub current: String,
    pub options: Vec<(String, String)>,
}

pub enum Event {
    Ready,
    Models(Models),
    Text(String),
    Activity(String),
    Permission {
        description: String,
        allow_once: bool,
        reply: oneshot::Sender<bool>,
    },
    Tool(Operation, Reply),
    Finished(Option<String>),
}

pub enum Command {
    Prompt(String, CancellationToken),
    Model(String, String),
}

pub struct Connection {
    pub commands: mpsc::Sender<Command>,
    stop: CancellationToken,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

#[derive(Clone)]
struct Events {
    sender: mpsc::Sender<Event>,
    turn: watch::Receiver<Option<CancellationToken>>,
}
impl Events {
    fn active(&self) -> Option<CancellationToken> {
        self.turn.borrow().clone().filter(|t| !t.is_cancelled())
    }
    async fn send(&self, event: Event) {
        let _ = self.sender.send(event).await;
    }
}

// Only the trusted launcher supplies this command. It must have a private cwd.
pub fn connect(
    command: tokio::process::Command,
    directory: tempfile::TempDir,
) -> (
    Connection,
    mpsc::Receiver<Event>,
    impl Future<Output = Result<()>> + Send + 'static,
) {
    let (commands, rx) = mpsc::channel(1);
    let (sender, events) = mpsc::channel(64);
    let stop = CancellationToken::new();
    let link = Connection {
        commands,
        stop: stop.clone(),
    };
    let worker = async move {
        let (turn, active) = watch::channel(None);
        let events = Events {
            sender,
            turn: active,
        };
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/mcp", socket.local_addr()?);
        let auth = format!("Bearer {}", uuid::Uuid::new_v4());
        let endpoint = router(events.clone(), auth.clone(), stop.child_token());
        let mcp =
            agent_client_protocol::v1::schema::McpServerHttp::new("marius", url).headers(vec![
                agent_client_protocol::v1::schema::HttpHeader::new("Authorization", auth),
            ]);
        let _shutdown = stop.clone().drop_guard();
        tokio::select! {
            result = axum::serve(socket,endpoint) => result.map_err(Into::into),
            result = acp::run(command,directory.path(),mcp,events,rx,turn,stop.clone()) => result,
        }
    };
    (link, events, worker)
}

fn router(events: Events, auth: String, stop: CancellationToken) -> Router {
    let service: StreamableHttpService<_, LocalSessionManager> = StreamableHttpService::new(
        move || Ok(events.clone()),
        Default::default(),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(2 * 1024 * 1024)
            .with_cancellation_token(stop.clone()),
    );
    Router::new()
        .route_service("/mcp", service)
        .layer(middleware::from_fn(move |req: Request, next: Next| {
            let authorized = !stop.is_cancelled()
                && req
                    .headers()
                    .get(header::AUTHORIZATION)
                    .is_some_and(|v| v.as_bytes() == auth.as_bytes());
            async move {
                if !authorized {
                    return Err(StatusCode::UNAUTHORIZED);
                }
                if req.headers().contains_key(header::ORIGIN) {
                    return Err(StatusCode::FORBIDDEN);
                }
                Ok(next.run(req).await)
            }
        }))
}
