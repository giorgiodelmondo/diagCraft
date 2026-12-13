//! The chat's settings: app-wide, never per drawing, saved as [`SETTINGS_FILE`] in DiagCraft's
//! settings folder next to the agents' `agents.json` (whose *Let AI Agents Use DiagCraft* consent
//! the chat also needs).

use crate::gate::Policy;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The chat settings file in the settings folder.
pub const SETTINGS_FILE: &str = "agent-chat.json";

/// The id of the agent that runs the custom command.
pub const CUSTOM_AGENT: &str = "custom";
/// The id of the Anthropic Messages API backend (an API key, not an agent).
pub const API_AGENT: &str = "api";
/// The id of the agent [`TEST_AGENT_ENV`] names.
pub const TEST_AGENT: &str = "test";
/// A command line for one more agent in the picker, for trying the chat with a scripted agent
/// (`diagcraft-fake-acp-agent`). Not a setting: it lasts as long as the environment does.
pub const TEST_AGENT_ENV: &str = "DIAGCRAFT_AGENT_CHAT_COMMAND";

/// What [`SETTINGS_FILE`] holds (camelCase). Missing keys take the defaults.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChatSettings {
    /// The chat may start agents. Off: the panel says so and nothing is started.
    pub enabled: bool,
    /// The agent picked last (a [`crate::discover::KNOWN`] id, [`CUSTOM_AGENT`], [`API_AGENT`]);
    /// empty: the first one found.
    pub agent: String,
    /// How much the agent may do without asking.
    pub policy: Policy,
    /// Changes one message may make; 0 is no limit.
    pub turn_limit: u32,
    /// The command line of the custom agent (an ACP agent DiagCraft doesn't know).
    pub custom_command: String,
    /// Send a picture of the page with each message, to agents that take pictures.
    pub attach_picture: bool,
    /// Tools the person always allows, per agent.
    pub always_allow: BTreeMap<String, BTreeSet<String>>,
}

impl Default for ChatSettings {
    fn default() -> Self {
        ChatSettings {
            enabled: true,
            agent: String::new(),
            policy: Policy::Edits,
            turn_limit: 0,
            custom_command: String::new(),
            attach_picture: false,
            always_allow: BTreeMap::new(),
        }
    }
}

impl ChatSettings {
    /// Whether `tool` is always allowed for `agent`.
    pub fn always_allowed(&self, agent: &str, tool: &str) -> bool {
        self.always_allow.get(agent).is_some_and(|tools| tools.contains(tool))
    }

    /// Always allows `tool` for `agent`.
    pub fn remember(&mut self, agent: &str, tool: &str) {
        self.always_allow.entry(agent.to_owned()).or_default().insert(tool.to_owned());
    }
}

/// The settings saved in `dir`; the defaults when there are none or they can't be read (logged).
pub fn load(dir: &Path) -> ChatSettings {
    let path = dir.join(SETTINGS_FILE);
    match std::fs::read(&path) {
        // a file saved by a Windows editor may start with a byte order mark
        Ok(bytes) => {
            serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).unwrap_or_else(|e| {
                log::warn!("{}: {e}", path.display());
                ChatSettings::default()
            })
        }
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("{}: {e}", path.display());
            }
            ChatSettings::default()
        }
    }
}

/// Saves `settings` in `dir` (made if missing): written to a temporary file, then moved over.
pub fn save(dir: &Path, settings: &ChatSettings) -> Result<(), String> {
    let path = dir.join(SETTINGS_FILE);
    let shown = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    std::fs::create_dir_all(dir).map_err(|e| shown(&e))?;
    let text = serde_json::to_string_pretty(settings).map_err(|e| shown(&e))?;
    let temp = dir.join(format!("{SETTINGS_FILE}.{}.tmp", std::process::id()));
    std::fs::write(&temp, text).map_err(|e| shown(&e))?;
    std::fs::rename(&temp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        shown(&e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_default_when_missing_or_broken() {
        let dir = std::env::temp_dir().join(format!("dc-chat-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir), ChatSettings::default());
        let mut s =
            ChatSettings { agent: "codex".into(), policy: Policy::Ask, turn_limit: 5, ..ChatSettings::default() };
        s.remember("codex", "export");
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir), s);
        assert!(load(&dir).always_allowed("codex", "export"));
        assert!(!load(&dir).always_allowed("claude", "export"));
        let text = std::fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(text.contains("\"policy\": \"ask\"") && text.contains("\"turnLimit\": 5"), "{text}");
        std::fs::write(dir.join(SETTINGS_FILE), "{ broken").unwrap();
        assert_eq!(load(&dir), ChatSettings::default());
        std::fs::write(dir.join(SETTINGS_FILE), r#"{"policy": "all"}"#).unwrap();
        assert_eq!(load(&dir).policy, Policy::All);
        assert!(load(&dir).enabled, "missing keys take the defaults");
        std::fs::write(dir.join(SETTINGS_FILE), b"\xEF\xBB\xBF{\"agent\": \"test\"}").unwrap();
        assert_eq!(load(&dir).agent, "test", "a byte order mark is skipped");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
