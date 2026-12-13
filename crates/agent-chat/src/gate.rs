//! What the chat's agent may do to the drawing. Every tool call it sends (whatever the backend)
//! passes here before it runs: tools that look or select run at once; tools that change the
//! drawing run at once or wait for the person's Allow or Deny, as the [`Policy`] says; writing
//! files always waits (unless the person allows everything, or always allowed that tool for that
//! agent); a name that is no tool never runs. Plain rules, tested without a window.

use diagcraft_tools::{Effect, ToolSpec};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How much the agent may do without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    /// Every change waits for Allow or Deny.
    Ask,
    /// Changes to the drawing run; files and undoing what came before the message ask (the default).
    #[default]
    Edits,
    /// Everything runs without asking.
    All,
}

impl Policy {
    pub const ALL: [Policy; 3] = [Policy::Ask, Policy::Edits, Policy::All];

    /// Its label.
    pub fn label(self) -> &'static str {
        match self {
            Policy::Ask => "Ask Every Time",
            Policy::Edits => "Allow Edits",
            Policy::All => "Allow Everything",
        }
    }
}

/// What happens to a tool call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Runs now. `change`: it may change the drawing (counted per message).
    Run { change: bool },
    /// Waits for Allow or Deny; the text says what it would do.
    Ask(String),
    /// Names no tool: the tools' own error goes back, and nothing runs.
    Unknown,
}

/// Up to `max` characters of a value, for a question.
fn short(v: &Value, max: usize) -> String {
    let text = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// What a tool call would do, in words, for its question.
pub fn describe(spec: &ToolSpec, args: &Value) -> String {
    match (spec.name, args.get("path")) {
        ("export", Some(path)) => format!("Export the drawing to {}", short(path, 200)),
        ("undo", _) => "Undo a change made before this message".to_owned(),
        ("redo", _) => "Redo a change undone before this message".to_owned(),
        _ => {
            let args = if args.as_object().is_some_and(serde_json::Map::is_empty) || args.is_null() {
                String::new()
            } else {
                format!(" {}", short(args, 160))
            };
            format!("{}{args}", spec.title)
        }
    }
}

/// The verdict on a call of `spec` (`None`: no such tool) with `args`, under `policy`.
/// `turn_calls`: the message's own changes so far (an undo or redo with none reaches before the
/// message). `always`: the person chose "Always Allow" for this tool and agent.
pub fn judge(spec: Option<&ToolSpec>, args: &Value, turn_calls: usize, policy: Policy, always: bool) -> Verdict {
    let Some(spec) = spec else { return Verdict::Unknown };
    let asks = match spec.effect {
        Effect::ReadOnly | Effect::Selection => return Verdict::Run { change: false },
        Effect::Files => true,
        Effect::Edits => policy == Policy::Ask || (matches!(spec.name, "undo" | "redo") && turn_calls == 0),
    };
    let change = spec.effect == Effect::Edits;
    if !asks || policy == Policy::All || always { Verdict::Run { change } } else { Verdict::Ask(describe(spec, args)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diagcraft_library::Catalog;
    use diagcraft_tools::ToolSet;
    use serde_json::json;
    use std::sync::Arc;

    fn tools() -> ToolSet {
        ToolSet::new(Arc::new(Catalog::default()))
    }

    fn verdict(tools: &ToolSet, name: &str, args: Value, calls: usize, policy: Policy) -> Verdict {
        judge(tools.find(name), &args, calls, policy, false)
    }

    #[test]
    fn looking_and_selecting_run_and_dont_count() {
        let t = tools();
        for name in ["list_pages", "describe_page", "get_shape", "search_symbols", "screenshot_page", "set_selection"] {
            for policy in Policy::ALL {
                assert_eq!(verdict(&t, name, json!({}), 0, policy), Verdict::Run { change: false }, "{name}");
            }
        }
    }

    #[test]
    fn the_policy_decides_what_asks() {
        let t = tools();
        let add = json!({"kind": "rect"});
        assert_eq!(verdict(&t, "add_shape", add.clone(), 0, Policy::Edits), Verdict::Run { change: true });
        assert_eq!(verdict(&t, "add_shape", add.clone(), 0, Policy::All), Verdict::Run { change: true });
        let Verdict::Ask(question) = verdict(&t, "add_shape", add.clone(), 0, Policy::Ask) else {
            panic!("no question")
        };
        assert!(question.starts_with("Add shape"), "{question}");
        assert_eq!(judge(t.find("add_shape"), &add, 0, Policy::Ask, true), Verdict::Run { change: true });
    }

    #[test]
    fn files_ask_unless_everything_is_allowed() {
        let t = tools();
        let path = json!({"path": "C:/out/a.pdf"});
        assert_eq!(
            verdict(&t, "export", path.clone(), 3, Policy::Edits),
            Verdict::Ask("Export the drawing to C:/out/a.pdf".into())
        );
        assert_eq!(verdict(&t, "export", path.clone(), 0, Policy::All), Verdict::Run { change: false });
        assert_eq!(judge(t.find("export"), &path, 0, Policy::Edits, true), Verdict::Run { change: false });
    }

    #[test]
    fn undo_asks_only_past_the_messages_own_changes() {
        let t = tools();
        assert!(matches!(verdict(&t, "undo", json!({}), 0, Policy::Edits), Verdict::Ask(_)));
        assert_eq!(verdict(&t, "undo", json!({}), 2, Policy::Edits), Verdict::Run { change: true });
        assert!(matches!(verdict(&t, "redo", json!({}), 0, Policy::Edits), Verdict::Ask(_)));
    }

    #[test]
    fn names_that_are_no_tool_never_run() {
        let t = tools();
        for name in ["", "run_lua", "export ", "export\n"] {
            assert_eq!(verdict(&t, name, json!({}), 0, Policy::All), Verdict::Unknown, "{name:?}");
        }
    }

    /// The gate judges the tool the call will run: the tools match a name in any case, and so
    /// does the gate's lookup, so `EXPORT` asks as `export` does.
    #[test]
    fn a_name_in_another_case_gets_the_tools_verdict() {
        let t = tools();
        let path = json!({"path": "C:/out/a.pdf"});
        assert!(matches!(verdict(&t, "EXPORT", path.clone(), 0, Policy::Edits), Verdict::Ask(_)));
        assert_eq!(verdict(&t, "LIST_PAGES", json!({}), 0, Policy::Ask), Verdict::Run { change: false });
    }

    #[test]
    fn long_arguments_are_cut_in_questions() {
        let t = tools();
        let Verdict::Ask(q) = verdict(&t, "update_shape", json!({"id": "x".repeat(500)}), 0, Policy::Ask) else {
            panic!("no question")
        };
        assert!(q.chars().count() < 200 && q.ends_with('…'), "{q}");
    }
}
