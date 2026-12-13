//! The app state the shell drives.

use crate::canvas::{self, CanvasState};
use craft::behavior::edit_history::Step;
use craft::ui::contract::BodyCx;
use craft::ui::runtime::commands::{Commands as _, EditCommands};
use craft::ui::runtime::env::{RootEnv, WindowKey};
use craft::ui::runtime::frame::{FrameInput, FrameOutput};
use craft::ui::shell::AppShell;
use craft::ui::shell::app::ShellApp;
use craft::ui::shell::embed::CloseDecision;
use diagcraft_engine::{Editor, Session};
use diagcraft_model::Document;
use egui::Ui;

/// The running app: its environment, the open document's editor and the canvas state.
pub struct DiagCraft {
    env: RootEnv,
    editor: Editor,
    canvas: CanvasState,
}

impl DiagCraft {
    /// The app over `document`, or one new, empty document.
    pub fn new(document: Option<Document>) -> Self {
        let mut editor = Editor::new(Session::new(document.unwrap_or_default()));
        editor.grid = Some(5.0);
        DiagCraft { env: RootEnv::default(), editor, canvas: CanvasState::default() }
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

fn body(ui: &mut Ui, cx: &mut BodyCx<'_>, app: &mut DiagCraft) {
    let (can_undo, can_redo) = (app.editor.session.can_undo(), app.editor.session.can_redo());
    while let Some(step) = cx.take_step(can_undo, can_redo) {
        match step {
            Step::Undo => {
                app.editor.undo();
            }
            Step::Redo => {
                app.editor.redo();
            }
            _ => {}
        }
    }
    while let Some((command, _)) = cx.take_command::<EditCommands>() {
        match command {
            EditCommands::SelectAll => app.editor.select_all(),
            EditCommands::Delete => app.editor.delete_selection(),
            _ => {}
        }
    }
    canvas::show(ui, &mut app.editor, &mut app.canvas);
}
