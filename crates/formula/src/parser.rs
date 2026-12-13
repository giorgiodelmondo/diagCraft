//! Tokenizer and recursive-descent parser for the Visio ShapeSheet formula language (universal
//! syntax: `.` decimal point, `,` list separator, as stored in VSDX F attributes).
//!
//! Ported from formula/Parser.h and formula/Parser.cpp.
//!
//! Precedence (low to high): comparison (`= <> < > <= >=`), `&` concatenation, `+ -`, `* /`, `^`,
//! unary `- +`. Binary operators are left associative (`2^3^2` = 64, like Excel) and unary minus
//! binds tighter than `^` (`-2^2` = 4).

use crate::value::{Dim, PI, Value};
use thiserror::Error;

/// The sheet a [`Ref`] points into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sheet {
    /// The shape owning the formula.
    #[default]
    Local,
    /// `Sheet.<id>!`: a shape by Visio id.
    Id,
    /// `Name!` or `'Name'!`: a shape by NameU.
    Name,
    /// `ThePage!`.
    Page,
    /// `TheDoc!`.
    Doc,
}

/// A cell reference, e.g. `Width`, `Geometry1.X2`, `User.Gain`, `Sheet.5!PinX`,
/// `ThePage!PageWidth`, `'My shape'!Width`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ref {
    pub sheet: Sheet,
    /// `Sheet::Id`: the Visio shape id (-1 otherwise).
    pub id: i32,
    /// `Sheet::Name`: shape NameU / Name.
    pub sheet_name: String,
    /// As written (canonicalised by the engine).
    pub cell: String,
}

impl Default for Ref {
    fn default() -> Self {
        Ref { sheet: Sheet::Local, id: -1, sheet_name: String::new(), cell: String::new() }
    }
}

/// Unary operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    Neg,
    Plus,
}

/// Binary operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

impl BinaryOp {
    /// The operator as written.
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Pow => "^",
            BinaryOp::Concat => "&",
            BinaryOp::Eq => "=",
            BinaryOp::Ne => "<>",
            BinaryOp::Lt => "<",
            BinaryOp::Gt => ">",
            BinaryOp::Le => "<=",
            BinaryOp::Ge => ">=",
        }
    }

    fn from_symbol(s: &str) -> Option<Self> {
        Some(match s {
            "+" => BinaryOp::Add,
            "-" => BinaryOp::Sub,
            "*" => BinaryOp::Mul,
            "/" => BinaryOp::Div,
            "^" => BinaryOp::Pow,
            "&" => BinaryOp::Concat,
            "=" => BinaryOp::Eq,
            "<>" => BinaryOp::Ne,
            "<" => BinaryOp::Lt,
            ">" => BinaryOp::Gt,
            "<=" => BinaryOp::Le,
            ">=" => BinaryOp::Ge,
            _ => return None,
        })
    }

    pub fn is_comparison(self) -> bool {
        matches!(self, BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge)
    }
}

/// An expression tree node.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Literal(Value),
    Reference(Ref),
    Unary(UnaryOp, Box<Node>),
    Binary(BinaryOp, Box<Node>, Box<Node>),
    /// A function call: upper-case name and arguments (omitted arguments are literal 0).
    Call(String, Vec<Node>),
}

/// A parse failure.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{message} (at {pos})")]
pub struct ParseError {
    pub message: String,
    /// Character offset in the formula (after the optional leading `=`).
    pub pos: usize,
}

/// Length/angle units: factor to mm, degrees, or a scalar factor (`%`).
const UNITS: &[(&str, Dim, f64)] = &[
    ("in", Dim::Length, 25.4),
    ("in.", Dim::Length, 25.4),
    ("inch", Dim::Length, 25.4),
    ("inches", Dim::Length, 25.4),
    ("in_f", Dim::Length, 25.4),
    ("\"", Dim::Length, 25.4),
    ("dl", Dim::Length, 25.4),
    ("dp", Dim::Length, 25.4),
    ("ft", Dim::Length, 304.8),
    ("ft.", Dim::Length, 304.8),
    ("feet", Dim::Length, 304.8),
    ("'", Dim::Length, 304.8),
    ("yd", Dim::Length, 914.4),
    ("yd.", Dim::Length, 914.4),
    ("mi", Dim::Length, 1_609_344.0),
    ("mm", Dim::Length, 1.0),
    ("cm", Dim::Length, 10.0),
    ("m", Dim::Length, 1000.0),
    ("km", Dim::Length, 1.0e6),
    ("pt", Dim::Length, 25.4 / 72.0),
    ("pt.", Dim::Length, 25.4 / 72.0),
    ("p", Dim::Length, 25.4 / 6.0),
    ("pc", Dim::Length, 25.4 / 6.0),
    ("dt", Dim::Length, 25.4 / 72.0),
    ("deg", Dim::Angle, 1.0),
    ("deg.", Dim::Angle, 1.0),
    ("da", Dim::Angle, 1.0),
    ("\u{b0}", Dim::Angle, 1.0),
    ("rad", Dim::Angle, 180.0 / PI),
    ("%", Dim::Scalar, 0.01),
];

