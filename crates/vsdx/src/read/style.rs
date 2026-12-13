//! Effective cell values: style sheet chains, the theme, colours and text formatting.

use super::Reader;
use super::geometry::function_args;
use crate::sheet::{RawCell, RawShape};
use diagcraft_formula::ThemeContext;
use diagcraft_model::{CellValue, Shape, text};

/// The style chain a cell is inherited through.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StyleKind {
    Line,
    Fill,
    Text,
}

/// Longest style chain followed (cyclic style sheets in hostile files).
const MAX_STYLE_CHAIN: usize = 32;

/// The format's built-in colour palette (indices 0..23); documents may extend it with `<Colors>`.
const PALETTE: [&str; 24] = [
    "#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff", "#800000", "#008000",
    "#000080", "#808000", "#800080", "#008080", "#c0c0c0", "#e6e6e6", "#cdcdcd", "#b3b3b3", "#9a9a9a", "#808080",
    "#666666", "#4d4d4d", "#333333", "#1a1a1a",
];

fn style_of(s: &RawShape, kind: StyleKind) -> i32 {
    match kind {
        StyleKind::Line => s.line_style,
        StyleKind::Fill => s.fill_style,
        StyleKind::Text => s.text_style,
    }
}

/// A cell of row 0 of a text section on one sheet.
#[derive(PartialEq)]
enum CharCell {
    Found(RawCell),
    Themed,
    Missing,
}

fn char_cell(sh: &RawShape, name: &str, section: &str, own: bool) -> CharCell {
    let Some(c) = sh.section(section).and_then(|sec| sec.row(0)).and_then(|r| r.cell(name)) else {
        return CharCell::Missing;
    };
    if c.is_themed() {
        return CharCell::Themed;
    }
    if c.v.is_empty() {
        return CharCell::Missing;
    }
    CharCell::Found(if own { c.clone() } else { RawCell { f: String::new(), ..c.clone() } })
}

/// The number of an optional cell, or `fallback`.
pub(super) fn num_of(c: Option<&RawCell>, fallback: f64) -> f64 {
    c.and_then(RawCell::number).unwrap_or(fallback)
}

