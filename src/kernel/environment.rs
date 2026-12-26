use std::{
    env,
    path::{Path, PathBuf},
};

fn interpreter(root: &Path) -> PathBuf {
    root.join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    })
}

#[derive(Default)]
pub struct Catalog {
    pub interpreters: Vec<PathBuf>,
    pub specs: Vec<super::spec::Spec>,
}

pub fn discover(directory: &Path) -> Catalog {
    let specs = super::spec::installed();
    let mut paths = Vec::new();
    let mut add = |path: PathBuf| {
        if path.is_absolute() && path.is_file() && !paths.contains(&path) {
            paths.push(path);
        }
    };
    for ancestor in directory.ancestors() {
        add(interpreter(&ancestor.join(".venv")));
    }
    if let Some(root) = env::var_os("VIRTUAL_ENV") {
        add(interpreter(Path::new(&root)));
    }
    for spec in &specs {
        if let Some(path) = spec.python() {
            add(path);
        }
    }
    for dir in env::split_paths(&env::var_os("PATH").unwrap_or_default()) {
        add(dir.join(if cfg!(windows) {
            "python.exe"
        } else {
            "python3"
        }));
    }
    Catalog {
        interpreters: paths,
        specs,
    }
}