/// Factor of a unit (case-insensitive) to mm / degrees, or a scalar factor (`%`).
pub fn unit_factor(unit: &str) -> Option<(Dim, f64)> {
    UNITS.iter().find(|(name, _, _)| name.to_lowercase() == unit.to_lowercase()).map(|&(_, dim, f)| (dim, f))
}

/// True for formula texts that mean "no formula": empty, `Inh`, `No Formula`.
pub fn is_literal_formula(text: &str) -> bool {
    let t = text.trim();
    t.is_empty() || t.eq_ignore_ascii_case("Inh") || t.eq_ignore_ascii_case("No Formula")
}

/// All references in an expression tree, in source order (duplicates included).
pub fn collect_refs(node: &Node, out: &mut Vec<Ref>) {
    match node {
        Node::Reference(r) => out.push(r.clone()),
        Node::Literal(_) => {}
        Node::Unary(_, a) => collect_refs(a, out),
        Node::Binary(_, a, b) => {
            collect_refs(a, out);
            collect_refs(b, out);
        }
        Node::Call(_, args) => {
            for a in args {
                collect_refs(a, out);
            }
        }
    }
}

/// Parses a formula (an optional leading `=` is ignored).
pub fn parse(text: &str) -> Result<Node, ParseError> {
    let s = text.trim();
    let s = s.strip_prefix('=').unwrap_or(s);
    Parser::new(s).run()
}

// --- lexer -------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TokenType {
    #[default]
    End,
    Number,
    String,
    Ident,
    Sheet,
    Op,
    LParen,
    RParen,
    Comma,
    Bad,
}

#[derive(Clone, Debug, Default)]
struct Token {
    ty: TokenType,
    /// Ident/Sheet name, Op symbol, String contents.
    text: String,
    number: Value,
    pos: usize,
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '.'
}

struct Lexer {
    s: Vec<char>,
    i: usize,
}

impl Lexer {
    fn new(s: &str) -> Self {
        Lexer { s: s.chars().collect(), i: 0 }
    }

    fn at(&self, i: usize) -> Option<char> {
        self.s.get(i).copied()
    }

    fn slice(&self, from: usize, to: usize) -> String {
        self.s[from..to].iter().collect()
    }

    fn next(&mut self) -> Token {
        while self.at(self.i).is_some_and(char::is_whitespace) {
            self.i += 1;
        }
        let mut t = Token { pos: self.i, ..Token::default() };
        let Some(c) = self.at(self.i) else { return t };
        if c.is_ascii_digit() || (c == '.' && self.at(self.i + 1).is_some_and(|d| d.is_ascii_digit())) {
            return self.number(t);
        }
        if c == '"' {
            return self.string(t);
        }
        if c == '\'' {
            return self.quoted_sheet(t);
        }
        if is_ident_start(c) {
            return self.ident(t);
        }
        self.i += 1;
        match c {
            '(' => t.ty = TokenType::LParen,
            ')' => t.ty = TokenType::RParen,
            ',' => t.ty = TokenType::Comma,
            '+' | '-' | '*' | '/' | '^' | '&' | '=' => {
                t.ty = TokenType::Op;
                t.text = c.to_string();
            }
            '<' => {
                t.ty = TokenType::Op;
                t.text = match self.at(self.i) {
                    Some(n @ ('>' | '=')) => {
                        self.i += 1;
                        format!("<{n}")
                    }
                    _ => "<".to_owned(),
                };
            }
            '>' => {
                t.ty = TokenType::Op;
                t.text = if self.at(self.i) == Some('=') {
                    self.i += 1;
                    ">=".to_owned()
                } else {
                    ">".to_owned()
                };
            }
            _ => {
                t.ty = TokenType::Bad;
                t.text = c.to_string();
            }
        }
        t
    }

    fn skip_digits(&self, mut j: usize) -> usize {
        while self.at(j).is_some_and(|d| d.is_ascii_digit()) {
            j += 1;
        }
        j
    }

