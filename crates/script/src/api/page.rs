//! `Page`: properties, shape lists and lookup, and the shape factories (`add_shape`,
//! `place_symbol`, `add_waveform`, `add_text`, `connect`).

use std::collections::BTreeMap;
use std::sync::Arc;

use diagcraft_engine::edit::remove_shapes;
use diagcraft_model::kurbo::{Point, Size};
use diagcraft_model::{CellValue, Shape, ShapeId};
use diagcraft_ops::{
    ConnectOptions, DescribeOptions, PlaceOptions, ShapeOptions, ShapeProps, StyleOptions, connector, create_shape,
    create_symbol, describe_page,
};
use rhai::{Array, Dynamic, Engine, FnPtr, ImmutableString, Map, NativeCallContext};

use super::shape::{end_spec, glue_mode};
use super::{RResult, Res, getter, method0, method1, method2, method3, setter, shape_array, shape_or_unit, with};
use crate::handles::{PageRef, ShapeRef};
use crate::state::{Shared, State};
use crate::values::{
    Opts, as_str, cell_from_dynamic, cell_spec, dynamic_to_json, json_to_dynamic, num, point, shape_list, truthy,
};

pub(super) fn register(engine: &mut Engine, sh: &Arc<Shared>) {
    properties(engine, sh);
    lists(engine, sh);
    factories(engine, sh);
    engine.register_fn("==", |a: PageRef, b: PageRef| a.id == b.id);
    engine.register_fn("!=", |a: PageRef, b: PageRef| a.id != b.id);
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn properties(engine: &mut Engine, sh: &Arc<Shared>) {
    getter(engine, sh, "id", |_, p: PageRef| Ok(p.id.0.to_string()));
    getter(engine, sh, "name", |st, p: PageRef| Ok(st.page(p)?.1.name.clone()));
    setter(engine, sh, "name", |st, p: PageRef, v| {
        let name = as_str(&v).ok_or_else(|| "a page name is a string".to_owned())?;
        let (i, _) = st.page(p)?;
        st.mutate(|doc| {
            doc.pages[i].name = name;
            Ok(())
        })
    });
    getter(engine, sh, "index", |st, p: PageRef| Ok(count(st.page(p)?.0) + 1));
    getter(engine, sh, "width", |st, p: PageRef| Ok(st.page(p)?.1.size.width));
    getter(engine, sh, "height", |st, p: PageRef| Ok(st.page(p)?.1.size.height));
    getter(engine, sh, "count", |st, p: PageRef| Ok(count(st.page(p)?.1.shapes.len())));
    method0(engine, sh, "size", |st, p: PageRef| {
        let s = st.page(p)?.1.size;
        Ok(vec![Dynamic::from_float(s.width), Dynamic::from_float(s.height)])
    });
    method2(engine, sh, "set_size", |st, p: PageRef, w: Dynamic, h: Dynamic| {
        let (w, h) = (num(&w, "width")?, num(&h, "height")?);
        if !(w > 0.0 && h > 0.0) {
            return Err("page size must be positive".to_owned());
        }
        let (i, _) = st.page(p)?;
        st.mutate(|doc| {
            let page = &mut doc.pages[i];
            page.set_size(Size::new(w, h));
            if page.auto_size {
                page.origin = Point::ZERO;
            }
            Ok(())
        })
    });
    method0(engine, sh, "activate", |st, p: PageRef| {
        let (i, _) = st.page(p)?;
        st.set_page(i);
        Ok(())
    });
}

fn ids(st: &State, p: PageRef, keep: impl Fn(&Shape) -> bool) -> Res<Vec<ShapeId>> {
    Ok(st.page(p)?.1.shapes.iter().filter(|s| keep(s)).map(|s| s.id).collect())
}

fn lists(engine: &mut Engine, sh: &Arc<Shared>) {
    method0(engine, sh, "shapes", |st, p: PageRef| Ok(shape_array(p.id, ids(st, p, |_| true)?)));
    method0(engine, sh, "list", |st, p: PageRef| Ok(shape_array(p.id, ids(st, p, |_| true)?)));
    method0(engine, sh, "connectors", |st, p: PageRef| Ok(shape_array(p.id, ids(st, p, Shape::is_connector)?)));
    method1(engine, sh, "find", |st, p: PageRef, id: ImmutableString| {
        let page = st.page(p)?.1;
        let found = ShapeId::parse(&id).filter(|id| page.shape(*id).is_some());
        Ok(shape_or_unit(found.map(|id| ShapeRef { page: p.id, id })))
    });
    method1(engine, sh, "find_text", |st, p: PageRef, text: ImmutableString| {
        let page = st.page(p)?.1;
        let found = page.shapes.iter().find(|s| s.text == text.as_str());
        Ok(shape_or_unit(found.map(|s| ShapeRef { page: p.id, id: s.id })))
    });
    method1(engine, sh, "delete", |st, p: PageRef, shapes: Dynamic| {
        let (i, page) = st.page(p)?;
        let ids: Vec<ShapeId> = shape_list(&shapes)?
            .into_iter()
            .filter(|r| r.page == p.id && page.shape(r.id).is_some())
            .map(|r| r.id)
            .collect();
        if !ids.is_empty() {
            st.mutate(|doc| {
                remove_shapes(&mut doc.pages[i], &ids);
                Ok(())
            })?;
        }
        Ok(count(ids.len()))
    });
    method0(engine, sh, "describe", |st, p: PageRef| describe(st, p, &Map::new()));
    method1(engine, sh, "describe", |st, p: PageRef, opts: Map| describe(st, p, &opts));
    let s = Arc::clone(sh);
    engine.register_fn("filter", move |ctx: NativeCallContext, p: PageRef, pred: FnPtr| filter(&ctx, &s, p, &pred));
}

/// `page.filter(|s| ...)`: the shapes the predicate keeps (the state is not locked while it runs).
fn filter(ctx: &NativeCallContext, sh: &Shared, p: PageRef, pred: &FnPtr) -> RResult<Array> {
    let all = with(sh, |st| ids(st, p, |_| true))?;
    let mut out = Array::new();
    for id in all {
        let r = ShapeRef { page: p.id, id };
        let keep: Dynamic = pred.call_within_context(ctx, (r,))?;
        if truthy(&keep) {
            out.push(Dynamic::from(r));
        }
    }
    Ok(out)
}

fn describe(st: &mut State, p: PageRef, opts: &Map) -> Res<Dynamic> {
    let o = Opts::new(opts);
    let options = DescribeOptions { include_cells: o.bool("cells"), include_geometry: o.bool("pins") };
    let (i, _) = st.page(p)?;
    let v = describe_page(st.doc()?, i, &options).ok_or_else(|| "page no longer exists".to_owned())?;
    Ok(json_to_dynamic(&v))
}

// --- factories --------------------------------------------------------------------------------

/// The entries of `data` / `user` maps as cell values.
fn value_map(o: Opts<'_>, key: &str) -> Res<BTreeMap<String, CellValue>> {
    let Some(m) = o.map(key)? else { return Ok(BTreeMap::new()) };
    m.iter()
        .map(|(k, v)| cell_from_dynamic(v).map(|v| (k.to_string(), v)).map_err(|e| format!("{key}.{k}: {e}")))
        .collect()
}

/// Text, style, data, user and raw cells of a new shape or connector.
pub(super) fn props(o: Opts<'_>) -> Res<ShapeProps> {
    let style = StyleOptions {
        fill: o.str("fill")?,
        line: o.str("line")?,
        text_color: o.str("text_color")?,
        line_weight: o.num("line_weight")?,
        text_size: o.num("text_size")?,
        line_pattern: o.int("line_pattern")?,
        fill_pattern: o.int("fill_pattern")?,
    };
    let mut cells = BTreeMap::new();
    if let Some(m) = o.map("cells")? {
        for (k, v) in &m {
            cells.insert(k.to_string(), cell_spec(v).map_err(|e| format!("cells.{k}: {e}"))?);
        }
    }
    let text = o.get("text").map(|v| as_str(v).unwrap_or_else(|| v.to_string()));
    Ok(ShapeProps { text, style, data: value_map(o, "data")?, user: value_map(o, "user")?, cells })
}

/// Adds `shapes` to page `i` (on top); returns the first one's handle.
fn insert(st: &mut State, p: PageRef, i: usize, shapes: Vec<Shape>) -> Res<ShapeRef> {
    let first = shapes.first().map(|s| s.id).ok_or_else(|| "nothing to add".to_owned())?;
    st.mutate(|doc| {
        for s in shapes {
            doc.pages[i].insert(s, None);
        }
        Ok(())
    })?;
    Ok(ShapeRef { page: p.id, id: first })
}

/// The position option: `x` and `y`, the page centre for those not given.
fn position(o: Opts<'_>, centre: Point) -> Res<Point> {
    Ok(Point::new(o.num("x")?.unwrap_or(centre.x), o.num("y")?.unwrap_or(centre.y)))
}

pub(super) fn add_shape(st: &mut State, p: PageRef, spec: &Map) -> Res<ShapeRef> {
    let o = Opts::new(spec);
    let kind = o.str("kind")?.unwrap_or_else(|| "rectangle".to_owned());
    let (i, page) = st.page(p)?;
    let points = match o.get("points").and_then(|v| v.read_lock::<Array>().map(|a| a.clone())) {
        Some(pts) => {
            pts.iter().map(point).collect::<Res<Vec<Point>>>().map_err(|_| "path points are [x, y] pairs".to_owned())?
        }
        None => Vec::new(),
    };
    let options = ShapeOptions {
        at: Some(position(o, page.rect().center())?),
        w: o.num("w")?,
        h: o.num("h")?,
        angle: o.num("angle")?,
        wavejson: o.str("wavejson")?,
        points,
        closed: o.bool("closed"),
        props: props(o)?,
    };
    let shape = create_shape(page, &kind, &options)?;
    insert(st, p, i, vec![shape])
}

fn place_symbol(st: &mut State, p: PageRef, symbol: &str, opts: &Map) -> Res<ShapeRef> {
    let o = Opts::new(opts);
    let (i, page) = st.page(p)?;
    let at = position(o, page.rect().center())?;
    let params = match o.map("params")? {
        Some(m) => match dynamic_to_json(&Dynamic::from_map(m)) {
            serde_json::Value::Object(m) => m,
            _ => serde_json::Map::new(),
        },
        None => serde_json::Map::new(),
    };
    let options = PlaceOptions {
        params,
        ref_des: o.str("refdes")?.unwrap_or_default(),
        value: o.str("value")?.unwrap_or_default(),
        data: value_map(o, "data")?,
        angle: o.num("angle")?.unwrap_or(0.0),
    };
    let shapes = create_symbol(&st.catalog, st.doc()?, i, symbol, at, &options)?;
    insert(st, p, i, shapes)
}

fn add_waveform(st: &mut State, p: PageRef, json: &str, opts: &Map) -> Res<ShapeRef> {
    let mut spec = opts.clone();
    spec.insert("kind".into(), "waveform".into());
    spec.insert("wavejson".into(), json.into());
    add_shape(st, p, &spec)
}

fn add_text(st: &mut State, p: PageRef, x: &Dynamic, y: &Dynamic, text: &Dynamic, opts: &Map) -> Res<ShapeRef> {
    let mut spec = opts.clone();
    spec.insert("kind".into(), "text".into());
    spec.insert("x".into(), Dynamic::from_float(num(x, "x")?));
    spec.insert("y".into(), Dynamic::from_float(num(y, "y")?));
    spec.insert("text".into(), text.clone());
    add_shape(st, p, &spec)
}

fn connect(st: &mut State, p: PageRef, a: &Dynamic, b: &Dynamic, opts: &Map) -> Res<ShapeRef> {
    let o = Opts::new(opts);
    let mode = glue_mode(o.str("mode")?)?;
    let from_mode = glue_mode(o.str("from_mode")?)?.or(mode);
    let to_mode = glue_mode(o.str("to_mode")?)?.or(mode);
    let from = end_spec(p, a, from_mode, o.num("t_from")?, o.text("from_pin")?)?;
    let to = end_spec(p, b, to_mode, o.num("t_to")?, o.text("to_pin")?)?;
    let options = ConnectOptions {
        route: o.str("route")?,
        begin_arrow: o.int("begin_arrow")?,
        end_arrow: o.int("end_arrow")?,
        props: props(o)?,
    };
    let (i, page) = st.page(p)?;
    let c = connector(page, &from, &to, &options)?;
    insert(st, p, i, vec![c])
}

fn factories(engine: &mut Engine, sh: &Arc<Shared>) {
    method0(engine, sh, "add_shape", |st, p: PageRef| add_shape(st, p, &Map::new()));
    method1(engine, sh, "add_shape", |st, p: PageRef, spec: Map| add_shape(st, p, &spec));
    method1(engine, sh, "place_symbol", |st, p: PageRef, id: ImmutableString| place_symbol(st, p, &id, &Map::new()));
    method2(engine, sh, "place_symbol", |st, p: PageRef, id: ImmutableString, opts: Map| {
        place_symbol(st, p, &id, &opts)
    });
    method1(engine, sh, "add_waveform", |st, p: PageRef, json: ImmutableString| {
        add_waveform(st, p, &json, &Map::new())
    });
    method2(engine, sh, "add_waveform", |st, p: PageRef, json: ImmutableString, opts: Map| {
        add_waveform(st, p, &json, &opts)
    });
    method3(engine, sh, "add_text", |st, p: PageRef, x: Dynamic, y: Dynamic, text: Dynamic| {
        add_text(st, p, &x, &y, &text, &Map::new())
    });
    let s = Arc::clone(sh);
    engine.register_fn("add_text", move |p: PageRef, x: Dynamic, y: Dynamic, text: Dynamic, opts: Map| {
        with(&s, |st| add_text(st, p, &x, &y, &text, &opts))
    });
    method2(engine, sh, "connect", |st, p: PageRef, a: Dynamic, b: Dynamic| connect(st, p, &a, &b, &Map::new()));
    method3(engine, sh, "connect", |st, p: PageRef, a: Dynamic, b: Dynamic, opts: Map| connect(st, p, &a, &b, &opts));
}
