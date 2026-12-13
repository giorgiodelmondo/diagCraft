//! Shapes from a kind name and friendly options: style, text, shape data.

use crate::values::parse_color;
use diagcraft_model::kurbo::{Point, Rect, Size};
use diagcraft_model::{Cell, CellValue, GeomRowType, GeometryRow, GeometrySection, Page, Shape, ShapeKind, names};
use diagcraft_wave::{default_wave_diagram, make_waveform_shape, parse_wave_json, sync_waveform_shape};
use std::collections::BTreeMap;

/// The two-line label of a library symbol: designator and value (either may be empty).
pub fn label_text(ref_des: &str, value: &str) -> String {
    match (ref_des.is_empty(), value.is_empty()) {
        (true, _) => value.to_owned(),
        (false, true) => ref_des.to_owned(),
        (false, false) => format!("{ref_des}\n{value}"),
    }
}

/// The style options shared by shapes and connectors (`fill`, `line`, `text_color`, ...).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleOptions {
    /// Fill colour, `#rrggbb` or a CSS name.
    pub fill: Option<String>,
    /// Line colour.
    pub line: Option<String>,
    /// Text colour.
    pub text_color: Option<String>,
    /// Line weight, mm.
    pub line_weight: Option<f64>,
    /// Text size, points.
    pub text_size: Option<f64>,
    /// 0 none, 1 solid, 2 dash, 3 dot, 4 dash-dot.
    pub line_pattern: Option<i32>,
    /// 0 no fill, 1 solid fill.
    pub fill_pattern: Option<i32>,
}

/// The cells `style` sets, colours validated and normalised (`#rrggbb`). For callers that apply
/// them as an undoable cell change.
pub fn style_cells(style: &StyleOptions) -> Result<Vec<(&'static str, CellValue)>, String> {
    let mut out = Vec::new();
    let colors = [
        ("fill", names::FILL_FOREGND, &style.fill),
        ("line", names::LINE_COLOR, &style.line),
        ("text_color", names::CHAR_COLOR, &style.text_color),
    ];
    for (key, cell, value) in colors {
        if let Some(v) = value {
            out.push((cell, CellValue::Text(parse_color(v, key)?)));
        }
    }
    let numbers = [
        ("line_weight", names::LINE_WEIGHT, style.line_weight),
        ("text_size", names::CHAR_SIZE, style.text_size),
        ("line_pattern", names::LINE_PATTERN, style.line_pattern.map(f64::from)),
        ("fill_pattern", names::FILL_PATTERN, style.fill_pattern.map(f64::from)),
    ];
    for (key, cell, value) in numbers {
        if let Some(v) = value {
            if !v.is_finite() {
                return Err(format!("{key} must be a finite number"));
            }
            out.push((cell, CellValue::Number(v)));
        }
    }
    Ok(out)
}

/// Text, style and data of a new shape or connector.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeProps {
    pub text: Option<String>,
    pub style: StyleOptions,
    /// Shape data: `Prop.<key>`.
    pub data: BTreeMap<String, CellValue>,
    /// User cells: `User.<key>`.
    pub user: BTreeMap<String, CellValue>,
    /// Raw cells by name (value and optional formula).
    pub cells: BTreeMap<String, Cell>,
}

/// Applies `props` to `s` (style first, then data, user and raw cells, which can override it).
pub fn apply_props(s: &mut Shape, props: &ShapeProps) -> Result<(), String> {
    for (cell, value) in style_cells(&props.style)? {
        s.set_value(cell, value);
    }
    if let Some(text) = &props.text {
        text.clone_into(&mut s.text);
    }
    for (k, v) in &props.data {
        s.set_value(format!("Prop.{k}"), v.clone());
    }
    for (k, v) in &props.user {
        s.set_value(format!("User.{k}"), v.clone());
    }
    for (k, c) in &props.cells {
        s.set_cell(k.clone(), c.clone());
    }
    Ok(())
}

/// How [`create_shape`] makes a shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeOptions {
    /// Centre (pin), page mm; `None` = the page centre.
    pub at: Option<Point>,
    /// Width, mm; default 30 (text 40; waveforms their natural size).
    pub w: Option<f64>,
    /// Height, mm; default 18 (text 10).
    pub h: Option<f64>,
    /// Rotation, degrees clockwise on screen.
    pub angle: Option<f64>,
    /// `waveform`: the WaveJSON; `None` = the default diagram.
    pub wavejson: Option<String>,
    /// `path`: the vertices, page mm (at least two); `at`, `w` and `h` are ignored.
    pub points: Vec<Point>,
    /// `path`: close the polygon (open paths are not filled).
    pub closed: bool,
    pub props: ShapeProps,
}

