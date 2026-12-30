use anyhow::{Context, Result, bail, ensure};
use futures_util::{SinkExt, StreamExt};
use jupyter_protocol::{Channel, JupyterMessage};
use reqwest::{
    Client, Method,
    header::{AUTHORIZATION, HeaderValue},
    redirect::Policy,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, client_async_tls,
    tungstenite::{Message, client::IntoClientRequest},
};
use url::{Host, Url};
use uuid::Uuid;

#[derive(Clone)]
pub struct Server {
    base: Url,
    token: Option<HeaderValue>,
    http: Client,
}

#[derive(Clone)]
pub struct Kernel {
    pub server: Server,
    pub name: String,
    pub language: String,
}

fn endpoint(input: &str) -> Result<Url> {
    let url = Url::parse(input.trim())?;
    let local = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain("localhost")) => true,
        _ => false,
    };
    ensure!(
        url.scheme() == "https" || (local && url.scheme() == "http"),
        "Use HTTPS or a loopback HTTP address."
    );
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Enter a URL without credentials, query parameters or a fragment."
    );
    Ok(url)
}

impl Server {
    pub fn new(input: &str, token: &str) -> Result<Self> {
        let mut base = endpoint(input)?;
        if !base.path().ends_with('/') {
            base.path_segments_mut().unwrap().push("");
        }
        let token = if token.is_empty() {
            None
        } else {
            let mut header = HeaderValue::from_str(&format!("token {token}"))?;
            header.set_sensitive(true);
            Some(header)
        };
        Ok(Self {
            base,
            token,
            http: Client::builder()
                .redirect(Policy::none())
                .timeout(Duration::from_secs(25))
                .build()?,
        })
    }

    pub fn same_connection(&self, other: &Self) -> bool {
        self.base == other.base && self.token == other.token
    }

    pub fn host(&self) -> &str {
        self.base.host_str().expect("validated server host")
    }

    pub fn address(&self) -> &str {
        self.base.as_str()
    }

    fn request(&self, method: Method, url: Url) -> reqwest::RequestBuilder {
        let request = self.http.request(method, url);
        if let Some(token) = &self.token {
            request.header(AUTHORIZATION, token.clone())
        } else {
            request
        }
    }

    pub async fn kernels(&self) -> Result<Vec<Kernel>> {
        let value: Value = send(self.request(Method::GET, self.base.join("api/kernelspecs")?))
            .await?
            .json()
            .await?;
        let specs = value["kernelspecs"]
            .as_object()
            .context("Expected Jupyter Server kernelspecs. Check the base URL and token.")?;
        ensure!(!specs.is_empty(), "The server has no installed kernels.");
        Ok(specs
            .iter()
            .map(|(name, spec)| Kernel {
                server: self.clone(),
                name: name.clone(),
                language: spec["spec"]["language"]
                    .as_str()
                    .unwrap_or("text")
                    .to_lowercase(),
            })
            .collect())
    }
}

async fn send(request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let response = request.send().await?.error_for_status()?;
    // Redirects are disabled. A login redirect does not confirm the operation.
    ensure!(
        response.status().is_success(),
        "Unexpected Jupyter Server response: {}",
        response.status()
    );
    Ok(response)
}

// This lease only ever references a kernel created by this document.
struct Lease {
    server: Server,
    url: Url,
    active: bool,
}
impl Lease {
    async fn interrupt(&self) -> Result<()> {
        let mut url = self.url.clone();
        url.path_segments_mut().unwrap().push("interrupt");
        send(self.server.request(Method::POST, url)).await?;
        Ok(())
    }

    async fn delete(&mut self) -> Result<()> {
        send(self.server.request(Method::DELETE, self.url.clone())).await?;
        self.active = false;
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if self.active
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let request = self.server.request(Method::DELETE, self.url.clone());
            runtime.spawn(async move {
                let _ = request.send().await;
            });
        }
    }
}

