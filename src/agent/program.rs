use crate::program::{is_executable, system_dirs};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};
use tokio::process::Command;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum Program {
    #[default]
    OpenCode,
    Codex,
    Custom {
        path: PathBuf,
        args: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Settings {
    pub selected: Program,
    pub custom: Option<Program>,
}

impl Settings {
    fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("marius").join("agents.json"))
    }
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| fs::read(p).ok())
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> Result<()> {
        let path = Self::path().ok_or_else(|| anyhow::anyhow!("No configuration directory"))?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(file.as_file(), self)?;
        file.persist(path)?;
        Ok(())
    }
}

impl Program {
    pub fn name(&self) -> &str {
        match self {
            Self::OpenCode => "OpenCode",
            Self::Codex => "Codex",
            Self::Custom { path, .. } => path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Custom agent"),
        }
    }

    pub fn command(&self) -> Result<Command> {
        let dirs = system_dirs();
        let find = |name: &str| {
            dirs.iter()
                .map(|dir| dir.join(format!("{name}{}", env::consts::EXE_SUFFIX)))
                .find(|p| is_executable(p))
        };
        let mut command = match self {
            Self::Custom { path, args } => {
                ensure!(
                    path.is_absolute() && is_executable(path),
                    "Choose an executable using its full path."
                );
                let mut cmd = Command::new(path);
                cmd.args(args);
                cmd
            }
            Self::OpenCode => {
                let path = find("opencode")
                    .or_else(|| {
                        dirs::home_dir()
                            .map(|home| home.join(".opencode/bin/opencode"))
                            .filter(|p| is_executable(p))
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!("Install OpenCode and sign in with opencode auth login.")
                    })?;
                let mut cmd = Command::new(path);
                cmd.arg("acp");
                // Limit common built-ins where the agent supports inline rules.
                // These are defense in depth. The child is still a trusted program.
                if env::var_os("OPENCODE_CONFIG_CONTENT").is_none() {
                    let config = serde_json::json!({
                        "permission": {
                            "bash":"deny", "read":"deny", "edit":"deny",
                            "glob":"deny", "grep":"deny", "list":"deny",
                            "external_directory":"deny","task":"deny"
                        }
                    });
                    cmd.env("OPENCODE_CONFIG_CONTENT", config.to_string());
                }
                cmd
            }
            Self::Codex => {
                let mut cmd = if let Some(path) = find("codex-acp") {
                    Command::new(path)
                } else if cfg!(windows)
                    && let Some(script) = dirs
                        .iter()
                        .map(|d| {
                            d.join("node_modules/@agentclientprotocol/codex-acp/dist/index.js")
                        })
                        .find(|p| p.is_file())
                    && let Some(node) = find("node")
                {
                    let mut cmd = Command::new(node);
                    cmd.arg(script);
                    cmd
                } else {
                    anyhow::bail!("Install @agentclientprotocol/codex-acp and sign in with Codex.")
                };
                cmd.env("INITIAL_AGENT_MODE", "read-only");
                cmd
            }
        };
        let exe = command.as_std().get_program();
        ensure!(
            !cfg!(windows)
                || !matches!(
                    PathBuf::from(exe)
                        .extension()
                        .map(|s| s.to_ascii_lowercase())
                        .as_deref()
                        .and_then(|s| s.to_str()),
                    Some("bat" | "cmd")
                ),
            "Choose a native executable, not a shell script."
        );
        command
            .env("PATH", env::join_paths(dirs)?)
            .env_remove("JUPYTER_TOKEN");
        Ok(command)
    }
}