    fn number(&mut self, mut t: Token) -> Token {
        let start = self.i;
        self.i = self.skip_digits(self.i);
        if self.at(self.i) == Some('.') {
            self.i = self.skip_digits(self.i + 1);
        }
        if matches!(self.at(self.i), Some('e' | 'E')) {
            let mut j = self.i + 1;
            if matches!(self.at(j), Some('+' | '-')) {
                j += 1;
            }
            if self.at(j).is_some_and(|d| d.is_ascii_digit()) {
                self.i = self.skip_digits(j);
            }
        }
        let v: f64 = self.slice(start, self.i).parse().unwrap_or(0.0);
        t.ty = TokenType::Number;
        t.number = Value::scalar(v);
        // optional unit suffix
        let mut j = self.i;
        while self.at(j) == Some(' ') {
            j += 1;
        }
        let mut k = j;
        if matches!(self.at(k), Some('%' | '"' | '\'' | '\u{b0}')) {
            k += 1;
        } else {
            while self.at(k).is_some_and(|c| c.is_alphabetic() || c == '_') {
                k += 1;
            }
            if k > j && self.at(k) == Some('.') && !self.at(k + 1).is_some_and(char::is_alphanumeric) {
                k += 1; // "in." style abbreviation
            }
        }
        if k > j {
            // a quote right after a number is a unit only when it does not start a sheet name
            let quote = self.at(j) == Some('\'');
            if !quote && let Some((dim, factor)) = unit_factor(&self.slice(j, k)) {
                self.i = k;
                t.number = match dim {
                    Dim::Length => Value::length_mm(v * factor),
                    Dim::Angle => Value::angle_deg(v * factor),
                    _ => Value::scalar(v * factor),
                };
            }
        }
        t
    }

    fn string(&mut self, mut t: Token) -> Token {
        self.i += 1;
        let mut out = String::new();
        while let Some(c) = self.at(self.i) {
            self.i += 1;
            if c == '"' {
                if self.at(self.i) == Some('"') {
                    out.push(c);
                    self.i += 1;
                    continue;
                }
                t.ty = TokenType::String;
                t.text = out;
                return t;
            }
            out.push(c);
        }
        t.ty = TokenType::Bad;
        t.text = "unterminated string".to_owned();
        t
    }

    fn quoted_sheet(&mut self, mut t: Token) -> Token {
        self.i += 1;
        let mut out = String::new();
        while let Some(c) = self.at(self.i).filter(|&c| c != '\'') {
            out.push(c);
            self.i += 1;
        }
        if self.at(self.i) == Some('\'') && self.at(self.i + 1) == Some('!') {
            self.i += 2;
            t.ty = TokenType::Sheet;
            t.text = out;
            return t;
        }
        t.ty = TokenType::Bad;
        t.text = "bad quoted sheet name".to_owned();
        t
    }

    fn ident(&mut self, mut t: Token) -> Token {
        let start = self.i;
        while self.at(self.i).is_some_and(is_ident_char) {
            self.i += 1;
        }
        // Pages[Name]!  style sheet references
        if self.at(self.i) == Some('[') {
            while self.at(self.i).is_some_and(|c| c != ']') {
                self.i += 1;
            }
            if self.i < self.s.len() {
                self.i += 1;
            }
        }
        t.text = self.slice(start, self.i);
        if self.at(self.i) == Some('!') {
            self.i += 1;
            t.ty = TokenType::Sheet;
        } else {
            t.ty = TokenType::Ident;
        }
        t
    }
}

// --- parser ------------------------------------------------------------------------------------

struct Parser {
    lex: Lexer,
    tok: Token,
    error: Option<ParseError>,
}

fn literal(v: Value) -> Node {
    Node::Literal(v)
}

fn zero() -> Node {
    literal(Value::scalar(0.0))
}

impl Parser {
    fn new(s: &str) -> Self {
        let mut lex = Lexer::new(s);
        let tok = lex.next();
        Parser { lex, tok, error: None }
    }

    fn run(mut self) -> Result<Node, ParseError> {
        let root = self.expression();
        if self.error.is_none() && self.tok.ty != TokenType::End {
            self.fail("unexpected input");
        }
        match self.error {
            Some(e) => Err(e),
            None => Ok(root),
        }
    }

    fn advance(&mut self) {
        self.tok = self.lex.next();
    }

