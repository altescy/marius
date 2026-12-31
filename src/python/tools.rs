use super::{Approval, executable};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tools {
    pub(super) bundled: bool,
    pub(super) fingerprint: Option<String>,
    pub(super) python: Option<PathBuf>,
    pub(super) ty: PathBuf,
    pub(super) ruff: PathBuf,
    pub(super) project: Option<PathBuf>,
    pub(super) pyright: Option<PathBuf>,
    pub(super) mypy: Option<PathBuf>,
    pub(super) pylint: Option<PathBuf>,
}

impl Tools {
    fn from_paths(ty: PathBuf, ruff: PathBuf, python: Option<PathBuf>) -> Self {
        Self {
            bundled: false,
            fingerprint: None,
            python,
            ty,
            ruff,
            project: None,
            pyright: None,
            mypy: None,
            pylint: None,
        }
    }

    fn from_dir(dir: &Path, python: Option<PathBuf>) -> Self {
        Self::from_paths(
            dir.join(executable("ty")),
            dir.join(executable("ruff")),
            python,
        )
    }

    fn external(python: Option<PathBuf>, dirs: &[PathBuf]) -> anyhow::Result<Self> {
        Self::from_paths(locate(dirs, "ty")?, locate(dirs, "ruff")?, python).bind_consent()
    }

    pub fn new(python: &Path) -> Self {
        let dir = python.parent().unwrap_or(python);
        let dir = if cfg!(windows) && !dir.join(executable("ty")).is_file() {
            dir.join("Scripts")
        } else {
            dir.to_owned()
        };
        Self::from_dir(&dir, Some(python.to_owned()))
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        for path in [&self.ty, &self.ruff] {
            anyhow::ensure!(
                is_executable(path),
                "Missing or non-executable {}. Install Marius editor tools or select a Python environment with ty and Ruff.",
                path.display()
            );
        }
        Ok(())
    }

    pub fn uses_bundled_checkers(&self) -> bool {
        self.bundled && self.pyright.is_none() && self.mypy.is_none() && self.pylint.is_none()
    }

    pub fn is_project(&self) -> bool {
        self.project.is_some()
    }

    fn bind_consent(mut self) -> anyhow::Result<Self> {
        if !self.uses_bundled_checkers() {
            self.fingerprint = Some(Approval::fingerprint(&self).ok_or_else(|| {
                anyhow::anyhow!("Could not verify the Python tools or project settings.")
            })?);
        }
        Ok(self)
    }

    // Check the same snapshot for one-time and remembered consent. Never do
    // file reads on the UI thread, including during explicit formatting.
    pub(super) async fn verify(&self) -> anyhow::Result<()> {
        if self.fingerprint.is_some() {
            let tools = self.clone();
            let valid = tokio::task::spawn_blocking(move || {
                Approval::fingerprint(&tools) == tools.fingerprint
            })
            .await?;
            if !valid {
                return Err(ConsentChanged.into());
            }
        }
        Ok(())
    }

