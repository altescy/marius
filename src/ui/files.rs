mod windows;

pub(super) use windows::Windows;

use std::{path::PathBuf, sync::Arc};

use marius::ipynb::{Document, Origin};
use nsh_base::alert_dialog;
use nsh_core::{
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
    windows: Windows,
    pub generation: Signal<u64>,
    next: Stored<Option<Document>>,
}

impl Workspace {
    pub fn new(windows: Windows, document: Document) -> Self {
        Self {
            windows,
            generation: signal(0),
            next: stored(Some(document)),
        }
    }

    pub fn cell_clipboard(self) -> Signal<Option<marius::notebook::Cell>> {
        self.windows.cell_clipboard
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

struct FileAction {
    id: &'static str,
    command: &'static str,
    label: &'static str,
    shortcut: &'static str,
    run: fn(Session),
}

impl FileAction {
    fn item(&self, run: impl Fn() + 'static) -> MenuItem {
        MenuItem::new(self.label)
            .shortcut(self.shortcut)
            .on_select(run)
    }
}

const NEW: FileAction = FileAction {
    id: "new",
    command: "New notebook",
    label: "New Notebook",
    shortcut: "mod+n",
    run: |s| s.file.workspace.windows.new_notebook(),
};
const OPEN: FileAction = FileAction {
    id: "open",
    command: "Open notebook",
    label: "Open…",
    shortcut: "mod+o",
    run: Session::choose_notebook,
};
const SAVE: &[FileAction] = &[
    FileAction {
        id: "save",
        command: "Save notebook",
        label: "Save",
        shortcut: "mod+s",
        run: |s| s.save(false),
    },
    FileAction {
        id: "save-as",
        command: "Save notebook as…",
        label: "Save As…",
        shortcut: "mod+shift+s",
        run: |s| s.save(true),
    },
];

pub(super) fn file_commands() -> impl Iterator<Item = (nsh_base::CommandItem, fn(Session))> {
    file_actions().map(|action| {
        (
            nsh_base::CommandItem::new(action.id, action.command)
                .group("Notebook")
                .shortcut(action.shortcut),
            action.run,
        )
    })
}

fn file_actions() -> impl Iterator<Item = &'static FileAction> {
    [&NEW, &OPEN].into_iter().chain(SAVE)
}

impl Session {
    pub fn file_menu(self) -> Vec<MenuItem> {
        file_actions()
            .map(move |action| action.item(move || (action.run)(self)))
            .collect()
    }

    pub fn choose_notebook(self) {
        self.file.workspace.windows.choose();
    }

    pub fn bind_files(self) {
        let windows = self.file.workspace.windows;
        let window = desktop::current_window();
        windows.register(window.clone(), self);
        let close = {
            let window = window.clone();
            move || windows.close(window.clone(), self)
        };
        let shortcut = close.clone();
        window.on_close_press(move |_| close());
        on_key("mod+w", move |_| shortcut());
        effect(move || {
            let mut attributes = nsh_core::desktop::WindowAttributes::default();
            attributes.title = Some(format!("{} · Marius", self.file.title()));
            window.set(attributes);
        });
        if os() == Os::Linux {
            for action in file_actions() {
                on_key(action.shortcut, move |_| (action.run)(self));
            }
        }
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
        let pending = blocking(move || document.prepare_save(path, create_only)).await??;
        let destination = pending.path().to_owned();
        let windows = self.file.workspace.windows;
        windows.reserve_save(&destination, self)?;
        let result = blocking(move || pending.write()).await;
        windows.release(&destination);
        let origin = result??;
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