/// A new shape of kind `kind` (`rectangle`, `ellipse`, `diamond`, `text`, `waveform`, `path`; any
/// case) on `page` (for the default position). Not inserted: the caller adds it.
pub fn create_shape(page: &Page, kind: &str, options: &ShapeOptions) -> Result<Shape, String> {
    let kind_name = kind.trim();
    let kind = ShapeKind::from_name(kind_name).ok_or_else(|| {
        format!("unknown shape kind '{kind_name}' (rectangle, ellipse, diamond, text, waveform or path)")
    })?;
    let at = options.at.unwrap_or_else(|| page.rect().center());
    if !at.x.is_finite() || !at.y.is_finite() {
        return Err("position must be finite".to_owned());
    }
    let mut s = match kind {
        ShapeKind::Connector => return Err("connectors are made with connect".to_owned()),
        ShapeKind::Group => return Err("groups are made by grouping shapes".to_owned()),
        ShapeKind::Path => return path_shape(&options.points, options.closed, &options.props),
        ShapeKind::Waveform => {
            let d = match options.wavejson.as_deref().filter(|j| !j.trim().is_empty()) {
                Some(json) => parse_wave_json(json).map_err(|e| format!("invalid WaveJSON: {e}"))?,
                None => default_wave_diagram(),
            };
            make_waveform_shape(at, &d)
        }
        ShapeKind::Text => Shape::create(kind, at, Size::new(40.0, 10.0)),
        ShapeKind::Rectangle | ShapeKind::Ellipse | ShapeKind::Diamond => {
            Shape::create(kind, at, Size::new(30.0, 18.0))
        }
    };
    let size = Size::new(options.w.unwrap_or(s.size().width), options.h.unwrap_or(s.size().height));
    if !(size.width > 0.0 && size.height > 0.0 && size.width.is_finite() && size.height.is_finite()) {
        return Err("w and h must be positive".to_owned());
    }
    s.set_size(size);
    if let Some(a) = options.angle {
        s.set_value(names::ANGLE, a);
    }
    apply_props(&mut s, &options.props)?;
    sync_waveform_shape(&mut s);
    Ok(s)
}

/// A polyline / polygon as one Path shape (MoveTo + LineTo rows).
fn path_shape(points: &[Point], closed: bool, props: &ShapeProps) -> Result<Shape, String> {
    if points.len() < 2 {
        return Err("a path needs at least 2 points".to_owned());
    }
    if points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return Err("path points must be finite".to_owned());
    }
    let mut bounds = Rect::from_points(points[0], points[0]);
    for p in &points[1..] {
        bounds = bounds.union_pt(*p);
    }
    // Horizontal and vertical lines still get a (tiny) positive box.
    const MIN: f64 = 0.02;
    if bounds.width() < MIN {
        bounds = Rect::new(bounds.x0 - MIN / 2.0, bounds.y0, bounds.x1 + MIN / 2.0, bounds.y1);
    }
    if bounds.height() < MIN {
        bounds = Rect::new(bounds.x0, bounds.y0 - MIN / 2.0, bounds.x1, bounds.y1 + MIN / 2.0);
    }
    let local = |p: Point| (p.x - bounds.x0, p.y - bounds.y0);
    let mut rows: Vec<GeometryRow> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (x, y) = local(*p);
            GeometryRow::new(if i == 0 { GeomRowType::MoveTo } else { GeomRowType::LineTo }, x, y)
        })
        .collect();
    let (first, last) = (points[0], points[points.len() - 1]);
    if closed && first != last {
        let (x, y) = local(first);
        rows.push(GeometryRow::new(GeomRowType::LineTo, x, y));
    }
    let mut s = Shape::create(ShapeKind::Path, bounds.center(), bounds.size());
    s.geometry = vec![GeometrySection { no_fill: !closed, rows, ..GeometrySection::default() }];
    s.ref_size = bounds.size();
    apply_props(&mut s, props)?;
    Ok(s)
}