    pub fn server_name(&self) -> &'static str {
        if self.pyright.is_some() {
            "Pyright"
        } else {
            "ty"
        }
    }

    pub fn checker_name(&self) -> &'static str {
        if self.mypy.is_some() {
            "mypy"
        } else {
            self.server_name()
        }
    }

    pub fn linter_name(&self) -> &'static str {
        if self.pylint.is_some() {
            "Pylint"
        } else {
            "Ruff"
        }
    }

    pub fn label(&self) -> String {
        let checker = if self.mypy.is_some() {
            "ty + mypy"
        } else {
            self.server_name()
        };
        format!("{checker} + {}", self.linter_name())
    }

    // A pip entry point may retain an absolute shebang from before a venv
    // was moved. Only reinterpret Python scripts belonging to the selected venv.
    pub(super) fn command(&self, program: &Path) -> tokio::process::Command {
        #[cfg(unix)]
        if let Some(python) = &self.python
            && python.parent() == program.parent()
            && python
                .parent()
                .and_then(Path::parent)
                .is_some_and(|root| root.join("pyvenv.cfg").is_file())
            && relocated_entry_point(program, python)
        {
            let mut cmd = tokio::process::Command::new(python);
            cmd.args(["-I", "-B"]).arg(program);
            return cmd;
        }
        tokio::process::Command::new(program)
    }

    pub fn programs(&self) -> String {
        [
            Some(self.pyright.as_ref().unwrap_or(&self.ty)),
            self.mypy.as_ref(),
            self.pylint.as_ref(),
            Some(&self.ruff),
        ]
        .into_iter()
        .flatten()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n")
    }

    // Only sidecars installed with the application may run without consent.
    pub fn bundled(python: Option<PathBuf>) -> Option<Self> {
        let exe = env::current_exe().ok()?;
        let bin = exe.parent()?;
        let mut dirs = vec![];
        if cfg!(target_os = "macos") && bin.ends_with("Contents/MacOS") {
            dirs.push(bin.parent()?.join("Helpers"));
        } else {
            dirs.push(bin.join("editor-tools"));
            // Only use staged development tools inside this checkout's build tree.
            let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
            if bin.starts_with(&target) {
                let tools = target.join("editor-tools");
                dirs.push(tools.join("bin"));
                dirs.push(tools.join("Scripts"));
            }
        }
        dirs.into_iter()
            .map(|dir| Self::from_dir(&dir, python.clone()))
            .find(|t| t.validate().is_ok())
            .map(|mut t| {
                t.bundled = true;
                t
            })
    }
}

// Desktop launchers may omit the shell's package-manager directories.
pub(super) fn system_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .collect();
    dirs.extend(fallback_dirs());
    dirs
}

fn fallback_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local/bin"));
        #[cfg(target_os = "macos")]
        dirs.push(home.join(".volta/bin"));
    }
    #[cfg(target_os = "linux")]
    dirs.push("/home/linuxbrew/.linuxbrew/bin".into());
    #[cfg(target_os = "macos")]
    dirs.push("/opt/homebrew/bin".into());
    #[cfg(unix)]
    dirs.extend([PathBuf::from("/usr/local/bin"), PathBuf::from("/usr/bin")]);
    dirs
}

fn search_dirs(
    python: Option<&Path>,
    project: Option<&Path>,
    system: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(bin) = python.and_then(Path::parent) {
        dirs.push(bin.to_owned());
        #[cfg(windows)]
        dirs.push(bin.join("Scripts"));
    }
    if let Some(root) = project {
        dirs.push(root.join("node_modules/.bin"));
    }
    dirs.extend(system);
    dirs
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

pub(super) fn locate(dirs: &[PathBuf], name: &str) -> anyhow::Result<PathBuf> {
    dirs.iter()
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| candidates(dir, name, cfg!(windows)))
        .find(|path| is_executable(path))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "Cannot find {name}. Install it in the selected environment or add it to PATH."
            )
        })
}

// npm installs a .cmd shim in node_modules/.bin and in the global bin
// directory on Windows. Pass only the fixed --stdio argument to that shim.
fn candidates(dir: &Path, name: &str, windows: bool) -> impl Iterator<Item = PathBuf> {
    let program = if windows {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::iter::once(dir.join(program)).chain(
        (windows && name == "pyright-langserver").then(|| dir.join("pyright-langserver.cmd")),
    )
}

#[derive(Debug)]
pub struct ConsentChanged;

impl std::fmt::Display for ConsentChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "Python tools or settings changed. Review the new configuration before continuing.",
        )
    }
}

impl std::error::Error for ConsentChanged {}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ToolPreference {
    #[default]
    Auto,
    Default,
    Project,
    Off,
}

