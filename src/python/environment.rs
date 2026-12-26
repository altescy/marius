use super::executable;
use anyhow::{Context, Result, bail};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const PACKAGES: &[&str] = &[
    "ipykernel",
    "ipywidgets",
    "pandas",
    "plotly",
    "nbformat",
    "matplotlib",
];

fn uv() -> Result<PathBuf> {
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local/bin"));
    }
    #[cfg(unix)]
    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    dirs.into_iter()
        .map(|dir| dir.join(executable("uv")))
        .find(|p| p.is_absolute() && p.is_file())
        .context("Install uv or add it to PATH, then reopen Marius.")
}

fn run(command: &mut Command) -> Result<()> {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x08000000);
    let result = command
        .stdin(Stdio::null())
        .output()
        .context("Could not launch uv")?;
    if !result.status.success() {
        let message = String::from_utf8_lossy(&result.stderr);
        bail!("{}", message.chars().take(1500).collect::<String>());
    }
    Ok(())
}

pub fn create(directory: &Path) -> Result<PathBuf> {
    let root = directory.join(".venv");
    let uv = uv()?;
    // Reserve the name exclusively, including against dangling symlinks.
    fs::create_dir(&root).with_context(|| {
        format!(
            "Cannot create {}. Existing environments are never replaced.",
            root.display()
        )
    })?;
    let command = || {
        let mut cmd = Command::new(&uv);
        cmd.current_dir(directory)
            .arg("--no-config")
            .env_remove("VIRTUAL_ENV");
        cmd
    };
    run(command()
        .args([
            "venv",
            "--no-project",
            "--allow-existing",
            "--python",
            "3.12",
        ])
        .arg(&root))
    .context("Could not initialize .venv")?;
    let python = root.join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    });
    run(command()
        .args(["pip", "install", "--python"])
        .arg(&python)
        .args(PACKAGES))
    .context("Package installation failed. The partial .venv was left in place.")?;
    Ok(python)
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    #[ignore = "downloads Python packages with uv"]
    async fn provisions_without_replacing_existing_files() {
        use crate::{
            notebook::CellId,
            python::{Server, Source, Tools},
        };
        let dir = tempfile::tempdir().unwrap();
        let python = super::create(dir.path()).unwrap();
        assert!(python.is_file());
        for tool in ["ty", "ruff"] {
            assert!(!python.with_file_name(super::executable(tool)).exists());
        }
        let tools = Tools::bundled(Some(python.clone())).unwrap();
        let source = Source(vec![(
            CellId(1),
            std::sync::Arc::new(
                "import pandas as pd
pd."
                .into(),
            ),
        )]);
        let items = Server::default()
            .complete(&tools, &source, CellId(1), 1, 3)
            .await
            .unwrap();
        assert!(items.iter().any(|item| item.label == "DataFrame"));
        assert!(super::create(dir.path()).is_err());
        assert!(python.is_file());
    }
}
