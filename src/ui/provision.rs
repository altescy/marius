use super::{files::message, kernels::Choice, session::Session};
use nsh_base::alert_dialog;
use nsh_core::prelude::*;

impl Session {
    pub fn create_environment(self) {
        if self.kernels.creating.get_untracked() {
            return;
        }
        if self.runtime.pending.get_untracked() > 0 {
            message("Finish running cells before creating a new environment.");
            return;
        }
        self.owner.run(|| spawn(self.provision()));
    }

    async fn provision(self) {
        let rt = self.runtime;
        let directory = if self.file.path.get_untracked().is_some() {
            self.file.directory()
        } else {
            match file_dialog()
                .title("Choose a directory for .venv")
                .open_folder()
                .await
            {
                Ok(Some(dir)) => dir,
                Err(error) => return message(error),
                _ => return,
            }
        };
        let description = format!(
            "Use uv to install Python 3.12 and {} in {}. This stops any idle kernel.",
            marius::python::PACKAGES.join(", "),
            directory.join(".venv").display()
        );
        let reply = alert_dialog()
            .title("Create a Python environment?")
            .description(description)
            .cancel("cancel", "Cancel")
            .action("create", "Create")
            .show()
            .await;
        if !matches!(reply, Ok(r) if r.action.as_deref() == Some("create"))
            || self.kernels.creating.get_untracked()
        {
            return;
        }
        self.kernels.creating.set(true);
        let generation = rt.generation();
        let result = blocking(move || marius::python::create(&directory)).await;
        self.kernels.creating.set(false);
        match result {
            Ok(Ok(path))
                if rt.pending.get_untracked() == 0
                    && generation == rt.generation()
                    && !rt.changing_connection() =>
            {
                self.apply_kernel(Choice::Python(path));
            }
            Ok(Ok(path)) => {
                self.kernels.remember(path);
                message("Environment created. Select it in the Python menu when ready.");
            }
            Ok(Err(err)) => message(format!("{err:#}")),
            Err(err) => message(err.to_string()),
        }
    }
}
