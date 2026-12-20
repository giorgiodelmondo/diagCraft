//! The JSON of pages and shapes, shared by `.diagcraft` and `.ldgt` v3 (ported from lDiagrams
//! io/NativeFormat.cpp). Readers are lenient like the original: missing fields take defaults,
//! unknown kinds and rows are skipped.

use diagcraft_model::kurbo::{Point, Size, Vec2};
use diagcraft_model::{
    Cell, ConnectionPoint, Document, Endpoint, GeomRowType, GeometryRow, GeometrySection, GlueMode, Layer, Page,
    PageId, PassThrough, Shape, ShapeId, ShapeKind, Unit,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use uuid::Uuid;

type Obj = Map<String, Value>;

fn num(o: &Obj, key: &str, fallback: f64) -> f64 {
    o.get(key).and_then(Value::as_f64).unwrap_or(fallback)
}

fn text<'a>(o: &'a Obj, key: &str) -> &'a str {
    o.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn obj<'a>(o: &'a Obj, key: &str) -> Option<&'a Obj> {
    o.get(key).and_then(Value::as_object)
}

fn arr<'a>(o: &'a Obj, key: &str) -> &'a [Value] {
    o.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn uuid(o: &Obj, key: &str) -> Option<Uuid> {
    ShapeId::parse(text(o, key)).map(|id| id.0)
}

/// Writes a number the way lDiagrams did: integral values without a fraction.
fn n(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) }
}

fn glue_mode_name(mode: GlueMode) -> &'static str {
    match mode {
        GlueMode::Free => "free",
        GlueMode::Perimeter => "perimeter",
        GlueMode::Dynamic => "dynamic",
        GlueMode::Pinned => "pinned",
    }
}

fn glue_mode(name: &str) -> GlueMode {
    match name {
        "perimeter" => GlueMode::Perimeter,
        "dynamic" => GlueMode::Dynamic,
        "pinned" => GlueMode::Pinned,
        _ => GlueMode::Free,
    }
}

fn row_type_name(t: GeomRowType) -> &'static str {
    match t {
        GeomRowType::MoveTo => "MoveTo",
        GeomRowType::LineTo => "LineTo",
        GeomRowType::ArcTo => "ArcTo",
        GeomRowType::EllipticalArcTo => "EllipticalArcTo",
        GeomRowType::Ellipse => "Ellipse",
        GeomRowType::CubicTo => "CubicTo",
        GeomRowType::QuadTo => "QuadTo",
        GeomRowType::PolylineTo => "PolylineTo",
    }
}

fn row_type(name: &str) -> Option<GeomRowType> {
    use GeomRowType::{ArcTo, CubicTo, Ellipse, EllipticalArcTo, LineTo, MoveTo, PolylineTo, QuadTo};
    [MoveTo, LineTo, ArcTo, EllipticalArcTo, Ellipse, CubicTo, QuadTo, PolylineTo]
        .into_iter()
        .find(|t| row_type_name(*t) == name)
}

fn formulas_to_json(f: &BTreeMap<String, String>) -> Value {
    Value::Object(f.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect())
}

fn formulas_from_json(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_object)
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned())).collect())
        .unwrap_or_default()
}

fn endpoint_to_json(e: &Endpoint) -> Value {
    let mut o = Obj::new();
    o.insert("mode".into(), json!(glue_mode_name(e.mode)));
    o.insert("x".into(), n(e.point.x));
    o.insert("y".into(), n(e.point.y));
    if e.mode != GlueMode::Free {
        o.insert("target".into(), json!(e.target.map(|t| t.to_string()).unwrap_or_default()));
        o.insert("t".into(), n(e.t));
        if e.mode == GlueMode::Pinned {
            o.insert("pin".into(), json!(e.pin.map_or(-1, |p| p as i64)));
        }
    }
    Value::Object(o)
}

