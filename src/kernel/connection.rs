use std::{
    io::Write,
    net::{IpAddr, Ipv4Addr},
    process::Stdio,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use jupyter_protocol::{
    ConnectionInfo, ExecutionState, InterruptRequest, JupyterMessage,
    JupyterMessageContent as Content, KernelInfoRequest, ShutdownRequest, Transport,
};
use jupyter_zmq_client as zmq;

use tempfile::NamedTempFile;
use tokio::{
    process::{Child, Command},
    time::timeout,
};
use uuid::Uuid;

use super::spec::Spec;
use std::path::Path;

pub(super) enum Program {
    Python(std::path::PathBuf),
    Installed(Spec),
}

pub(super) struct Connection {
    child: Child,
    #[cfg(unix)]
    signal: bool,
    shell: zmq::ClientShellConnection,
    iopub: zmq::ClientIoPubConnection,
    control: zmq::ClientControlConnection,
    _file: NamedTempFile,
}

impl Connection {
    pub async fn open(program: Program, directory: &Path) -> Result<Self> {
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let (ports, reservations) = zmq::peek_ports_with_listeners(ip, 5).await?;
        let info = ConnectionInfo {
            ip: ip.to_string(),
            transport: Transport::TCP,
            shell_port: ports[0],
            iopub_port: ports[1],
            stdin_port: ports[2],
            control_port: ports[3],
            hb_port: ports[4],
            key: Uuid::new_v4().to_string(),
            signature_scheme: "hmac-sha256".into(),
            kernel_name: Some(match &program {
                Program::Python(_) => "python3".into(),
                Program::Installed(s) => s.name.clone(),
            }),
        };
        let mut file = NamedTempFile::with_suffix(".json")?;
        serde_json::to_writer(&mut file, &info)?;
        file.flush()?;
        #[cfg(unix)]
        let signal = matches!(&program,Program::Installed(spec) if spec.signal_interrupt());
        let mut command = match program {
            Program::Python(python) => {
                let mut cmd = Command::new(python);
                cmd.args(["-P", "-m", "ipykernel_launcher", "-f"])
                    .arg(file.path())
                    .env("MPLBACKEND", "module://matplotlib_inline.backend_inline")
                    .env("PLOTLY_RENDERER", "plotly_mimetype");
                cmd
            }
            Program::Installed(spec) => spec.command(file.path()),
        };
        command
            .current_dir(directory)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        drop(reservations);
        let mut child = command
            .spawn()
            .context("Could not start the selected kernel")?;
        let session = Uuid::new_v4().to_string();
        let connect = async {
            let mut iopub = zmq::create_client_iopub_connection(&info, "", &session).await?;
            let mut shell = zmq::create_client_shell_connection_with_identity(
                &info,
                &session,
                zmq::peer_identity_for_session(&session)?,
            )
            .await?;
            let control = zmq::create_client_control_connection(&info, &session).await?;
            // The first IOPub messages can precede the subscription. Probe both
            // channels before dispatching the first user request.
            loop {
                let probe: JupyterMessage = KernelInfoRequest {}.into();
                let id = probe.header.msg_id.clone();
                shell.send(probe).await?;
                let wait = async {
                    let (mut reply, mut idle) = (false, false);
                    while !(reply && idle) {
                        tokio::select! {
                            message = shell.read() => {
                                let message = message?;
                                reply |= matches_id(&message, &id) && matches!(message.content, Content::KernelInfoReply(_));
                            }
                            message = iopub.read() => {
                                let message = message?;
                                idle |= matches_id(&message, &id) && is_idle(&message.content);
                            }
                        }
                    }
                    Ok::<_, anyhow::Error>(())
                };
                if let Ok(result) = timeout(Duration::from_secs(2), wait).await {
                    result?;
                    break;
                }
            }
            Ok::<_, anyhow::Error>((shell, iopub, control))
        };
        let (shell, iopub, control) = tokio::select! {
            status = child.wait() => bail!("Kernel exited ({}). Check the interpreter or kernelspec.", status?),
            result = connect => result?,
        };
        Ok(Self {
            #[cfg(unix)]
            signal,
            child,
            shell,
            iopub,
            control,
            _file: file,
        })
    }

    pub async fn send(&mut self, msg: JupyterMessage) -> Result<()> {
        self.shell.send(msg).await?;
        Ok(())
    }
    pub async fn read(&mut self) -> Result<JupyterMessage> {
        tokio::select! {
            status=self.child.wait()=>bail!("Kernel exited ({})",status?),
            message=self.shell.read()=>Ok(message?),
            message=self.iopub.read()=>Ok(message?),
        }
    }
    pub async fn interrupt(&mut self) -> Result<()> {
        #[cfg(unix)]
        if self.signal {
            let pid = self.child.id().context("Kernel has exited")?;
            // SAFETY: send SIGINT only to the child we own and have not reaped.
            if unsafe { libc::kill(pid as libc::pid_t, libc::SIGINT) } != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            return Ok(());
        }
        self.control.send(InterruptRequest {}.into()).await?;
        Ok(())
    }

    pub async fn shutdown(&mut self) {
        let _ = timeout(Duration::from_secs(2), async {
            self.control
                .send(ShutdownRequest { restart: false }.into())
                .await?;
            self.child.wait().await?;
            Ok::<_, anyhow::Error>(())
        })
        .await;
    }
}

pub(super) fn matches_id(message: &JupyterMessage, id: &str) -> bool {
    message
        .parent_header
        .as_ref()
        .is_some_and(|parent| parent.msg_id == id)
}

pub(super) fn is_idle(content: &Content) -> bool {
    matches!(content, Content::Status(status) if matches!(status.execution_state, ExecutionState::Idle))
}
