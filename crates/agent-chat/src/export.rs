//! The conversation as Markdown, for copying out of the panel.

use crate::acp::ToolStatus;
use crate::chat::Item;

fn quote(text: &str) -> String {
    text.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")
}

fn status_word(status: Option<ToolStatus>) -> &'static str {
    match status {
        Some(ToolStatus::Completed) => "done",
        Some(ToolStatus::Failed) => "failed",
        Some(ToolStatus::Pending | ToolStatus::InProgress) | None => "running",
    }
}

fn item(out: &mut Vec<String>, item: &Item) {
    match item {
        Item::User(text) => out.push(format!("**You:**\n\n{text}")),
        Item::Reply { text, thought: false } => out.push(text.clone()),
        Item::Reply { text, thought: true } => out.push(quote(text)),
        Item::Tool { title, status, output, .. } => {
            let mut line = format!("- Tool `{title}`: {}", status_word(*status));
            if let Some(output) = output.as_deref().filter(|o| !o.is_empty()) {
                line.push_str(&format!("\n\n```\n{output}\n```"));
            }
            out.push(line);
        }
        Item::Plan(entries) => {
            let lines: Vec<String> = entries.iter().map(|(text, status)| format!("- [{status}] {text}")).collect();
            out.push(format!("Plan:\n\n{}", lines.join("\n")));
        }
        Item::Permission { title, answer, .. } => {
            out.push(format!("_Asked: {title} ({})_", answer.as_deref().unwrap_or("not answered")));
        }
        Item::Approval { title, answer, .. } => {
            let answer = match answer {
                Some(true) => "allowed",
                Some(false) => "declined",
                None => "not answered",
            };
            out.push(format!("_Approval: {title} ({answer})_"));
        }
        Item::Notice { text, .. } => out.push(format!("_{text}_")),
    }
}

/// `items` as Markdown, under a heading naming `agent`.
pub fn transcript(agent: &str, items: &[Item]) -> String {
    let title =
        if agent.is_empty() { "DiagCraft agent chat".to_owned() } else { format!("DiagCraft agent chat with {agent}") };
    let mut out = vec![format!("# {title}")];
    for i in items {
        item(&mut out, i);
    }
    out.join("\n\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Tone;

    #[test]
    fn the_transcript_reads_as_markdown() {
        let items = [
            Item::User("add a resistor".into()),
            Item::Reply { text: "hm".into(), thought: true },
            Item::Tool {
                id: "1".into(),
                title: "place_symbol".into(),
                status: Some(ToolStatus::Completed),
                output: Some("ok".into()),
            },
            Item::Reply { text: "Done.".into(), thought: false },
            Item::Approval { id: 1, title: "Export".into(), tool: "export".into(), answer: Some(false) },
            Item::Notice { text: "Stopped".into(), tone: Tone::Warn },
        ];
        let t = transcript("Fake 1.0", &items);
        assert!(t.starts_with("# DiagCraft agent chat with Fake 1.0\n"));
        assert!(t.contains("**You:**\n\nadd a resistor"));
        assert!(t.contains("> hm"));
        assert!(t.contains("- Tool `place_symbol`: done\n\n```\nok\n```"));
        assert!(t.contains("_Approval: Export (declined)_"));
    }
}