fn endpoint_from_json(o: Option<&Obj>) -> Endpoint {
    let Some(o) = o else { return Endpoint::default() };
    let mut e = Endpoint {
        mode: glue_mode(text(o, "mode")),
        point: Point::new(num(o, "x", 0.0), num(o, "y", 0.0)),
        ..Endpoint::default()
    };
    if e.mode != GlueMode::Free {
        e.target = ShapeId::parse(text(o, "target"));
        e.t = num(o, "t", 0.0);
        if e.mode == GlueMode::Pinned {
            e.pin = o.get("pin").and_then(Value::as_i64).and_then(|p| usize::try_from(p).ok());
        }
        if e.target.is_none() || (e.mode == GlueMode::Pinned && e.pin.is_none()) {
            e.mode = GlueMode::Free;
        }
    }
    e
}

fn row_to_json(r: &GeometryRow) -> Value {
    let mut o = Obj::new();
    o.insert("t".into(), json!(row_type_name(r.kind)));
    o.insert("x".into(), n(r.x));
    o.insert("y".into(), n(r.y));
    let fields: &[(&str, f64)] = match r.kind {
        GeomRowType::MoveTo | GeomRowType::LineTo | GeomRowType::PolylineTo => &[],
        GeomRowType::ArcTo => &[("a", r.a)],
        GeomRowType::QuadTo => &[("a", r.a), ("b", r.b)],
        GeomRowType::EllipticalArcTo | GeomRowType::Ellipse | GeomRowType::CubicTo => {
            &[("a", r.a), ("b", r.b), ("c", r.c), ("d", r.d)]
        }
    };
    for (k, v) in fields {
        o.insert((*k).into(), n(*v));
    }
    if r.kind == GeomRowType::PolylineTo {
        o.insert("points".into(), Value::Array(r.points.iter().flat_map(|p| [n(p.x), n(p.y)]).collect()));
    }
    if !r.formulas.is_empty() {
        o.insert("f".into(), formulas_to_json(&r.formulas));
    }
    Value::Object(o)
}

fn row_from_json(o: &Obj) -> Option<GeometryRow> {
    let kind = row_type(text(o, "t"))?;
    let pts: Vec<f64> = arr(o, "points").iter().map(|v| v.as_f64().unwrap_or(0.0)).collect();
    Some(GeometryRow {
        kind,
        x: num(o, "x", 0.0),
        y: num(o, "y", 0.0),
        a: num(o, "a", 0.0),
        b: num(o, "b", 0.0),
        c: num(o, "c", 0.0),
        d: num(o, "d", 0.0),
        points: pts.as_chunks::<2>().0.iter().map(|[x, y]| Point::new(*x, *y)).collect(),
        formulas: formulas_from_json(o.get("f")),
    })
}

fn geometry_to_json(s: &Shape) -> Value {
    let sections: Vec<Value> = s
        .geometry
        .iter()
        .map(|sec| {
            let mut so = Obj::new();
            so.insert("rows".into(), Value::Array(sec.rows.iter().map(row_to_json).collect()));
            for (key, on) in [("noFill", sec.no_fill), ("noLine", sec.no_line), ("noShow", sec.no_show)] {
                if on {
                    so.insert(key.into(), json!(true));
                }
            }
            Value::Object(so)
        })
        .collect();
    json!({"refWidth": n(s.ref_size.width), "refHeight": n(s.ref_size.height), "sections": sections})
}

fn geometry_from_json(shape: &mut Shape, g: &Obj) {
    shape.geometry = arr(g, "sections")
        .iter()
        .filter_map(Value::as_object)
        .map(|so| GeometrySection {
            no_fill: so.get("noFill").and_then(Value::as_bool).unwrap_or(false),
            no_line: so.get("noLine").and_then(Value::as_bool).unwrap_or(false),
            no_show: so.get("noShow").and_then(Value::as_bool).unwrap_or(false),
            rows: arr(so, "rows").iter().filter_map(Value::as_object).filter_map(row_from_json).collect(),
        })
        .collect();
    shape.ref_size = Size::new(num(g, "refWidth", 0.0), num(g, "refHeight", 0.0));
}