#[cfg(unix)]
fn relocated_entry_point(path: &Path, python: &Path) -> bool {
    use std::io::{BufRead, Read};
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut first = String::new();
    if std::io::BufReader::new(file.take(1024))
        .read_line(&mut first)
        .is_err()
    {
        return false;
    }
    let Some(shebang) = first.trim_end().strip_prefix("#!") else {
        return false;
    };
    let original = Path::new(shebang);
    if !original.is_absolute() || original == python || original.is_file() {
        return false;
    }
    let Some(version) = shebang
        .rsplit('/')
        .next()
        .and_then(|bin| bin.strip_prefix("python"))
    else {
        return false;
    };
    version.bytes().all(|c| c.is_ascii_digit() || c == b'.')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub setup_error: Option<String>,
    pub bundled: Option<Tools>,
    pub approval: Option<Approval>,
    pub automatic: bool,
    pub local: Result<Tools, String>,
    pub project: Option<(Project, Result<Tools, String>)>,
}

impl Discovery {
    /// Resolve the user's choice separately from the available programs.
    /// The second value requests confirmation before using external tools.
    pub fn resolve(&self, preference: ToolPreference, saved: bool) -> (Option<Tools>, bool) {
        match preference {
            ToolPreference::Off => (None, false),
            ToolPreference::Default => (
                self.bundled.clone(),
                self.bundled.is_none() && self.local.is_ok(),
            ),
            ToolPreference::Project | ToolPreference::Auto => {
                if let Some((_, Ok(tools))) = &self.project {
                    if self.automatic {
                        return (Some(tools.clone()), false);
                    }
                    return (
                        self.bundled.clone(),
                        saved || preference == ToolPreference::Project,
                    );
                }
                (self.bundled.clone(), false)
            }
        }
    }

    pub fn scan(directory: &Path, python: Option<PathBuf>) -> Self {
        let approvals = dirs::config_dir().map(|dir| dir.join("Marius/project-tool-approvals"));
        Self::scan_with(
            directory,
            Tools::bundled(python.clone()),
            python,
            approvals.as_deref(),
        )
    }

