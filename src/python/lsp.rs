mod prefetch;

use super::LineMap;
use super::{Diagnostic, Source, Tools};
use crate::notebook::CellId;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{collections::HashMap, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};
use url::Url;

struct Connection {
    child: Child,
    stderr: tokio::task::JoinHandle<String>,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    uri: Url,
    version: u32,
    next_id: u64,
    warming: Vec<u64>,
    notebook: Option<Url>,
    cells: Source,
    published: HashMap<String, CellDiagnostics>,
    tools: Tools,
    _directory: tempfile::TempDir,
}

struct CellDiagnostics {
    version: u32,
    items: Option<Value>,
}

impl CellDiagnostics {
    fn new(version: u32) -> Self {
        Self {
            version,
            items: None,
        }
    }

    fn publish(&mut self, params: &Value) {
        if params["version"] == self.version && params["diagnostics"].is_array() {
            self.items = Some(params["diagnostics"].clone());
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stderr.abort();
    }
}

// Drain the pipe independently of LSP traffic. Keep only the end of the log
// for startup failures, even if a server is very verbose.
async fn stderr_tail(mut pipe: tokio::process::ChildStderr) -> String {
    let mut tail = Vec::new();
    let mut buf = [0; 4096];
    while let Ok(n) = pipe.read(&mut buf).await {
        if n == 0 {
            break;
        }
        tail.extend_from_slice(&buf[..n]);
        let excess = tail.len().saturating_sub(buf.len());
        tail.drain(..excess);
    }
    String::from_utf8_lossy(&tail).trim().to_owned()
}

fn position_params(uri: &Url, line: u32, column: u32) -> Value {
    json!({
        "textDocument": {"uri": uri.as_str()},
        "position": {"line": line, "character": column}
    })
}

impl Connection {
    async fn failure(&mut self, error: anyhow::Error) -> anyhow::Error {
        let _ = self.child.start_kill();
        let program = self.tools.pyright.as_ref().unwrap_or(&self.tools.ty);
        let error = error.context(program.display().to_string());
        // A descendant may still hold the pipe open after the server exits.
        match timeout(Duration::from_millis(200), &mut self.stderr).await {
            Ok(Ok(detail)) if !detail.is_empty() => error.context(detail),
            _ => error,
        }
    }

    async fn send(&mut self, body: Value) -> Result<()> {
        let body = serde_json::to_vec(&body)?;
        self.input
            .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
            .await?;
        self.input.write_all(&body).await?;
        self.input.flush().await?;
        Ok(())
    }

    async fn receive(&mut self) -> Result<Value> {
        let mut length = None;
        loop {
            let mut header = String::new();
            ensure!(
                self.output.read_line(&mut header).await? > 0,
                "Language server stopped"
            );
            if header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':')
                && name.eq_ignore_ascii_case("Content-Length")
            {
                length = Some(value.trim().parse::<usize>()?);
            }
        }
        let length = length.context("Missing LSP message length")?;
        ensure!(length <= 32 * 1024 * 1024, "LSP message too large");
        let mut bytes = vec![0; length];
        self.output.read_exact(&mut bytes).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    async fn receive_event(&mut self) -> Result<Value> {
        loop {
            let msg = self.receive().await?;
            let Some(method) = msg["method"].as_str() else {
                return Ok(msg);
            };
            if let Some(id) = msg.get("id") {
                let reply = match method {
                    "workspace/configuration" => {
                        let result: Vec<_> = msg["params"]["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|item| match item["section"].as_str() {
                                Some("python") => json!({"pythonPath": self.tools.python}),
                                Some("python.analysis") => json!({
                                    "diagnosticMode": "openFilesOnly",
                                    "autoImportCompletions": false
                                }),
                                _ => Value::Null,
                            })
                            .collect();
                        json!({"jsonrpc":"2.0","id":id,"result":result})
                    }
                    _ => {
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported request"}})
                    }
                };
                self.send(reply).await?;
            } else if method == "textDocument/publishDiagnostics" {
                if self.tools.pyright.is_some() {
                    return Ok(msg);
                }
                let params = &msg["params"];
                if let Some(uri) = params["uri"].as_str()
                    && let Some(cell) = self.published.get_mut(uri)
                {
                    cell.publish(params);
                }
            }
        }
    }

