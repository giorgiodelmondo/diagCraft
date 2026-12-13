//! `Shape`: properties (geometry, text, style, data), cells, connections and edits; and the
//! `shape.data` / `shape.user` proxies.

use std::sync::Arc;

use diagcraft_engine::edit::{move_shapes, remove_shapes};
use diagcraft_model::kurbo::{Rect, Shape as _, Vec2};
use diagcraft_model::{Cell, CellValue, GlueMode, Page, Shape, names, resolve_endpoint};
use diagcraft_ops::{EndSpec, ShapeEnd, Traversal, endpoint_for, neighbours, parse_color, pins, traverse};
use rhai::{Array, Dynamic, Engine, ImmutableString, Map};

use super::{Res, getter, method0, method1, method2, setter, shape_array, shape_or_unit};
use crate::handles::{DataRef, PageRef, ShapeRef};
use crate::state::{Shared, State};
use crate::values::{Opts, as_str, cell_from_dynamic, cell_to_dynamic, num, point};

pub(super) fn register(engine: &mut Engine, sh: &Arc<Shared>) {
    properties(engine, sh);
    setters(engine, sh);
    cells(engine, sh);
    connections(engine, sh);
    data(engine, sh);
    engine.register_fn("==", |a: ShapeRef, b: ShapeRef| a.id == b.id);
    engine.register_fn("!=", |a: ShapeRef, b: ShapeRef| a.id != b.id);
}

fn properties(engine: &mut Engine, sh: &Arc<Shared>) {
    getter(engine, sh, "id", |_, r: ShapeRef| Ok(r.id.to_string()));
    getter(engine, sh, "valid", |st, r: ShapeRef| Ok(st.exists(r)));
    getter(engine, sh, "kind", |st, r: ShapeRef| Ok(st.resolve(r)?.2.kind.name().to_lowercase()));
    getter(engine, sh, "is_connector", |st, r: ShapeRef| Ok(st.resolve(r)?.2.is_connector()));
    getter(engine, sh, "page", |_, r: ShapeRef| Ok(PageRef { id: r.page }));
    getter(engine, sh, "index", |st, r: ShapeRef| {
        let (_, page, _) = st.resolve(r)?;
        Ok(page.index_of(r.id).map_or(0, |i| i64::try_from(i).unwrap_or(i64::MAX) + 1))
    });
    getter(engine, sh, "text", |st, r: ShapeRef| Ok(st.resolve(r)?.2.text.clone()));
    getter(engine, sh, "x", |st, r: ShapeRef| centre(st, r).map(|(x, _)| x));
    getter(engine, sh, "y", |st, r: ShapeRef| centre(st, r).map(|(_, y)| y));
    getter(engine, sh, "w", |st, r: ShapeRef| Ok(st.resolve(r)?.2.size().width));
    getter(engine, sh, "h", |st, r: ShapeRef| Ok(st.resolve(r)?.2.size().height));
    getter(engine, sh, "angle", |st, r: ShapeRef| Ok(st.resolve(r)?.2.angle()));
    getter(engine, sh, "fill", |st, r: ShapeRef| Ok(st.resolve(r)?.2.fill_color().to_string()));
    getter(engine, sh, "line", |st, r: ShapeRef| Ok(st.resolve(r)?.2.line_color().to_string()));
    getter(engine, sh, "text_color", |st, r: ShapeRef| Ok(st.resolve(r)?.2.text_color().to_string()));
    getter(engine, sh, "line_weight", |st, r: ShapeRef| Ok(st.resolve(r)?.2.line_weight()));
    getter(engine, sh, "text_size", |st, r: ShapeRef| Ok(st.resolve(r)?.2.char_size()));
    getter(engine, sh, "data", |st, r: ShapeRef| st.resolve(r).map(|_| DataRef { shape: r, prefix: "Prop." }));
    getter(engine, sh, "user", |st, r: ShapeRef| st.resolve(r).map(|_| DataRef { shape: r, prefix: "User." }));
    getter(engine, sh, "from", |st, r: ShapeRef| glued_end(st, r, 0));
    getter(engine, sh, "to", |st, r: ShapeRef| glued_end(st, r, 1));
}

/// The pin of a shape; the middle of a connector's ends.
fn centre(st: &State, r: ShapeRef) -> Res<(f64, f64)> {
    let (_, page, s) = st.resolve(r)?;
    if s.is_connector() {
        let m = resolve_endpoint(page, s, 0).midpoint(resolve_endpoint(page, s, 1));
        return Ok((m.x, m.y));
    }
    Ok((s.pin().x, s.pin().y))
}

