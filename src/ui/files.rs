use std::{path::PathBuf, sync::Arc};

use marius::ipynb::{Document, Origin};
use nsh_base::alert_dialog;
use nsh_core::{
    desktop::MenuRole,
    element::{
        desktop::{self, MenuItem},
        os,
    },
    file_dialog::FileFilter,
    platform::Os,
    prelude::*,
};
use serde_json::{Map, Value};

use super::session::Session;

#[derive(Clone, Copy)]
pub(super) struct Workspace {
    pub generation: Signal<u64>,
    next: Stored<Option<Document>>,
}

impl Workspace {
    pub fn new(document: Document) -> Self {
        Self {
            generation: signal(0),
            next: stored(Some(document)),
        }
    }

    pub fn take(self) -> Document {
        self.next
            .replace(None)
            .expect("one document per generation")
    }

    fn replace(self, document: Document) {
        self.next.replace(Some(document));
        self.generation.update(|n| *n += 1);
    }
}

#[derive(Clone, Copy)]
pub(super) struct FileState {
    workspace: Workspace,
    origin: Stored<Option<Origin>>,
    fields: Stored<Arc<Map<String, Value>>>,
    pub path: Signal<Option<PathBuf>>,
    revision: Signal<u64>,
    saved: Signal<u64>,
    busy: Signal<bool>,
}

impl FileState {
    pub fn new(
        workspace: Workspace,
        origin: Option<Origin>,
        fields: Arc<Map<String, Value>>,
    ) -> Self {
        Self {
            workspace,
            path: signal(origin.as_ref().map(|o| o.path.clone())),
            origin: stored(origin),
            fields: stored(fields),
            revision: signal(0),
            saved: signal(0),
            busy: signal(false),
        }
    }

    pub fn kernel_hint(self) -> Option<(String, String)> {
        self.fields.with(|fields| {
            let metadata = fields.get("metadata")?;
            let spec = &metadata["kernelspec"];
            let language = spec["language"]
                .as_str()
                .or_else(|| metadata["language_info"]["name"].as_str())?;
            Some((
                spec["name"].as_str().unwrap_or_default().to_owned(),
                language.to_lowercase(),
            ))
        })
    }

    pub fn set_kernel(self, name: &str, language: &str) {
        let changed = self.fields.with(|fields| {
            let Some(metadata) = Arc::make_mut(fields)
                .get_mut("metadata")
                .and_then(Value::as_object_mut)
            else {
                return false;
            };
            if metadata
                .get("kernelspec")
                .is_some_and(|s| s["name"] == name && s["language"] == language)
            {
                return false;
            }
            let value = metadata
                .entry("kernelspec")
                .or_insert_with(|| serde_json::json!({}));
            if let Some(spec) = value.as_object_mut() {
                spec.insert("name".into(), name.into());
                spec.insert("display_name".into(), name.into());
                spec.insert("language".into(), language.into());
            }
            if let Some(info) = metadata
                .get_mut("language_info")
                .and_then(Value::as_object_mut)
            {
                info.insert("name".into(), language.into());
            }
            true
        });
        if changed {
            self.changed();
        }
    }
    pub fn changed(self) {
        self.revision.update(|n| *n += 1);
    }

    fn dirty(self) -> bool {
        self.revision.get() != self.saved.get()
    }

    pub fn title(self) -> String {
        let name = self.path.with(|path| {
            path.as_ref().and_then(|p| p.file_name()).map_or_else(
                || "Untitled.ipynb".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            )
        });
        format!("{}{}", if self.dirty() { "● " } else { "" }, name)
    }

    pub fn directory(self) -> PathBuf {
        self.path
            .with(|path| path.as_ref().and_then(|p| p.parent()).map(PathBuf::from))
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .filter(|path| path.parent().is_some())
            })
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

pub(super) fn message(text: impl Into<String>) {
    let answer = alert_dialog()
        .title("Marius")
        .description(text.into())
        .action("ok", "OK")
        .show();
    spawn(async move {
        let _ = answer.await;
    });
}

fn filter() -> FileFilter {
    FileFilter::new("Jupyter notebook", ["ipynb"])
}

pub(super) enum Open {
    Blank,
    Choose,
    Path(PathBuf),
    Quit,
}

struct FileAction {
    label: &'static str,
    shortcut: &'static str,
    run: fn(Session),
}

const FILE_ACTIONS: &[FileAction] = &[
    FileAction {
        label: "New Notebook",
        shortcut: "mod+n",
        run: |s| s.open(Open::Blank),
    },
    FileAction {
        label: "Open…",
        shortcut: "mod+o",
        run: |s| s.open(Open::Choose),
    },
    FileAction {
        label: "Save",
        shortcut: "mod+s",
        run: |s| s.save(false),
    },
    FileAction {
        label: "Save As…",
        shortcut: "mod+shift+s",
        run: |s| s.save(true),
    },
];

impl Session {
    pub fn file_menu(self) -> Vec<MenuItem> {
        FILE_ACTIONS
            .iter()
            .map(move |action| {
                MenuItem::new(action.label)
                    .shortcut(action.shortcut)
                    .on_select(move || (action.run)(self))
            })
            .collect()
    }

