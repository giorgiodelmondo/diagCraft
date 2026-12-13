//! The tools that only look: list_pages, describe_page, get_shape, search_symbols, get_selection,
//! screenshot_page.

use crate::args::{bool_arg, int_arg, num2, page_arg, shape_arg, str_arg};
use crate::render::{DEFAULT_MAX_PIXELS, render_page};
use crate::result::ToolError;
use crate::toolset::Call;
use diagcraft_model::Page;
use diagcraft_model::kurbo::Shape as _;
use diagcraft_ops::{DescribeOptions, describe_page, describe_shape, list_pages, search_symbols};
use serde_json::{Value, json};

/// The description tools return for a shape they made or changed: with pin positions.
pub(crate) fn brief(page: &Page, id: diagcraft_model::ShapeId) -> Value {
    let options = DescribeOptions { include_cells: false, include_geometry: true };
    page.shape(id).map_or(Value::Null, |s| describe_shape(page, s, &options))
}

pub(crate) fn list_pages_tool(call: &mut Call<'_>, _: &Value) -> Result<Value, ToolError> {
    Ok(json!({ "current_page": call.editor.page_index() + 1, "pages": list_pages(call.doc()) }))
}

pub(crate) fn describe_page_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let current = call.editor.page_index();
    let page = page_arg(call.doc(), args, current)?;
    let options = DescribeOptions {
        include_cells: bool_arg(args, "include_cells").unwrap_or(false),
        include_geometry: bool_arg(args, "include_pins").unwrap_or(false),
    };
    let mut o = describe_page(call.doc(), page, &options).ok_or_else(|| ToolError::not_found("no such page"))?;
    if page == current {
        let selection: Vec<String> = call.editor.selection().iter().map(ToString::to_string).collect();
        o["selection"] = json!(selection);
    }
    Ok(o)
}

pub(crate) fn get_shape_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let (page_index, id) = shape_arg(call.doc(), str_arg(args, "id").unwrap_or_default())?;
    let page = &call.doc().pages[page_index];
    let Some(s) = page.shape(id) else { return Err(ToolError::not_found("no such shape")) };
    let mut o = describe_shape(page, s, &DescribeOptions { include_cells: true, include_geometry: true });
    o["page"] = json!(page_index + 1);
    if !s.is_connector() {
        let b = s.outline().bounding_box();
        o["bounds"] = json!({ "x": num2(b.x0), "y": num2(b.y0), "w": num2(b.width()), "h": num2(b.height()) });
    }
    Ok(o)
}

pub(crate) fn search_symbols_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let query = str_arg(args, "query").unwrap_or_default().trim();
    if query.is_empty() {
        return Err(ToolError::invalid("query must not be empty"));
    }
    let limit = int_arg(args, "limit").and_then(|l| usize::try_from(l).ok()).unwrap_or(12);
    let hits = search_symbols(call.set.catalog(), query, limit);
    let mut o = json!({ "query": query, "results": hits });
    if hits_empty(&o) {
        o["hint"] = json!(
            "No symbol matched; try a shorter or more generic word (e.g. 'amplifier', 'filter', 'resistor', \
             'connector'), or use add_shape."
        );
    }
    Ok(o)
}

fn hits_empty(o: &Value) -> bool {
    o["results"].as_array().is_none_or(Vec::is_empty)
}

pub(crate) fn get_selection_tool(call: &mut Call<'_>, _: &Value) -> Result<Value, ToolError> {
    let index = call.editor.page_index();
    let shapes: Vec<Value> = call
        .editor
        .page()
        .map(|p| call.editor.selection().into_iter().map(|id| brief(p, id)).collect())
        .unwrap_or_default();
    Ok(json!({ "page": index + 1, "shapes": shapes }))
}

pub(crate) fn screenshot_page_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let page = page_arg(call.doc(), args, call.editor.page_index())?;
    let max = int_arg(args, "max_pixels").and_then(|v| u32::try_from(v).ok()).unwrap_or(DEFAULT_MAX_PIXELS);
    let image = render_page(call.doc(), page, max).map_err(ToolError::failed)?;
    let width_mm = call.doc().pages[page].rect().width().max(1e-9);
    let o = json!({
        "page": page + 1,
        "width_px": image.width,
        "height_px": image.height,
        "px_per_mm": num2(f64::from(image.width) / width_mm),
    });
    call.image = Some(image);
    Ok(o)
}
