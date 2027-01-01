//! One ACP child and one authenticated loopback MCP listener per conversation.
mod acp;
mod program;
pub mod tools;
use anyhow::Result;
use axum::{
    Router,
    extract::Request,
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
};
pub use program::{LaunchOptions, Program, Settings};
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

#[derive(Clone, Copy, PartialEq)]
pub enum ToolState {
    Queued,
    Running,
    Completed,
    Failed,
}

pub enum Event {
    Ready,
    Models(Models),
    Text(String),
    Thinking,
    Activity {
        id: String,
        title: String,
        state: ToolState,
        input: Option<serde_json::Value>,
        output: Option<serde_json::Value>,
        notebook: bool,
    },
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
            let access = authorize(req.headers(), &auth, &stop);
            async move {
                access?;
                Ok::<_, StatusCode>(next.run(req).await)
            }
        }))
}

fn authorize(headers: &HeaderMap, auth: &str, stop: &CancellationToken) -> Result<(), StatusCode> {
    if stop.is_cancelled()
        || !headers
            .get(header::AUTHORIZATION)
            .is_some_and(|v| v.as_bytes() == auth.as_bytes())
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    if headers.contains_key(header::ORIGIN) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_live_session_can_access_the_endpoint() {
        let mut headers = HeaderMap::new();
        let stop = CancellationToken::new();
        let auth = format!("Bearer {}", uuid::Uuid::new_v4());
        let access = |headers: &HeaderMap| authorize(headers, &auth, &stop);
        assert_eq!(access(&headers), Err(StatusCode::UNAUTHORIZED));
        headers.insert(header::AUTHORIZATION, "Bearer other".parse().unwrap());
        assert_eq!(access(&headers), Err(StatusCode::UNAUTHORIZED));
        headers.insert(header::AUTHORIZATION, auth.parse().unwrap());
        assert_eq!(access(&headers), Ok(()));
        headers.insert(header::ORIGIN, "null".parse().unwrap());
        assert_eq!(access(&headers), Err(StatusCode::FORBIDDEN));
        headers.remove(header::ORIGIN);
        stop.cancel();
        assert_eq!(access(&headers), Err(StatusCode::UNAUTHORIZED));
    }

    #[tokio::test]
    async fn only_permission_denials_instruct_the_agent_to_stop_retrying() {
        let (_turn, active) = watch::channel(Some(CancellationToken::new()));
        let (sender, mut receive) = mpsc::channel(1);
        let events = Events {
            sender,
            turn: active,
        };
        for (error, denied) in [
            (
                anyhow::Error::new(tools::PermissionDenied("Notebook is read only")),
                true,
            ),
            (
                anyhow::anyhow!("Cell changed. Read it again before continuing."),
                false,
            ),
        ] {
            let (result, ()) = tokio::join!(events.request(Operation::Notebook), async {
                let Some(Event::Tool(_, reply)) = receive.recv().await else {
                    panic!("Missing notebook request")
                };
                reply.send(Err(error)).unwrap();
            });
            let result = result.unwrap();
            assert_eq!(result.is_error, Some(true));
            let value = result.structured_content.unwrap();
            assert_eq!(
                value["error"].as_str().unwrap().contains("Do not retry"),
                denied
            );
            assert_eq!(value["retryable"].as_bool(), denied.then_some(false));
        }
    }

    #[tokio::test]
    async fn requests_expire_with_the_prompt() {
        let (turn, active) = watch::channel(None);
        let (sender, mut receive) = mpsc::channel(1);
        let events = Events {
            sender,
            turn: active,
        };
        assert!(events.request(Operation::Notebook).await.is_err());
        let token = CancellationToken::new();
        turn.send_replace(Some(token.clone()));
        let request = tokio::spawn(async move { events.request(Operation::Notebook).await });
        let Some(Event::Tool(_, reply)) = receive.recv().await else {
            panic!("Missing notebook request")
        };
        token.cancel();
        assert!(request.await.unwrap().is_err());
        assert!(reply.is_closed());
    }
}
