//! Application-wide routing for independent notebook windows.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use marius::ipynb::Document;
use nsh_base::alert_dialog;
use nsh_core::{
    desktop::MenuRole,
    element::{
        SignalEquals,
        desktop::{self, MenuItem, WindowRef},
        signal_with,
    },
    prelude::*,
};

use super::{NEW, OPEN, SAVE, Session, filter, message};
use crate::ui::{notebook_window, toolbar::CellMenu};

#[derive(Clone, Copy)]
pub(in crate::ui) struct Windows {
    owner: Owner,
    pub(super) cell_clipboard: Signal<Option<marius::notebook::Cell>>,
    notebooks: Signal<Vec<(WindowRef, Session)>>,
    // Cover the gap between loading a file and mounting its session, and
    // between choosing a Save As destination and publishing the new path.
    reserved: Stored<HashSet<PathBuf>>,
    quitting: Stored<bool>,
}

impl Windows {
    pub fn new() -> Self {
        Self {
            owner: Owner::current(),
            cell_clipboard: signal(None),
            notebooks: signal_with(Vec::new(), SignalEquals::Never),
            reserved: stored(HashSet::new()),
            quitting: stored(false),
        }
    }

    pub fn bind(self) {
        let cells = computed(move || {
            let session = self.editable()?;
            // Cell history is stored outside the reactive graph. Every history
            // change advances the document revision.
            session.file.revision.get();
            Some(CellMenu::new(session))
        });
        effect(move || self.set_menu(cells.get()));
        desktop::on_quit_request(move || self.quit());
        desktop::on_reopen(move || {
            if let Some((window, _)) = self.notebooks.with(|books| books.last().cloned()) {
                if self.focused().is_none() {
                    window.focus();
                }
            } else {
                self.new_notebook();
            }
        });
        spawn(async move {
            let mut paths = std::env::args_os()
                .skip(1)
                .map(PathBuf::from)
                .filter(|path| {
                    path.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("ipynb"))
                })
                .collect();
            loop {
                self.open_paths(paths).await;
                paths = next_open_files().await;
                if paths.is_empty() {
                    break;
                }
            }
        });
    }

    fn set_menu(self, cells: Option<CellMenu>) {
        // The application menu outlives every individual document.
        let mut file = vec![
            NEW.item(move || self.new_notebook()),
            OPEN.item(move || self.choose()),
        ];
        file.extend(SAVE.iter().map(move |action| {
            action.item(move || {
                if let Some(session) = self.focused() {
                    (action.run)(session);
                }
            })
        }));
        let role = |role: MenuRole| MenuItem::role(role).label(role.label());
        let mut edit = vec![
            role(MenuRole::Undo),
            role(MenuRole::Redo),
            MenuItem::separator(),
            role(MenuRole::Cut),
            role(MenuRole::Copy),
            role(MenuRole::Paste),
            MenuItem::separator(),
            role(MenuRole::SelectAll),
        ];
        if let Some(cells) = cells {
            edit.push(MenuItem::separator());
            edit.push(MenuItem::submenu(
                "Cell",
                cells.items(move || self.editable()),
            ));
        }
        desktop::set_application_menu(vec![
            MenuItem::submenu("File", file),
            MenuItem::submenu("Edit", edit),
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
    }

    fn editable(self) -> Option<Session> {
        self.focused().filter(|s| {
            s.palette.get().is_none()
                && !s.server_open.get()
                && !s.agent.focused.get()
                && !s.agent.custom.get()
        })
    }

    pub fn register(self, window: WindowRef, session: Session) {
        if let Some(path) = session.file.path.get_untracked() {
            self.release(&path);
        }
        self.notebooks.update(|books| books.push((window, session)));
        cleanup(move || {
            if let Some(mut books) = self.notebooks.try_get() {
                books.retain(|(_, s)| s.owner != session.owner);
                self.notebooks.set(books);
            }
        });
    }

    fn focused(self) -> Option<Session> {
        self.notebooks.with(|books| {
            books
                .iter()
                .find(|(w, _)| w.state().is_some_and(|s| s.focused))
                .map(|(_, s)| *s)
        })
    }

    fn find(self, path: &Path) -> Option<(WindowRef, Session)> {
        self.notebooks.with(|books| {
            books
                .iter()
                .find(|(_, s)| s.file.path.with_untracked(|p| p.as_deref() == Some(path)))
                .cloned()
        })
    }

    pub(super) fn reserve_save(self, path: &Path, session: Session) -> anyhow::Result<()> {
        let other = self
            .find(path)
            .is_some_and(|(_, s)| s.owner != session.owner);
        anyhow::ensure!(
            !other && self.reserved.with(|paths| paths.insert(path.to_owned())),
            "This file is in use by another window. Choose a different name."
        );
        Ok(())
    }

    pub(super) fn release(self, path: &Path) {
        self.reserved.with(|paths| paths.remove(path));
    }

    pub(super) fn new_notebook(self) {
        if !self.quitting.get() {
            self.show(Document::blank());
        }
    }

    fn show(self, document: Document) {
        let path = document.origin.as_ref().map(|o| o.path.clone());
        if desktop::open_window(notebook_window(self, document)).is_none() {
            if let Some(path) = path {
                self.release(&path);
            }
            message("Could not create a notebook window.");
        }
    }

    pub(super) fn choose(self) {
        if self.quitting.get() {
            return;
        }
        self.owner.run(|| {
            spawn(async move {
                match file_dialog().filter(filter()).open_files().await {
                    Ok(paths) => self.open_paths(paths).await,
                    Err(error) => message(format!("Could not open notebook. {error}")),
                }
            })
        });
    }

    async fn open_paths(self, paths: Vec<PathBuf>) {
        for path in paths {
            if let Err(error) = self.open(path.clone()).await {
                message(format!("Could not open {}. {error:#}", path.display()));
            }
        }
    }

    async fn open(self, path: PathBuf) -> anyhow::Result<()> {
        let path = blocking(move || path.canonicalize()).await??;
        if self.quitting.get() {
            return Ok(());
        }
        if let Some((window, _)) = self.find(&path) {
            window.focus();
            return Ok(());
        }
        if !self.reserved.with(|paths| paths.insert(path.clone())) {
            return Ok(());
        }
        // Registering the new session releases the reservation on success.
        let document = match load(path.clone()).await {
            Ok(document) if !self.quitting.get() => document,
            result => {
                self.release(&path);
                return result.map(|_| ());
            }
        };
        // Recheck after I/O. A user can type or start a kernel while the
        // file is loading, even in the initial window.
        let blank = self.notebooks.with(|books| {
            books
                .iter()
                .filter(|(_, s)| {
                    !s.file.busy.get_untracked()
                        && !s.file.dirty()
                        && s.is_blank()
                        && !s.agent.active()
                        && !s.runtime.connected()
                        && !s.runtime.changing_connection()
                        && !s.kernels.creating.get_untracked()
                        && !s.server_open.get_untracked()
                })
                .max_by_key(|(window, _)| window.state().is_some_and(|s| s.focused))
                .cloned()
        });
        if let Some((window, session)) = blank {
            session.file.busy.set(true);
            session.file.workspace.replace(document);
            window.focus();
        } else {
            self.show(document);
        }
        Ok(())
    }

    pub(super) fn close(self, window: WindowRef, session: Session) {
        if session.file.busy.get_untracked() || self.quitting.get() {
            return;
        }
        session.file.busy.set(true);
        session.owner.run(|| {
            spawn(async move {
                if finish(&[(window.clone(), session)]).await {
                    window.close();
                } else {
                    session.file.busy.set(false);
                }
            })
        });
    }

    fn quit(self) {
        if self.quitting.get() {
            return;
        }
        let books = self.notebooks.get_untracked();
        if books.iter().any(|(_, s)| s.file.busy.get_untracked()) {
            desktop::cancel_quit_request();
            return;
        }
        self.quitting.replace(true);
        for (_, session) in &books {
            session.file.busy.set(true);
        }
        spawn(async move {
            if finish(&books).await {
                desktop::quit();
            } else {
                for (_, session) in books {
                    session.file.busy.set(false);
                }
                self.quitting.replace(false);
                desktop::cancel_quit_request();
            }
        });
    }
}

async fn load(path: PathBuf) -> anyhow::Result<Document> {
    blocking(move || {
        let document = Document::open(&path)?;
        anyhow::ensure!(
            document.origin.as_ref().is_some_and(|o| o.path == path),
            "The notebook path changed while opening it. Try again."
        );
        Ok(document)
    })
    .await?
}

// Confirm every affected document before disconnecting even the first kernel.
async fn finish(books: &[(WindowRef, Session)]) -> bool {
    let mut revisions = Vec::new();
    for (window, session) in books {
        let chat = session.agent.has_chat();
        if session.file.dirty() || session.runtime.pending.get_untracked() != 0 || chat {
            window.focus();
            let name = session.file.path.with_untracked(|path| {
                path.as_ref()
                    .map_or_else(|| "Untitled.ipynb".to_owned(), |p| p.display().to_string())
            });
            let mut notice = name;
            if session.runtime.pending.get_untracked() != 0 {
                notice.push_str("\nClosing stops running code.");
            }
            if session.file.dirty() {
                notice.push_str("\nDiscarding loses unsaved changes.");
            }
            if chat {
                notice.push_str("\nClosing clears the agent conversation and draft, even if you save the notebook.");
            }
            let mut dialog = alert_dialog()
                .title("Leave this notebook?")
                .description(notice)
                .cancel("cancel", "Cancel");
            if session.file.dirty() {
                dialog = dialog.action("save", "Save");
            }
            let dialog = dialog.destructive("discard", "Discard and close");
            let Ok(answer) = dialog.show().await else {
                return false;
            };
            match answer.action.as_deref() {
                Some("discard") => {}
                Some("save") => match session.try_save(false).await {
                    Ok(true) if !session.file.dirty() => {}
                    Ok(true) => {
                        message("The notebook changed during the save. Review it before closing.");
                        return false;
                    }
                    Ok(false) => return false,
                    Err(error) => {
                        message(format!("Could not save notebook. {error:#}"));
                        return false;
                    }
                },
                _ => return false,
            }
        }
        revisions.push((
            session.file.revision.get_untracked(),
            session.runtime.pending.get_untracked(),
        ));
    }
    // Other windows can change during a prompt or a remote shutdown.
    let changed = || {
        books
            .iter()
            .zip(&revisions)
            .any(|((_, s), &(revision, pending))| {
                s.file.revision.get_untracked() != revision
                    || s.runtime.pending.get_untracked() > pending
                    || s.runtime.changing_connection()
            })
    };
    if !changed() {
        for (_, s) in books {
            s.agent.disconnect();
        }
        futures_util::future::join_all(books.iter().map(|(_, s)| s.close_connection())).await;
        if !changed() && !books.iter().any(|(_, s)| s.runtime.connected()) {
            return true;
        }
    }
    message("A notebook changed during shutdown. Review it before closing.");
    false
}
