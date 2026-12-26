//! Remember an explicit choice for a Python project on this machine.
use super::Tools;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    file: PathBuf,
    key: String,
}

impl Approval {
    pub(super) fn new(base: &Path, tools: &Tools) -> Option<Self> {
        let project = tools.project.as_ref()?.canonicalize().ok()?;
        let path_key = Sha256::digest(project.as_os_str().as_encoded_bytes());
        Some(Self {
            file: base.join(URL_SAFE_NO_PAD.encode(path_key)),
            key: tools.fingerprint.clone()?,
        })
    }

    pub(super) fn fingerprint(tools: &Tools) -> Option<String> {
        let project = tools
            .project
            .as_ref()
            .map(fs::canonicalize)
            .transpose()
            .ok()?;
        let mut digest = Sha256::new();
        digest.update(b"Marius tool approval");
        digest.update(
            serde_json::to_vec(&(
                &project,
                &tools.python,
                &tools.pyright,
                &tools.mypy,
                &tools.pylint,
            ))
            .ok()?,
        );
        for program in [
            tools.python.as_ref(),
            tools.pyright.as_ref().or(Some(&tools.ty)),
            tools.mypy.as_ref(),
            tools.pylint.as_ref(),
            Some(&tools.ruff),
        ]
        .into_iter()
        .flatten()
        {
            let path = program.canonicalize().ok()?;
            let metadata = path.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            digest.update(serde_json::to_vec(&path).ok()?);
            // Bundled helpers are replaced on app updates. A rebuild should not
            // revoke consent for an otherwise unchanged project environment.
            if !tools.bundled || (program != &tools.ty && program != &tools.ruff) {
                let mut file = fs::File::open(path).ok()?;
                let mut content = Sha256::new();
                let mut buffer = [0; 65536];
                loop {
                    let n = file.read(&mut buffer).ok()?;
                    if n == 0 {
                        break;
                    }
                    content.update(&buffer[..n]);
                }
                digest.update(content.finalize());
            }
        }
        let Some(project) = project else {
            return Some(URL_SAFE_NO_PAD.encode(digest.finalize()));
        };
        for name in [
            "pyproject.toml",
            "pyrightconfig.json",
            "mypy.ini",
            ".mypy.ini",
            "setup.cfg",
            ".pylintrc",
            "pylintrc",
            ".pylintrc.toml",
            "pylintrc.toml",
            "ruff.toml",
            ".ruff.toml",
            "ty.toml",
        ] {
            let path = project.join(name);
            if !path.try_exists().ok()? {
                continue;
            }
            let info = path.symlink_metadata().ok()?;
            if !info.is_file() || info.len() > 1024 * 1024 {
                return None;
            }
            let mut content = vec![];
            fs::File::open(path)
                .ok()?
                .take(1024 * 1024 + 1)
                .read_to_end(&mut content)
                .ok()?;
            digest.update(name);
            digest.update(Sha256::digest(content));
        }
        Some(URL_SAFE_NO_PAD.encode(digest.finalize()))
    }

    pub fn allowed(&self) -> bool {
        fs::read_to_string(&self.file).is_ok_and(|v| v == self.key)
    }

    pub fn remember(&self) -> io::Result<()> {
        let dir = self.file.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(self.key.as_bytes())?;
        tmp.persist(&self.file)?;
        Ok(())
    }

    pub fn forget(&self) -> io::Result<()> {
        match fs::remove_file(&self.file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_is_shared_by_project_but_bound_to_environment_and_settings() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let nested = root.join("notebooks/sub");
        fs::create_dir_all(&nested).unwrap();
        let mut tools = Tools::new(&root.join("python"));
        tools.ty = root.join("ty");
        tools.ruff = root.join("ruff");
        tools.pylint = Some(root.join("pylint"));
        for name in ["python", "python2", "pylint", "ty", "ruff", ".pylintrc"] {
            fs::write(root.join(name), "").unwrap();
        }
        let key = |folder: &Path, t: &Tools| {
            let mut tools = t.clone();
            tools.project = Some(crate::python::Project::detect(folder).unwrap().directory);
            tools.fingerprint = Approval::fingerprint(&tools);
            Approval::new(&dir.path().join("saved"), &tools).unwrap()
        };
        let approval = key(&root, &tools);
        assert!(!approval.allowed());
        approval.remember().unwrap();
        assert!(key(&nested, &tools).allowed());
        fs::write(nested.join(".pylintrc"), "").unwrap();
        assert!(!key(&nested, &tools).allowed());
        let mut different = tools.clone();
        different.python = Some(root.join("python2"));
        assert!(!key(&root, &different).allowed());
        fs::write(root.join(".pylintrc"), "changed").unwrap();
        assert!(!key(&root, &tools).allowed());
        approval.forget().unwrap();
        assert!(!approval.allowed());
    }
}
