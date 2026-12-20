//! DiagCraft: the desktop app. `diagcraft [FILE]` opens a `.diagcraft` or `.ldgt` drawing.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod agents;
mod app;
mod assistant;
mod canvas;
mod colorwell;
mod commands;
mod connectors;
mod datagraphics;
mod docfile;
mod drawings;
mod export;
mod files;
mod findreplace;
mod formatbar;
mod i18n;
mod inspector;
mod manual;
mod pagesetup;
mod palette;
mod print;
mod recovery;
mod ribbon;
mod schematic;
mod script_keys;
mod scripting;
mod shapes;
mod side;
mod toolbar;
mod waveedit;
mod wavesource;
mod wire;

use craft::behavior::placement::Defaults;
use craft::ui::shell::app::{AppSpec, run};

/// The app id: settings folder, Wayland app id, launcher id.
pub const APP_ID: &str = diagcraft_agents::APP_ID;
/// The product name.
pub const APP_NAME: &str = diagcraft_agents::APP_NAME;

const WINDOW: [f32; 2] = [1280.0, 800.0];
const WINDOW_MIN: [f32; 2] = [800.0, 560.0];
/// The window and taskbar icon.
const ICON: &[u8] = include_bytes!("../../../packaging/icons/diagcraft-256.png");

fn main() -> std::process::ExitCode {
    let spec = AppSpec::new(APP_ID, APP_NAME, Defaults::new(WINDOW, WINDOW_MIN)).icon(ICON);
    let document = match std::env::args_os().nth(1).map(std::path::PathBuf::from) {
        Some(path) => match docfile::open(&path) {
            Ok(opened) => {
                for warning in &opened.warnings {
                    log::warn!("{}: {warning}", path.display());
                }
                Some((opened.document, path))
            }
            Err(error) => {
                log::error!("{}: {error}", path.display());
                None
            }
        },
        None => None,
    };
    match run(spec, move |_| app::DiagCraft::new(document)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{APP_NAME} could not start: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
