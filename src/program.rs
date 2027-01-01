use std::{
    env,
    path::{Path, PathBuf},
};
// Desktop launchers may omit the shell's package-manager directories.
pub(crate) fn system_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .collect();
    dirs.extend(fallback_dirs());
    dirs
}

pub(crate) fn fallback_dirs() -> Vec<PathBuf> {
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

pub(crate) fn is_executable(path: &Path) -> bool {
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