    async fn start_request(&mut self, method: &str, params: Value) -> Result<u64> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        Ok(id)
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.start_request(method, params).await?;
        self.response(id, None).await
    }

    async fn response(&mut self, id: u64, mut preview: Option<prefetch::Preview>) -> Result<Value> {
        loop {
            // Speculative replies can arrive before or after the foreground response.
            let mut msg = self.receive_event().await?;
            if msg["id"] == id {
                if let Some(error) = msg.get("error") {
                    bail!("Language server: {error}");
                }
                return Ok(msg["result"].take());
            }
            self.warming.retain(|&pending| msg["id"] != pending);
            if let Some(preview) = &mut preview {
                preview.receive(&mut msg);
            }
        }
    }

    fn start(tools: &Tools) -> Result<(Self, Value)> {
        let directory = tempfile::tempdir()?;
        let workspace = tools.project.as_deref().unwrap_or(directory.path());
        let root = Url::from_directory_path(workspace)
            .ok()
            .context("Invalid workspace")?;
        let mut capabilities = json!({
            "general": {"positionEncodings": ["utf-16"]},
            "textDocument": {"completion": {"completionItem": {"snippetSupport": false}}}
        });
        let mut options = json!({});
        let mut command = if let Some(path) = &tools.pyright {
            capabilities["workspace"] = json!({"configuration":true});
            let mut cmd = tools.command(path);
            cmd.arg("--stdio");
            // Finder starts GUI apps without the shell's Homebrew or Volta PATH.
            #[cfg(target_os = "macos")]
            {
                let mut dirs = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                    .collect::<Vec<_>>();
                dirs.extend([
                    std::path::PathBuf::from("/opt/homebrew/bin"),
                    "/usr/local/bin".into(),
                ]);
                if let Some(home) = dirs::home_dir() {
                    dirs.push(home.join(".volta/bin"));
                }
                cmd.env("PATH", std::env::join_paths(dirs)?);
            }
            cmd
        } else {
            capabilities["textDocument"]["diagnostic"] = json!({});
            capabilities["notebookDocument"] =
                json!({"synchronization":{"dynamicRegistration":false}});
            options = json!({
                "diagnosticMode": if tools.mypy.is_some() {"off"} else {"openFilesOnly"},
                "completions": {"autoImport": false},
                "showSyntaxErrors": tools.pylint.is_some(),
                "untrustedWorkspace": true
            });
            if let Some(python) = &tools.python {
                options["configuration"] = json!({"environment":{"python":python}});
            }
            let mut cmd = Command::new(&tools.ty);
            cmd.arg("server")
                .env("TY_UV", "off")
                .env_remove("TY_CONFIG_FILE")
                .env_remove("VIRTUAL_ENV");
            cmd
        };
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let mut child = command
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| {
                format!(
                    "Could not start {}",
                    tools.pyright.as_ref().unwrap_or(&tools.ty).display()
                )
            })?;
        let server = Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            uri: root.join(&format!("marius-{}.py", uuid::Uuid::new_v4()))?,
            stderr: tokio::spawn(stderr_tail(child.stderr.take().unwrap())),
            child,
            version: 0,
            next_id: 0,
            warming: vec![],
            tools: tools.clone(),
            notebook: None,
            cells: Source::default(),
            published: HashMap::new(),
            _directory: directory,
        };
        let params = json!({
            "processId":std::process::id(),"rootUri":root.as_str(),
            "workspaceFolders":[{"uri":root.as_str(),"name":"Marius"}],
            "initializationOptions":options,"capabilities":capabilities
        });
        Ok((server, params))
    }

    async fn initialize(&mut self, params: Value) -> Result<()> {
        let init = self.request("initialize", params).await?;
        if self.tools.pyright.is_none() && init["capabilities"]["notebookDocumentSync"].is_object()
        {
            self.notebook = Some(
                self.uri
                    .join(&format!("marius-{}.ipynb", uuid::Uuid::new_v4()))?,
            );
        }
        self.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}))
            .await
    }

    // Structural changes reopen the virtual notebook. Edits update only changed cells.
    async fn sync(&mut self, source: &Source) -> Result<Option<LineMap>> {
        self.version += 1;
        let v = self.version;
        let Some(notebook) = self.notebook.clone() else {
            let (text, map) = source.flat();
            let update = if v == 1 {
                json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":self.uri.as_str(),"version":v,"languageId":"python","text":text}},"jsonrpc":"2.0"})
            } else {
                json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":self.uri.as_str(),"version":v},"contentChanges":[{"text":text}]},"jsonrpc":"2.0"})
            };
            self.send(update).await?;
            return Ok(Some(map));
        };
        let cell_uri =
            |id: crate::notebook::CellId| notebook.join(&format!("marius-cell-{}.py", id.0));
        let old = &self.cells.0;
        let current = &source.0;
        if old.iter().map(|c| c.0).eq(current.iter().map(|c| c.0)) {
            let mut changes = vec![];
            for ((id, text), (_, previous)) in current.iter().zip(old) {
                if !std::sync::Arc::ptr_eq(text, previous) {
                    let uri = cell_uri(*id)?;
                    self.published
                        .insert(uri.to_string(), CellDiagnostics::new(v));
                    changes.push(json!({"document":{"uri":uri.as_str(),"version":v},"changes":[{"text":**text}]}));
                }
            }
            if !changes.is_empty() {
                // Editing one cell can affect all others. Unchanged documents
                // keep their LSP versions even when their diagnostics change.
                for cell in self.published.values_mut() {
                    cell.items = None;
                }
                self.send(json!({"jsonrpc":"2.0","method":"notebookDocument/didChange","params":{
                    "notebookDocument":{"uri":notebook.as_str(),"version":v},"change":{"cells":{"textContent":changes}}}})).await?;
            }
        } else {
            self.published.clear();
            if !old.is_empty() {
                let docs = old
                    .iter()
                    .map(|(id, _)| Ok(json!({"uri":cell_uri(*id)?.as_str()})))
                    .collect::<Result<Vec<_>>>()?;
                self.send(
                    json!({"jsonrpc":"2.0","method":"notebookDocument/didClose","params":{
                    "notebookDocument":{"uri":notebook.as_str()},"cellTextDocuments":docs}}),
                )
                .await?;
            }
            // With ty 1.5, opening 5,000 cells in didOpen took about 8 seconds.
            // Inserting them in one structural edit keeps cell boundaries and
            // avoids the slow initialization path, including after a reorder.
            self.send(json!({
                "jsonrpc": "2.0", "method": "notebookDocument/didOpen",
                "params": {
                    "notebookDocument": {
                        "uri": notebook.as_str(), "notebookType": "jupyter-notebook",
                        "version": v, "cells": []
                    },
                    "cellTextDocuments": []
                }
            }))
            .await?;
            self.version += 1;
            let mut cells = Vec::with_capacity(current.len());
            let mut docs = Vec::with_capacity(current.len());
            for (id, text) in current {
                let uri = cell_uri(*id)?;
                self.published
                    .insert(uri.to_string(), CellDiagnostics::new(self.version));
                cells.push(json!({"kind":2,"document":uri.as_str()}));
                docs.push(
                    json!({"uri":uri.as_str(),"languageId":"python","version":self.version,"text":**text}),
                );
            }
            // Move the two large arrays into the opening update. Embedding them
            // directly in json! would copy every cell and its source again.
            let mut update = json!({
                "jsonrpc": "2.0", "method": "notebookDocument/didChange",
                "params": {
                    "notebookDocument": {"uri": notebook.as_str(), "version": self.version},
                    "change": {"cells": {"structure": {
                        "array": {"start": 0, "deleteCount": 0}
                    }}}
                }
            });
            let structure = &mut update["params"]["change"]["cells"]["structure"];
            structure["array"]["cells"] = Value::Array(cells);
            structure["didOpen"] = Value::Array(docs);
            self.send(update).await?;
        }
        self.cells = source.clone();
        Ok(None)
    }

    async fn diagnostics(&mut self, source: &Source) -> Result<Vec<Diagnostic>> {
        if source.0.is_empty() {
            return Ok(Vec::new());
        }
        let first = self.version == 0;
        let flat = self.sync(source).await?;
        if let Some(notebook) = self.notebook.clone() {
            let mut reports = vec![];
            // ty publishes all cells during notebook sync. The first pull drains those
            // notifications. Pull individually only if a cell did not get a report.
            for (i, (id, _)) in source.0.iter().enumerate() {
                let uri = notebook.join(&format!("marius-cell-{}.py", id.0))?;
                let cached = self
                    .published
                    .get(uri.as_str())
                    .and_then(|cell| cell.items.as_ref());
                let pulled;
                let items = match cached {
                    Some(items) if i > 0 => items,
                    _ => {
                        pulled = self.pull(&uri).await?;
                        &pulled
                    }
                };
                Self::append(&mut reports, items, "ty", |start, end| {
                    Some((*id, start, end))
                })?;
            }
            // Give diagnostics priority. Only warm a new bundled server, and
            // release the connection without waiting for speculative replies.
            if first && self.tools.uses_bundled_checkers() && self.tools.python.is_some() {
                for member in prefetch::targets(source) {
                    let uri = notebook.join(&format!("marius-cell-{}.py", member.cell.0))?;
                    let params = position_params(&uri, member.line, member.end);
                    let id = self
                        .start_request("textDocument/completion", params)
                        .await?;
                    self.warming.push(id);
                }
            }
            return Ok(reports);
        }
        let map = flat.context("Missing line map")?;
        let (name, items) = if self.tools.pyright.is_some() {
            loop {
                let msg = self.receive_event().await?;
                let params = &msg["params"];
                if params["uri"] == self.uri.as_str() && params["version"] == self.version {
                    break ("Pyright", params["diagnostics"].clone());
                }
            }
        } else {
            ("ty", self.pull(&self.uri.clone()).await?)
        };
        let mut reports = vec![];
        Self::append(&mut reports, &items, name, |start, end| {
            map.localize(start, end)
        })?;
        Ok(reports)
    }

    async fn pull(&mut self, uri: &Url) -> Result<Value> {
        let mut report = self
            .request(
                "textDocument/diagnostic",
                json!({"textDocument":{"uri":uri.as_str()}}),
            )
            .await?;
        Ok(report["items"].take())
    }

    fn append(
        reports: &mut Vec<Diagnostic>,
        items: &Value,
        name: &'static str,
        locate: impl Fn(super::Position, super::Position) -> Option<super::CellRange>,
    ) -> Result<()> {
        let pos = |p: &Value| Some((p["line"].as_u64()? as u32, p["character"].as_u64()? as u32));
        reports.extend(
            items
                .as_array()
                .context("Missing diagnostics")?
                .iter()
                .filter_map(|item| {
                    let severity = item["severity"].as_u64().unwrap_or(1);
                    if severity > 2 {
                        return None;
                    }
                    let message = item["message"].as_str()?;
                    let (cell, start, end) =
                        locate(pos(&item["range"]["start"])?, pos(&item["range"]["end"])?)?;
                    Some(Diagnostic {
                        cell,
                        start,
                        end,
                        message: match item["code"].as_str() {
                            Some(code) => format!("{code}  {message}"),
                            None => message.to_owned(),
                        },
                        error: severity == 1,
                        source: name,
                    })
                }),
        );
        Ok(())
    }

    async fn complete(
        &mut self,
        source: &Source,
        cell: CellId,
        line: u32,
        column: u32,
        preview: Option<tokio::sync::oneshot::Sender<String>>,
    ) -> Result<Vec<Completion>> {
        let cold = self.version == 0 || !self.warming.is_empty();
        let (uri, offset) = match self.sync(source).await? {
            Some(map) => {
                let (offset, _) = map
                    .starts
                    .iter()
                    .find(|(_, id)| *id == cell)
                    .context("No active cell")?;
                (self.uri.clone(), *offset)
            }
            None => (
                self.notebook
                    .as_ref()
                    .unwrap()
                    .join(&format!("marius-cell-{}.py", cell.0))?,
                0,
            ),
        };
        let params = position_params(&uri, line + offset, column);
        let preview = if cold
            && self.notebook.is_some()
            && self.tools.uses_bundled_checkers()
            && let Some(sender) = preview
        {
            prefetch::Preview::start(self, source, cell, line, column, &uri, sender).await?
        } else {
            None
        };
        let id = self
            .start_request("textDocument/completion", params)
            .await?;
        let response = self.response(id, preview).await?;
        Ok(response
            .get("items")
            .unwrap_or(&response)
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| item["additionalTextEdits"].is_null())
            .filter_map(|item| {
                Some(Completion {
                    label: item["label"].as_str()?.to_owned(),
                    detail: item["detail"].as_str().map(str::to_owned),
                    documentation: item["documentation"]
                        .as_str()
                        .or_else(|| item["documentation"]["value"].as_str())
                        .map(str::to_owned),
                    sort_text: item["sortText"].as_str().map(str::to_owned),
                })
            })
            .collect())
    }
}

