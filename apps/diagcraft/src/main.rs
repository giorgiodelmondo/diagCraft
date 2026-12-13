//! DiagCraft: the desktop app. F0: the suite shell with an empty document area.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use craft::behavior::placement::Defaults;
use craft::ui::shell::app::{AppSpec, run};

/// The app id: settings folder, Wayland app id, launcher id.
pub const APP_ID: &str = "diagcraft";
/// The product name.
pub const APP_NAME: &str = "DiagCraft";

const WINDOW: [f32; 2] = [1280.0, 800.0];
const WINDOW_MIN: [f32; 2] = [800.0, 560.0];

fn main() -> std::process::ExitCode {
    let spec = AppSpec::new(APP_ID, APP_NAME, Defaults::new(WINDOW, WINDOW_MIN));
    match run(spec, |_| app::DiagCraft::new()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{APP_NAME} could not start: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
