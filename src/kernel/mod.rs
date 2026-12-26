mod connection;
pub mod environment;
pub mod remote;
mod response;
pub mod spec;
mod transport;
pub mod widget;

use anyhow::{Context, Result};
use jupyter_protocol::{
    CommMsg, ExecuteRequest, JupyterMessage, JupyterMessageContent as Content, ReplyStatus,
};
use std::{path::PathBuf, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::notebook::{CellId, Output};
use connection::{is_idle, matches_id};
use transport::Transport;

pub struct Launch {
    pub python: PathBuf,
    pub directory: PathBuf,
}

pub enum Target {
    Python(Launch),
    Installed(spec::Spec, PathBuf),
    Remote(remote::Kernel),
}
impl From<Launch> for Target {
    fn from(value: Launch) -> Self {
        Self::Python(value)
    }
}

pub struct Request {
    pub cell: CellId,
    pub code: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    Failed,
    Interrupted,
}

#[derive(Debug)]
pub enum Event {
    Ready,
    Started(CellId),
    Clear(CellId),
    Output(CellId, Output),
    Display(CellId, String, Output),
    UpdateDisplay(String, Output),
    Finished(CellId, usize, Outcome),
    Widget(widget::Change),
    Failed(String),
}

pub struct Client {
    requests: mpsc::UnboundedSender<Request>,
    interrupts: mpsc::Sender<()>,
    comms: mpsc::UnboundedSender<CommMsg>,
    done: oneshot::Receiver<Result<()>>,
}

impl Client {
    pub fn execute(&self, request: Request) -> bool {
        self.requests.send(request).is_ok()
    }
    pub fn interrupt(&self) {
        let _ = self.interrupts.try_send(());
    }
    pub fn communicate(&self, msg: CommMsg) -> bool {
        self.comms.send(msg).is_ok()
    }
    pub async fn close(self) -> Result<()> {
        let Self {
            done,
            requests,
            interrupts,
            comms,
        } = self;
        drop((requests, interrupts, comms));
        done.await?
    }
}

pub type Events = mpsc::Receiver<Event>;
type Sender = mpsc::Sender<Event>;

pub fn session<T: Into<Target>>(
    target: T,
) -> (Client, Events, impl Future<Output = ()> + Send + use<T>) {
    let target = target.into();
    let (requests, queue) = mpsc::unbounded_channel();
    let (interrupts, stop) = mpsc::channel(1);
    let (comms, messages) = mpsc::unbounded_channel();
    let (tx, events) = mpsc::channel(64);
    let (finished, done) = oneshot::channel();
    let worker = async move {
        let result = async {
            let mut kernel = timeout(Duration::from_secs(35), Transport::open(target))
                .await
                .context("Kernel startup timed out")??;
            let result = run(&mut kernel, queue, stop, messages, &tx).await;
            let shutdown = kernel.shutdown().await;
            result.and(shutdown)
        }
        .await;
        if let Err(error) = &result {
            let _ = tx.send(Event::Failed(format!("{error:#}"))).await;
        }
        let _ = finished.send(result);
    };
    (
        Client {
            requests,
            interrupts,
            comms,
            done,
        },
        events,
        worker,
    )
}

struct Active {
    cell: CellId,
    id: String,
    reply: Option<(usize, Outcome)>,
    idle: bool,
    clear: bool,
}

impl Active {
    async fn receive(&mut self, message: JupyterMessage, tx: &Sender) -> Result<bool> {
        if !matches_id(&message, &self.id) {
            return Ok(false);
        }
        match message.content {
            Content::ExecuteReply(reply) => {
                let outcome = match reply.status {
                    ReplyStatus::Ok => Outcome::Completed,
                    ReplyStatus::Aborted => Outcome::Interrupted,
                    ReplyStatus::Error
                        if reply
                            .error
                            .as_ref()
                            .is_some_and(|e| e.ename == "KeyboardInterrupt") =>
                    {
                        Outcome::Interrupted
                    }
                    ReplyStatus::Error => Outcome::Failed,
                };
                self.reply = Some((reply.execution_count.value(), outcome));
            }
            Content::ClearOutput(reset) => {
                self.clear = reset.wait;
                if !self.clear {
                    tx.send(Event::Clear(self.cell)).await?;
                }
            }
            content if is_idle(&content) => self.idle = true,
            content => {
                if let Some(output) = response::output(content)? {
                    if self.clear {
                        tx.send(Event::Clear(self.cell)).await?;
                        self.clear = false;
                    }
                    tx.send(response::cell_event(self.cell, output)).await?;
                }
            }
        }
        if self.idle
            && let Some((count, outcome)) = self.reply
        {
            tx.send(Event::Finished(self.cell, count, outcome)).await?;
            return Ok(true);
        }
        Ok(false)
    }
}

async fn run(
    kernel: &mut Transport,
    mut queue: mpsc::UnboundedReceiver<Request>,
    mut stop: mpsc::Receiver<()>,
    mut messages: mpsc::UnboundedReceiver<CommMsg>,
    tx: &Sender,
) -> Result<()> {
    tx.send(Event::Ready).await?;
    let mut active: Option<Active> = None;
    let mut captures = widget::Captures::default();
    loop {
        tokio::select! {
            _ = tx.closed() => break,
            next = queue.recv(), if active.is_none() => {
                let Some(request) = next else { break };
                if queue.is_closed() {
                    break;
                }
                tx.send(Event::Started(request.cell)).await?;
                let mut execute = ExecuteRequest::new(request.code);
                execute.allow_stdin = false;
                let msg: JupyterMessage = execute.into();
                active = Some(Active {
                    cell: request.cell,
                    id: msg.header.msg_id.clone(),
                    reply: None,
                    idle: false,
                    clear: false,
                });
                kernel.send(msg).await?;
            }
            interrupt = stop.recv() => {
                if interrupt.is_none() {
                    break;
                }
                if active.is_some() {
                    kernel.interrupt().await?;
                }
            }
            comm = messages.recv() => {
                let Some(comm) = comm else { break };
                kernel.send(comm.into()).await?;
            }
            message = kernel.read() => {
                let message = message?;
                // A display can be updated by another request or an idle callback.
                if let Content::UpdateDisplayData(update) = message.content {
                    if let Some(id) = update.transient.display_id.filter(|s| !s.is_empty()) {
                        let output = Output::new(serde_json::json!({
                            "output_type":"display_data", "data":update.data, "metadata":update.metadata
                        }));
                        tx.send(Event::UpdateDisplay(id, output)).await?;
                    }
                } else if let Some(change) = captures.route(&message)? {
                    tx.send(Event::Widget(change)).await?;
                } else if let Some(current) = &mut active
                    && current.receive(message, tx).await?
                {
                    active = None;
                }
            }
        }
    }
    if let Some(mut request) = active {
        // Drain the interrupted reply before shutting down the transport.
        let _ = timeout(Duration::from_secs(2), async {
            kernel.interrupt().await?;
            let mut replied = request.reply.is_some();
            while !request.idle || !replied {
                let message = kernel.read().await?;
                if matches_id(&message, &request.id) {
                    request.idle |= is_idle(&message.content);
                    replied |= matches!(message.content, Content::ExecuteReply(_));
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .await;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
