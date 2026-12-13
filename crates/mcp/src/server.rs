//! The MCP server over a headless editor.

use crate::options::Options;
use craft::mcp::roots::{Access, Roots};
use craft::mcp_server::{Info, Options as ServerOptions, Server, Tools};
use diagcraft_engine::{Editor, Session};
use diagcraft_library::Catalog;
use diagcraft_model::Document;
use diagcraft_tools::{ErrorCode, FileAccess, ToolError, ToolOptions, ToolSet, mcp_result};
use serde_json::Value;
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::Arc;

/// Who the server says it is at `initialize`; requests up to 64 MiB (as lDiagrams).
pub const INFO: Info =
    Info { name: "diagcraft", title: "DiagCraft", version: env!("CARGO_PKG_VERSION"), max_line: 64 << 20 };

/// What every client is told at `initialize` about the drawing and the tools (lDiagrams' text
/// without RF), before what it says about files.
pub(crate) const GUIDE: &str = "DiagCraft is a diagram editor for electrical and electronic engineering: block \
     diagrams, schematics, flowcharts and timing diagrams (a Visio alternative). Units are millimetres, origin at the \
     top-left of the page, y grows downwards; an A4 landscape page is 297 x 210 mm. Typical workflow: list_pages / \
     describe_page to see the drawing, search_symbols then place_symbol for components, add_shape for plain blocks, \
     labels and waveforms, connect to wire pins (by pin name or number) or shapes, screenshot_page to check the \
     layout. Lay signal chains out left to right with about 15-25 mm between symbols. Each tools/call that changes \
     the drawing is one undo step; undo reverts the last one.";

/// What every client is told at `initialize`, with the roots.
pub fn instructions(roots: &Roots) -> String {
    format!("{GUIDE} export writes only inside the write roots ({}).", roots.describe())
}

/// DiagCraft's tools on one headless editor, served by craft's [`Server`].
pub struct DiagTools {
    tools: ToolSet,
    editor: Editor,
    /// The MCP `tools/list` array (fixed).
    listing: Vec<Value>,
    roots: Roots,
    busy: Option<Box<dyn Fn() -> Option<String>>>,
}

impl DiagTools {
    /// The tools over `catalog` on a new editor over `doc`; files only inside `roots`.
    pub fn new(catalog: Arc<Catalog>, roots: Roots, doc: Document) -> Self {
        let options = ToolOptions { files: FileAccess::Roots(roots.clone()), ..ToolOptions::default() };
        let tools = ToolSet::with_options(catalog, options);
        let listing = tools.mcp_tools();
        DiagTools { tools, editor: Editor::new(Session::new(doc)), listing, roots, busy: None }
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn editor_mut(&mut self) -> &mut Editor {
        &mut self.editor
    }

    pub fn tools(&self) -> &ToolSet {
        &self.tools
    }

    /// Refuses calls that change the drawing while `busy` gives a reason (the in-app assistant is
    /// working, in attach mode).
    pub fn set_busy(&mut self, busy: Option<Box<dyn Fn() -> Option<String>>>) {
        self.busy = busy;
    }
}

impl Tools for DiagTools {
    fn instructions(&self) -> String {
        instructions(&self.roots)
    }

    fn list(&mut self) -> Vec<Value> {
        self.listing.clone()
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        let mutates = self.tools.find(name).is_some_and(|t| t.mutates());
        if let Some(reason) = self.busy.as_ref().filter(|_| mutates).and_then(|busy| busy()) {
            return ToolError::new(ErrorCode::Busy, reason).mcp_result();
        }
        let outcome = self.tools.call(&mut self.editor, name, args);
        if let Err(e) = &outcome {
            log::info!("tool {name} failed: {e}");
        }
        mcp_result(&outcome)
    }
}

/// Reads the drawing at `path` (native, lDiagrams or Visio), which must lie inside a read root.
pub fn open_drawing(path: &Path, roots: &Roots) -> Result<Document, String> {
    let path = roots.check(path, Access::Read).map_err(|e| e.to_string())?;
    if diagcraft_vsdx::is_visio_file(&path) {
        let imported = diagcraft_vsdx::read::read_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for w in &imported.warnings {
            log::warn!("{}: {w}", path.display());
        }
        Ok(imported.document)
    } else {
        diagcraft_io::file::open(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Serves `input` / `output` until `input` closes, with `catalog` and the drawing and roots of
/// `options`. Errors: roots that cannot be used, a drawing that cannot be opened, I/O.
pub fn serve(options: &Options, catalog: Arc<Catalog>, input: impl BufRead, output: impl Write) -> Result<(), String> {
    let roots = Roots::required(&options.read_roots, &options.write_roots).map_err(|e| e.to_string())?;
    let doc = match &options.open {
        Some(path) => open_drawing(path, &roots)?,
        None => Document::default(),
    };
    let tools = DiagTools::new(catalog, roots, doc);
    let server_options = ServerOptions { tool_errors_as_results: true, strict_request_ids: true, website_url: None };
    let mut server = Server::new(INFO, tools).with_options(server_options);
    server.serve(input, output).map_err(|e| format!("MCP stdio: {e}"))
}

/// [`serve`] on this process's stdin / stdout (only JSON-RPC goes to stdout).
pub fn serve_stdio(options: &Options, catalog: Arc<Catalog>) -> Result<(), String> {
    serve(options, catalog, std::io::stdin().lock(), std::io::stdout().lock())
}
