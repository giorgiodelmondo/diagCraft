//! A small S-expression parser for KiCad files.
//!
//! Lists are `(head item item ...)`; atoms are bare words (anything up to whitespace or a
//! parenthesis) or double-quoted strings with backslash escapes (`\n` is a newline, any other
//! escaped character stands for itself). Lines starting with `#` are comments.

use crate::KicadError;

/// Deepest list nesting accepted (KiCad files nest well below 20 levels).
pub const MAX_DEPTH: usize = 200;

/// One S-expression node: a list (with `head` as its first atom) or an atom (`head` is its value).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Node {
    /// List head for lists, value for atoms.
    pub head: String,
    /// True for lists.
    pub is_list: bool,
    /// List children, excluding the head.
    pub items: Vec<Node>,
}

impl Node {
    /// First child list whose head is `head`.
    pub fn child(&self, head: &str) -> Option<&Node> {
        self.items.iter().find(|n| n.is_list && n.head == head)
    }

    /// All child lists whose head is `head`, in order.
    pub fn children<'a>(&'a self, head: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.items.iter().filter(move |n| n.is_list && n.head == head)
    }

    /// The `i`-th atom argument (lists are skipped); empty when absent.
    pub fn arg(&self, i: usize) -> &str {
        self.items.iter().filter(|n| !n.is_list).nth(i).map_or("", |n| n.head.as_str())
    }

    /// The `i`-th atom argument as a finite number, `fallback` when absent or not a number.
    pub fn num(&self, i: usize, fallback: f64) -> f64 {
        match self.arg(i).parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => fallback,
        }
    }

    /// A bare flag atom (`hide`) or a `(hide yes)` child list (KiCad 8) not set to `no`.
    pub fn has_flag(&self, flag: &str) -> bool {
        if self.items.iter().any(|n| !n.is_list && n.head == flag) {
            return true;
        }
        self.child(flag).is_some_and(|h| h.arg(0) != "no")
    }
}

/// Parses the first top-level list of `text` (anything after it is ignored).
pub fn parse(text: &str) -> Result<Node, KicadError> {
    let mut p = Parser { s: text, i: 0 };
    p.skip();
    if p.peek() != Some('(') {
        return Err(p.fail("expected '('"));
    }
    p.list(0)
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.s[self.i..].chars().next()
    }

    fn fail(&self, message: &str) -> KicadError {
        let end = self.i.min(self.s.len());
        let line = 1 + self.s.as_bytes()[..end].iter().filter(|&&b| b == b'\n').count();
        KicadError::Parse { line, message: message.to_owned() }
    }

    fn skip(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.i += c.len_utf8();
            } else if c == '#' && (self.i == 0 || self.s.as_bytes()[self.i - 1] == b'\n') {
                // comment line
                self.i = self.s[self.i..].find('\n').map_or(self.s.len(), |k| self.i + k);
            } else {
                break;
            }
        }
    }

    fn atom(&mut self) -> Result<String, KicadError> {
        let mut out = String::new();
        if self.peek() == Some('"') {
            self.i += 1;
            let mut chars = self.s[self.i..].char_indices();
            while let Some((k, c)) = chars.next() {
                match c {
                    '"' => {
                        self.i += k + 1;
                        return Ok(out);
                    }
                    '\\' => match chars.next() {
                        Some((_, 'n')) => out.push('\n'),
                        Some((_, e)) => out.push(e),
                        None => out.push('\\'),
                    },
                    _ => out.push(c),
                }
            }
            self.i = self.s.len();
            return Err(self.fail("unterminated string"));
        }
        let rest = &self.s[self.i..];
        let len = rest.find(|c: char| c.is_whitespace() || c == '(' || c == ')').unwrap_or(rest.len());
        out.push_str(&rest[..len]);
        self.i += len;
        Ok(out)
    }

    fn list(&mut self, depth: usize) -> Result<Node, KicadError> {
        if depth > MAX_DEPTH {
            return Err(self.fail("nesting too deep"));
        }
        self.i += 1; // '('
        let mut node = Node { is_list: true, ..Node::default() };
        self.skip();
        if self.peek().is_some_and(|c| c != '(' && c != ')') {
            node.head = self.atom()?;
        }
        loop {
            self.skip();
            match self.peek() {
                None => return Err(self.fail("unexpected end of file")),
                Some(')') => {
                    self.i += 1;
                    return Ok(node);
                }
                Some('(') => node.items.push(self.list(depth + 1)?),
                Some(_) => node.items.push(Node { head: self.atom()?, ..Node::default() }),
            }
        }
    }
}