fn connections_to_json(s: &Shape) -> Value {
    Value::Array(
        s.connections
            .iter()
            .map(|c| {
                let mut o = Obj::new();
                o.insert("x".into(), n(c.pos.x));
                o.insert("y".into(), n(c.pos.y));
                if c.dir != Vec2::ZERO {
                    o.insert("dirX".into(), n(c.dir.x));
                    o.insert("dirY".into(), n(c.dir.y));
                }
                if c.kind != 0 {
                    o.insert("type".into(), json!(c.kind));
                }
                if !c.name.is_empty() {
                    o.insert("name".into(), json!(c.name));
                }
                if !c.formulas.is_empty() {
                    o.insert("f".into(), formulas_to_json(&c.formulas));
                }
                Value::Object(o)
            })
            .collect(),
    )
}

fn connections_from_json(a: &[Value]) -> Vec<ConnectionPoint> {
    a.iter()
        .filter_map(Value::as_object)
        .map(|o| ConnectionPoint {
            pos: Point::new(num(o, "x", 0.0), num(o, "y", 0.0)),
            dir: Vec2::new(num(o, "dirX", 0.0), num(o, "dirY", 0.0)),
            kind: o.get("type").and_then(Value::as_i64).and_then(|t| i32::try_from(t).ok()).unwrap_or(0),
            name: text(o, "name").to_owned(),
            formulas: formulas_from_json(o.get("f")),
        })
        .collect()
}

/// One shape as stored in a page's `shapes` array (also the clipboard payload).
pub fn shape_to_json(s: &Shape) -> Value {
    let cells: Obj = s.cells.iter().map(|(k, c)| (k.clone(), serde_json::to_value(c).unwrap_or(Value::Null))).collect();
    let mut o = Obj::new();
    o.insert("id".into(), json!(s.id.to_string()));
    o.insert("kind".into(), json!(s.kind.name()));
    o.insert("cells".into(), Value::Object(cells));
    if !s.text.is_empty() {
        o.insert("text".into(), json!(s.text));
    }
    if s.is_connector() {
        o.insert("begin".into(), endpoint_to_json(&s.ends[0]));
        o.insert("end".into(), endpoint_to_json(&s.ends[1]));
    }
    if !s.geometry.is_empty() || (s.ref_size.width > 0.0 && s.ref_size.height > 0.0) {
        o.insert("geometry".into(), geometry_to_json(s));
    }
    if !s.connections.is_empty() {
        o.insert("connections".into(), connections_to_json(s));
    }
    if !s.pass_through.is_empty() {
        o.insert("passThrough".into(), Value::Object(s.pass_through.clone()));
    }
    Value::Object(o)
}

/// A shape from its JSON; `None` for unknown kinds.
pub fn shape_from_json(o: &Obj) -> Option<Shape> {
    let kind = ShapeKind::from_name(text(o, "kind"))?;
    let id = uuid(o, "id").map_or_else(ShapeId::new, ShapeId);
    let mut shape = Shape::with_id(kind, id);
    if let Some(cells) = obj(o, "cells") {
        for (name, v) in cells {
            if let Ok(cell) = serde_json::from_value::<Cell>(v.clone()) {
                shape.cells.insert(name.clone(), cell);
            }
        }
    }
    shape.text = text(o, "text").to_owned();
    if kind == ShapeKind::Connector {
        shape.ends = [endpoint_from_json(obj(o, "begin")), endpoint_from_json(obj(o, "end"))];
    }
    if let Some(g) = obj(o, "geometry") {
        geometry_from_json(&mut shape, g);
    }
    shape.connections = connections_from_json(arr(o, "connections"));
    shape.pass_through = obj(o, "passThrough").cloned().unwrap_or_default();
    Some(shape)
}

