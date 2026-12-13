//! A small JSON value (objects keep their keys sorted, as Qt's `QJsonObject` does), the relaxed
//! parser WaveDrom users need (JSON5-like JavaScript object syntax) and the compact writer.

use std::collections::BTreeMap;

/// An object: keys in sorted order.
pub type JsonObject = BTreeMap<String, JsonValue>;

/// A JSON value.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(JsonObject),
}

impl JsonValue {
    pub fn as_str(&self) -> Option<&str> {
        if let JsonValue::String(s) = self { Some(s) } else { None }
    }

    pub fn as_f64(&self) -> Option<f64> {
        if let JsonValue::Number(n) = self { Some(*n) } else { None }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        if let JsonValue::Array(a) = self { Some(a) } else { None }
    }

    pub fn as_object(&self) -> Option<&JsonObject> {
        if let JsonValue::Object(o) = self { Some(o) } else { None }
    }

    pub fn is_string(&self) -> bool {
        matches!(self, JsonValue::String(_))
    }

    pub fn is_number(&self) -> bool {
        matches!(self, JsonValue::Number(_))
    }

    pub fn is_array(&self) -> bool {
        matches!(self, JsonValue::Array(_))
    }

    pub fn is_object(&self) -> bool {
        matches!(self, JsonValue::Object(_))
    }

    /// The number, or 0 (`QJsonValue::toDouble`).
    pub fn to_f64(&self) -> f64 {
        self.as_f64().unwrap_or(0.0)
    }

    /// The string, or empty (`QJsonValue::toString`).
    pub fn to_string_value(&self) -> String {
        self.as_str().unwrap_or_default().to_owned()
    }

    /// Compact JSON text (`QJsonDocument::Compact`).
    pub fn to_compact(&self) -> String {
        let mut out = String::new();
        write_compact(self, &mut out);
        out
    }
}

impl From<&str> for JsonValue {
    fn from(s: &str) -> Self {
        JsonValue::String(s.to_owned())
    }
}

impl From<String> for JsonValue {
    fn from(s: String) -> Self {
        JsonValue::String(s)
    }
}

impl From<f64> for JsonValue {
    fn from(n: f64) -> Self {
        JsonValue::Number(n)
    }
}

impl From<bool> for JsonValue {
    fn from(b: bool) -> Self {
        JsonValue::Bool(b)
    }
}

// --- writing ------------------------------------------------------------------------------------

/// A JSON string literal with Qt's escapes.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn write_compact(v: &JsonValue, out: &mut String) {
    match v {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Number(n) => out.push_str(&shortest_number(*n)),
        JsonValue::String(s) => out.push_str(&quote(s)),
        JsonValue::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_compact(x, out);
            }
            out.push(']');
        }
        JsonValue::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&quote(k));
                out.push(':');
                write_compact(x, out);
            }
            out.push('}');
        }
    }
}

/// Splits Rust's `{:e}` text into (digits without the point, decimal exponent).
fn sci_parts(text: &str) -> (String, i32) {
    let (mant, exp) = text.split_once('e').unwrap_or((text, "0"));
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    (digits, exp.parse().unwrap_or(0))
}

/// `digits` (first digit before the point) times 10^`exp`, in Qt's `'g'` style: fixed notation when
/// -4 <= exp < `limit`, else `d.ddde+XX`. Trailing zeros dropped.
fn g_style(negative: bool, digits: &str, exp: i32, limit: i32) -> String {
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if exp < -4 || exp >= limit {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push_str(&format!("e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs()));
    } else if exp < 0 {
        out.push_str("0.");
        out.push_str(&"0".repeat((-exp - 1) as usize));
        out.push_str(digits);
    } else {
        let int_len = exp as usize + 1;
        if digits.len() <= int_len {
            out.push_str(digits);
            out.push_str(&"0".repeat(int_len - digits.len()));
        } else {
            out.push_str(&digits[..int_len]);
            out.push('.');
            out.push_str(&digits[int_len..]);
        }
    }
    out
}

/// `QString::number(v, 'g', precision)`.
pub fn number_g(v: f64, precision: usize) -> String {
    if !v.is_finite() {
        return if v.is_nan() {
            "nan".into()
        } else if v > 0.0 {
            "inf".into()
        } else {
            "-inf".into()
        };
    }
    if v == 0.0 {
        return "0".into();
    }
    let p = precision.max(1);
    let (digits, exp) = sci_parts(&format!("{:.*e}", p - 1, v.abs()));
    g_style(v < 0.0, &digits, exp, p as i32)
}

/// The shortest text that reads back as `v` (Qt's compact JSON numbers); non-finite: `null`.
pub fn shortest_number(v: f64) -> String {
    if !v.is_finite() {
        return "null".into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let (digits, exp) = sci_parts(&format!("{:e}", v.abs()));
    g_style(v < 0.0, &digits, exp, (digits.trim_end_matches('0').len() as i32).max(17))
}

// --- relaxed parsing ------------------------------------------------------------------------------

/// A parse error: message and position.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WaveParseError {
    pub message: String,
    /// 1-based; 0 = unknown.
    pub line: usize,
    /// 1-based, in characters.
    pub column: usize,
    /// Character offset in the text; `None` = unknown.
    pub offset: Option<usize>,
}

impl WaveParseError {
    /// A message without a position.
    pub fn new(message: impl Into<String>) -> Self {
        WaveParseError { message: message.into(), ..WaveParseError::default() }
    }
}

impl std::fmt::Display for WaveParseError {
    /// `Line L, column C: message` (the message alone without a position).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line > 0 {
            write!(f, "Line {}, column {}: {}", self.line, self.column, self.message)
        } else {
            f.write_str(&self.message)
        }
    }
}

