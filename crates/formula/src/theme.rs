//! Visio themes (DrawingML theme part + Visio 2013 extensions): colour scheme, variation colour
//! and style schemes, fill/line/font style matrices (shape and connector variants), font scheme.
//! Used to resolve "Themed" stylesheet values and THEMEVAL().
//!
//! Ported from formula/Theme.h and formula/Theme.cpp. XML is read with `quick-xml` into a small
//! element tree (local names only), like the C++ `XNode` tree built from QXmlStreamReader.

use crate::color::{from_hsl, from_rgb_f, gray, hsl, named};
use crate::value::color_name;
use diagcraft_model::{CellValue, Color};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::collections::HashMap;
use thiserror::Error;

/// The theme-related cells of a shape (effective values after style inheritance).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeContext {
    /// QuickStyleLineColor.
    pub line_color: i32,
    /// QuickStyleFillColor.
    pub fill_color: i32,
    /// QuickStyleShadowColor.
    pub shadow_color: i32,
    /// QuickStyleFontColor.
    pub font_color: i32,
    /// QuickStyleLineMatrix.
    pub line_matrix: i32,
    /// QuickStyleFillMatrix.
    pub fill_matrix: i32,
    /// QuickStyleEffectsMatrix.
    pub effects_matrix: i32,
    /// QuickStyleFontMatrix.
    pub font_matrix: i32,
    /// 65534/65535 (follow page) map to 0.
    pub variation_color_index: i32,
    pub variation_style_index: i32,
    /// Use the connector style matrices (1-D shapes).
    pub connector: bool,
}

impl Default for ThemeContext {
    fn default() -> Self {
        ThemeContext {
            line_color: 100,
            fill_color: 100,
            shadow_color: 100,
            font_color: 100,
            line_matrix: 100,
            fill_matrix: 100,
            effects_matrix: 100,
            font_matrix: 100,
            variation_color_index: 0,
            variation_style_index: 0,
            connector: false,
        }
    }
}

/// A colour reference: scheme colour name (`accent1`, `phClr`, ...) or an explicit sRGB value,
/// followed by DrawingML transforms (shade, tint, lumMod, lumOff, satMod, ...).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColorRef {
    pub scheme: String,
    pub rgb: Option<Color>,
    /// Transform name and value / 100000.
    pub mods: Vec<(String, f64)>,
}