    fn fail(&mut self, msg: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some(ParseError { message: msg.into(), pos: self.tok.pos });
        }
    }

    fn ok(&self) -> bool {
        self.error.is_none()
    }

    fn is_op(&self, op: &str) -> bool {
        self.tok.ty == TokenType::Op && self.tok.text == op
    }

    /// The current token as one of `ops`, if it is.
    fn op_of(&self, ops: &[BinaryOp]) -> Option<BinaryOp> {
        if !self.ok() || self.tok.ty != TokenType::Op {
            return None;
        }
        BinaryOp::from_symbol(&self.tok.text).filter(|op| ops.contains(op))
    }

    fn expression(&mut self) -> Node {
        self.comparison()
    }

    /// One left-associative precedence level: `next (op next)*`.
    fn level(&mut self, ops: &[BinaryOp], next: fn(&mut Self) -> Node) -> Node {
        let mut left = next(self);
        while let Some(op) = self.op_of(ops) {
            self.advance();
            let right = next(self);
            left = Node::Binary(op, Box::new(left), Box::new(right));
        }
        left
    }

    fn comparison(&mut self) -> Node {
        use BinaryOp::{Eq, Ge, Gt, Le, Lt, Ne};
        self.level(&[Eq, Ne, Lt, Gt, Le, Ge], Self::concat)
    }

    fn concat(&mut self) -> Node {
        self.level(&[BinaryOp::Concat], Self::additive)
    }

    fn additive(&mut self) -> Node {
        self.level(&[BinaryOp::Add, BinaryOp::Sub], Self::term)
    }

    fn term(&mut self) -> Node {
        self.level(&[BinaryOp::Mul, BinaryOp::Div], Self::power)
    }

    fn power(&mut self) -> Node {
        self.level(&[BinaryOp::Pow], Self::unary)
    }

    fn unary(&mut self) -> Node {
        if self.is_op("-") || self.is_op("+") {
            let op = if self.is_op("-") { UnaryOp::Neg } else { UnaryOp::Plus };
            self.advance();
            return Node::Unary(op, Box::new(self.unary()));
        }
        self.primary()
    }

    fn primary(&mut self) -> Node {
        match self.tok.ty {
            TokenType::Number => {
                let v = std::mem::take(&mut self.tok.number);
                self.advance();
                literal(v)
            }
            TokenType::String => {
                let s = std::mem::take(&mut self.tok.text);
                self.advance();
                literal(Value::string(s))
            }
            TokenType::LParen => {
                self.advance();
                let e = self.expression();
                if self.tok.ty != TokenType::RParen {
                    self.fail("')' expected");
                    return zero();
                }
                self.advance();
                e
            }
            TokenType::Sheet => self.sheet_reference(),
            TokenType::Ident => self.ident_or_call(),
            TokenType::Bad => {
                let msg = format!("unexpected '{}'", self.tok.text);
                self.fail(msg);
                zero()
            }
            TokenType::End => {
                self.fail("unexpected end of formula");
                zero()
            }
            _ => {
                self.fail("unexpected token");
                zero()
            }
        }
    }

    fn sheet_reference(&mut self) -> Node {
        let mut r = Ref::default();
        let s = std::mem::take(&mut self.tok.text);
        if s.eq_ignore_ascii_case("ThePage") {
            r.sheet = Sheet::Page;
        } else if s.eq_ignore_ascii_case("TheDoc") {
            r.sheet = Sheet::Doc;
        } else if s.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("Sheet.")) {
            match s[6..].parse::<i32>() {
                Ok(id) => {
                    r.sheet = Sheet::Id;
                    r.id = id;
                }
                Err(_) => {
                    r.sheet = Sheet::Name;
                    r.sheet_name = s;
                }
            }
        } else {
            r.sheet = Sheet::Name;
            r.sheet_name = s;
        }
        self.advance();
        if self.tok.ty != TokenType::Ident {
            self.fail("cell name expected after '!'");
            return zero();
        }
        r.cell = std::mem::take(&mut self.tok.text);
        self.advance();
        Node::Reference(r)
    }

    fn ident_or_call(&mut self) -> Node {
        let id = std::mem::take(&mut self.tok.text);
        self.advance();
        if self.tok.ty == TokenType::LParen {
            self.advance();
            let mut args = Vec::new();
            if self.tok.ty != TokenType::RParen {
                while self.ok() {
                    if matches!(self.tok.ty, TokenType::Comma | TokenType::RParen) {
                        args.push(zero()); // omitted argument
                    } else {
                        args.push(self.expression());
                    }
                    if self.tok.ty == TokenType::Comma {
                        self.advance();
                        continue;
                    }
                    break;
                }
            }
            if self.tok.ty != TokenType::RParen {
                self.fail(format!("')' expected after arguments of {id}"));
                return zero();
            }
            self.advance();
            return Node::Call(id.to_uppercase(), args);
        }
        if id.eq_ignore_ascii_case("TRUE") {
            return literal(Value::boolean(true));
        }
        if id.eq_ignore_ascii_case("FALSE") {
            return literal(Value::boolean(false));
        }
        Node::Reference(Ref { cell: id, ..Ref::default() })
    }
}