/// The shape end `which` of connector `r` is glued to, or `()`.
fn glued_end(st: &State, r: ShapeRef, which: usize) -> Res<Dynamic> {
    let (_, _, s) = st.resolve(r)?;
    Ok(shape_or_unit(s.ends[which].glued_to().map(|id| ShapeRef { page: r.page, id })))
}

/// Changes shape `r` (one step of the run's undo step).
fn edit(st: &mut State, r: ShapeRef, f: impl FnOnce(&mut Shape) -> Res<()>) -> Res<()> {
    let (pi, _, _) = st.resolve(r)?;
    st.mutate(|doc| {
        let s = doc.pages[pi].shape_mut(r.id).ok_or_else(|| format!("shape {} no longer exists", r.id))?;
        f(s)
    })
}

/// Sets a cell value (dropping its formula) unless it already holds it.
fn set_value(st: &mut State, r: ShapeRef, name: &str, value: CellValue) -> Res<()> {
    if st.resolve(r)?.2.cell(name).is_some_and(|c| c.value == value && c.formula.is_empty()) {
        return Ok(());
    }
    edit(st, r, |s| {
        s.set_value(name, value);
        Ok(())
    })
}

fn set_geometry(st: &mut State, r: ShapeRef, name: &str, v: &Dynamic) -> Res<()> {
    if st.resolve(r)?.2.is_connector() {
        return Err(format!("{name} cannot be set on a connector (glue or move its ends)"));
    }
    let v = num(v, name)?;
    set_value(st, r, name, CellValue::Number(v))
}

fn set_color(st: &mut State, r: ShapeRef, name: &str, key: &str, v: &Dynamic) -> Res<()> {
    let text = as_str(v).ok_or_else(|| format!("{key} must be a colour string"))?;
    set_value(st, r, name, CellValue::Text(parse_color(&text, key)?))
}

fn setters(engine: &mut Engine, sh: &Arc<Shared>) {
    setter(engine, sh, "text", |st, r: ShapeRef, v| {
        let text = as_str(&v).unwrap_or_else(|| v.to_string());
        if st.resolve(r)?.2.text == text {
            return Ok(());
        }
        edit(st, r, |s| {
            s.text = text;
            Ok(())
        })
    });
    setter(engine, sh, "x", |st, r: ShapeRef, v| set_geometry(st, r, names::PIN_X, &v));
    setter(engine, sh, "y", |st, r: ShapeRef, v| set_geometry(st, r, names::PIN_Y, &v));
    setter(engine, sh, "w", |st, r: ShapeRef, v| set_geometry(st, r, names::WIDTH, &v));
    setter(engine, sh, "h", |st, r: ShapeRef, v| set_geometry(st, r, names::HEIGHT, &v));
    setter(engine, sh, "angle", |st, r: ShapeRef, v| set_geometry(st, r, names::ANGLE, &v));
    setter(engine, sh, "fill", |st, r: ShapeRef, v| set_color(st, r, names::FILL_FOREGND, "fill", &v));
    setter(engine, sh, "line", |st, r: ShapeRef, v| set_color(st, r, names::LINE_COLOR, "line", &v));
    setter(engine, sh, "text_color", |st, r: ShapeRef, v| set_color(st, r, names::CHAR_COLOR, "text_color", &v));
    setter(engine, sh, "line_weight", |st, r: ShapeRef, v| {
        set_value(st, r, names::LINE_WEIGHT, CellValue::Number(num(&v, "line_weight")?))
    });
    setter(engine, sh, "text_size", |st, r: ShapeRef, v| {
        set_value(st, r, names::CHAR_SIZE, CellValue::Number(num(&v, "text_size")?))
    });
    // `s.data.Gain = 20` writes through the proxy, then assigns it back: nothing to do.
    setter(engine, sh, "data", |_, _: ShapeRef, _| Ok(()));
    setter(engine, sh, "user", |_, _: ShapeRef, _| Ok(()));
}

// --- cells ------------------------------------------------------------------------------------

/// Sets (`Some`) or removes (`None`) cells of `r` in one change; unchanged cells are skipped.
fn set_cells(st: &mut State, r: ShapeRef, cells: Vec<(String, Option<Cell>)>) -> Res<()> {
    let s = st.resolve(r)?.2;
    let changes: Vec<(String, Option<Cell>)> =
        cells.into_iter().filter(|(name, after)| s.cell(name) != after.as_ref()).collect();
    if changes.is_empty() {
        return Ok(());
    }
    edit(st, r, |s| {
        for (name, cell) in changes {
            match cell {
                Some(c) => s.set_cell(name, c),
                None => {
                    s.remove_cell(&name);
                }
            }
        }
        Ok(())
    })
}