pub(super) struct Remote {
    lease: Lease,
    session: String,
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl Remote {
    pub async fn open(kernel: Kernel) -> Result<Self> {
        let server = kernel.server;
        let mut url = server.base.join("api/kernels")?;
        let result: Value = send(
            server
                .request(Method::POST, url.clone())
                .json(&json!({"name":kernel.name})),
        )
        .await?
        .json()
        .await?;
        let id = result["id"]
            .as_str()
            .context("Server did not create a kernel.")?;
        ensure!(
            !id.is_empty()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
            "Invalid remote kernel ID."
        );
        url.path_segments_mut().unwrap().push(id);
        let lease = Lease {
            server,
            url: url.clone(),
            active: true,
        };
        let session = Uuid::new_v4().to_string();
        url.path_segments_mut().unwrap().push("channels");
        url.query_pairs_mut().append_pair("session_id", &session);
        url.set_scheme(if url.scheme() == "https" { "wss" } else { "ws" })
            .unwrap();
        let mut request = url.as_str().into_client_request()?;
        if let Some(token) = &lease.server.token {
            request.headers_mut().insert(AUTHORIZATION, token.clone());
        }
        let host = url.host_str().unwrap().trim_matches(['[', ']']);
        let stream = TcpStream::connect((host, url.port_or_known_default().unwrap())).await?;
        let (socket, _) = client_async_tls(request, stream)
            .await
            .context("Could not open the Jupyter channels WebSocket")?;
        Ok(Self {
            lease,
            session,
            socket,
        })
    }

    pub async fn send(&mut self, mut message: JupyterMessage) -> Result<()> {
        message.header.session = self.session.clone();
        message.channel = Some(Channel::Shell);
        self.socket
            .send(Message::Text(serde_json::to_string(&message)?.into()))
            .await?;
        Ok(())
    }
    pub async fn read(&mut self) -> Result<JupyterMessage> {
        loop {
            let msg = self
                .socket
                .next()
                .await
                .context("Jupyter Server disconnected")??;
            return Ok(match msg {
                Message::Text(text) => serde_json::from_str(&text)?,
                Message::Binary(bytes) => serde_json::from_slice(json_part(&bytes)?)?,
                Message::Close(_) => bail!("Jupyter Server closed the kernel connection."),
                _ => continue,
            });
        }
    }
    pub async fn interrupt(&self) -> Result<()> {
        self.lease.interrupt().await
    }
    pub async fn shutdown(&mut self) -> Result<()> {
        let _ = self.socket.close(None).await;
        self.lease.delete().await
    }
}

// The default Jupyter WebSocket protocol prefixes binary messages with big-endian offsets.
fn json_part(bytes: &[u8]) -> Result<&[u8]> {
    let word = |at| -> Result<usize> {
        let data = bytes.get(at..at + 4).context("Short Jupyter frame")?;
        Ok(u32::from_be_bytes(data.try_into()?) as usize)
    };
    let n = word(0)?;
    let first = word(4)?;
    ensure!(
        n > 0 && n < bytes.len() / 4 && first == (n + 1) * 4,
        "Invalid Jupyter frame"
    );
    let end = if n == 1 { bytes.len() } else { word(8)? };
    bytes
        .get(first..end)
        .context("Invalid Jupyter frame offsets")
}

#[test]
fn binary_frame_keeps_json_separate_from_attachments() {
    assert_eq!(
        json_part(b"\0\0\0\x02\0\0\0\x0c\0\0\0\x0e{}abc").unwrap(),
        b"{}"
    );
    assert!(json_part(&[0xff; 12]).is_err());
}

#[tokio::test]
#[ignore = "requires local sockets"]
async fn redirect_does_not_release_the_kernel_lease() -> Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let server = Server::new(&format!("http://{}/", listener.local_addr()?), "")?;
    let mut lease = Lease {
        url: server.base.join("api/kernels/test")?,
        server,
        active: true,
    };
    let respond = async |method: &str, status: &str| -> Result<()> {
        let (mut stream, _) = listener.accept().await?;
        let mut lines = BufReader::new(&mut stream).lines();
        assert_eq!(
            lines.next_line().await?.unwrap(),
            format!("{method} HTTP/1.1")
        );
        while lines
            .next_line()
            .await?
            .is_some_and(|line| !line.is_empty())
        {}
        let response = format!(
            "HTTP/1.1 {status}\r\nLocation: /login\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(response.as_bytes()).await?;
        Ok(())
    };
    let (sent, interrupted) = tokio::join!(
        respond("POST /api/kernels/test/interrupt", "307 Temporary Redirect"),
        lease.interrupt()
    );
    sent?;
    assert!(interrupted.is_err());
    let (sent, deleted) = tokio::join!(
        respond("DELETE /api/kernels/test", "302 Found"),
        lease.delete()
    );
    sent?;
    assert!(deleted.is_err());
    assert!(lease.active);
    let (sent, deleted) = tokio::join!(
        respond("DELETE /api/kernels/test", "204 No Content"),
        lease.delete()
    );
    sent?;
    deleted?;
    assert!(!lease.active);
    Ok(())
}

#[test]
fn rejects_insecure_or_credential_bearing_endpoints() {
    for url in [
        "http://example.org",
        "https://host/?token=abc",
        "https://user:secret@host",
        "file:///tmp",
    ] {
        assert!(endpoint(url).is_err());
    }
    assert!(endpoint("https://example.org/base").is_ok());
    assert!(endpoint("http://127.0.0.1:8888").is_ok());
}