impl ColorRef {
    pub fn valid(&self) -> bool {
        !self.scheme.is_empty() || self.rgb.is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FillStyle {
    pub none: bool,
    /// Solid fill colour, or the first gradient stop.
    pub color: ColorRef,
    pub gradient: bool,
    /// Visio fill pattern from the vt:fillStyles extension.
    pub pattern: i32,
}

impl Default for FillStyle {
    fn default() -> Self {
        FillStyle { none: false, color: ColorRef::default(), gradient: false, pattern: 1 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineStyle {
    pub none: bool,
    pub width_emu: f64,
    pub color: ColorRef,
    /// Visio pattern (prstDash / vt:lineEx).
    pub pattern: i32,
    /// Visio LineCap: 0 round, 1 square, 2 flat.
    pub cap: i32,
    pub begin_arrow: i32,
    pub end_arrow: i32,
    pub begin_arrow_size: i32,
    pub end_arrow_size: i32,
    pub rounding_emu: f64,
}

impl Default for LineStyle {
    fn default() -> Self {
        LineStyle {
            none: false,
            width_emu: 9525.0,
            color: ColorRef::default(),
            pattern: 1,
            cap: 0,
            begin_arrow: 0,
            end_arrow: 0,
            begin_arrow_size: 2,
            end_arrow_size: 2,
            rounding_emu: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontStyle {
    pub color: ColorRef,
    pub style: i32,
}

/// fmtScheme or the Visio fmtConnectorScheme.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleSet {
    pub fills: Vec<FillStyle>,
    pub lines: Vec<LineStyle>,
    pub fonts: Vec<FontStyle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariationStyle {
    pub fill_idx: i32,
    pub line_idx: i32,
    pub effect_idx: i32,
    pub font_idx: i32,
}

impl Default for VariationStyle {
    fn default() -> Self {
        VariationStyle { fill_idx: 1, line_idx: 1, effect_idx: 1, font_idx: 1 }
    }
}

/// Why a theme part could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ThemeError {
    #[error("not a DrawingML theme")]
    NotATheme,
    #[error("theme without themeElements")]
    NoElements,
    #[error("theme without colour scheme")]
    NoColors,
    #[error("XML error: {0}")]
    Xml(String),
}

/// A Visio theme. The fields are the parsed data; build one with [`Theme::parse`] or fill the
/// fields directly. A theme is valid when it has scheme colours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    pub name: String,
    /// Scheme colours by name (`dk1`, `lt1`, `accent1`..`accent6`, `hlink`, `folHlink`, `bkgnd`).
    pub colors: HashMap<String, Color>,
    /// Variation colour schemes, each `varColor1..7` (`None` when unresolvable).
    pub variation_colors: Vec<Vec<Option<Color>>>,
    /// Variation style schemes, each up to 4 `varStyle` entries.
    pub variation_styles: Vec<Vec<VariationStyle>>,
    pub shape: StyleSet,
    pub connector: StyleSet,
    pub minor_font: String,
    pub major_font: String,
}

// --- minimal element tree ----------------------------------------------------------------------

#[derive(Default)]
struct XNode {
    name: String,
    attrs: HashMap<String, String>,
    children: Vec<XNode>,
}

impl XNode {
    fn child(&self, n: &str) -> Option<&XNode> {
        self.children.iter().find(|c| c.name == n)
    }

    fn all<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a XNode> + 'a {
        self.children.iter().filter(move |c| c.name == n)
    }

    /// First descendant with the given name (depth-first).
    fn find(&self, n: &str) -> Option<&XNode> {
        for c in &self.children {
            if c.name == n {
                return Some(c);
            }
            if let Some(d) = c.find(n) {
                return Some(d);
            }
        }
        None
    }

    fn attr(&self, n: &str) -> Option<&str> {
        self.attrs.get(n).map(String::as_str)
    }

    fn num(&self, n: &str, fallback: f64) -> f64 {
        self.attr(n).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(fallback)
    }

    fn int(&self, n: &str, fallback: i32) -> i32 {
        self.num(n, f64::from(fallback)) as i32
    }
}

fn start_node(e: &BytesStart<'_>) -> Result<XNode, ThemeError> {
    let mut node = XNode { name: String::from_utf8_lossy(e.local_name().as_ref()).into_owned(), ..XNode::default() };
    for a in e.attributes() {
        let a = a.map_err(|e| ThemeError::Xml(e.to_string()))?;
        let key = String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned();
        let value = a.normalized_value(XmlVersion::Implicit1_0).map_err(|e| ThemeError::Xml(e.to_string()))?;
        node.attrs.insert(key, value.into_owned());
    }
    Ok(node)
}

/// Reads the whole document into a tree; returns the root element.
fn read_tree(xml: &[u8]) -> Result<XNode, ThemeError> {
    let mut reader = Reader::from_reader(xml);
    let mut stack: Vec<XNode> = Vec::new();
    loop {
        let event = reader.read_event().map_err(|e| ThemeError::Xml(e.to_string()))?;
        match event {
            Event::Start(e) => {
                let node = start_node(&e)?;
                if stack.is_empty() && node.name != "theme" {
                    return Err(ThemeError::NotATheme);
                }
                stack.push(node);
            }
            Event::Empty(e) => {
                let node = start_node(&e)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None if node.name == "theme" => return Ok(node),
                    None => return Err(ThemeError::NotATheme),
                }
            }
            Event::End(_) => {
                let Some(node) = stack.pop() else { return Err(ThemeError::Xml("unbalanced end tag".into())) };
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => return Ok(node),
                }
            }
            Event::Eof => {
                return Err(if stack.is_empty() {
                    ThemeError::NotATheme
                } else {
                    ThemeError::Xml("unexpected end of document".into())
                });
            }
            _ => {}
        }
    }
}

// --- parsing -----------------------------------------------------------------------------------

fn is_color_element(n: &str) -> bool {
    matches!(n, "srgbClr" | "schemeClr" | "sysClr" | "scrgbClr" | "prstClr" | "hslClr")
}

fn hex_color(hex: &str) -> Option<Color> {
    Color::parse(&format!("#{hex}"))
}

fn parse_color(parent: Option<&XNode>) -> ColorRef {
    let mut r = ColorRef::default();
    let Some(c) = parent.and_then(|p| p.children.iter().find(|ch| is_color_element(&ch.name))) else { return r };
    match c.name.as_str() {
        "srgbClr" => r.rgb = hex_color(c.attr("val").unwrap_or_default()),
        "schemeClr" => r.scheme = c.attr("val").unwrap_or_default().to_owned(),
        "sysClr" => r.rgb = hex_color(c.attr("lastClr").unwrap_or("000000")),
        "scrgbClr" => {
            let ch = |n: &str| (c.num(n, 0.0) / 100_000.0).clamp(0.0, 1.0);
            r.rgb = Some(from_rgb_f(ch("r"), ch("g"), ch("b")));
        }
        "prstClr" => r.rgb = named(c.attr("val").unwrap_or_default()),
        _ => {}
    }
    for m in &c.children {
        r.mods.push((m.name.clone(), m.num("val", 0.0) / 100_000.0));
    }
    r
}

fn dash_pattern(d: &str) -> i32 {
    match d {
        "dash" | "sysDash" => 2,
        "dot" | "sysDot" => 3,
        "dashDot" | "sysDashDot" => 4,
        "lgDash" => 9,
        "lgDashDot" => 5,
        "lgDashDotDot" | "sysDashDotDot" => 6,
        _ => 1, // solid, empty, unknown
    }
}

fn parse_fill(n: &XNode) -> FillStyle {
    let mut f = FillStyle::default();
    match n.name.as_str() {
        "noFill" => f.none = true,
        "solidFill" => f.color = parse_color(Some(n)),
        "gradFill" => {
            f.gradient = true;
            if let Some(gs) = n.find("gs") {
                f.color = parse_color(Some(gs));
            }
        }
        "pattFill" => f.color = parse_color(n.child("fgClr")),
        _ => f.color.scheme = "phClr".to_owned(),
    }
    f
}

fn parse_line(n: &XNode) -> LineStyle {
    let mut l = LineStyle { width_emu: n.num("w", 9525.0), ..LineStyle::default() };
    l.cap = match n.attr("cap") {
        Some("sq") => 1,
        Some("flat") => 2,
        _ => 0,
    };
    if n.child("noFill").is_some() {
        l.none = true;
    }
    if let Some(sf) = n.child("solidFill") {
        l.color = parse_color(Some(sf));
    }
    if let Some(gs) = n.child("gradFill").and_then(|gf| gf.find("gs")) {
        l.color = parse_color(Some(gs));
    }
    if let Some(d) = n.child("prstDash") {
        l.pattern = dash_pattern(d.attr("val").unwrap_or_default());
    }
    l
}

fn parse_style_set(scheme: &XNode, set: &mut StyleSet) {
    if let Some(fl) = scheme.child("fillStyleLst") {
        set.fills.extend(fl.children.iter().map(parse_fill));
    }
    if let Some(ll) = scheme.child("lnStyleLst") {
        set.lines.extend(ll.all("ln").map(parse_line));
    }
}

/// The Visio line extensions have one more entry than lnStyleLst: entry k belongs to style matrix
/// k (entry 0 = matrix 0, "no style"), i.e. to lnStyleLst[k - 1].
fn apply_line_ex(group: Option<&XNode>, lines: &mut Vec<LineStyle>) {
    let Some(group) = group else { return };
    let all: Vec<&XNode> = group.all("lineStyle").collect();
    let offset = usize::from(all.len() > lines.len());
    for (k, style) in all.iter().enumerate().skip(offset) {
        let i = k - offset;
        if i >= lines.len() {
            lines.push(LineStyle::default());
        }
        if let Some(ex) = style.child("lineEx") {
            let l = &mut lines[i];
            l.pattern = ex.int("pattern", l.pattern);
            l.rounding_emu = ex.num("rndg", 0.0);
            l.begin_arrow = ex.int("start", 0);
            l.end_arrow = ex.int("end", 0);
            l.begin_arrow_size = ex.int("startSize", 2);
            l.end_arrow_size = ex.int("endSize", 2);
        }
    }
}

fn parse_fonts(group: Option<&XNode>, fonts: &mut Vec<FontStyle>) {
    let Some(group) = group else { return };
    for fp in group.all("fontProps") {
        fonts.push(FontStyle { style: fp.int("style", 0), color: parse_color(fp.child("color")) });
    }
}

/// sRGB to linear light.
fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear light to sRGB.
fn to_srgb(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

impl Theme {
    /// Parses a DrawingML theme part (theme1.xml).
    pub fn parse(xml: &[u8]) -> Result<Theme, ThemeError> {
        let root = read_tree(xml)?;
        let mut out = Theme { name: root.attr("name").unwrap_or_default().to_owned(), ..Theme::default() };
        let elements = root.child("themeElements").ok_or(ThemeError::NoElements)?;
        if let Some(cs) = elements.child("clrScheme") {
            out.parse_color_scheme(cs);
        }
        if let Some(fs) = elements.child("fontScheme") {
            let typeface = |n: &str| {
                fs.child(n).and_then(|f| f.child("latin")).and_then(|l| l.attr("typeface")).map(str::to_owned)
            };
            if let Some(f) = typeface("minorFont") {
                out.minor_font = f;
            }
            if let Some(f) = typeface("majorFont") {
                out.major_font = f;
            }
        }
        if let Some(fmt) = elements.child("fmtScheme") {
            parse_style_set(fmt, &mut out.shape);
        }
        if let Some(ext) = elements.child("extLst") {
            out.parse_extensions(ext);
        }
        if !out.is_valid() {
            return Err(ThemeError::NoColors);
        }
        Ok(out)
    }

    fn parse_color_scheme(&mut self, cs: &XNode) {
        for c in cs.children.iter().filter(|c| c.name != "extLst") {
            if let Some(rgb) = parse_color(Some(c)).rgb {
                self.colors.insert(c.name.clone(), rgb);
            }
        }
        if let Some(rgb) = parse_color(cs.find("bkgnd")).rgb {
            self.colors.insert("bkgnd".to_owned(), rgb);
        }
        if let Some(vl) = cs.find("variationClrSchemeLst") {
            for v in vl.all("variationClrScheme") {
                let colors = (1..=7)
                    .map(|i| {
                        let r = parse_color(v.child(&format!("varColor{i}")));
                        r.rgb.or_else(|| self.colors.get(&r.scheme).copied())
                    })
                    .collect();
                self.variation_colors.push(colors);
            }
        }
    }

    fn parse_extensions(&mut self, ext: &XNode) {
        if let Some(cs) = ext.find("fmtConnectorScheme") {
            parse_style_set(cs, &mut self.connector);
        }
        if let Some(fp) = ext.find("fillStyles") {
            for (i, p) in fp.all("fillProps").enumerate() {
                if let Some(f) = self.shape.fills.get_mut(i) {
                    f.pattern = p.int("pattern", 1);
                }
            }
        }
        if let Some(ls) = ext.find("lineStyles") {
            apply_line_ex(ls.child("fmtSchemeLineStyles"), &mut self.shape.lines);
            apply_line_ex(ls.child("fmtConnectorSchemeLineStyles"), &mut self.connector.lines);
        }
        if let Some(fg) = ext.find("fontStylesGroup") {
            parse_fonts(fg.child("fontStyles"), &mut self.shape.fonts);
            parse_fonts(fg.child("connectorFontStyles"), &mut self.connector.fonts);
        }
        if let Some(vs) = ext.find("variationStyleSchemeLst") {
            for s in vs.all("variationStyleScheme") {
                let styles = s
                    .all("varStyle")
                    .map(|v| VariationStyle {
                        fill_idx: v.int("fillIdx", 1),
                        line_idx: v.int("lineIdx", 1),
                        effect_idx: v.int("effectIdx", 1),
                        font_idx: v.int("fontIdx", 1),
                    })
                    .collect();
                self.variation_styles.push(styles);
            }
        }
    }

    /// Whether the theme has a colour scheme.
    pub fn is_valid(&self) -> bool {
        !self.colors.is_empty()
    }

    /// Scheme colour: dk1 lt1 dk2 lt2 accent1..6 hlink folHlink bkgnd; tx1/bg1/tx2/bg2 aliases.
    pub fn scheme_color(&self, name: &str) -> Option<Color> {
        let name = match name {
            "tx1" => "dk1",
            "bg1" => "lt1",
            "tx2" => "dk2",
            "bg2" => "lt2",
            n => n,
        };
        self.colors.get(name).copied()
    }

    /// QuickStyle colour index (0 dk1, 1 lt1, 2..7 accent1..6, 8 dk2, 9 lt2, 100..106 variation
    /// colours 1..7); anything else is accent1.
    pub fn quick_style_color(&self, index: i32, ctx: &ThemeContext) -> Option<Color> {
        const BASIC: [&str; 10] =
            ["dk1", "lt1", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "dk2", "lt2"];
        if (100..=106).contains(&index) {
            let k = (index - 100) as usize;
            if !self.variation_colors.is_empty() {
                let s = ctx.variation_color_index.clamp(0, self.variation_colors.len() as i32 - 1) as usize;
                if let Some(c) = self.variation_colors[s].get(k).copied().flatten() {
                    return Some(c);
                }
            }
            return if k < 6 { self.scheme_color(&format!("accent{}", k + 1)) } else { self.scheme_color("dk2") };
        }
        match usize::try_from(index).ok().and_then(|i| BASIC.get(i)) {
            Some(name) => self.scheme_color(name),
            None => self.scheme_color("accent1"),
        }
    }

    /// Resolves a colour reference; `phClr` (and a missing colour) take `placeholder`.
    pub fn resolve(&self, r: &ColorRef, placeholder: Option<Color>) -> Option<Color> {
        let mut base = r.rgb;
        if !r.scheme.is_empty() {
            base = if r.scheme == "phClr" { placeholder } else { self.scheme_color(&r.scheme) };
        }
        let base = base.or(placeholder)?;
        Some(Self::apply_mods(base, &r.mods))
    }

    /// DrawingML colour transforms (shade/tint operate in linear RGB like Office).
    pub fn apply_mods(mut c: Color, mods: &[(String, f64)]) -> Color {
        for (name, v) in mods {
            let v = *v;
            match name.as_str() {
                "shade" | "tint" => {
                    let ch = |x: u8| {
                        let lin = to_linear(f64::from(x) / 255.0);
                        let lin = if name == "shade" { lin * v } else { lin * v + (1.0 - v) };
                        (to_srgb(lin) * 255.0).round() as u8
                    };
                    c = Color::rgb(ch(c.r), ch(c.g), ch(c.b));
                }
                "lumMod" | "lumOff" | "satMod" | "satOff" | "hueOff" | "hueMod" => {
                    let (h, s, l) = hsl(c);
                    let (mut h, mut s, mut l) = (if h < 0.0 { 0.0 } else { h }, s, l);
                    match name.as_str() {
                        "lumMod" => l *= v,
                        "lumOff" => l += v,
                        "satMod" => s *= v,
                        "satOff" => s += v,
                        "hueMod" => h = (h * v) % 1.0,
                        _ => h = (h + v * 100_000.0 / 21_600_000.0) % 1.0,
                    }
                    c = from_hsl(h.clamp(0.0, 1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
                }
                "comp" => c = Color::rgb(255 - c.r, 255 - c.g, 255 - c.b),
                "gray" => {
                    let g = gray(c);
                    c = Color::rgb(g, g, g);
                }
                _ => {} // alpha and the remaining transforms do not change the opaque colour
            }
        }
        c
    }

    fn style_index(&self, matrix: i32, field: fn(&VariationStyle) -> i32, ctx: &ThemeContext) -> i32 {
        if (100..=103).contains(&matrix) {
            let k = (matrix - 100) as usize;
            if !self.variation_styles.is_empty() {
                let s = ctx.variation_style_index.clamp(0, self.variation_styles.len() as i32 - 1) as usize;
                if let Some(v) = self.variation_styles[s].get(k) {
                    return field(v);
                }
            }
            return k as i32 + 1;
        }
        matrix
    }

    fn set(&self, ctx: &ThemeContext, has: fn(&StyleSet) -> bool) -> &StyleSet {
        if ctx.connector && has(&self.connector) { &self.connector } else { &self.shape }
    }

    pub fn fill_style(&self, ctx: &ThemeContext) -> Option<&FillStyle> {
        let set = self.set(ctx, |s| !s.fills.is_empty());
        pick(&set.fills, self.style_index(ctx.fill_matrix, |v| v.fill_idx, ctx))
    }

    pub fn line_style(&self, ctx: &ThemeContext) -> Option<&LineStyle> {
        let set = self.set(ctx, |s| !s.lines.is_empty());
        pick(&set.lines, self.style_index(ctx.line_matrix, |v| v.line_idx, ctx))
    }

    pub fn font_style(&self, ctx: &ThemeContext) -> Option<&FontStyle> {
        let set = self.set(ctx, |s| !s.fonts.is_empty());
        pick(&set.fonts, self.style_index(ctx.font_matrix, |v| v.font_idx, ctx))
    }

    /// Themed value of a ShapeSheet cell in raw Visio units (inches for LineWeight, `#rrggbb` text
    /// for colours, numbers for patterns), or `None` if the theme does not define it. `cell` is a
    /// Visio cell name (FillForegnd, LineColor, LineWeight, Char.Color, ...) or a THEMEVAL type
    /// (FillColor, LineColor, LineWeight, TextColor, FontColor, ...).
    pub fn value(&self, cell: &str, ctx: &ThemeContext) -> Option<CellValue> {
        if !self.is_valid() {
            return None;
        }
        let c = cell.strip_prefix("Char.").unwrap_or(cell);
        let is = |names: &[&str]| names.iter().any(|n| c.eq_ignore_ascii_case(n));
        let color = |col: Option<Color>| col.map(|c| CellValue::Text(color_name(c)));
        let int = |v: i32| Some(CellValue::Number(f64::from(v)));

        if is(&["FillForegnd", "FillColor", "FillBkgnd", "FillColor2"]) {
            let f = self.fill_style(ctx)?;
            return color(self.resolve(&f.color, self.quick_style_color(ctx.fill_color, ctx)));
        }
        if is(&["FillPattern"]) {
            return int(self.fill_style(ctx).filter(|f| !f.none).map_or(0, |f| f.pattern));
        }
        if is(&["LineColor"]) {
            let l = self.line_style(ctx)?;
            return color(self.resolve(&l.color, self.quick_style_color(ctx.line_color, ctx)));
        }
        if is(&["LineWeight", "ConnectorWeight"]) {
            return Some(CellValue::Number(self.line_style(ctx)?.width_emu / 914_400.0));
        }
        if is(&["LinePattern"]) {
            return int(self.line_style(ctx).filter(|l| !l.none).map_or(0, |l| l.pattern));
        }
        if is(&["LineCap"]) {
            return int(self.line_style(ctx).map_or(0, |l| l.cap));
        }
        if is(&["Rounding"]) {
            return Some(CellValue::Number(self.line_style(ctx).map_or(0.0, |l| l.rounding_emu / 914_400.0)));
        }
        if is(&["BeginArrow", "EndArrow", "BeginArrowSize", "EndArrowSize"]) {
            let l = self.line_style(ctx)?;
            return int(if is(&["BeginArrow"]) {
                l.begin_arrow
            } else if is(&["EndArrow"]) {
                l.end_arrow
            } else if is(&["BeginArrowSize"]) {
                l.begin_arrow_size
            } else {
                l.end_arrow_size
            });
        }
        if is(&["Color", "TextColor", "FontColor"]) {
            let ph = self.quick_style_color(ctx.font_color, ctx);
            return color(match self.font_style(ctx) {
                Some(f) => self.resolve(&f.color, ph),
                None => self.scheme_color("dk1"),
            });
        }
        if is(&["Font", "TextFont", "LatinFont"]) {
            return Some(CellValue::Text(self.minor_font.clone()));
        }
        if is(&["Style"]) {
            return int(self.font_style(ctx).map_or(0, |f| f.style));
        }
        if is(&["ShdwForegnd", "ShadowColor"]) {
            return color(self.quick_style_color(ctx.shadow_color, ctx));
        }
        let lower = c.to_ascii_lowercase();
        if lower.ends_with("trans") || is(&["ShdwPattern", "ShapeShdwType", "ShapeShdwShow"]) {
            return int(0);
        }
        None
    }
}

/// Style `i` (1-based, clamped to the last); `None` for 0 / negative or an empty list.
fn pick<T>(list: &[T], i: i32) -> Option<&T> {
    if i <= 0 || list.is_empty() {
        return None;
    }
    list.get((i as usize).min(list.len()) - 1)
}
