//! The app state the shell drives.

use craft::ui::contract::{BodyCx, Show as _};
use craft::ui::display::Text;
use craft::ui::runtime::env::{RootEnv, WindowKey};
use craft::ui::runtime::frame::{FrameInput, FrameOutput};
use craft::ui::shell::AppShell;
use craft::ui::shell::app::ShellApp;
use craft::ui::shell::embed::CloseDecision;
use diagcraft_model::Document;
use egui::Ui;

/// The running app: its environment and the open document.
pub struct DiagCraft {
    env: RootEnv,
    document: Document,
}

impl DiagCraft {
    /// The app with one new, empty document.
    pub fn new() -> Self {
        DiagCraft { env: RootEnv::default(), document: Document::default() }
    }
}

impl ShellApp for DiagCraft {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.env.clone())
    }

    fn ui(&mut self, ui: &mut Ui) {
        AppShell::new(WindowKey::main()).window_title(crate::APP_NAME).body_label("Diagram").body(body).show(ui, self);
    }

    fn output(&mut self, _output: FrameOutput) {}

    fn close_requested(&mut self) -> CloseDecision {
        CloseDecision::Close
    }
}

fn body(ui: &mut Ui, _: &mut BodyCx<'_>, app: &mut DiagCraft) {
    let page = app.document.pages.first().map(|page| page.name.clone()).unwrap_or_default();
    Text::new(format!("{page} — the canvas arrives in F2")).show(ui);
}
