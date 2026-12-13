//! The command registry: every named command once, for the menus, the command palette and later
//! scripts, the MCP server and the assistant (one command bus). Ported from lDiagrams
//! commands/ActionRegistry. Commands are data here; the app runs them by id.

use std::cmp::Ordering;

/// A named, discoverable command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandSpec {
    /// Stable identifier, e.g. `file.save`.
    pub id: String,
    /// User-visible title, e.g. `Save`.
    pub title: String,
    /// Menu category, e.g. `File`.
    pub category: String,
    /// Synonyms searched by the palette.
    pub keywords: Vec<String>,
    /// Shortcut as shown in menus, e.g. `Ctrl+S`.
    pub shortcut: Option<String>,
}

impl CommandSpec {
    pub fn new(id: &str, title: &str, category: &str) -> Self {
        CommandSpec { id: id.to_owned(), title: title.to_owned(), category: category.to_owned(), ..Self::default() }
    }

    pub fn keywords(mut self, keywords: &[&str]) -> Self {
        self.keywords = keywords.iter().map(|k| (*k).to_owned()).collect();
        self
    }

    pub fn shortcut(mut self, shortcut: &str) -> Self {
        self.shortcut = Some(shortcut.to_owned());
        self
    }
}

/// A search hit.
#[derive(Clone, Copy, Debug)]
pub struct Match<'a> {
    pub command: &'a CommandSpec,
    pub score: i32,
}

/// The registered commands, in registration order.
#[derive(Clone, Debug, Default)]
pub struct CommandRegistry {
    commands: Vec<CommandSpec>,
}

fn len_i32(chars: &[char]) -> i32 {
    i32::try_from(chars.len()).unwrap_or(i32::MAX)
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a command; one with the same id is replaced in place.
    pub fn add(&mut self, command: CommandSpec) {
        match self.commands.iter_mut().find(|c| c.id == command.id) {
            Some(existing) => *existing = command,
            None => self.commands.push(command),
        }
    }

    pub fn find(&self, id: &str) -> Option<&CommandSpec> {
        self.commands.iter().find(|c| c.id == id)
    }

    pub fn commands(&self) -> &[CommandSpec] {
        &self.commands
    }

    /// Case-insensitive fuzzy match; `None` when `query` is not a subsequence of `text`. Exact,
    /// prefix and substring matches rank first; otherwise consecutive and word-start characters
    /// score, and shorter texts win.
    pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
        let q: Vec<char> = query.trim().to_lowercase().chars().collect();
        let t: Vec<char> = text.to_lowercase().chars().collect();
        if q.is_empty() {
            return Some(0);
        }
        let n = len_i32(&t);
        if t == q {
            return Some(1000);
        }
        if t.starts_with(&q) {
            return Some(800 - n);
        }
        if let Some(idx) = t.windows(q.len()).position(|w| w == q.as_slice()) {
            let word_start = idx == 0 || !t[idx - 1].is_alphanumeric();
            return Some(if word_start { 600 } else { 400 } - n);
        }
        let mut score = 0;
        let mut ti = 0;
        let mut prev: Option<usize> = None;
        for c in q.into_iter().filter(|c| !c.is_whitespace()) {
            let found = ti + t[ti..].iter().position(|x| *x == c)?;
            ti = found + 1;
            score += 10;
            if prev.is_some_and(|p| found == p + 1) {
                score += 15;
            }
            if found == 0 || !t[found - 1].is_alphanumeric() {
                score += 20;
            }
            prev = Some(found);
        }
        Some(score - n)
    }

    /// Commands matching `query`, best first (at most `limit`; 0 = all). An empty query lists every
    /// command by category and title.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Match<'_>> {
        let empty = query.trim().is_empty();
        let mut out: Vec<Match<'_>> = Vec::new();
        for c in &self.commands {
            if empty {
                out.push(Match { command: c, score: 0 });
                continue;
            }
            let mut best = Self::fuzzy_score(query, &c.title);
            let mut consider = |s: Option<i32>, penalty: i32| {
                if let Some(s) = s
                    && best.is_none_or(|b| s - penalty > b)
                {
                    best = Some(s - penalty);
                }
            };
            consider(Self::fuzzy_score(query, &format!("{} {}", c.category, c.title)), 50);
            for k in &c.keywords {
                consider(Self::fuzzy_score(query, k), 30);
            }
            if let Some(score) = best {
                out.push(Match { command: c, score });
            }
        }
        out.sort_by(|x, y| {
            let by_title = || x.command.title.cmp(&y.command.title);
            if empty {
                x.command.category.cmp(&y.command.category).then_with(by_title)
            } else {
                match y.score.cmp(&x.score) {
                    Ordering::Equal => by_title(),
                    o => o,
                }
            }
        });
        if limit > 0 {
            out.truncate(limit);
        }
        out
    }
}