fn set_cell(st: &mut State, r: ShapeRef, name: &str, value: &Dynamic, formula: &Dynamic) -> Res<()> {
    let formula = as_str(formula).unwrap_or_default();
    set_cells(st, r, vec![(name.to_owned(), Some(Cell { value: cell_from_dynamic(value)?, formula }))])
}

fn set_prop(st: &mut State, r: ShapeRef, name: &str, value: &Dynamic, label: &Dynamic) -> Res<()> {
    let key = format!("Prop.{name}");
    let mut cells =
        vec![(key.clone(), if value.is_unit() { None } else { Some(Cell::new(cell_from_dynamic(value)?)) })];
    if let Some(label) = as_str(label) {
        cells.push((format!("{key}.Label"), Some(Cell::new(label))));
    }
    set_cells(st, r, cells)
}

fn cells(engine: &mut Engine, sh: &Arc<Shared>) {
    method1(engine, sh, "cell", |st, r: ShapeRef, name: ImmutableString| {
        Ok(cell_to_dynamic(st.resolve(r)?.2.value(&name)))
    });
    method1(engine, sh, "formula", |st, r: ShapeRef, name: ImmutableString| {
        let s = st.resolve(r)?.2;
        Ok(s.cell(&name).filter(|c| !c.formula.is_empty()).map_or(Dynamic::UNIT, |c| c.formula.clone().into()))
    });
    method1(engine, sh, "has_cell", |st, r: ShapeRef, name: ImmutableString| Ok(st.resolve(r)?.2.has_cell(&name)));
    method2(engine, sh, "set_cell", |st, r: ShapeRef, name: ImmutableString, v: Dynamic| {
        set_cell(st, r, &name, &v, &Dynamic::UNIT)
    });
    super::method3(engine, sh, "set_cell", |st, r: ShapeRef, name: ImmutableString, v: Dynamic, f: Dynamic| {
        set_cell(st, r, &name, &v, &f)
    });
    method1(engine, sh, "remove_cell", |st, r: ShapeRef, name: ImmutableString| {
        set_cells(st, r, vec![(name.to_string(), None)])
    });
    method0(engine, sh, "cells", |st, r: ShapeRef| {
        let s = st.resolve(r)?.2;
        Ok(s.cells.iter().map(|(k, c)| (k.as_str().into(), cell_to_dynamic(Some(&c.value)))).collect::<Map>())
    });
    method1(engine, sh, "prop", |st, r: ShapeRef, name: ImmutableString| {
        Ok(cell_to_dynamic(st.resolve(r)?.2.value(&format!("Prop.{name}"))))
    });
    method2(engine, sh, "set_prop", |st, r: ShapeRef, name: ImmutableString, v: Dynamic| {
        set_prop(st, r, &name, &v, &Dynamic::UNIT)
    });
    super::method3(engine, sh, "set_prop", |st, r: ShapeRef, name: ImmutableString, v: Dynamic, label: Dynamic| {
        set_prop(st, r, &name, &v, &label)
    });
}

// --- connections ------------------------------------------------------------------------------

/// `"begin"` / `"from"` / 0, `"end"` / `"to"` / 1.
fn which_end(v: &Dynamic) -> Res<usize> {
    match (v.as_int().ok(), as_str(v).as_deref()) {
        (Some(0), _) | (_, Some("begin" | "from")) => Ok(0),
        (Some(1), _) | (_, Some("end" | "to")) => Ok(1),
        _ => Err("connector end must be \"begin\"/\"end\" (or 0/1)".to_owned()),
    }
}

/// A glue mode option: `perimeter`, `dynamic` or `free` (`None` when not given).
pub(super) fn glue_mode(v: Option<String>) -> Res<Option<GlueMode>> {
    match v.as_deref() {
        None => Ok(None),
        Some("perimeter") => Ok(Some(GlueMode::Perimeter)),
        Some("dynamic") => Ok(Some(GlueMode::Dynamic)),
        Some("free") => Ok(Some(GlueMode::Free)),
        Some("pinned" | "pin") => Ok(Some(GlueMode::Pinned)),
        Some(_) => Err("glue mode must be \"perimeter\", \"dynamic\" or \"free\"".to_owned()),
    }
}

