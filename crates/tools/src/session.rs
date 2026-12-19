//! The tools on pages, the selection, the history and files: add_page, set_selection, undo,
//! redo, export.

use crate::args::{bool_arg, num_arg, page_arg, shape_arg, str_arg};
use crate::result::ToolError;
use crate::toolset::Call;
use craft::mcp::roots::Access;
use diagcraft_export::{ExportOptions, export_file};
use diagcraft_model::Page;
use diagcraft_model::kurbo::Size;
use diagcraft_ops::export_document;
use serde_json::{Value, json};
use std::path::Path;

pub(crate) fn add_page_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let name = str_arg(args, "name").map_or_else(|| call.doc().next_page_name(), str::to_owned);
    let mut page = Page::new(name);
    let (width, height) = (num_arg(args, "width"), num_arg(args, "height"));
    if width.is_some() || height.is_some() {
        let size = Size::new(width.unwrap_or(page.size.width), height.unwrap_or(page.size.height));
        if !(size.width > 0.0 && size.height > 0.0 && size.width.is_finite() && size.height.is_finite()) {
            return Err(ToolError::invalid("page size must be positive"));
        }
        page.set_size(size);
    }
    let index = call.apply(|doc| Ok(doc.insert_page(page, None)))?;
    if bool_arg(args, "activate").unwrap_or(true) {
        call.show_page(index);
    }
    let p = &call.doc().pages[index];
    Ok(json!({
        "index": index + 1,
        "name": p.name,
        "id": p.id.0.to_string(),
        "width": p.size.width,
        "height": p.size.height,
    }))
}

pub(crate) fn set_selection_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let mut ids = Vec::new();
    let mut page = None;
    for v in args.get("ids").and_then(Value::as_array).into_iter().flatten() {
        let (p, id) = shape_arg(call.doc(), v.as_str().unwrap_or_default())?;
        if page.is_some_and(|q| q != p) {
            return Err(ToolError::invalid("the selection must be on one page"));
        }
        page = Some(p);
        ids.push(id);
    }
    if let Some(p) = page {
        call.show_page(p);
    }
    call.editor.set_selection(&ids);
    Ok(json!({ "selected": call.editor.selection().len(), "page": call.editor.page_index() + 1 }))
}

pub(crate) fn undo_tool(call: &mut Call<'_>, _: &Value) -> Result<Value, ToolError> {
    if let Some(turn) = call.turn.as_deref_mut() {
        if turn.undo_call(call.editor) {
            call.changed = true;
            return Ok(json!({ "undone": "last tool call of this turn" }));
        }
        let label = call.editor.session.undo_text().map(str::to_owned);
        if !call.editor.undo() {
            turn.restart(call.editor);
            return Err(ToolError::failed("nothing to undo"));
        }
        turn.restart(call.editor);
        call.changed = true;
        return Ok(json!({ "undone": label }));
    }
    let label = call.editor.session.undo_text().map(str::to_owned);
    if !call.editor.undo() {
        return Err(ToolError::failed("nothing to undo"));
    }
    call.changed = true;
    Ok(json!({ "undone": label }))
}

pub(crate) fn redo_tool(call: &mut Call<'_>, _: &Value) -> Result<Value, ToolError> {
    let label = call.editor.session.redo_text().map(str::to_owned);
    if let Some(turn) = call.turn.as_deref_mut() {
        if turn.calls() > 0 {
            return Err(ToolError::failed("redo is not available after changes in this turn"));
        }
        let redone = call.editor.redo();
        turn.restart(call.editor);
        if !redone {
            return Err(ToolError::failed("nothing to redo"));
        }
    } else if !call.editor.redo() {
        return Err(ToolError::failed("nothing to redo"));
    }
    call.changed = true;
    Ok(json!({ "redone": label }))
}

/// The formats export writes.
const FORMATS: &[&str] = &["diagcraft", "vsdx", "svg", "png", "jpg", "jpeg", "pdf", "html", "htm"];

pub(crate) fn export_tool(call: &mut Call<'_>, args: &Value) -> Result<Value, ToolError> {
    let given = Path::new(str_arg(args, "path").unwrap_or_default());
    let ext = given.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !FORMATS.contains(&ext.as_str()) {
        // export_document names the supported formats (and why .ldgt is not one) without writing.
        let message = export_document(call.doc(), given).err().unwrap_or_default();
        return Err(ToolError::invalid(message));
    }
    let path = call.set.options().files.check(given, Access::Write)?;
    let single_page =
        args.get("page").is_some() && matches!(ext.as_str(), "svg" | "png" | "jpg" | "jpeg" | "pdf" | "html" | "htm");
    let warnings = if single_page {
        let page = page_arg(call.doc(), args, call.editor.page_index())?;
        export_file(call.doc(), &[page], &path, &ExportOptions::default())
            .map(|_| Vec::new())
            .map_err(|e| ToolError::failed(e.to_string()))?
    } else {
        export_document(call.doc(), &path).map_err(ToolError::failed)?
    };
    let mut o = json!({ "path": path.display().to_string() });
    if !warnings.is_empty() {
        o["warnings"] = json!(warnings);
    }
    Ok(o)
}