impl Reader {
    /// The style sheets of the `kind` chain of `s`, nearest first.
    fn style_chain<'a>(&'a self, s: &RawShape, kind: StyleKind) -> Vec<&'a RawShape> {
        let mut out = Vec::new();
        let mut id = style_of(s, kind);
        for _ in 0..MAX_STYLE_CHAIN {
            if id < 0 {
                break;
            }
            let Some(st) = self.styles.get(&id) else { break };
            out.push(st);
            let next = style_of(st, kind);
            if next == id {
                break;
            }
            id = next;
        }
        out
    }

    /// The cell through the style chain, ignoring themed values.
    fn lookup_plain<'a>(&'a self, s: &'a RawShape, name: &str, kind: StyleKind) -> Option<&'a RawCell> {
        let usable = |c: &&RawCell| !c.is_themed() && !c.v.is_empty();
        if let Some(c) = s.cell(name).filter(usable) {
            return Some(c);
        }
        self.style_chain(s, kind).into_iter().find_map(|st| st.cell(name).filter(usable))
    }

    pub(super) fn theme_context(&self, s: &RawShape) -> ThemeContext {
        let mut tc = ThemeContext::default();
        let get = |name: &str, kind: StyleKind, out: &mut i32| {
            if let Some(v) = self.lookup_plain(s, name, kind).and_then(RawCell::number) {
                *out = v as i32;
            }
        };
        get("QuickStyleLineColor", StyleKind::Line, &mut tc.line_color);
        get("QuickStyleFillColor", StyleKind::Fill, &mut tc.fill_color);
        get("QuickStyleShadowColor", StyleKind::Fill, &mut tc.shadow_color);
        get("QuickStyleFontColor", StyleKind::Text, &mut tc.font_color);
        get("QuickStyleLineMatrix", StyleKind::Line, &mut tc.line_matrix);
        get("QuickStyleFillMatrix", StyleKind::Fill, &mut tc.fill_matrix);
        get("QuickStyleEffectsMatrix", StyleKind::Fill, &mut tc.effects_matrix);
        get("QuickStyleFontMatrix", StyleKind::Text, &mut tc.font_matrix);
        get("VariationColorIndex", StyleKind::Line, &mut tc.variation_color_index);
        get("VariationStyleIndex", StyleKind::Line, &mut tc.variation_style_index);
        if tc.variation_color_index >= 65534 {
            tc.variation_color_index = 0;
        }
        if tc.variation_style_index >= 65534 {
            tc.variation_style_index = 0;
        }
        let mut ty = 0;
        get("QuickStyleType", StyleKind::Line, &mut ty);
        tc.connector = self.connector_ctx.get() && ty != 2;
        tc
    }

    /// The theme's value of `name` for `s`, as a cell with the formula `THEMEVAL()`.
    fn themed(&self, s: &RawShape, name: &str) -> Option<RawCell> {
        if !self.theme.is_valid() {
            self.themed_fallback.set(true);
            return None;
        }
        let Some(v) = self.theme.value(name, &self.theme_context(s)) else {
            self.themed_fallback.set(true);
            return None;
        };
        let text = match v {
            CellValue::Number(n) => diagcraft_formula::format_number(n),
            other => other.to_text(),
        };
        Some(RawCell::new(text, "THEMEVAL()"))
    }

    /// The effective cell through the style chain; `Themed` values are resolved with the theme.
    /// Style formulas are not shape formulas: inherited cells lose theirs.
    pub(super) fn lookup(&self, s: &RawShape, name: &str, kind: StyleKind) -> Option<RawCell> {
        if let Some(c) = s.cell(name) {
            if c.is_themed() {
                return self.themed(s, name);
            }
            if !c.v.is_empty() {
                return Some(c.clone());
            }
        }
        for st in self.style_chain(s, kind) {
            let Some(c) = st.cell(name) else { continue };
            if c.is_themed() {
                if let Some(t) = self.themed(s, name) {
                    return Some(t);
                }
            } else if !c.v.is_empty() {
                return Some(RawCell { f: String::new(), ..c.clone() });
            }
        }
        None
    }

    /// Cell `name` of row 0 of the Character (or `section`) section, through the text style chain.
    pub(super) fn lookup_char(&self, s: &RawShape, name: &str, section: &str) -> Option<RawCell> {
        let mut found = char_cell(s, name, section, true);
        if found == CharCell::Missing {
            for st in self.style_chain(s, StyleKind::Text) {
                found = char_cell(st, name, section, false);
                if found != CharCell::Missing {
                    break;
                }
            }
        }
        match found {
            CharCell::Found(c) => Some(c),
            CharCell::Themed => {
                let prefix = if section == "Character" { "Char." } else { "Para." };
                self.themed(s, &format!("{prefix}{name}"))
            }
            CharCell::Missing => None,
        }
    }

    /// The number of the effective cell `name`, or `fallback`.
    pub(super) fn num(&self, s: &RawShape, name: &str, fallback: f64, kind: StyleKind) -> f64 {
        num_of(self.lookup(s, name, kind).as_ref(), fallback)
    }

    /// A colour cell as `#rrggbb`: literal, palette index (document colours first) or `RGB(r,g,b)`.
    pub(super) fn color(&self, c: Option<&RawCell>, fallback: &str) -> String {
        let Some(c) = c else { return fallback.to_owned() };
        let v = c.v.trim();
        if v.starts_with('#') && v.chars().count() == 7 {
            return v.to_lowercase();
        }
        if let Ok(ix) = v.parse::<i32>() {
            if let Some(col) = self.colors.get(&ix) {
                return col.clone();
            }
            if let Some(col) = usize::try_from(ix).ok().and_then(|i| PALETTE.get(i)) {
                return (*col).to_owned();
            }
        }
        if v.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("RGB(")) {
            let a = function_args(v);
            if let [r, g, b] = a.as_slice() {
                let ch = |x: f64| (x as i64).clamp(0, 255);
                return format!("#{:02x}{:02x}{:02x}", ch(*r), ch(*g), ch(*b));
            }
        }
        fallback.to_owned()
    }

    /// Text formatting cells of the model's `text` module: font family, paragraph alignment,
    /// spacing and bullets, vertical alignment and margins.
    pub(super) fn read_text_format(&self, shape: &mut Shape, eff: &RawShape) {
        // Char.Font: a font name (VSDX), or a FaceNames id in older files.
        if let Some(f) = self.lookup_char(eff, "Font", "Character") {
            let mut name = f.v.trim().to_owned();
            if let Ok(id) = name.parse::<i32>() {
                name = self.face_names.get(&id).cloned().unwrap_or_default();
            }
            if !name.is_empty() && !f.is_themed() {
                shape.set_value(text::CHAR_FONT, name);
            }
        }
        self.read_paragraph_format(shape, eff);
        // VerticalAlign and the margins: shape cells (kept raw when on the shape), else from the
        // text style.
        for name in [text::VERTICAL_ALIGN, text::LEFT_MARGIN, text::RIGHT_MARGIN, text::TOP_MARGIN, text::BOTTOM_MARGIN]
        {
            if shape.has_cell(name) || eff.cell(name).is_some() {
                continue;
            }
            if let Some(v) = self.lookup(eff, name, StyleKind::Text).and_then(|c| c.number()) {
                shape.set_value(name, v);
            }
        }
    }

    fn read_paragraph_format(&self, shape: &mut Shape, eff: &RawShape) {
        const PARA: &str = "Paragraph";
        if let Some(v) = self.lookup_char(eff, "HorzAlign", PARA).and_then(|c| c.number()) {
            let v = v as i32;
            if v != 1 && (0..=4).contains(&v) {
                shape.set_value(text::HORZ_ALIGN, v);
            }
        }
        if let Some(sp) = self.lookup_char(eff, "SpLine", PARA) {
            // Negative: a percentage of the font size (-1.2 = 120 % = single spacing); positive:
            // inches.
            let mut factor = 1.0;
            match sp.number() {
                Some(v) if v < 0.0 => factor = -v / 1.2,
                Some(v) if v > 0.0 && shape.char_size() > 0.0 => factor = v * 72.0 / (shape.char_size() * 1.2),
                _ => {}
            }
            factor = (factor * 1000.0).round() / 1000.0;
            if (factor - 1.0).abs() > 1e-6 && factor > 0.0 {
                shape.set_value(text::LINE_SPACING, factor);
            }
        }
        if let Some(v) = self.lookup_char(eff, "Bullet", PARA).and_then(|c| c.number()) {
            let v = v as i32;
            if v != 0 {
                shape.set_value(text::BULLET, v);
            }
        }
    }
}