/// The connector end `target` names on page `page`: a shape (with an optional pin, glue mode
/// and perimeter parameter) or a free point.
pub(super) fn end_spec(
    page: PageRef,
    target: &Dynamic,
    mode: Option<GlueMode>,
    t: Option<f64>,
    pin: Option<String>,
) -> Res<EndSpec> {
    if let Some(r) = target.clone().try_cast::<ShapeRef>() {
        if r.page != page.id {
            return Err("cannot connect shapes on different pages".to_owned());
        }
        let glue = mode.filter(|m| *m != GlueMode::Free);
        return Ok(EndSpec::Shape(ShapeEnd { id: r.id, pin, glue, t }));
    }
    if pin.is_some() {
        return Err("a pin needs a shape as connector end".to_owned());
    }
    point(target).map(EndSpec::Point).map_err(|_| "connector end must be a shape or a point #{x: .., y: ..}".to_owned())
}

fn connector(st: &State, r: ShapeRef) -> Res<(usize, &Page, &Shape)> {
    let found = st.resolve(r)?;
    if !found.2.is_connector() {
        return Err("not a connector".to_owned());
    }
    Ok(found)
}

fn glue_name(mode: GlueMode) -> &'static str {
    match mode {
        GlueMode::Free => "free",
        GlueMode::Perimeter => "perimeter",
        GlueMode::Dynamic => "dynamic",
        GlueMode::Pinned => "pinned",
    }
}

fn endpoint(st: &mut State, r: ShapeRef, which: Dynamic) -> Res<Map> {
    let (_, page, c) = connector(st, r)?;
    let w = which_end(&which)?;
    let ep = &c.ends[w];
    let mut m = Map::new();
    m.insert("mode".into(), glue_name(ep.mode).into());
    if let Some(target) = ep.glued_to() {
        m.insert("target".into(), Dynamic::from(ShapeRef { page: r.page, id: target }));
    }
    if ep.mode == GlueMode::Perimeter {
        m.insert("t".into(), Dynamic::from_float(ep.t));
    }
    if let (GlueMode::Pinned, Some(pin), Some(t)) = (ep.mode, ep.pin, ep.target.and_then(|t| page.shape(t)))
        && let Some(p) = pins(t).into_iter().find(|p| p.index == pin)
    {
        m.insert("pin".into(), p.label().to_owned().into());
    }
    let p = resolve_endpoint(page, c, w);
    m.insert("x".into(), Dynamic::from_float(p.x));
    m.insert("y".into(), Dynamic::from_float(p.y));
    Ok(m)
}

fn glue(st: &mut State, r: ShapeRef, which: &Dynamic, target: &Dynamic, opts: &Map) -> Res<()> {
    let (pi, page, c) = connector(st, r)?;
    let w = which_end(which)?;
    let o = Opts::new(opts);
    let after = if target.is_unit() {
        diagcraft_model::Endpoint::free(resolve_endpoint(page, c, w)) // unglue in place
    } else {
        let mode = glue_mode(o.str("mode")?)?;
        let spec = end_spec(PageRef { id: r.page }, target, mode, o.num("t")?, o.text("pin")?)?;
        endpoint_for(page, &spec, resolve_endpoint(page, c, 1 - w))?
    };
    st.mutate(|doc| {
        let c = doc.pages[pi].shape_mut(r.id).ok_or_else(|| "connector no longer exists".to_owned())?;
        c.ends[w] = after;
        Ok(())
    })
}

fn pin_list(st: &mut State, r: ShapeRef) -> Res<Array> {
    let s = st.resolve(r)?.2;
    Ok(pins(s)
        .into_iter()
        .map(|p| {
            let at = s.connection_point_on_page(p.index);
            let mut m = Map::new();
            m.insert("index".into(), Dynamic::from_int(i64::try_from(p.index).unwrap_or(i64::MAX) + 1));
            m.insert("number".into(), p.number.into());
            m.insert("name".into(), p.name.into());
            m.insert("type".into(), p.kind.into());
            m.insert("x".into(), Dynamic::from_float(at.x));
            m.insert("y".into(), Dynamic::from_float(at.y));
            Dynamic::from_map(m)
        })
        .collect())
}

fn bounds(st: &mut State, r: ShapeRef) -> Res<Map> {
    let (_, page, s) = st.resolve(r)?;
    let b = if s.is_connector() {
        let route = diagcraft_routing::route_connector(page, s);
        route
            .iter()
            .skip(1)
            .fold(route.first().map(|p| Rect::from_points(*p, *p)).unwrap_or_default(), |b, p| b.union_pt(*p))
    } else {
        s.outline().bounding_box()
    };
    let mut m = Map::new();
    for (k, v) in [("x", b.x0), ("y", b.y0), ("w", b.width()), ("h", b.height())] {
        m.insert(k.into(), Dynamic::from_float(v));
    }
    Ok(m)
}