fn page_to_json(p: &Page) -> Value {
    let mut o = Obj::new();
    o.insert("id".into(), json!(p.id.0.to_string()));
    o.insert("name".into(), json!(p.name));
    o.insert("width".into(), n(p.size.width));
    o.insert("height".into(), n(p.size.height));
    o.insert("shapes".into(), Value::Array(p.shapes.iter().map(shape_to_json).collect()));
    // Auto Size: flag, base tile and origin (non-zero when the page grew left or up).
    o.insert("autoSize".into(), json!(p.auto_size));
    let tile = p.tile_size();
    o.insert("tileWidth".into(), n(tile.width));
    o.insert("tileHeight".into(), n(tile.height));
    if p.origin != Point::ZERO {
        o.insert("originX".into(), n(p.origin.x));
        o.insert("originY".into(), n(p.origin.y));
    }
    if !p.layers.is_empty() {
        let layers =
            p.layers.iter().map(|l| json!({"name": l.name, "visible": l.visible, "print": l.print, "lock": l.lock}));
        o.insert("layers".into(), Value::Array(layers.collect()));
    }
    if p.is_scaled() {
        o.insert("scale".into(), n(p.scale));
        o.insert("units".into(), json!(p.units.symbol()));
    }
    if p.background {
        o.insert("background".into(), json!(true));
    }
    if let Some(back) = p.back_page {
        o.insert("backPage".into(), json!(back.0.to_string()));
    }
    if !p.data_links.is_empty() {
        o.insert("dataLinks".into(), serde_json::to_value(&p.data_links).unwrap_or(Value::Null));
    }
    if !p.data_graphics.is_default() {
        o.insert("dataGraphics".into(), serde_json::to_value(&p.data_graphics).unwrap_or(Value::Null));
    }
    if !p.pass_through.is_empty() {
        o.insert("passThrough".into(), Value::Object(p.pass_through.clone()));
    }
    Value::Object(o)
}

/// A page layer; flags missing from the file take the defaults of a new layer.
fn layer_from_json(o: &Obj) -> Layer {
    let flag = |key: &str, default: bool| o.get(key).and_then(Value::as_bool).unwrap_or(default);
    Layer {
        name: text(o, "name").to_owned(),
        visible: flag("visible", true),
        print: flag("print", true),
        lock: flag("lock", false),
    }
}

fn page_from_json(o: &Obj) -> Page {
    let mut page = Page::new(text(o, "name"));
    if let Some(id) = uuid(o, "id") {
        page.id = PageId(id);
    }
    page.set_size(Size::new(num(o, "width", 297.0), num(o, "height", 210.0)));
    // Files written before Auto Size existed keep their fixed page size.
    page.auto_size = o.get("autoSize").and_then(Value::as_bool).unwrap_or(false);
    let tile = Size::new(num(o, "tileWidth", 0.0), num(o, "tileHeight", 0.0));
    if tile.width > 0.0 && tile.height > 0.0 {
        page.tile = tile;
    }
    page.origin = Point::new(num(o, "originX", 0.0), num(o, "originY", 0.0));
    page.pass_through = obj(o, "passThrough").cloned().unwrap_or_default();
    page.shapes = arr(o, "shapes").iter().filter_map(Value::as_object).filter_map(shape_from_json).collect();
    page.layers = arr(o, "layers").iter().filter_map(Value::as_object).map(layer_from_json).collect();
    page.scale = Some(num(o, "scale", 1.0)).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0);
    page.units = Unit::from_symbol(text(o, "units")).unwrap_or_default();
    page.background = o.get("background").and_then(Value::as_bool).unwrap_or(false);
    page.back_page = uuid(o, "backPage").map(PageId);
    // linked data and data graphics: a damaged entry is dropped, not the page
    page.data_links = arr(o, "dataLinks").iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
    page.data_graphics = o.get("dataGraphics").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    page
}

/// The pages, units and pass-through of a document (the header is the caller's).
pub fn document_body(doc: &Document) -> Obj {
    let mut root = Obj::new();
    root.insert("units".into(), json!("mm"));
    root.insert("pages".into(), Value::Array(doc.pages.iter().map(page_to_json).collect()));
    if !doc.pass_through.is_empty() {
        root.insert("passThrough".into(), Value::Object(doc.pass_through.clone()));
    }
    root
}

/// A document from its JSON body; a document always has at least one page.
pub fn document_from_body(root: &Obj) -> Document {
    let mut doc = Document::empty();
    doc.pages = arr(root, "pages").iter().filter_map(Value::as_object).map(page_from_json).collect();
    if doc.pages.is_empty() {
        doc.add_page();
    }
    doc.pass_through = obj(root, "passThrough").cloned().unwrap_or_else(PassThrough::new);
    doc
}
