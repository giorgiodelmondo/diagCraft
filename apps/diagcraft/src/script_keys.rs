//! The shortcuts of script actions: the `shortcut` a script gives `app.register_action`. craft's
//! keymap binds only the commands the app declares, so the app reads these keys itself, before
//! the frame's widgets see them, and only when no text field has the keyboard. A shortcut that a
//! DiagCraft command already uses, an earlier action took, or that does not read as one chord is
//! left out, and the person is told.

use crate::commands::{DiagCommand, Tool};
use crate::i18n::trf;
use craft::keymap::egui::matches;
use craft::keymap::{Chord, Platform};
use craft::ui::canvas::ViewCommands;
use craft::ui::runtime::commands::{CommandSet, EditCommands};
use diagcraft_engine::CommandSpec;
use egui::{Context, Event};

/// The script actions' shortcuts.
#[derive(Debug, Default)]
pub struct ScriptKeys {
    keys: Vec<(Chord, String)>,
}

/// The chords DiagCraft's own commands use.
fn taken() -> Vec<Chord> {
    let sets = [DiagCommand::defs(), Tool::defs(), EditCommands::defs(), ViewCommands::defs()];
    let defs = sets.into_iter().flatten().flatten();
    defs.flat_map(|d| d.defaults).filter(|b| !b.trigger.is_hold()).map(|b| b.trigger.chord).collect()
}

impl ScriptKeys {
    /// The shortcuts of `actions`, and a note for each one left out.
    pub fn new(actions: &[CommandSpec]) -> (ScriptKeys, Vec<String>) {
        Self::with_taken(actions, &taken())
    }

    /// Chords are compared as the platform shows them: on Windows and Linux `Ctrl+S` is the
    /// `Cmd+S` of DiagCraft's Save.
    fn with_taken(actions: &[CommandSpec], taken: &[Chord]) -> (ScriptKeys, Vec<String>) {
        let platform = Platform::current();
        let taken: Vec<String> = taken.iter().map(|c| c.display(platform)).collect();
        let mut keys: Vec<(Chord, String)> = Vec::new();
        let mut notes = Vec::new();
        for a in actions {
            let Some(text) = a.shortcut.as_deref().map(str::trim).filter(|t| !t.is_empty()) else { continue };
            let chord = match Chord::parse(text) {
                Ok(chord) => chord,
                Err(e) => {
                    let (action, error) = (a.title.as_str(), e.to_string());
                    let args = [("action", action), ("shortcut", text), ("error", &error)];
                    notes.push(trf("{action}: shortcut {shortcut} left out ({error})", &args));
                    continue;
                }
            };
            let shown = chord.display(platform);
            if taken.contains(&shown) {
                let args = [("action", a.title.as_str()), ("shortcut", &shown)];
                notes.push(trf("{action}: {shortcut} is a DiagCraft shortcut, left out", &args));
            } else if let Some((_, other)) = keys.iter().find(|(c, _)| c.display(platform) == shown) {
                let args = [("action", a.title.as_str()), ("shortcut", &shown), ("other", other)];
                notes.push(trf("{action}: {shortcut} is already the shortcut of {other}, left out", &args));
            } else {
                keys.push((chord, a.id.clone()));
            }
        }
        (ScriptKeys { keys }, notes)
    }

    /// The action whose shortcut was pressed this frame; its key press is taken out of the
    /// frame's input. `None` while a text field has the keyboard.
    pub fn pressed(&self, ctx: &Context) -> Option<String> {
        if self.keys.is_empty() || ctx.egui_wants_keyboard_input() {
            return None;
        }
        let platform = Platform::current();
        ctx.input_mut(|input| {
            let mut hit = None;
            input.events.retain(|event| {
                if hit.is_some() {
                    return true;
                }
                let Event::Key { key, pressed: true, repeat: false, modifiers, .. } = event else { return true };
                match self.keys.iter().find(|(chord, _)| matches(chord, *key, modifiers, platform)) {
                    Some((_, id)) => {
                        hit = Some(id.clone());
                        false
                    }
                    None => true,
                }
            });
            hit
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(id: &str, shortcut: &str) -> CommandSpec {
        CommandSpec::new(id, id, "Script").shortcut(shortcut)
    }

    #[test]
    fn shortcuts_that_clash_or_dont_read_are_left_out() {
        let taken = [Chord::parse("Cmd+S").unwrap()];
        let actions = [
            action("a", "Ctrl+Alt+R"),
            action("b", "Cmd+S"),
            action("c", if cfg!(target_os = "macos") { "Ctrl+Alt+R" } else { "Cmd+Alt+R" }),
            action("d", "Ctrl+Nope"),
            CommandSpec::new("e", "e", "Script"),
        ];
        let (keys, notes) = ScriptKeys::with_taken(&actions, &taken);
        assert_eq!(keys.keys.len(), 1);
        assert_eq!(keys.keys[0].1, "a");
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(notes[0].starts_with("b:") && notes[1].contains("shortcut of a") && notes[2].starts_with("d:"));
    }

    #[test]
    fn diagcrafts_own_shortcuts_are_taken() {
        let save = Chord::parse("Cmd+S").unwrap();
        assert!(taken().contains(&save));
        // the platform's spelling of Save's shortcut clashes too
        let spelled = if cfg!(target_os = "macos") { "Cmd+S" } else { "Ctrl+S" };
        let (keys, notes) = ScriptKeys::new(&[action("s", spelled)]);
        assert!(keys.keys.is_empty() && notes.len() == 1, "{notes:?}");
    }
}
