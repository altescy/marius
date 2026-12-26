#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod ui;

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

use nsh_core::{element::Root, platform::Appearance};
use platform::{AppOptions, AppSource};

fn main() -> impl std::process::Termination {
    platform::run_app(
        AppSource::Rust(Root::of::<ui::App>().tokens(ui::tokens())),
        AppOptions {
            app_id: "com.altescy.marius".into(),
            title: "Marius".into(),
            size: (980, 780),
            appearance: Appearance::System,
            ..Default::default()
        },
    )
}
