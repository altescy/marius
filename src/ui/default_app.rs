//! Offer the packaged app as the notebook editor once per macOS user.
use block2::RcBlock;
use nsh_base::alert_dialog;
use nsh_core::prelude::blocking;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSError, NSString, NSUserDefaults, ns_string};
use objc2_uniform_type_identifiers::UTType;

use crate::APP_ID;

pub(super) async fn offer() {
    let bundle = NSBundle::mainBundle();
    // An unbundled executable (cargo run, tests) cannot be a Finder handler.
    if bundle.bundleIdentifier().as_deref() != Some(&NSString::from_str(APP_ID))
        || !first_launch(&NSUserDefaults::standardUserDefaults())
    {
        return;
    }
    let Ok(Some(notebook)) = blocking(|| autoreleasepool(|_| notebook_to_offer())).await else {
        return;
    };
    if !confirm().await {
        return;
    }

    // AppKit may ask for additional consent and complete on a different thread.
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    let completion = RcBlock::new(move |error: *mut NSError| {
        let _ = tx.try_send(error.is_null());
    });
    NSWorkspace::sharedWorkspace().setDefaultApplicationAtURL_toOpenContentType_completionHandler(
        &bundle.bundleURL(),
        &notebook,
        Some(&completion),
    );
    if rx.recv().await == Some(false) {
        super::files::message(
            "The default app was not changed. To set it in Finder, select a notebook, choose File > Get Info, select Marius under Open with, then click Change All.",
        );
    }
}

fn first_launch(defaults: &NSUserDefaults) -> bool {
    let key = ns_string!("MariusDidCheckDefaultNotebookApp");
    if defaults.boolForKey(key) {
        return false;
    }
    // Respect later changes in Finder even if Marius is already the default today.
    defaults.setBool_forKey(true, key);
    true
}

fn notebook_to_offer() -> Option<Retained<UTType>> {
    let notebook = UTType::typeWithFilenameExtension(ns_string!("ipynb"))?;
    let current = NSWorkspace::sharedWorkspace()
        .URLForApplicationToOpenContentType(&notebook)
        .and_then(|url| NSBundle::bundleWithURL(&url))
        .and_then(|bundle| bundle.bundleIdentifier());
    should_offer(
        notebook.preferredFilenameExtension().as_deref(),
        current.as_deref(),
    )
    .then_some(notebook)
}

fn should_offer(extension: Option<&NSString>, current_app: Option<&NSString>) -> bool {
    // Never offer to take over a broader type such as JSON.
    extension == Some(ns_string!("ipynb")) && current_app != Some(&NSString::from_str(APP_ID))
}

async fn confirm() -> bool {
    alert_dialog()
        .title("Make Marius the default app for Jupyter notebooks?")
        .description("When you double-click an .ipynb file in Finder, it will open in Marius.")
        .cancel("cancel", "No Thanks")
        .action("accept", "Make Default")
        .show()
        .await
        .is_ok_and(|answer| answer.action.as_deref() == Some("accept"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        element::{Root, desktop},
        prelude::*,
    };
    use nsh_engine::EngineConfig;
    use nsh_testing::{DialogAnswer, Headless};
    use objc2::AnyThread;

    #[test]
    fn only_offer_for_notebooks_without_marius_as_default() {
        let ipynb = Some(ns_string!("ipynb"));
        assert!(should_offer(ipynb, None));
        assert!(should_offer(ipynb, Some(ns_string!("org.example.editor"))));
        assert!(!should_offer(ipynb, Some(&NSString::from_str(APP_ID))));
        assert!(!should_offer(Some(ns_string!("json")), None));
        assert!(!should_offer(None, None));
    }

    #[test]
    fn first_launch_is_remembered_across_instances() {
        let suite = NSString::from_str(&format!("marius.test.{}", uuid::Uuid::new_v4()));
        let defaults =
            || NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&suite)).unwrap();
        assert!(first_launch(&defaults()));
        assert!(!first_launch(&defaults()));
        defaults().removePersistentDomainForName(&suite);
    }

    #[component]
    fn Prompt() -> impl IntoElement {
        desktop::window().id("main").content(|| {
            let result = signal("Ask");
            view()
                .test_id("ask")
                .size(px(80.0))
                .child(text(move || result.get()))
                .on_press(move || {
                    spawn(async move {
                        result.set(if confirm().await {
                            "Accepted"
                        } else {
                            "Declined"
                        });
                    });
                })
        })
    }

    #[test]
    fn changing_the_default_requires_explicit_consent() {
        let mut app = Headless::start(EngineConfig::new(Root::of::<Prompt>())).unwrap();
        app.wait_for("id:ask").unwrap();
        app.answer_dialogs_myself();
        for (button, result) in [("No Thanks", "Declined"), ("Make Default", "Accepted")] {
            app.press("id:ask").unwrap();
            app.answer_dialog(DialogAnswer::Press(button.into()))
                .unwrap();
            assert!(app.shows(result));
        }
    }
}
