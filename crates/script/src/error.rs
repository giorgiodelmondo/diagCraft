//! Run results and script errors (lDiagrams `RunResult`, `ScriptError`, `cleanErrorMessage`).

use rhai::{Dynamic, EvalAltResult, Map, ParseError, Position};

use crate::values::{as_str, truthy};

/// What a run gave back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunResult {
    pub ok: bool,
    /// Failed runs: `<chunk>:<line>: <message>` and, on the next lines, Rhai's full error (the
    /// function call chain), for script authors.
    pub error: String,
    /// The script's value, as text (the console's echo); empty when it is `()`.
    pub values: Vec<String>,
    /// Failed runs: the error message alone, without positions (what a user reads).
    pub message: String,
    /// The script raised the error on purpose for a user mistake (`ld.user_error(msg)` or
    /// `throw #{ message: msg, user: true }`), rather than failing.
    pub user_error: bool,
}

impl RunResult {
    pub(crate) fn success(values: Vec<String>) -> Self {
        RunResult { ok: true, values, ..RunResult::default() }
    }

    pub(crate) fn failure(error: String, message: String, user_error: bool) -> Self {
        RunResult { ok: false, error, message, user_error, values: Vec::new() }
    }

    /// A syntax error of `chunk`.
    pub(crate) fn syntax(chunk: &str, e: &ParseError) -> Self {
        let message = e.err_type().to_string();
        let error = format!("{chunk}:{}: {message}", line_of(e.position()));
        RunResult::failure(error, message, false)
    }

    /// A runtime error of `chunk`.
    pub(crate) fn from_eval(chunk: &str, e: &EvalAltResult) -> Self {
        let inner = innermost(e);
        let (message, user) = describe(inner);
        let pos = if inner.position().is_none() { e.position() } else { inner.position() };
        let error = format!("{chunk}:{}: {message}\n{e}", line_of(pos));
        RunResult::failure(error, message, user)
    }
}

fn line_of(pos: Position) -> String {
    pos.line().map_or_else(|| "?".to_owned(), |l| l.to_string())
}

/// The error inside function call and module wrappers.
fn innermost(e: &EvalAltResult) -> &EvalAltResult {
    match e {
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) | EvalAltResult::ErrorInModule(_, inner, _) => {
            innermost(inner)
        }
        other => other,
    }
}

/// The message of a thrown value and whether it is a user error.
pub(crate) fn thrown_message(v: &Dynamic) -> (String, bool) {
    if let Some(m) = v.read_lock::<Map>() {
        let user = m.get("user").is_some_and(truthy);
        return match m
            .get("message")
            .and_then(|x| as_str(x).or_else(|| crate::values::as_num(x).map(|n| n.to_string())))
        {
            Some(msg) => (msg, user),
            None => ("(error object is a map value)".to_owned(), user),
        };
    }
    if let Some(s) = as_str(v) {
        return (s, false);
    }
    if v.is_unit() {
        return ("Unknown error".to_owned(), false);
    }
    (v.to_string(), false)
}

/// The readable message of `e` (no position) and whether it is a user error.
fn describe(e: &EvalAltResult) -> (String, bool) {
    match e {
        EvalAltResult::ErrorRuntime(v, _) => thrown_message(v),
        EvalAltResult::ErrorTerminated(v, _) => (as_str(v).unwrap_or_else(|| "script stopped".to_owned()), false),
        EvalAltResult::ErrorTooManyOperations(_) => ("script stopped: operation limit exceeded".to_owned(), false),
        other => {
            let mut text = other.to_string();
            if let Some(i) = text.rfind(" (line ") {
                text.truncate(i);
            }
            (text, false)
        }
    }
}

/// The readable part of an error text: the first line, without leading `chunk:line:` positions;
/// "Unknown error" when nothing is left.
pub fn clean_error_message(raw: &str) -> String {
    let mut m = raw.lines().next().unwrap_or_default().trim().to_owned();
    for _ in 0..8 {
        let Some(stripped) = strip_position(&m) else { break };
        m = stripped.trim_start().to_owned();
    }
    let m = m.trim();
    if m.is_empty() { "Unknown error".to_owned() } else { m.to_owned() }
}

/// `rest` of `name:123: rest` (name: letters, digits, `_ .-/\` and spaces).
fn strip_position(m: &str) -> Option<&str> {
    let colon = m.find(':')?;
    let name = &m[..colon];
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || " _.-/\\".contains(c)) {
        return None;
    }
    let rest = &m[colon + 1..];
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    rest[digits..].strip_prefix(':')
}

/// Where a reported failure came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorSource {
    /// A palette action registered by a script.
    Action,
    /// A script run at startup.
    Autoload,
    /// A script file run by the user.
    File,
}

/// A failed script command, for the UI (message box) and logs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError {
    /// The command title ("Add Test Box"), the script file name, "Startup script x.rhai".
    pub title: String,
    /// Cleaned, user-readable.
    pub message: String,
    /// Positions and the call chain, for script authors.
    pub details: String,
    pub user: bool,
    pub source: ErrorSource,
    /// The action id or script path.
    pub id: String,
}

impl ScriptError {
    pub fn new(title: &str, r: &RunResult, source: ErrorSource, id: &str) -> Self {
        ScriptError {
            title: title.to_owned(),
            message: if r.message.is_empty() { clean_error_message(&r.error) } else { r.message.clone() },
            details: r.error.clone(),
            user: r.user_error,
            source,
            id: id.to_owned(),
        }
    }
}