    pub fn bind_files(self) {
        // Menu handlers belong to the current document's reactive scope.
        // NSH supplies the standard application and Edit menus.
        desktop::set_application_menu(vec![
            MenuItem::submenu("File", self.file_menu()),
            MenuItem::submenu(
                "Window",
                [
                    MenuItem::role(MenuRole::Minimize),
                    MenuItem::role(MenuRole::Zoom),
                    MenuItem::role(MenuRole::ToggleFullScreen),
                    MenuItem::separator(),
                    MenuItem::role(MenuRole::Close),
                ],
            ),
        ]);
        // NSH's Linux host does not expose the application menu bar.
        if os() == Os::Linux {
            for action in FILE_ACTIONS {
                on_key(action.shortcut, move |_| (action.run)(self));
            }
        }
        desktop::on_quit_request(move || self.open(Open::Quit));
        desktop::current_window().on_close_press(move |_| self.open(Open::Quit));
        if self.file.workspace.generation.get_untracked() == 0
            && let Some(path) = std::env::args_os().nth(1).map(PathBuf::from)
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("ipynb"))
        {
            self.open(Open::Path(path));
        }
        spawn(async move {
            loop {
                let Some(path) = next_open_files().await.into_iter().next() else {
                    break;
                };
                self.open(Open::Path(path));
            }
        });
    }

    pub fn open(self, action: Open) {
        let quit = matches!(action, Open::Quit);
        if self.file.busy.get_untracked() {
            if quit {
                desktop::cancel_quit_request();
            }
            return;
        }
        self.file.busy.set(true);
        self.owner.run(|| {
            spawn(async move {
                let result = self.try_open(action).await;
                if !matches!(result, Ok(true)) {
                    self.file.busy.set(false);
                    if quit {
                        desktop::cancel_quit_request();
                    }
                    if let Err(error) = result {
                        message(format!("Could not open notebook. {error:#}"));
                    }
                }
            })
        });
    }

    async fn try_open(self, action: Open) -> anyhow::Result<bool> {
        let document = match action {
            Open::Blank => Some(Document::blank()),
            Open::Quit => None,
            other => {
                let path = match other {
                    Open::Path(path) => path,
                    _ => {
                        let Some(path) = file_dialog()
                            .filter(filter())
                            .open_file()
                            .await
                            .map_err(anyhow::Error::msg)?
                        else {
                            return Ok(false);
                        };
                        path
                    }
                };
                Some(blocking(move || Document::open(&path)).await??)
            }
        };
        if self.file.dirty() || self.runtime.pending.get_untracked() > 0 {
            let choice = alert_dialog()
                .title("Leave this notebook?")
                .description("Unsaved changes will be lost and any running code will stop.")
                .cancel("cancel", "Cancel")
                .destructive("discard", "Discard and close")
                .show()
                .await
                .map_err(anyhow::Error::msg)?;
            if choice.action.as_deref() != Some("discard") {
                return Ok(false);
            }
        }
        // Remote shutdown can take seconds. Do not discard edits or a new
        // execution that started after the user confirmed leaving.
        let revision = self.file.revision.get_untracked();
        self.close_connection().await;
        if self.file.revision.get_untracked() != revision
            || self.runtime.connected()
            || self.runtime.choosing()
        {
            message("This notebook changed during shutdown. Review it before closing.");
            return Ok(false);
        }
        if let Some(doc) = document {
            self.file.workspace.replace(doc);
        } else {
            desktop::quit();
        }
        Ok(true)
    }

    pub fn save(self, save_as: bool) {
        if self.file.busy.get_untracked() {
            return;
        }
        self.file.busy.set(true);
        self.owner.run(|| {
            spawn(async move {
                if let Err(error) = self.try_save(save_as).await {
                    message(format!("Could not save notebook. {error:#}"));
                }
                self.file.busy.set(false);
            })
        });
    }

    pub fn snapshot(self) -> Document {
        Document {
            origin: self.file.origin.get(),
            fields: self.file.fields.get(),
            cells: self.rows.with_untracked(|rows| {
                rows.values()
                    .map(|row| row.cell.with_untracked(marius::notebook::Cell::snapshot))
                    .collect()
            }),
        }
    }

    async fn try_save(self, save_as: bool) -> anyhow::Result<()> {
        let old = self.file.path.get_untracked();
        let (path, create_only) = if let Some(path) = old.as_ref().filter(|_| !save_as) {
            (path.clone(), false)
        } else {
            let name = old
                .as_ref()
                .and_then(|p| p.file_name()?.to_str())
                .unwrap_or("Untitled.ipynb");
            let Some(mut path) = file_dialog()
                .file_name(name)
                .filter(filter())
                .save_file()
                .await
                .map_err(anyhow::Error::msg)?
            else {
                return Ok(());
            };
            let implicit = path.extension().is_none();
            if implicit {
                path.set_extension("ipynb");
            }
            (path, implicit)
        };
        let revision = self.file.revision.get_untracked();
        let document = self.snapshot();
        let origin = blocking(move || {
            if create_only {
                document.save_new(path)
            } else {
                document.save(path)
            }
        })
        .await??;
        let directory = self.file.directory();
        let path_changed = self.file.path.get_untracked().as_ref() != Some(&origin.path);
        self.file.path.set(Some(origin.path.clone()));
        self.file.origin.replace(Some(origin));
        self.file.saved.set(revision);
        if path_changed {
            if self.file.directory() != directory && self.runtime.running.get_untracked().is_none()
            {
                self.assist.reset();
                self.discover();
            } else {
                self.refresh_tools();
            }
        }
        Ok(())
    }
}