impl std::error::Error for WaveParseError {}

struct Parser {
    s: Vec<char>,
    i: usize,
    depth: usize,
    err: Option<(String, usize)>,
}

type Step<T> = Result<T, ()>;

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

fn is_ident_part(c: char) -> bool {
    is_ident_start(c) || c.is_numeric()
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

impl Parser {
    fn at(&self, i: usize) -> Option<char> {
        self.s.get(i).copied()
    }

    fn cur(&self) -> Option<char> {
        self.at(self.i)
    }

    fn fail<T>(&mut self, msg: impl Into<String>) -> Step<T> {
        if self.err.is_none() {
            self.err = Some((msg.into(), self.i.min(self.s.len())));
        }
        Err(())
    }

    fn error(&self) -> WaveParseError {
        let (message, at) = self.err.clone().unwrap_or_else(|| ("parse error".into(), self.i));
        let (mut line, mut column) = (1, 1);
        for &c in self.s.iter().take(at) {
            if c == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        WaveParseError { message, line, column, offset: Some(at) }
    }

    fn find(&self, from: usize, pat: &[char]) -> Option<usize> {
        (from..self.s.len()).find(|&k| self.s[k..].starts_with(pat))
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.cur() {
            if c.is_whitespace() {
                self.i += 1;
            } else if c == '/' && self.at(self.i + 1) == Some('/') {
                while self.cur().is_some_and(|c| c != '\n') {
                    self.i += 1;
                }
            } else if c == '/' && self.at(self.i + 1) == Some('*') {
                self.i = self.find(self.i + 2, &['*', '/']).map_or(self.s.len(), |e| e + 2);
            } else {
                break;
            }
        }
    }

    fn parse(&mut self) -> Step<JsonValue> {
        // Leading junk (e.g. "wavedrom = ", "<script type='WaveDrom'>") up to the first '{' or '['.
        self.skip_ws();
        if self.cur().is_some_and(|c| c != '{' && c != '[')
            && let Some(brace) = self.find(self.i, &['{'])
        {
            self.i = brace;
        }
        let v = self.value()?;
        self.skip_ws();
        // A trailing ';' or ')' (pasted JavaScript), then only whitespace (or closing markup).
        while matches!(self.cur(), Some(';' | ')')) {
            self.i += 1;
            self.skip_ws();
        }
        if self.i < self.s.len() {
            let rest: String = self.s[self.i..].iter().collect();
            if !rest.trim().starts_with("</") {
                return self.fail("unexpected text after the end of the document");
            }
        }
        Ok(v)
    }

    fn value(&mut self) -> Step<JsonValue> {
        self.skip_ws();
        let Some(c) = self.cur() else { return self.fail("unexpected end of text") };
        self.depth += 1;
        if self.depth > 256 {
            return self.fail("nesting too deep");
        }
        let out = match c {
            '{' => self.object().map(JsonValue::Object),
            '[' => self.array().map(JsonValue::Array),
            '"' | '\'' | '`' => self.string().map(JsonValue::String),
            c if is_digit(c) || matches!(c, '-' | '+' | '.') => self.number().map(JsonValue::Number),
            c if is_ident_start(c) => Ok(match self.ident().as_str() {
                "true" => JsonValue::Bool(true),
                "false" => JsonValue::Bool(false),
                "null" | "undefined" => JsonValue::Null,
                "Infinity" | "NaN" => JsonValue::Number(0.0),
                id => JsonValue::String(id.to_owned()), // a bare word: kept as a string
            }),
            c => self.fail(format!("unexpected character '{c}'")),
        };
        self.depth -= 1;
        out
    }

    fn ident(&mut self) -> String {
        let start = self.i;
        while self.cur().is_some_and(is_ident_part) {
            self.i += 1;
        }
        self.s[start..self.i].iter().collect()
    }

    fn object(&mut self) -> Step<JsonObject> {
        self.i += 1; // {
        let mut o = JsonObject::new();
        loop {
            self.skip_ws();
            let Some(c) = self.cur() else { return self.fail("unterminated object (missing '}')") };
            if c == '}' {
                self.i += 1;
                return Ok(o);
            }
            let key = if matches!(c, '"' | '\'' | '`') {
                self.string()?
            } else if is_ident_start(c) {
                self.ident()
            } else if is_digit(c) {
                number_g(self.number()?, 15)
            } else {
                return self.fail("expected a key or '}'");
            };
            self.skip_ws();
            if self.cur() != Some(':') {
                return self.fail(format!("expected ':' after key \"{key}\""));
            }
            self.i += 1;
            let v = self.value()?;
            o.insert(key, v);
            self.skip_ws();
            match self.cur() {
                None => return self.fail("unterminated object (missing '}')"),
                Some(',') => self.i += 1,
                Some('}') => {
                    self.i += 1;
                    return Ok(o);
                }
                Some(_) => return self.fail("expected ',' or '}'"),
            }
        }
    }

    fn array(&mut self) -> Step<Vec<JsonValue>> {
        self.i += 1; // [
        let mut a = Vec::new();
        loop {
            self.skip_ws();
            match self.cur() {
                None => return self.fail("unterminated array (missing ']')"),
                Some(']') => {
                    self.i += 1;
                    return Ok(a);
                }
                Some(',') => {
                    // elision: [a,,b]
                    self.i += 1;
                    a.push(JsonValue::Null);
                    continue;
                }
                Some(_) => {}
            }
            a.push(self.value()?);
            self.skip_ws();
            match self.cur() {
                None => return self.fail("unterminated array (missing ']')"),
                Some(',') => self.i += 1,
                Some(']') => {
                    self.i += 1;
                    return Ok(a);
                }
                Some(_) => return self.fail("expected ',' or ']'"),
            }
        }
    }

    fn hex(&mut self, n: usize, what: &str) -> Step<u32> {
        let digits: Option<String> = (0..n).map(|k| self.at(self.i + k)).collect();
        match digits.filter(|d| d.chars().all(|c| c.is_ascii_hexdigit())) {
            Some(d) => {
                self.i += n;
                u32::from_str_radix(&d, 16).or_else(|_| self.fail(what.to_owned()))
            }
            None => self.fail(what.to_owned()),
        }
    }

    /// `\uXXXX`, joining a surrogate pair; a lone surrogate becomes U+FFFD.
    fn unicode_escape(&mut self, out: &mut String) -> Step<()> {
        let code = self.hex(4, "bad \\u escape")?;
        if (0xD800..0xDC00).contains(&code) && self.at(self.i) == Some('\\') && self.at(self.i + 1) == Some('u') {
            let save = self.i;
            self.i += 2;
            if let Ok(low) = self.hex(4, "bad \\u escape")
                && (0xDC00..0xE000).contains(&low)
            {
                let c = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                out.push(char::from_u32(c).unwrap_or('\u{fffd}'));
                return Ok(());
            }
            self.err = None;
            self.i = save;
        }
        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
        Ok(())
    }

    fn string(&mut self) -> Step<String> {
        let quote = self.s[self.i];
        self.i += 1;
        let mut out = String::new();
        while let Some(c) = self.cur() {
            self.i += 1;
            if c == quote {
                return Ok(out);
            }
            if c == '\n' && quote != '`' {
                self.i -= 1;
                return self.fail("unterminated string");
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            let Some(e) = self.cur() else { break };
            self.i += 1;
            match e {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                '0' => out.push('\0'),
                '\n' => {} // line continuation
                'u' => self.unicode_escape(&mut out)?,
                'x' => {
                    let code = self.hex(2, "bad \\x escape")?;
                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                e => out.push(e), // \" \' \\ \/ and unknown escapes
            }
        }
        self.fail("unterminated string")
    }

    fn number(&mut self) -> Step<f64> {
        let start = self.i;
        if matches!(self.cur(), Some('-' | '+')) {
            self.i += 1;
        }
        if self.cur() == Some('0') && matches!(self.at(self.i + 1), Some('x' | 'X')) {
            self.i += 2;
            let hs = self.i;
            while self.cur().is_some_and(|c| c.is_ascii_hexdigit()) {
                self.i += 1;
            }
            let digits: String = self.s[hs..self.i].iter().collect();
            let Ok(v) = i64::from_str_radix(&digits, 16) else { return self.fail("bad hexadecimal number") };
            return Ok(if self.s[start] == '-' { -(v as f64) } else { v as f64 });
        }
        while let Some(c) = self.cur() {
            let exp_sign = matches!(c, '-' | '+') && matches!(self.at(self.i - 1), Some('e' | 'E'));
            if is_digit(c) || matches!(c, '.' | 'e' | 'E') || exp_sign {
                self.i += 1;
            } else {
                break;
            }
        }
        let text: String = self.s[start..self.i].iter().collect();
        let text = text.strip_prefix('+').unwrap_or(&text);
        let ok = text.bytes().any(|b| b.is_ascii_digit());
        match text.parse::<f64>() {
            Ok(v) if ok => Ok(v),
            _ => {
                self.i = start;
                self.fail("bad number")
            }
        }
    }
}

/// Relaxed JSON (JSON5-like) to a value. Accepts unquoted keys, `'…'` and `` `…` `` strings,
/// trailing commas, `//` and `/* */` comments, hex numbers and leading junk before the first `{`
/// (e.g. `wavedrom = `).
pub fn parse_relaxed_json(text: &str) -> Result<JsonValue, WaveParseError> {
    let mut p = Parser { s: text.chars().collect(), i: 0, depth: 0, err: None };
    p.parse().map_err(|()| p.error())
}
