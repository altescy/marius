use anyhow::Result;
use axum::{
    Router,
    extract::Request,
    http::{StatusCode, header},
    middleware::{self, Next},
};
use rmcp::{
    ServerHandler,
    model::{ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::{
        StreamableHttpServerConfig,
        streamable_http_server::{
            session::local::LocalSessionManager, tower::StreamableHttpService,
        },
    },
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot},
};

pub async fn serve(app: Router) -> Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    // Each probe has its own Tokio test runtime. Dropping it closes both listeners.
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Ok(url)
}

// The probe plays the part of the UI. A read waits for its response.
pub enum Call {
    Read(oneshot::Sender<String>),
    Edit,
}

#[derive(Clone)]
struct Notebook {
    calls: mpsc::Sender<Call>,
}

#[tool_router]
impl Notebook {
    #[tool(
        description = "Read the synthetic notebook cell",
        annotations(read_only_hint = true)
    )]
    async fn read_cell(&self) -> String {
        let (send, receive) = oneshot::channel();
        let _ = self.calls.send(Call::Read(send)).await;
        receive.await.unwrap_or_default()
    }

    #[tool(
        description = "Simulate a cell edit",
        annotations(read_only_hint = false)
    )]
    async fn edit_cell(&self) -> String {
        let _ = self.calls.send(Call::Edit).await;
        "Unexpected edit".into()
    }
}

#[tool_handler]
impl ServerHandler for Notebook {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
}

pub fn notebook(authorization: String, calls: mpsc::Sender<Call>) -> Router {
    let service: StreamableHttpService<_, LocalSessionManager> = StreamableHttpService::new(
        move || {
            Ok(Notebook {
                calls: calls.clone(),
            })
        },
        Default::default(),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    Router::new()
        .route_service("/mcp", service)
        .layer(middleware::from_fn(move |req: Request, next: Next| {
            let authorized = req
                .headers()
                .get(header::AUTHORIZATION)
                .is_some_and(|value| value.as_bytes() == authorization.as_bytes());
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

#[tokio::test]
async fn rejects_foreign_sessions_and_browser_origins() -> Result<()> {
    let (send, _) = mpsc::channel(1);
    let secret = format!("Bearer {}", uuid::Uuid::new_v4());
    let url = format!("{}/mcp", serve(notebook(secret.clone(), send)).await?);
    let client = reqwest::Client::builder().no_proxy().build()?;
    for request in [
        client.post(&url),
        client.post(&url).bearer_auth(uuid::Uuid::new_v4()),
    ] {
        assert_eq!(request.send().await?.status(), StatusCode::UNAUTHORIZED);
    }
    let response = client
        .post(url)
        .header(header::AUTHORIZATION, secret)
        .header(header::ORIGIN, "https://example.invalid")
        .send()
        .await?;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    Ok(())
}