fn related(st: &mut State, r: ShapeRef, which: Traversal) -> Res<Array> {
    let page = st.resolve(r)?.1;
    Ok(shape_array(r.page, neighbours(page, r.id, which)))
}

fn walk(st: &mut State, r: ShapeRef, downstream: bool) -> Res<Array> {
    let page = st.resolve(r)?.1;
    Ok(shape_array(r.page, traverse(page, r.id, downstream)))
}

fn connections(engine: &mut Engine, sh: &Arc<Shared>) {
    method1(engine, sh, "endpoint", endpoint);
    method2(engine, sh, "glue", |st, r: ShapeRef, which: Dynamic, target: Dynamic| {
        glue(st, r, &which, &target, &Map::new())
    });
    super::method3(engine, sh, "glue", |st, r: ShapeRef, which: Dynamic, target: Dynamic, opts: Map| {
        glue(st, r, &which, &target, &opts)
    });
    method0(engine, sh, "pins", pin_list);
    method0(engine, sh, "connectors", |st, r: ShapeRef| {
        let page = st.resolve(r)?.1;
        Ok(shape_array(r.page, page.connectors_glued_to(r.id).map(|c| c.id)))
    });
    method0(engine, sh, "outgoing", |st, r: ShapeRef| related(st, r, Traversal::Outgoing));
    method0(engine, sh, "incoming", |st, r: ShapeRef| related(st, r, Traversal::Incoming));
    method0(engine, sh, "neighbors", |st, r: ShapeRef| related(st, r, Traversal::Both));
    method0(engine, sh, "downstream", |st, r: ShapeRef| walk(st, r, true));
    method0(engine, sh, "upstream", |st, r: ShapeRef| walk(st, r, false));
    method0(engine, sh, "bounds", bounds);
    method2(engine, sh, "move", |st, r: ShapeRef, dx: Dynamic, dy: Dynamic| {
        let delta = Vec2::new(num(&dx, "dx")?, num(&dy, "dy")?);
        let (pi, _, _) = st.resolve(r)?;
        st.mutate(|doc| {
            move_shapes(&mut doc.pages[pi], &[r.id], delta);
            Ok(())
        })
    });
    method0(engine, sh, "delete", |st, r: ShapeRef| {
        let (pi, _, _) = st.resolve(r)?;
        st.mutate(|doc| {
            remove_shapes(&mut doc.pages[pi], &[r.id]);
            Ok(())
        })
    });
}

// --- shape.data / shape.user --------------------------------------------------------------------

fn data_get(st: &mut State, d: DataRef, key: ImmutableString) -> Res<Dynamic> {
    Ok(cell_to_dynamic(st.resolve(d.shape)?.2.value(&format!("{}{key}", d.prefix))))
}

fn data_set(st: &mut State, d: DataRef, key: ImmutableString, v: Dynamic) -> Res<()> {
    let name = format!("{}{key}", d.prefix);
    let cell = if v.is_unit() { None } else { Some(Cell::new(cell_from_dynamic(&v)?)) };
    set_cells(st, d.shape, vec![(name, cell)])
}

/// The entries of a data proxy: `Prop.X` without sub-keys (`Prop.X.Label`).
fn data_entries(st: &State, d: DataRef) -> Res<Map> {
    let s = st.resolve(d.shape)?.2;
    Ok(s.cells
        .iter()
        .filter_map(|(k, c)| {
            k.strip_prefix(d.prefix).filter(|k| !k.contains('.')).map(|k| (k.into(), cell_to_dynamic(Some(&c.value))))
        })
        .collect())
}

fn data(engine: &mut Engine, sh: &Arc<Shared>) {
    let s = Arc::clone(sh);
    engine
        .register_indexer_get(move |d: &mut DataRef, key: ImmutableString| super::with(&s, |st| data_get(st, *d, key)));
    let s = Arc::clone(sh);
    engine.register_indexer_set(move |d: &mut DataRef, key: ImmutableString, v: Dynamic| {
        super::with(&s, |st| data_set(st, *d, key, v))
    });
    method0(engine, sh, "to_map", |st, d: DataRef| data_entries(st, d));
    method0(engine, sh, "keys", |st, d: DataRef| {
        Ok(data_entries(st, d)?.into_keys().map(|k| Dynamic::from(k.to_string())).collect::<Array>())
    });
    method0(engine, sh, "len", |st, d: DataRef| Ok(i64::try_from(data_entries(st, d)?.len()).unwrap_or(i64::MAX)));
}
