//! The command line of `diagcraft-cli mcp`.

use std::path::PathBuf;

/// Opens a drawing (inside a read root) instead of starting from a new one.
pub const OPEN_FLAG: &str = "--open";
/// A folder the tools may read from (repeatable, at least one).
pub const READ_ROOT_FLAG: &str = "--automation-read-root";
/// A folder the tools may write to (repeatable, at least one).
pub const WRITE_ROOT_FLAG: &str = "--automation-write-root";

/// How to start the server.
pub const USAGE: &str =
    "diagcraft-cli mcp [--open <drawing>] --automation-read-root <dir>... --automation-write-root <dir>...";

/// The server's options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The drawing to open; `None` = a new drawing.
    pub open: Option<PathBuf>,
    pub read_roots: Vec<PathBuf>,
    pub write_roots: Vec<PathBuf>,
}

impl Options {
    /// The options from the arguments after `mcp` (`--flag value` or `--flag=value`). Both kinds
    /// of root are required; an unknown argument is an error.
    pub fn parse(args: &[String]) -> Result<Options, String> {
        let o = Options::parse_loose(args, USAGE)?;
        o.require_roots(USAGE)?;
        Ok(o)
    }

    /// [`Options::parse`] without requiring the roots; `usage` ends the errors.
    pub(crate) fn parse_loose(args: &[String], usage: &str) -> Result<Options, String> {
        let mut o = Options::default();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((f, v)) if f.starts_with("--") => (f, Some(v.to_owned())),
                _ => (arg.as_str(), None),
            };
            if ![OPEN_FLAG, READ_ROOT_FLAG, WRITE_ROOT_FLAG].contains(&flag) {
                return Err(format!("unknown argument `{arg}`\nusage: {usage}"));
            }
            let value = inline
                .or_else(|| it.next().cloned())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("{flag} needs a value\nusage: {usage}"))?;
            match flag {
                OPEN_FLAG if o.open.is_some() => return Err(format!("{OPEN_FLAG} given twice")),
                OPEN_FLAG => o.open = Some(PathBuf::from(value)),
                READ_ROOT_FLAG => o.read_roots.push(PathBuf::from(value)),
                _ => o.write_roots.push(PathBuf::from(value)),
            }
        }
        Ok(o)
    }

    /// Both kinds of root were given.
    pub fn has_roots(&self) -> bool {
        !self.read_roots.is_empty() && !self.write_roots.is_empty()
    }

    /// An error naming both root flags unless [`Options::has_roots`].
    pub(crate) fn require_roots(&self, usage: &str) -> Result<(), String> {
        if self.has_roots() {
            return Ok(());
        }
        Err(format!(
            "the MCP server needs at least one {READ_ROOT_FLAG} and one {WRITE_ROOT_FLAG}: the folders its \
             tools may read from and write to\nusage: {usage}"
        ))
    }
}
