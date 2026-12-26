use super::{
    Target,
    connection::{Connection, Program},
    remote::Remote,
};
use anyhow::Result;
use jupyter_protocol::JupyterMessage;

pub(super) enum Transport {
    Local(Box<Connection>),
    Server(Box<Remote>),
}

impl Transport {
    pub async fn open(target: Target) -> Result<Self> {
        let (program, directory) = match target {
            Target::Python(launch) => (Program::Python(launch.python), launch.directory),
            Target::Installed(spec, dir) => (Program::Installed(spec), dir),
            Target::Remote(kernel) => {
                return Ok(Self::Server(Box::new(Remote::open(kernel).await?)));
            }
        };
        Ok(Self::Local(Box::new(
            Connection::open(program, &directory).await?,
        )))
    }
    pub async fn send(&mut self, msg: JupyterMessage) -> Result<()> {
        match self {
            Self::Local(c) => c.send(msg).await,
            Self::Server(c) => c.send(msg).await,
        }
    }
    pub async fn read(&mut self) -> Result<JupyterMessage> {
        match self {
            Self::Local(c) => c.read().await,
            Self::Server(c) => c.read().await,
        }
    }
    pub async fn interrupt(&mut self) -> Result<()> {
        match self {
            Self::Local(c) => c.interrupt().await,
            Self::Server(c) => c.interrupt().await,
        }
    }
    pub async fn shutdown(&mut self) -> Result<()> {
        match self {
            Self::Local(c) => {
                c.shutdown().await;
                Ok(())
            }
            Self::Server(c) => c.shutdown().await,
        }
    }
}