    fn scan_with(
        directory: &Path,
        bundled: Option<Tools>,
        python: Option<PathBuf>,
        approvals: Option<&Path>,
    ) -> Self {
        let local = match &bundled {
            Some(tools) => Ok(tools.clone()),
            None => {
                let dirs = search_dirs(python.as_deref(), None, system_dirs());
                Tools::external(python, &dirs).map_err(|e| e.to_string())
            }
        };
        let detected = Project::find(directory);
        let mut setup_error = detected.as_ref().err().cloned();
        let project = detected.ok().flatten().map(|p| {
            let configured = local
                .clone()
                .and_then(|t| p.configure(t).map_err(|e| e.to_string()));
            if let Err(error) = &configured {
                setup_error = Some(format!(
                    "Project setup failed in {}\n{error}",
                    p.directory.display()
                ));
            }
            (p, configured)
        });
        let mut approval = None;
        let mut automatic = false;
        if let Some((_, Ok(tools))) = &project {
            if tools.uses_bundled_checkers() {
                automatic = true;
            } else if let Some(dir) = approvals {
                approval = Approval::new(dir, tools);
                automatic = approval.as_ref().is_some_and(Approval::allowed);
            }
        }
        Self {
            setup_error: setup_error.or_else(|| local.as_ref().err().cloned()),
            bundled,
            local,
            project,
            automatic,
            approval,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub directory: PathBuf,
    pub names: Vec<&'static str>,
}

impl Project {
    pub fn detect(directory: &Path) -> Option<Self> {
        Self::find(directory).ok().flatten()
    }

    fn find(directory: &Path) -> Result<Option<Self>, String> {
        for root in directory.ancestors() {
            let pyproject = root.join("pyproject.toml");
            let parsed = fs::symlink_metadata(&pyproject)
                .ok()
                .filter(|m| m.is_file() && m.len() <= 1024 * 1024)
                .map(|_| {
                    let text = fs::read_to_string(&pyproject)
                        .map_err(|e| format!("Could not read {}\n{e}", pyproject.display()))?;
                    text.parse::<toml::Table>()
                        .map_err(|e| format!("Could not parse {}\n{e}", pyproject.display()))
                })
                .transpose()?;
            let table = parsed.as_ref().and_then(|t| t.get("tool"));
            let mut names = vec![];
            for (name, key, files) in [
                ("Pyright", "pyright", &["pyrightconfig.json"][..]),
                ("mypy", "mypy", &["mypy.ini", ".mypy.ini"]),
                (
                    "Pylint",
                    "pylint",
                    &["pylintrc", ".pylintrc", "pylintrc.toml", ".pylintrc.toml"],
                ),
                ("ty", "ty", &["ty.toml"]),
                ("Ruff", "ruff", &["ruff.toml", ".ruff.toml"]),
            ] {
                if table
                    .and_then(|t| t.get(key))
                    .is_some_and(toml::Value::is_table)
                    || files.iter().any(|f| root.join(f).is_file())
                {
                    names.push(name);
                }
            }
            if !names.is_empty() {
                return Ok(Some(Self {
                    directory: root.to_owned(),
                    names,
                }));
            }
            if root.join(".git").exists() || Some(root) == dirs::home_dir().as_deref() {
                break;
            }
        }
        Ok(None)
    }

    pub fn configure(&self, mut tools: Tools) -> anyhow::Result<Tools> {
        let dirs = search_dirs(
            tools.python.as_deref(),
            Some(&self.directory),
            system_dirs(),
        );
        if self.names.contains(&"Pyright") {
            tools.pyright = Some(locate(&dirs, "pyright-langserver")?);
        } else if self.names.contains(&"mypy") {
            tools.mypy = Some(locate(&dirs, "mypy")?);
        }
        if self.names.contains(&"Pylint") {
            tools.pylint = Some(locate(&dirs, "pylint")?);
        }
        tools.project = Some(self.directory.clone());
        tools.bind_consent()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(executable(name));
        fs::write(&path, "prior").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linuxbrew_is_a_fallback_even_without_a_shell_path() {
        let dirs = fallback_dirs();
        assert!(dirs.ends_with(&[
            "/home/linuxbrew/.linuxbrew/bin".into(),
            "/usr/local/bin".into(),
            "/usr/bin".into(),
        ]));
    }

    #[test]
    fn path_tools_work_without_an_interpreter() {
        let tmp = tempfile::tempdir().unwrap();
        let ty = program(tmp.path(), "ty");
        let ruff = program(tmp.path(), "ruff");
        let tools = Tools::external(None, &[tmp.path().into()]).unwrap();
        assert_eq!(tools.ty, ty);
        assert_eq!(tools.ruff, ruff);
        assert!(tools.fingerprint.is_some());
    }

    #[tokio::test]
    async fn external_tools_resolve_independently_and_recheck_both_programs() {
        let env = tempfile::tempdir().unwrap();
        let system = tempfile::tempdir().unwrap();
        let python = program(env.path(), "python");
        let ty = program(env.path(), "ty");
        program(system.path(), "ty");
        let dirs = search_dirs(Some(&python), None, vec![system.path().to_owned()]);
        assert!(Tools::external(Some(python.clone()), &dirs).is_err());
        #[cfg(unix)]
        fs::write(env.path().join("ruff"), "not executable").unwrap();
        let ruff = program(system.path(), "ruff");
        let tools = Tools::external(Some(python), &dirs).unwrap();
        assert_eq!(tools.ty, ty);
        assert_eq!(tools.ruff, ruff);
        assert!(!tools.uses_bundled_checkers());
        for path in [ty, ruff] {
            tools.verify().await.unwrap();
            fs::write(&path, "other").unwrap();
            assert!(tools.verify().await.unwrap_err().is::<ConsentChanged>());
            fs::write(path, "prior").unwrap();
        }
    }

    #[test]
    fn only_bundled_defaults_are_automatic() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join(".git")).unwrap();
        let python = program(root, "python");
        program(root, "ty");
        program(root, "ruff");
        let external = Discovery::scan_with(root, None, Some(python.clone()), None);
        assert!(external.local.as_ref().unwrap().fingerprint.is_some());
        let mut bundled = Tools::from_dir(&root.join("sidecars"), Some(python.clone()));
        bundled.bundled = true;
        let default = Discovery::scan_with(root, Some(bundled.clone()), Some(python), None);
        assert_eq!(default.local.as_ref().unwrap(), &bundled);
        assert_eq!(external.resolve(ToolPreference::Auto, true), (None, false));
        for preference in [ToolPreference::Auto, ToolPreference::Default] {
            assert_eq!(
                default.resolve(preference, true),
                (Some(bundled.clone()), false)
            );
        }
    }

    #[tokio::test]
    async fn explicit_external_defaults_prompt_again_after_refresh_or_upgrade() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join(".git")).unwrap();
        let python = program(root, "python");
        program(root, "ty");
        let ruff = program(root, "ruff");
        let scan = || Discovery::scan_with(root, None, Some(python.clone()), None);
        let approved = scan().local.unwrap();
        for saved in [false, true] {
            assert_eq!(scan().resolve(ToolPreference::Default, saved), (None, true));
        }
        fs::write(ruff, "upgrade").unwrap();
        assert!(approved.verify().await.unwrap_err().is::<ConsentChanged>());
        let mut refreshed = scan();
        assert_ne!(refreshed.local.as_ref().unwrap(), &approved);
        assert_eq!(
            refreshed.resolve(ToolPreference::Default, true),
            (None, true)
        );
        refreshed.local = Err("Missing Ruff".into());
        assert_eq!(
            refreshed.resolve(ToolPreference::Default, true),
            (None, false)
        );
    }

    #[test]
    fn external_ruff_project_remembers_and_revalidates_consent() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let approvals = root.join("approvals");
        let python = program(root, "python");
        program(root, "ty");
        let ruff = program(root, "ruff");
        let config = root.join("ruff.toml");
        fs::write(&config, "").unwrap();
        let scan = || Discovery::scan_with(root, None, Some(python.clone()), Some(&approvals));
        let initial = scan();
        assert_eq!(initial.resolve(ToolPreference::Auto, true), (None, true));
        let approval = initial.approval.unwrap();
        approval.remember().unwrap();
        let reopened = scan();
        let (tools, ask) = reopened.resolve(ToolPreference::Auto, true);
        assert!(!ask);
        assert!(tools.unwrap().is_project());
        assert_eq!(
            reopened.resolve(ToolPreference::Default, true),
            (None, true)
        );
        fs::write(&config, "line-length = 100").unwrap();
        assert_eq!(scan().resolve(ToolPreference::Auto, true), (None, true));
        fs::write(config, "").unwrap();
        fs::write(ruff, "upgrade").unwrap();
        assert_eq!(scan().resolve(ToolPreference::Auto, true), (None, true));
    }

    #[test]
    fn windows_accepts_npm_pyright_shim_after_native_launcher() {
        let bin = Path::new("node_modules/.bin");
        assert_eq!(
            candidates(bin, "pyright-langserver", true).collect::<Vec<_>>(),
            [
                bin.join("pyright-langserver.exe"),
                bin.join("pyright-langserver.cmd")
            ]
        );
        assert_eq!(candidates(bin, "mypy", true).count(), 1);
        assert_eq!(candidates(bin, "pyright-langserver", false).count(), 1);
    }

    #[tokio::test]
    async fn checks_external_consent_again_before_each_operation() {
        use crate::python::{Server, Source, format, lint, mypy};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let python = root.join(executable("python"));
        for name in ["ty", "ruff", "python", "pylint", "mypy"] {
            program(root, name);
        }
        let config = root.join("mypy.ini");
        fs::write(&config, "[mypy]").unwrap();
        fs::write(root.join(".pylintrc"), "").unwrap();
        let tools = Project::detect(root)
            .unwrap()
            .configure(Tools::new(&python))
            .unwrap();
        tools.verify().await.unwrap();
        let source = Source::default();
        fs::write(&config, "[mypy]\nstrict = True").unwrap();
        assert!(
            mypy(&tools, &source)
                .await
                .unwrap_err()
                .is::<ConsentChanged>()
        );
        assert!(
            lint(&tools, &source)
                .await
                .unwrap_err()
                .is::<ConsentChanged>()
        );
        assert!(
            format(&tools, "x=1")
                .await
                .unwrap_err()
                .is::<ConsentChanged>()
        );
        assert!(
            Server::default()
                .diagnostics(&tools, &source)
                .await
                .unwrap_err()
                .is::<ConsentChanged>()
        );
        fs::write(&config, "[mypy]").unwrap();
        tools.verify().await.unwrap();
        let program = root.join(executable("pylint"));
        let modified = program.metadata().unwrap().modified().unwrap();
        fs::write(&program, "other").unwrap();
        fs::File::options()
            .write(true)
            .open(&program)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert!(tools.verify().await.unwrap_err().is::<ConsentChanged>());
    }

    #[cfg(unix)]
    #[test]
    fn relocated_python_launcher_uses_its_own_venv_only() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        fs::write(root.path().join("pyvenv.cfg"), "").unwrap();
        let python = bin.join("python");
        let launcher = bin.join("pyright-langserver");
        let tools = Tools::new(&python);
        let script = "#!/previous/location/.venv/bin/python3.13\nimport sys\n";
        fs::write(&launcher, script).unwrap();
        let cmd = tools.command(&launcher);
        assert_eq!(cmd.as_std().get_program(), python);
        assert_eq!(cmd.as_std().get_args().last().unwrap(), launcher);
        let other = root.path().join("pyright-langserver");
        fs::write(&other, script).unwrap();
        assert_eq!(tools.command(&other).as_std().get_program(), other);
        fs::write(&launcher, "#!/usr/bin/env node\n").unwrap();
        assert_eq!(tools.command(&launcher).as_std().get_program(), launcher);
    }

    #[test]
    fn discovery_reuses_approval_only_below_the_same_project_root() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        let bin = project.join(".venv/bin");
        let nested = project.join("notebooks/examples");
        let approvals = tmp.path().join("approvals");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&nested).unwrap();
        for name in ["python", "ty", "ruff", "pyright-langserver"] {
            program(&bin, name);
        }
        fs::write(project.join("pyrightconfig.json"), "{}").unwrap();
        let scan = |path: &Path| {
            Discovery::scan_with(
                path,
                None,
                Some(bin.join(executable("python"))),
                Some(&approvals),
            )
        };
        let initial = scan(&project);
        assert!(!initial.automatic);
        initial.approval.as_ref().unwrap().remember().unwrap();
        let subsequent = scan(&nested);
        assert!(subsequent.automatic);
        assert_eq!(subsequent.resolve(ToolPreference::Off, true), (None, false));
        assert_eq!(
            subsequent.resolve(ToolPreference::Default, true),
            (None, true)
        );
        assert!(
            subsequent
                .resolve(ToolPreference::Auto, true)
                .0
                .unwrap()
                .is_project()
        );
        assert_eq!(initial.resolve(ToolPreference::Default, true), (None, true));
        assert!(initial.resolve(ToolPreference::Project, true).1);
        fs::write(nested.join("pyrightconfig.json"), "{}").unwrap();
        assert!(!scan(&nested).automatic);
        subsequent.approval.unwrap().forget().unwrap();
        assert!(!scan(&project).automatic);
    }

    #[test]
    fn nearest_config_and_repository_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let sub = root.join("notebooks");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(dir.path().join("mypy.ini"), "").unwrap();
        fs::write(
            sub.join("pyproject.toml"),
            "# [tool.mypy]\n[project]\nname='ruff'",
        )
        .unwrap();
        assert!(Project::detect(&sub).is_none());
        fs::write(
            root.join("pyproject.toml"),
            "[tool.pyright]\n[tool.pylint.main]\n[tool.ruff.lint]\n",
        )
        .unwrap();
        let project = Project::detect(&sub).unwrap();
        assert_eq!(project.names, ["Pyright", "Pylint", "Ruff"]);
        assert_eq!(project.directory, root);
        fs::write(sub.join(".mypy.ini"), "").unwrap();
        assert_eq!(Project::detect(&sub).unwrap().names, ["mypy"]);
    }
}
