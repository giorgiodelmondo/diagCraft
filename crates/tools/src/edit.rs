//! The tools that make and change shapes: place_symbol, add_shape, update_shape, delete_shapes.

use crate::args::{data_arg, num_arg, obj_arg, page_arg, removed_keys, shape_arg, str_arg, style_arg};
use crate::read::brief;
use crate::result::ToolError;
use crate::toolset::Call;
use diagcraft_engine::edit::{insert_shapes, move_shapes, remove_shapes};
use diagcraft_library::cells;
use diagcraft_model::group::{fit_group_to_members, with_descendants};
use diagcraft_model::kurbo::{Point, Vec2};
use diagcraft_model::{CellValue, Page, Shape, ShapeId, names};
use diagcraft_ops::{
    PlaceOptions, ShapeOptions, ShapeProps, cell_value_from_json, create_shape, create_symbol, style_cells,
    symbol_label,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn place_symbol_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let page = page_arg(call.doc(), args, call.editor.page_index())?;
    let options = PlaceOptions {
        params: obj_arg(args, "params").cloned().unwrap_or_default(),
        ref_des: str_arg(args, "refdes").unwrap_or_default().to_owned(),
        value: str_arg(args, "value").unwrap_or_default().to_owned(),
        data: data_arg(args, "data")?,
        angle: num_arg(args, "angle").unwrap_or(0.0),
    };
    let at = Point::new(num_arg(args, "x").unwrap_or(0.0), num_arg(args, "y").unwrap_or(0.0));
    let symbol = str_arg(args, "symbol_id").unwrap_or_default();
    let set = call.set;
    let catalog = set.catalog();
    let ids = call.apply(|doc| {
        let shapes = create_symbol(catalog, doc, page, symbol, at, &options).map_err(|e| {
            if e.starts_with("unknown symbol") { ToolError::not_found(e) } else { ToolError::failed(e) }
        })?;
        let ids: Vec<ShapeId> = shapes.iter().map(|s| s.id).collect();
        insert_shapes(&mut doc.pages[page], shapes);
        Ok(ids)
    })?;
    let mut o = brief(&call.doc().pages[page], ids[0]);
    if ids.len() > 1 {
        o["ids"] = json!(ids.iter().map(ToString::to_string).collect::<Vec<_>>());
    }
    Ok(o)
}

pub(crate) fn add_shape_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let page = page_arg(call.doc(), args, call.editor.page_index())?;
    let center = call.doc().pages[page].rect().center();
    let options = ShapeOptions {
        at: Some(Point::new(num_arg(args, "x").unwrap_or(center.x), num_arg(args, "y").unwrap_or(center.y))),
        w: num_arg(args, "w"),
        h: num_arg(args, "h"),
        angle: num_arg(args, "angle"),
        wavejson: str_arg(args, "wavejson").map(str::to_owned),
        props: ShapeProps {
            text: str_arg(args, "text").map(str::to_owned),
            style: style_arg(args),
            data: data_arg(args, "data")?,
            ..ShapeProps::default()
        },
        ..ShapeOptions::default()
    };
    let kind = str_arg(args, "kind").unwrap_or("rectangle");
    let id = call.apply(|doc| {
        let shape = create_shape(&doc.pages[page], kind, &options).map_err(ToolError::invalid)?;
        let id = shape.id;
        insert_shapes(&mut doc.pages[page], vec![shape]);
        Ok(id)
    })?;
    Ok(brief(&call.doc().pages[page], id))
}

/// The geometry keys of update_shape: x / y move the shape (glued connectors follow), w / h /
/// angle set its cells.
fn update_geometry(page: &mut Page, id: ShapeId, args: &Value) -> Result<(), ToolError> {
    let Some(s) = page.shape(id) else { return Err(ToolError::not_found("no such shape")) };
    let keys = ["x", "y", "w", "h", "angle"];
    if s.is_connector()
        && let Some(k) = keys.iter().find(|k| args.get(**k).is_some())
    {
        return Err(ToolError::invalid(format!("{k} cannot be set on a connector (reconnect its ends instead)")));
    }
    let pin = s.pin();
    let to = Point::new(num_arg(args, "x").unwrap_or(pin.x), num_arg(args, "y").unwrap_or(pin.y));
    if to != pin {
        move_shapes(page, &[id], Vec2::new(to.x - pin.x, to.y - pin.y));
    }
    let Some(s) = page.shape_mut(id) else { return Ok(()) };
    for (key, cell) in [("w", names::WIDTH), ("h", names::HEIGHT)] {
        if let Some(v) = num_arg(args, key) {
            if !(v > 0.0 && v.is_finite()) {
                return Err(ToolError::invalid(format!("{key} must be positive")));
            }
            s.set_value(cell, v);
        }
    }
    if let Some(a) = num_arg(args, "angle") {
        s.set_value(names::ANGLE, a);
    }
    Ok(())
}

