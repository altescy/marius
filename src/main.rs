#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod ui;

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

use nsh_core::{element::Root, file_type::FILE_SCHEME, platform::Appearance};
use platform::{AppOptions, AppSource};

const WINDOW_SIZE: (i32, i32) = (980, 780);
const APP_ID: &str = "com.altescy.marius";

fn root() -> Root {
    Root::of::<ui::App>()
        .tokens(ui::tokens())
        .url_schemes([FILE_SCHEME])
}

fn main() -> impl std::process::Termination {
    platform::run_app(
        AppSource::Rust(root()),
        AppOptions {
            app_id: APP_ID.into(),
            title: "Marius".into(),
            size: WINDOW_SIZE,
            appearance: Appearance::System,
            ..Default::default()
        },
    )
}
