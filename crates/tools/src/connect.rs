//! The connect tool: a connector between shapes, pins or free points.

use crate::args::{bool_arg, num_arg, page_arg, pin_text, shape_arg, str_arg, style_arg};
use crate::read::brief;
use crate::result::ToolError;
use crate::toolset::Call;
use diagcraft_engine::edit::insert_shapes;
use diagcraft_model::kurbo::Point;
use diagcraft_model::{Document, GlueMode};
use diagcraft_ops::{ConnectOptions, EndSpec, ShapeEnd, ShapeProps, connector};
use serde_json::Value;

/// End `which` (`from` / `to`) of the arguments, and the page of its shape if it names one.
fn end_spec(doc: &Document, spec: &Value, which: &str) -> Result<(EndSpec, Option<usize>), ToolError> {
    if let Some(text) = str_arg(spec, "shape") {
        let (page, id) = shape_arg(doc, text)?;
        let glue = match str_arg(spec, "glue") {
            Some("perimeter") => Some(GlueMode::Perimeter),
            Some(_) => Some(GlueMode::Dynamic),
            None => None,
        };
        let end = ShapeEnd { id, pin: spec.get("pin").and_then(pin_text), glue, t: num_arg(spec, "t") };
        return Ok((EndSpec::Shape(end), Some(page)));
    }
    match (num_arg(spec, "x"), num_arg(spec, "y")) {
        (Some(x), Some(y)) => Ok((EndSpec::Point(Point::new(x, y)), None)),
        _ => Err(ToolError::invalid(format!("{which} needs either 'shape' or both 'x' and 'y'"))),
    }
}

fn arrow(args: &Value, key: &str) -> Option<i32> {
    bool_arg(args, key).map(i32::from)
}

pub(crate) fn connect_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let null = Value::Null;
    let (from, from_page) = end_spec(call.doc(), args.get("from").unwrap_or(&null), "from")?;
    let (to, to_page) = end_spec(call.doc(), args.get("to").unwrap_or(&null), "to")?;
    let page = match from_page.or(to_page) {
        Some(p) => p,
        None => page_arg(call.doc(), args, call.editor.page_index())?,
    };
    let options = ConnectOptions {
        route: str_arg(args, "route").map(str::to_owned),
        begin_arrow: arrow(args, "begin_arrow"),
        end_arrow: arrow(args, "end_arrow"),
        props: ShapeProps {
            text: str_arg(args, "text").map(str::to_owned),
            style: style_arg(args),
            ..ShapeProps::default()
        },
    };
    let id = call.apply(|doc| {
        let c = connector(&doc.pages[page], &from, &to, &options).map_err(ToolError::invalid)?;
        let id = c.id;
        insert_shapes(&mut doc.pages[page], vec![c]);
        Ok(id)
    })?;
    Ok(brief(&call.doc().pages[page], id))
}