/// Sets (or, for `None`, removes) cell `name`.
fn set_or_remove(s: &mut Shape, name: &str, value: Option<CellValue>) {
    match value {
        Some(v) => s.set_value(name, v),
        None => {
            s.remove_cell(name);
        }
    }
}

/// A cell to set, or (`None`) to remove.
type CellChange = (String, Option<CellValue>);

/// The cells update_shape sets (`None` removes): style, data, designator / value, raw cells.
/// Also whether a symbol label field changed.
fn update_cells(args: &Value) -> Result<(Vec<CellChange>, bool), ToolError> {
    let mut out: Vec<CellChange> = style_cells(&style_arg(args))
        .map_err(ToolError::invalid)?
        .into_iter()
        .map(|(k, v)| (k.to_owned(), Some(v)))
        .collect();
    let data: BTreeMap<String, CellValue> = data_arg(args, "data")?;
    out.extend(data.into_iter().map(|(k, v)| (format!("Prop.{k}"), Some(v))));
    out.extend(removed_keys(args, "data").into_iter().map(|k| (format!("Prop.{k}"), None)));
    for (key, cell) in [("refdes", cells::REF_DES), ("value", cells::VALUE)] {
        if let Some(v) = str_arg(args, key) {
            out.push((cell.to_owned(), Some(CellValue::Text(v.to_owned()))));
        }
    }
    for (k, v) in obj_arg(args, "cells").into_iter().flatten() {
        let value = if v.is_null() { None } else { Some(cell_value_from_json(v).map_err(ToolError::invalid)?) };
        out.push((k.clone(), value));
    }
    let label = out.iter().any(|(k, _)| k == cells::REF_DES || k == cells::VALUE);
    Ok((out, label))
}

pub(crate) fn update_shape_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let (page, id) = shape_arg(call.doc(), str_arg(args, "id").unwrap_or_default())?;
    let (cell_changes, label_changed) = update_cells(args)?;
    call.apply(|doc| {
        let p = &mut doc.pages[page];
        update_geometry(p, id, args)?;
        let Some(s) = p.shape_mut(id) else { return Err(ToolError::not_found("no such shape")) };
        for (name, value) in cell_changes {
            set_or_remove(s, &name, value);
        }
        if let Some(text) = str_arg(args, "text") {
            text.clone_into(&mut s.text);
        } else if label_changed && let Some(text) = symbol_label(s) {
            s.text = text;
        }
        Ok(())
    })?;
    Ok(brief(&call.doc().pages[page], id))
}

pub(crate) fn delete_shapes_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let mut by_page: BTreeMap<usize, Vec<ShapeId>> = BTreeMap::new();
    let mut missing = Vec::new();
    for v in args.get("ids").and_then(Value::as_array).into_iter().flatten() {
        let text = v.as_str().unwrap_or_default();
        match shape_arg(call.doc(), text) {
            Ok((page, id)) => {
                let ids = by_page.entry(page).or_default();
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            Err(_) => missing.push(v.clone()),
        }
    }
    let count: usize = by_page.values().map(Vec::len).sum();
    call.apply(|doc| {
        for (page, ids) in &by_page {
            let p = &mut doc.pages[*page];
            let parents: Vec<ShapeId> =
                ids.iter().filter_map(|id| p.shape(*id).and_then(Shape::parent_group_id)).collect();
            let all = with_descendants(p, ids);
            remove_shapes(p, &all);
            for g in parents {
                fit_group_to_members(p, g);
            }
        }
        Ok(())
    })?;
    let mut o = json!({ "deleted": count });
    if !missing.is_empty() {
        o["not_found"] = Value::Array(missing);
    }
    Ok(o)
}
