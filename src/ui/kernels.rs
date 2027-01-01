use super::{files::message, session::Session};
use marius::kernel::{
    Launch, Target,
    environment::{self, Catalog},
    remote::Kernel,
    spec::Spec,
};
use nsh_core::{
    element::desktop::{self, MenuItem},
    prelude::*,
};
use std::path::PathBuf;

#[derive(Clone)]
pub(super) enum Choice {
    Python(PathBuf),
    Local(Spec),
    Remote(Kernel),
}

impl Choice {
    fn same_target(&self, other: &Self) -> bool {
        match (self, other) {
            // Keep distinct virtual environments even when python is a symlink.
            (Self::Python(a), Self::Python(b)) => a == b,
            (Self::Local(a), Self::Local(b)) => a == b,
            (Self::Remote(a), Self::Remote(b)) => {
                a.name == b.name && a.server.same_connection(&b.server)
            }
            _ => false,
        }
    }

    fn description(&self) -> String {
        match self {
            Self::Python(path) => path.display().to_string(),
            Self::Local(spec) => spec.file.display().to_string(),
            Self::Remote(k) => format!("{} · {}", k.server.address(), k.name),
        }
    }

    fn details(&self) -> (&str, &str) {
        match self {
            Self::Python(_) => ("python3", "python"),
            Self::Local(spec) => (&spec.name, &spec.language),
            Self::Remote(kernel) => (&kernel.name, &kernel.language),
        }
    }

