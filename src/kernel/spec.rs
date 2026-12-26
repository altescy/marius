use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};
use tokio::process::Command;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spec {
    pub name: String,
    pub language: String,
    pub file: PathBuf,
    argv: Vec<String>,
    env: BTreeMap<String, String>,
    #[cfg(unix)]
    signal: bool,
}

impl Spec {
    pub fn read(file: &Path) -> Result<Self> {
        let value: Value = serde_json::from_slice(&fs::read(file)?)?;
        let argv: Vec<String> = serde_json::from_value(value["argv"].clone())?;
        ensure!(
            argv.len() > 1
                && !argv[0].is_empty()
                && argv
                    .iter()
                    .skip(1)
                    .any(|arg| arg.contains("{connection_file}")),
            "Expected a kernel.json command with a connection file argument."
        );
        let env = match value.get("env") {
            Some(env) => serde_json::from_value(env.clone())?,
            None => BTreeMap::new(),
        };
        let name = file
            .parent()
            .and_then(Path::file_name)
            .context("Expected a kernelspec directory")?
            .to_string_lossy()
            .into_owned();
        Ok(Self {
            name,
            language: value["language"].as_str().unwrap_or("text").to_lowercase(),
            file: file.to_owned(),
            argv,
            env,
            #[cfg(unix)]
            signal: value["interrupt_mode"] != "message",
        })
    }
    pub(super) fn python(&self) -> Option<PathBuf> {
        (self.language == "python").then(|| PathBuf::from(&self.argv[0]))
    }

    pub fn command_line(&self) -> String {
        self.argv.join(" ")
    }
    pub(super) fn command(&self, connection: &Path) -> Command {
        let resource = self.file.parent().unwrap().to_string_lossy();
        let mut cmd = Command::new(&self.argv[0]);
        cmd.args(self.argv[1..].iter().map(|arg| {
            arg.replace("{connection_file}", &connection.to_string_lossy())
                .replace("{resource_dir}", &resource)
        }));
        cmd.envs(&self.env);
        cmd
    }
    #[cfg(unix)]
    pub(super) fn signal_interrupt(&self) -> bool {
        self.signal
    }
}

pub fn installed() -> Vec<Spec> {
    let mut roots = vec![];
    if let Some(dirs) = env::var_os("JUPYTER_PATH") {
        roots.extend(env::split_paths(&dirs));
    }
    if let Some(data) = env::var_os("JUPYTER_DATA_DIR") {
        roots.push(data.into());
    }
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Library/Jupyter"));
        roots.push(home.join(".local/share/jupyter"));
    }
    if let Some(data) = dirs::data_dir() {
        roots.push(data.join("jupyter"));
    }
    for key in ["VIRTUAL_ENV", "CONDA_PREFIX"] {
        if let Some(prefix) = env::var_os(key) {
            roots.push(PathBuf::from(prefix).join("share/jupyter"));
        }
    }
    #[cfg(unix)]
    roots.extend([
        "/usr/local/share/jupyter".into(),
        "/usr/share/jupyter".into(),
        "/opt/homebrew/share/jupyter".into(),
    ]);
    #[cfg(windows)]
    if let Some(prefix) = env::var_os("PROGRAMDATA") {
        roots.push(PathBuf::from(prefix).join("jupyter"));
    }
    roots.sort();
    roots.dedup();
    let mut paths: Vec<_> = roots
        .into_iter()
        .filter(|p| p.is_absolute())
        .flat_map(|root| {
            fs::read_dir(root.join("kernels"))
                .into_iter()
                .flatten()
                .flatten()
        })
        .map(|entry| entry.path().join("kernel.json"))
        .collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .filter_map(|path| Spec::read(&path).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn julia_and_r_arguments_remain_separate() -> Result<()> {
        for (language, args) in [
            (
                "julia",
                vec![
                    "/path with spaces/julia",
                    "-i",
                    "--project=@.",
                    "{resource_dir}/kernel.jl",
                    "{connection_file}",
                ],
            ),
            (
                "R",
                vec![
                    "R",
                    "--slave",
                    "-e",
                    "IRkernel::main()",
                    "--args",
                    "{connection_file}",
                ],
            ),
        ] {
            let dir = tempfile::tempdir()?;
            let file = dir.path().join("kernel.json");
            fs::write(
                &file,
                serde_json::json!({"language":language,"argv":args}).to_string(),
            )?;
            let spec = Spec::read(&file)?;
            let connection = dir.path().join("sample connection.json");
            let cmd = spec.command(&connection);
            let actual = cmd.as_std().get_args().collect::<Vec<_>>();
            assert_eq!(actual.len(), args.len() - 1);
            assert_eq!(*actual.last().unwrap(), connection.as_os_str());
            assert_eq!(spec.language, language.to_lowercase());
            if language == "julia" {
                assert_eq!(actual[2], dir.path().join("kernel.jl"));
            }
        }
        Ok(())
    }
}