#[test]
fn delayed_notifications_cannot_replace_a_newer_cell_report_or_skip_its_pull() {
    let mut cell = CellDiagnostics::new(3);
    let old = json!({"version":2,"diagnostics":[{"message":"fixed"}]});
    cell.publish(&old);
    cell.publish(&json!({"diagnostics":[]}));
    cell.publish(&json!({"version":4,"diagnostics":[]}));
    assert!(cell.items.is_none());
    cell.publish(&json!({"version":3,"diagnostics":[]}));
    cell.publish(&old);
    assert_eq!(cell.items, Some(json!([])));
}

#[derive(Debug)]
pub struct Completion {
    pub label: String,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub sort_text: Option<String>,
}

#[derive(Default)]
pub struct Server(Option<Connection>);

impl Server {
    async fn run<T>(
        &mut self,
        tools: &Tools,
        op: impl AsyncFnOnce(&mut Connection) -> Result<T>,
    ) -> Result<T> {
        tools.verify().await?;
        // A cancelled read may have consumed part of a frame. Only reuse a healthy stream.
        let previous = self.0.take().filter(|s| &s.tools == tools);
        let (mut server, init) = match previous {
            Some(server) => (server, None),
            None => {
                let (server, params) = Connection::start(tools)?;
                (server, Some(params))
            }
        };
        let result = timeout(Duration::from_secs(12), async {
            if let Some(params) = init {
                server.initialize(params).await?;
            }
            op(&mut server).await
        })
        .await
        .context("Language server timed out")
        .and_then(|result| result);
        let answer = match result {
            Ok(value) => value,
            Err(error) => return Err(server.failure(error).await),
        };
        self.0 = Some(server);
        Ok(answer)
    }

    pub async fn complete(
        &mut self,
        tools: &Tools,
        source: &Source,
        cell: CellId,
        line: u32,
        column: u32,
    ) -> Result<Vec<Completion>> {
        self.complete_with_preview(tools, source, cell, line, column, None)
            .await
    }

    /// Optionally deliver one verified name while the full completion request
    /// is in flight. The final list always comes from the active caret.
    pub async fn complete_with_preview(
        &mut self,
        tools: &Tools,
        source: &Source,
        cell: CellId,
        line: u32,
        column: u32,
        preview: Option<tokio::sync::oneshot::Sender<String>>,
    ) -> Result<Vec<Completion>> {
        self.run(tools, async |s| {
            s.complete(source, cell, line, column, preview).await
        })
        .await
    }
    pub async fn diagnostics(&mut self, tools: &Tools, source: &Source) -> Result<Vec<Diagnostic>> {
        self.run(tools, async |s| s.diagnostics(source).await).await
    }
}