    fn label(&self) -> String {
        let (prefix, name) = match self {
            Self::Python(path) => (
                "Python · ",
                path.parent()
                    .and_then(|bin| bin.parent())
                    .and_then(|root| root.file_name())
                    .and_then(|name| name.to_str())
                    .unwrap_or("Python"),
            ),
            Self::Local(spec) => ("", spec.name.as_str()),
            Self::Remote(kernel) => {
                return format!("Remote · {} · {}", kernel.server.host(), kernel.name);
            }
        };
        format!("{prefix}{}", name.chars().take(20).collect::<String>())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Kernels {
    choice: Stored<Option<Choice>>,
    pub selection: Stored<u64>,
    catalog: Stored<Catalog>,
    explicit: Stored<bool>,
    label: Signal<String>,
    description: Signal<String>,
    pub language: Signal<String>,
    pub creating: Signal<bool>,
}

impl Kernels {
    pub fn new() -> Self {
        Self {
            choice: stored(None),
            selection: stored(0),
            catalog: stored(Catalog::default()),
            explicit: stored(false),
            label: signal("Choose kernel".into()),
            description: signal("Choose kernel or interpreter".into()),
            language: signal("python".into()),
            creating: signal(false),
        }
    }
    pub fn python(self) -> Option<PathBuf> {
        self.choice.with(|c| match c {
            Some(Choice::Python(path)) => Some(path.clone()),
            _ => None,
        })
    }
    pub fn remote(self) -> bool {
        self.choice.with(|c| matches!(c, Some(Choice::Remote(_))))
    }
    pub fn label(self) -> String {
        if self.creating.get() {
            "Creating .venv…".into()
        } else {
            self.label.get()
        }
    }
    fn select(self, choice: Option<Choice>, explicit: bool) {
        self.label.set(
            choice
                .as_ref()
                .map_or_else(|| "Choose kernel".into(), Choice::label),
        );
        self.description.set(choice.as_ref().map_or_else(
            || "Choose kernel or interpreter".into(),
            Choice::description,
        ));
        self.language.set(
            choice
                .as_ref()
                .map_or("python", |c| c.details().1)
                .to_owned(),
        );
        self.explicit.replace(explicit);
        self.selection.with(|n| *n += 1);
        self.choice.replace(choice);
    }
    pub fn remember(self, path: PathBuf) {
        self.catalog.with(|entries| {
            if !entries.interpreters.contains(&path) {
                entries.interpreters.insert(0, path);
            }
        });
    }
}

impl Session {
    pub fn working_directory_changed(self) -> bool {
        self.runtime
            .directory
            .with(|d| d.as_ref().is_some_and(|dir| *dir != self.file.directory()))
    }

    pub fn kernel_description(self) -> String {
        let mut label = self.kernels.description.get();
        if let Some(dir) = self.runtime.directory.get() {
            label.push_str(&format!("\nWorking folder: {}", dir.display()));
            if self.working_directory_changed() {
                label.push_str("\nRestart to use the new notebook folder.");
            }
        }
        label
    }

    pub fn discover(self) {
        let origin = self.file.directory();
        let directory = origin.clone();
        let kernels = self.kernels;
        self.owner.run(|| {
            spawn(async move {
                let Ok(catalog) = blocking(move || environment::discover(&directory)).await else {
                    return;
                };
                if origin != self.file.directory() {
                    return;
                }
                if !self.runtime.connected()
                    && !self.runtime.changing_connection()
                    && !kernels.explicit.get()
                {
                    if let Some((name, language)) = self
                        .file
                        .kernel_hint()
                        .filter(|(_, lang)| !lang.is_empty() && lang != "python")
                    {
                        let spec = catalog
                            .specs
                            .iter()
                            .find(|spec| spec.name == name && spec.language == language);
                        kernels.select(spec.cloned().map(Choice::Local), false);
                        kernels.language.set(language);
                    } else {
                        kernels.select(
                            catalog.interpreters.first().cloned().map(Choice::Python),
                            false,
                        );
                    }
                }
                kernels.catalog.replace(catalog);
                if let Some(path) = kernels.python() {
                    kernels.remember(path);
                }
                self.refresh_tools();
            })
        });
    }

    pub fn environment_menu(self) {
        let selected = self.kernels.python();
        let mut items = self.kernels.catalog.with(|catalog| {
            let mut items = Vec::new();
            for path in &catalog.interpreters {
                let path = path.clone();
                items.push(
                    MenuItem::new(path.display().to_string())
                        .checked(selected.as_ref() == Some(&path))
                        .on_select(move || self.choose_kernel(Choice::Python(path.clone()))),
                );
            }
            for spec in catalog.specs.iter().cloned() {
                let label = format!(
                    "{} · {} ({})",
                    spec.language,
                    spec.name,
                    spec.file.display()
                );
                items.push(
                    MenuItem::new(label)
                        .on_select(move || self.choose_kernel(Choice::Local(spec.clone()))),
                );
            }
            items
        });
        items.push(
            MenuItem::new("Choose Python executable…").on_select(move || {
                self.owner.run(|| {
                    spawn(async move {
                        match file_dialog()
                            .title("Choose a Python executable")
                            .open_file()
                            .await
                        {
                            Ok(Some(path)) => self.choose_kernel(Choice::Python(path)),
                            Err(e) => message(e),
                            _ => {}
                        }
                    })
                });
            }),
        );
        items.push(
            MenuItem::new("Create .venv with uv…").on_select(move || self.create_environment()),
        );
        items.push(MenuItem::new("Open kernel.json…").on_select(move || self.open_spec()));
        items.push(
            MenuItem::new("Connect to Jupyter Server…")
                .on_select(move || self.server_open.set(true)),
        );
        if self.kernels.remote() {
            items
                .push(MenuItem::new("Disconnect from server").on_select(move || self.disconnect()));
        }
        drop(desktop::popup_menu(items));
    }

    pub fn open_spec(self) {
        self.owner.run(|| {
            spawn(async move {
                match file_dialog()
                    .title("Choose a Jupyter kernel.json")
                    .open_file()
                    .await
                {
                    Ok(Some(path)) => match blocking(move || Spec::read(&path)).await {
                        Ok(Ok(spec)) => self.choose_kernel(Choice::Local(spec)),
                        Ok(Err(e)) => message(format!("{e:#}")),
                        Err(e) => message(e.to_string()),
                    },
                    Err(e) => message(e),
                    _ => {}
                }
            })
        });
    }

    pub fn choose_kernel(self, choice: Choice) {
        if self
            .kernels
            .choice
            .with(|current| current.as_ref().is_some_and(|c| c.same_target(&choice)))
        {
            self.kernels.explicit.replace(true);
            return;
        }
        if self.runtime.pending.get_untracked() > 0 || self.runtime.changing_connection() {
            return message("Finish running cells before changing kernels.");
        }
        if self.runtime.connected() {
            let description = format!(
                "Switch to {}?\n\nThe current kernel will stop and its variables will be lost. Notebook outputs stay visible.",
                choice.description()
            );
            self.confirm_reset("Switch kernel?", "Switch", description, move || {
                if self.runtime.pending.get_untracked() == 0 {
                    self.apply_kernel(choice);
                }
            });
        } else {
            self.apply_kernel(choice);
        }
    }

    pub(super) fn apply_kernel(self, choice: Choice) {
        self.reset_kernel();
        if let Choice::Python(path) = &choice {
            self.kernels.remember(path.clone());
        }
        let (name, language) = choice.details();
        self.set_kernel_metadata(name, language);
        self.kernels.select(Some(choice), true);
        self.refresh_tools();
    }

    pub fn disconnect(self) {
        if !self.kernels.remote() {
            return;
        }
        self.kernels.select(None, false);
        self.refresh_tools();
        self.owner.run(|| {
            spawn(async move {
                self.close_connection().await;
                self.discover();
            })
        });
    }

    pub fn target(self) -> Option<Target> {
        Some(match self.kernels.choice.get()? {
            Choice::Python(python) => Target::Python(Launch {
                python,
                directory: self.file.directory(),
            }),
            Choice::Local(spec) => Target::Installed(spec, self.file.directory()),
            Choice::Remote(kernel) => Target::Remote(kernel),
        })
    }
}

pub(super) fn confirmation(target: &Target) -> (&'static str, String) {
    match target {
        Target::Python(Launch { python, directory }) => (
            "Run Python on this computer?",
            format!(
                "Only run code you trust. Code has access to your files and network.\n\nPython: {}\nFolder: {}",
                python.display(),
                directory.display()
            ),
        ),
        Target::Installed(spec, dir) => (
            "Launch this local kernel?",
            format!(
                "Only run trusted kernelspecs. The program and its environment have access to your files and network.\n\n{}\n{}\nFolder: {}",
                spec.file.display(),
                spec.command_line(),
                dir.display()
            ),
        ),
        Target::Remote(kernel) => (
            "Run on Jupyter Server?",
            format!(
                "Code cells you run and live widget changes will be sent to {} using {}. Local notebook files are not uploaded. Only use servers you trust.",
                kernel.server.address(),
                kernel.name
            ),
        ),
    }
}
