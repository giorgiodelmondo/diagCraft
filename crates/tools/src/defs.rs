//! The tool definitions: name, title, description, input schema, effect and handler. Ported from
//! lDiagrams `ToolRegistry::ToolRegistry()` without the RF wording and without run_lua.

use crate::connect::connect_tool;
use crate::edit::{add_shape_tool, delete_shapes_tool, place_symbol_tool, update_shape_tool};
use crate::read::{
    describe_page_tool, get_selection_tool, get_shape_tool, list_pages_tool, screenshot_page_tool, search_symbols_tool,
};
use crate::schema::{
    add_style_props, endpoint_schema, free_object, id_list, object, page_prop, prop, prop_enum, prop_int,
};
use crate::session::{add_page_tool, export_tool, redo_tool, set_selection_tool, undo_tool};
use crate::toolset::{Effect, Handler, Tool, ToolSpec};
use serde_json::{Value, json};

fn tool(
    name: &'static str,
    title: &'static str,
    description: &'static str,
    schema: Value,
    effect: Effect,
    handler: Handler,
) -> Tool {
    let destructive = matches!(name, "delete_shapes" | "update_shape");
    Tool { spec: ToolSpec { name, title, description, input_schema: schema, effect, destructive }, handler }
}

fn read_tools() -> Vec<Tool> {
    vec![
        tool(
            "list_pages",
            "List pages",
            "Lists the pages of the open drawing (index, name, size in mm, shape/connector counts) and the current \
             page. Call this first when you do not know the drawing.",
            object(json!({}), &[]),
            Effect::ReadOnly,
            list_pages_tool,
        ),
        tool(
            "describe_page",
            "Describe page",
            "Returns a compact JSON description of a page: every shape (id, kind, text, centre x/y, size w/h in mm, \
             library symbol id, shape data, pins) and every connector (from/to ends with glued shape id, pin and \
             position). Call it before editing an existing drawing and after larger edits to check the result. \
             Coordinates: mm, origin top-left, y down.",
            object(
                json!({
                    "page": page_prop(),
                    "include_cells": prop("boolean", "Also list raw ShapeSheet cells (verbose)."),
                    "include_pins": prop("boolean", "Also give pin page positions and types."),
                }),
                &[],
            ),
            Effect::ReadOnly,
            describe_page_tool,
        ),
        tool(
            "get_shape",
            "Get shape",
            "Full details of one shape or connector by id: cells, shape data, pins with page positions, bounds.",
            object(json!({ "id": prop("string", "Shape id from describe_page.") }), &["id"]),
            Effect::ReadOnly,
            get_shape_tool,
        ),
        tool(
            "search_symbols",
            "Search symbols",
            "Fuzzy search of the component library (electronics, electrical/power, instruments, networks; IEC and \
             ANSI styles) by name, keyword or synonym, e.g. 'op amp', 'resistor', 'voltage regulator', 'mixer', \
             'circuit breaker'. Returns symbol ids with pins (names/numbers), size and default value. Call this \
             before place_symbol whenever the user asks for a component.",
            object(
                json!({
                    "query": prop("string", "Search words."),
                    "limit": prop_int(1, 50, "Max results (default 12)."),
                }),
                &["query"],
            ),
            Effect::ReadOnly,
            search_symbols_tool,
        ),
        tool(
            "get_selection",
            "Get selection",
            "Returns the shapes the user has selected in the editor (current page). Call it when the user says \
             'this', 'these' or 'the selected ...'.",
            object(json!({}), &[]),
            Effect::ReadOnly,
            get_selection_tool,
        ),
        tool(
            "screenshot_page",
            "Screenshot page",
            "Renders a page to a PNG image so you can check the layout visually (overlaps, label placement, \
             routing).",
            object(
                json!({
                    "page": page_prop(),
                    "max_pixels": prop_int(256, 2000, "Longer image side in pixels (default 1200)."),
                }),
                &[],
            ),
            Effect::ReadOnly,
            screenshot_page_tool,
        ),
    ]
}

fn place_symbol() -> Tool {
    tool(
        "place_symbol",
        "Place symbol",
        "Places a library symbol (id from search_symbols) centred at x, y (mm). The reference designator is \
         numbered automatically (R1, U2, ...) unless refdes is given; value overrides the label value; data sets \
         shape data (e.g. {\"Tolerance\": \"1%\", \"Power\": 0.25}). Returns the new shape id and its pins with \
         positions, for connect.",
        object(
            json!({
                "symbol_id": prop("string", "Library symbol id, e.g. \"electronics:resistor\"."),
                "x": prop("number", "Centre x in mm."),
                "y": prop("number", "Centre y in mm."),
                "page": page_prop(),
                "refdes": prop("string", "Reference designator, e.g. \"U3\"."),
                "value": prop("string", "Value text, e.g. \"10k\" or \"LM7805\"."),
                "angle": prop("number", "Rotation in degrees, clockwise."),
                "params": free_object("Generator parameters of parametric symbols (see search result 'params')."),
                "data": free_object("Shape data (Prop.*) to set, e.g. Tolerance, Power, Voltage, Part."),
            }),
            &["symbol_id", "x", "y"],
        ),
        Effect::Edits,
        place_symbol_tool,
    )
}

