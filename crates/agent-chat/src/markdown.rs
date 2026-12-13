//! The agent's replies as Markdown blocks, for the panel to draw with its own text styles: headings,
//! paragraphs, bullet and numbered items, fenced code and rules. Inline marks (`**strong**`,
//! `*emphasis*`, `` `code` ``, links) are reduced to their text. Bounded: at most [`MAX_BLOCKS`]
//! blocks are read; the rest of a very long reply is one paragraph.

/// The most blocks read from one reply.
pub const MAX_BLOCKS: usize = 400;

/// One block of a reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// A heading of level 1 to 6.
    Heading(u8, String),
    Paragraph(String),
    /// A list item: its marker (`•` or `3.`), its depth (0 at the margin) and its text.
    Item {
        marker: String,
        depth: usize,
        text: String,
    },
    /// Fenced or indented code, its lines kept as they are.
    Code(String),
    Rule,
}

/// `[text](url)` becomes `text (url)`; anything else is kept.
fn links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else { break };
        let Some(end) = after[close + 2..].find(')') else { break };
        out.push_str(&rest[..open]);
        let (label, url) = (&after[..close], &after[close + 2..close + 2 + end]);
        out.push_str(label);
        if url != label {
            out.push_str(" (");
            out.push_str(url);
            out.push(')');
        }
        rest = &after[close + 2 + end + 1..];
    }
    out.push_str(rest);
    out
}

/// The text of a line with its inline marks taken off.
pub fn inline(text: &str) -> String {
    let text = links(text);
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                out.extend(next);
                i += 2;
                continue;
            }
            '`' => {}
            '*' | '_' if next == Some(c) => i += 1,
            // A lone `*` or `_` between letters is text (snake_case, 2*3); at a word's edge a mark.
            '*' | '_' => {
                let before = i.checked_sub(1).and_then(|b| chars.get(b)).is_some_and(|b| b.is_alphanumeric());
                let after = next.is_some_and(char::is_alphanumeric);
                if before && after {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

fn heading(line: &str) -> Option<Block> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let rest = &line[level..];
    ((1..=6).contains(&level) && (rest.is_empty() || rest.starts_with(' ')))
        .then(|| Block::Heading(u8::try_from(level).unwrap_or(6), inline(rest.trim().trim_end_matches('#').trim())))
}

fn item(line: &str) -> Option<Block> {
    let indent = line.len() - line.trim_start().len();
    let t = line.trim_start();
    let depth = indent / 2;
    for bullet in ["- ", "* ", "+ "] {
        if let Some(text) = t.strip_prefix(bullet) {
            return Some(Block::Item { marker: "•".into(), depth, text: inline(text.trim()) });
        }
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &t[digits..];
    if (1..=9).contains(&digits) && (rest.starts_with(". ") || rest.starts_with(") ")) {
        return Some(Block::Item { marker: format!("{}.", &t[..digits]), depth, text: inline(rest[2..].trim()) });
    }
    None
}

fn is_rule(line: &str) -> bool {
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && ['-', '*', '_'].iter().any(|m| t.chars().all(|c| c == *m))
}

/// The blocks of `text`.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut code: Option<Vec<&str>> = None;
    let flush = |paragraph: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            out.push(Block::Paragraph(inline(&paragraph.join(" "))));
            paragraph.clear();
        }
    };
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if out.len() >= MAX_BLOCKS {
            let rest: Vec<&str> = std::iter::once(line).chain(lines.by_ref()).collect();
            out.push(Block::Paragraph(rest.join("\n")));
            break;
        }
        let trimmed = line.trim_start();
        if let Some(open) = code.as_mut() {
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                out.push(Block::Code(open.join("\n")));
                code = None;
            } else {
                open.push(line);
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            flush(&mut paragraph, &mut out);
            code = Some(Vec::new());
        } else if trimmed.is_empty() {
            flush(&mut paragraph, &mut out);
        } else if let Some(block) =
            heading(trimmed).or_else(|| is_rule(trimmed).then_some(Block::Rule)).or_else(|| item(line))
        {
            flush(&mut paragraph, &mut out);
            out.push(block);
        } else {
            paragraph.push(trimmed);
        }
    }
    flush(&mut paragraph, &mut out);
    if let Some(open) = code {
        out.push(Block::Code(open.join("\n")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_reads_as_headings_items_code_and_paragraphs() {
        let text = "# Done\nI placed **R1** and `C1`\non page 1.\n\n- one\n  - nested\n2. two\n\n```rust\nlet x = 1;\n```\n---\nSee [docs](https://x.y).";
        assert_eq!(
            blocks(text),
            [
                Block::Heading(1, "Done".into()),
                Block::Paragraph("I placed R1 and C1 on page 1.".into()),
                Block::Item { marker: "•".into(), depth: 0, text: "one".into() },
                Block::Item { marker: "•".into(), depth: 1, text: "nested".into() },
                Block::Item { marker: "2.".into(), depth: 0, text: "two".into() },
                Block::Code("let x = 1;".into()),
                Block::Rule,
                Block::Paragraph("See docs (https://x.y).".into()),
            ]
        );
    }

    #[test]
    fn marks_inside_words_are_text() {
        assert_eq!(inline("snake_case and 2*3 and *em* and \\*star\\*"), "snake_case and 2*3 and em and *star*");
        assert_eq!(inline("#hashtag"), "#hashtag");
        assert_eq!(blocks("#hashtag"), [Block::Paragraph("#hashtag".into())]);
    }

    #[test]
    fn an_open_fence_keeps_its_code_and_a_huge_reply_is_bounded() {
        assert_eq!(blocks("```\na\nb"), [Block::Code("a\nb".into())]);
        let long = "- x\n".repeat(MAX_BLOCKS + 50);
        let b = blocks(&long);
        assert_eq!(b.len(), MAX_BLOCKS + 1);
        assert!(matches!(b.last(), Some(Block::Paragraph(rest)) if rest.lines().count() == 50));
    }
}
