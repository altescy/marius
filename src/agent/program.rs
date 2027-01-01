use crate::program::{is_executable, system_dirs};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, fs, path::PathBuf};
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
#[serde(default)]
pub struct LaunchOptions {
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
}

impl LaunchOptions {
    pub fn parse(args: &str, vars: &str) -> Result<Self> {
        let mut options = Self {
            args: args
                .lines()
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
                .collect(),
            ..Self::default()
        };
        for line in vars.lines().filter(|line| !line.trim().is_empty()) {
            let Some((name, value)) = line.split_once('=') else {
                anyhow::bail!("Use NAME=value, one per line.")
            };
            ensure!(
                options
                    .env
                    .insert(name.trim().to_owned(), value.to_owned())
                    .is_none(),
                "Duplicate variable name."
            );
        }
        options.validate()?;
        Ok(options)
    }
    fn validate(&self) -> Result<()> {
        for (name, value) in &self.env {
            ensure!(
                !name.is_empty()
                    && name.bytes().enumerate().all(|(i, b)| b == b'_'
                        || b.is_ascii_alphabetic()
                        || (i > 0 && b.is_ascii_digit())),
                "Invalid variable name."
            );
            ensure!(
                !name.eq_ignore_ascii_case("JUPYTER_TOKEN"),
                "JUPYTER_TOKEN is reserved."
            );
            ensure!(!value.contains('\0'), "Invalid variable value.");
        }
        ensure!(
            self.args.iter().all(|v| !v.contains('\0')),
            "Invalid argument."
        );
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub selected: Program,
    pub custom: Option<Program>,
    opencode: LaunchOptions,
    codex: LaunchOptions,
    custom_env: BTreeMap<String, String>,
}

impl Settings {
    pub fn options(&self) -> LaunchOptions {
        match &self.selected {
            Program::OpenCode => self.opencode.clone(),
            Program::Codex => self.codex.clone(),
            Program::Custom { args, .. } => LaunchOptions {
                args: args.clone(),
                env: self.custom_env.clone(),
            },
        }
    }

    pub fn set_options(&mut self, options: LaunchOptions) {
        match &mut self.selected {
            Program::OpenCode => self.opencode = options,
            Program::Codex => self.codex = options,
            Program::Custom { args, .. } => {
                *args = options.args;
                self.custom_env = options.env;
                self.custom = Some(self.selected.clone());
            }
        }
    }

    pub fn command(&self) -> Result<Command> {
        let options = self.options();
        options.validate()?;
        let mut cmd = self.selected.command()?;
        if !matches!(self.selected, Program::Custom { .. }) {
            cmd.args(options.args);
        }
        cmd.envs(options.env);
        Ok(cmd)
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn options_follow_the_agent_and_preserve_argument_boundaries() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"selected":"OpenCode","custom":null}"#).unwrap();
        let opts = LaunchOptions::parse("--profile\nwork profile", "PROFILE=A=B").unwrap();
        settings.set_options(opts.clone());
        settings.selected = Program::Codex;
        assert_eq!(settings.options(), LaunchOptions::default());
        settings.selected = Program::Custom {
            path: std::env::current_exe().unwrap(),
            args: vec![],
        };
        settings.set_options(opts.clone());
        let cmd = settings.command().unwrap();
        let cmd = cmd.as_std();
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            ["--profile", "work profile"]
        );
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "PROFILE" && v == Some(std::ffi::OsStr::new("A=B")))
        );
        settings.selected = Program::OpenCode;
        assert_eq!(settings.options(), opts);
        for invalid in [
            "MISSING",
            "=foo",
            "1x=foo",
            "x=y\nx=z",
            "JUPYTER_TOKEN=value",
        ] {
            assert!(LaunchOptions::parse("", invalid).is_err());
        }
    }
}