fn add_shape() -> Tool {
    let mut p = json!({
        "kind": prop_enum(&["rectangle", "ellipse", "diamond", "text", "waveform"],
            "Shape kind (default rectangle). Use place_symbol for components."),
        "x": prop("number", "Centre x in mm."),
        "y": prop("number", "Centre y in mm."),
        "w": prop("number", "Width in mm (default 30, text 40)."),
        "h": prop("number", "Height in mm (default 18, text 10)."),
        "angle": prop("number", "Rotation in degrees, clockwise."),
        "text": prop("string", "Text inside the shape (\\n for new lines)."),
        "page": page_prop(),
        "data": free_object("Shape data (Prop.*), e.g. {\"Owner\": \"QA\"}."),
        "wavejson": prop("string", "kind=waveform: WaveDrom WaveJSON, e.g. {\"signal\":[{\"name\":\"clk\",\"wave\":\"p...\"}]}."),
    });
    add_style_props(&mut p);
    tool(
        "add_shape",
        "Add shape",
        "Adds a basic shape (block, ellipse, decision diamond, free text) or a waveform/timing diagram (WaveJSON) \
         at x, y (centre, mm). Use for block diagrams and labels; use place_symbol for schematic components.",
        object(p, &[]),
        Effect::Edits,
        add_shape_tool,
    )
}

fn update_shape() -> Tool {
    let mut p = json!({
        "id": prop("string", "Shape id."),
        "text": prop("string", "New text."),
        "x": prop("number", "New centre x (mm)."),
        "y": prop("number", "New centre y (mm)."),
        "w": prop("number", "New width (mm)."),
        "h": prop("number", "New height (mm)."),
        "angle": prop("number", "Rotation (degrees, clockwise)."),
        "refdes": prop("string", "Reference designator of a symbol (updates its label)."),
        "value": prop("string", "Value of a symbol (updates its label)."),
        "data": free_object("Shape data to set; null removes a field."),
        "cells": free_object("Raw ShapeSheet cells by name (advanced); null removes."),
    });
    add_style_props(&mut p);
    tool(
        "update_shape",
        "Update shape",
        "Changes text, position/size/rotation, style or shape data of an existing shape. Moving a shape keeps its \
         glued connectors attached.",
        object(p, &["id"]),
        Effect::Edits,
        update_shape_tool,
    )
}

fn connect() -> Tool {
    let mut p = json!({
        "from": endpoint_schema("begin"),
        "to": endpoint_schema("end"),
        "route": prop_enum(&["orthogonal", "straight"],
            "Routing style (default orthogonal: obstacle-avoiding right angles)."),
        "end_arrow": prop("boolean", "Arrow head at the end (default true; use false for schematic wires)."),
        "begin_arrow": prop("boolean", "Arrow head at the begin (default false)."),
        "text": prop("string", "Label on the connector."),
        "page": page_prop(),
    });
    add_style_props(&mut p);
    tool(
        "connect",
        "Connect",
        "Draws a connector (wire / signal line) between two shapes or points. For library symbols glue to a pin \
         by name or number (e.g. from regulator pin \"OUT\" to resistor pin 1); plain shapes use dynamic glue so \
         the router picks the best side. Signal flow goes from 'from' to 'to'.",
        object(p, &["from", "to"]),
        Effect::Edits,
        connect_tool,
    )
}

fn edit_tools() -> Vec<Tool> {
    vec![
        place_symbol(),
        add_shape(),
        update_shape(),
        tool(
            "delete_shapes",
            "Delete shapes",
            "Deletes shapes or connectors by id. Connectors glued to deleted shapes stay, unglued.",
            object(json!({ "ids": id_list("Shape ids.") }), &["ids"]),
            Effect::Edits,
            delete_shapes_tool,
        ),
        connect(),
        tool(
            "add_page",
            "Add page",
            "Adds a page (default A4 landscape 297 x 210 mm) at the end and makes it current.",
            object(
                json!({
                    "name": prop("string", "Page name."),
                    "width": prop("number", "Width in mm."),
                    "height": prop("number", "Height in mm."),
                    "activate": prop("boolean", "Make it the current page (default true)."),
                }),
                &[],
            ),
            Effect::Edits,
            add_page_tool,
        ),
    ]
}

fn session_tools() -> Vec<Tool> {
    vec![
        tool(
            "set_selection",
            "Set selection",
            "Selects shapes in the editor (all on one page; switches to that page). Empty list clears.",
            object(json!({ "ids": id_list("Shape ids.") }), &["ids"]),
            Effect::Selection,
            set_selection_tool,
        ),
        tool(
            "export",
            "Export",
            "Saves a copy of the drawing to an absolute path: .diagcraft (native), .vsdx, or the pages as \
             .svg / .png / .jpg (one file per page) / .pdf / .html (one file); with page, only that page. Only \
             when the user asks for a file.",
            object(
                json!({
                    "path": prop("string", "Absolute output path; the extension selects the format."),
                    "page": page_prop(),
                }),
                &["path"],
            ),
            Effect::Files,
            export_tool,
        ),
        tool(
            "undo",
            "Undo",
            "Undoes the last tool call of the current turn, or else the last undo step of the drawing.",
            object(json!({}), &[]),
            Effect::Edits,
            undo_tool,
        ),
        tool("redo", "Redo", "Redoes the last undone step.", object(json!({}), &[]), Effect::Edits, redo_tool),
    ]
}

/// Every tool (unsorted).
pub(crate) fn tools() -> Vec<Tool> {
    let mut out = read_tools();
    out.extend(edit_tools());
    out.extend(session_tools());
    out
}
