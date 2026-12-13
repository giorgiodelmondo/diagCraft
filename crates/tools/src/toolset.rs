//! The tool registry and its dispatch: [`ToolSet`] holds the definitions, the symbol catalog and
//! the session's options; [`ToolSet::call`] validates the arguments and runs a tool against an
//! [`Editor`].

use crate::result::{ErrorCode, Image, ToolError, ToolResult};
use crate::schema;
use crate::turn::Turn;
use craft::mcp::roots::{Access, Roots};
use diagcraft_engine::Editor;
use diagcraft_library::Catalog;
use diagcraft_model::Document;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a tool may do, for approval prompts (MCP annotations) and the busy guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Only looks.
    ReadOnly,
    /// Changes the editor's page or selection, not the drawing.
    Selection,
    /// Changes the drawing, undoably.
    Edits,
    /// Writes files.
    Files,
}

/// A tool's definition.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// A JSON Schema object (the subset [`crate::schema`] knows).
    pub input_schema: Value,
    pub effect: Effect,
    /// Removes or overwrites what is there (delete_shapes, update_shape).
    pub destructive: bool,
}

impl ToolSpec {
    /// Whether the tool changes the drawing.
    pub fn mutates(&self) -> bool {
        self.effect == Effect::Edits
    }

    /// The Messages API definition: `{name, description, input_schema}` (plus
    /// `eager_input_streaming` when asked).
    pub fn to_anthropic(&self, eager_input_streaming: bool) -> Value {
        let mut o = json!({ "name": self.name, "description": self.description, "input_schema": self.input_schema });
        if eager_input_streaming {
            o["eager_input_streaming"] = Value::Bool(true);
        }
        o
    }

    /// The MCP `Tool`: `{name, title, description, inputSchema, annotations}`.
    pub fn to_mcp(&self) -> Value {
        let read_only = self.effect == Effect::ReadOnly;
        let mut annotations = json!({ "title": self.title, "readOnlyHint": read_only, "openWorldHint": false });
        if read_only {
            annotations["idempotentHint"] = Value::Bool(true);
        } else {
            annotations["destructiveHint"] = Value::Bool(self.destructive || self.effect == Effect::Files);
        }
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": self.input_schema,
            "annotations": annotations,
        })
    }
}

/// Where tools may read and write files.
#[derive(Clone, Debug, Default)]
pub enum FileAccess {
    /// No file access: export is disabled.
    #[default]
    Denied,
    /// Inside the read / write roots only (the MCP server).
    Roots(Roots),
    /// Any absolute path (the in-app assistant, acting for the user in front of it).
    Unrestricted,
}

impl FileAccess {
    /// `path` (absolute) as it may be used for `access`, or why not.
    pub fn check(&self, path: &Path, access: Access) -> Result<PathBuf, ToolError> {
        if !path.is_absolute() {
            return Err(ToolError::invalid("path must be absolute"));
        }
        match self {
            FileAccess::Denied => {
                Err(ToolError::new(ErrorCode::Disabled, format!("file access is disabled in this session ({access})")))
            }
            FileAccess::Roots(roots) => {
                roots.check(path, access).map_err(|e| ToolError::new(ErrorCode::Forbidden, e.to_string()))
            }
            FileAccess::Unrestricted => Ok(path.to_path_buf()),
        }
    }
}

/// Session options of a [`ToolSet`].
#[derive(Clone, Debug)]
pub struct ToolOptions {
    /// Where export may write.
    pub files: FileAccess,
    /// Undo steps are labelled `<prefix>: <tool title>`.
    pub label_prefix: String,
}

impl Default for ToolOptions {
    fn default() -> Self {
        ToolOptions { files: FileAccess::Denied, label_prefix: "Claude".to_owned() }
    }
}

pub(crate) type Handler = fn(&mut Call<'_>, &Value) -> Result<Value, ToolError>;

pub(crate) struct Tool {
    pub spec: ToolSpec,
    pub handler: Handler,
}

/// The tools, shared by the MCP server, the in-app assistant and the running app.
pub struct ToolSet {
    catalog: Arc<Catalog>,
    options: ToolOptions,
    tools: Vec<Tool>,
}

impl ToolSet {
    /// The tools over `catalog` (search_symbols, place_symbol) with default options (no file
    /// access).
    pub fn new(catalog: Arc<Catalog>) -> Self {
        ToolSet::with_options(catalog, ToolOptions::default())
    }

    pub fn with_options(catalog: Arc<Catalog>, options: ToolOptions) -> Self {
        let mut tools = crate::defs::tools();
        tools.sort_by_key(|t| t.spec.name);
        ToolSet { catalog, options, tools }
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Replaces the catalog (libraries imported or removed).
    pub fn set_catalog(&mut self, catalog: Arc<Catalog>) {
        self.catalog = catalog;
    }

    pub fn options(&self) -> &ToolOptions {
        &self.options
    }

    pub fn set_options(&mut self, options: ToolOptions) {
        self.options = options;
    }

    /// Every tool's definition, sorted by name (stable, for prompt caching).
    pub fn list(&self) -> Vec<&ToolSpec> {
        self.tools.iter().map(|t| &t.spec).collect()
    }

    /// The Messages API `tools` array.
    pub fn anthropic_tools(&self, eager_input_streaming: bool) -> Vec<Value> {
        self.tools.iter().map(|t| t.spec.to_anthropic(eager_input_streaming)).collect()
    }

    /// The MCP `tools/list` array.
    pub fn mcp_tools(&self) -> Vec<Value> {
        self.tools.iter().map(|t| t.spec.to_mcp()).collect()
    }

    fn tool(&self, name: &str) -> Option<&Tool> {
        self.tools
            .iter()
            .find(|t| t.spec.name == name)
            // models occasionally vary the case of tool names
            .or_else(|| self.tools.iter().find(|t| t.spec.name.eq_ignore_ascii_case(name)))
    }

    /// The definition of tool `name` (exact, else ignoring case).
    pub fn find(&self, name: &str) -> Option<&ToolSpec> {
        self.tool(name).map(|t| &t.spec)
    }

    /// Runs tool `name` with `args` (an object; null = no arguments) against `editor`. A call that
    /// changes the drawing is one undo step labelled after the tool; a failed call leaves the
    /// drawing unchanged.
    pub fn call(&self, editor: &mut Editor, name: &str, args: &Value) -> Result<ToolResult, ToolError> {
        self.run(editor, None, name, args)
    }

    /// [`ToolSet::call`] inside an open [`Turn`]: the change joins the turn's single undo step,
    /// and `undo` takes back the turn's last call.
    pub fn call_in_turn(
        &self,
        turn: &mut Turn,
        editor: &mut Editor,
        name: &str,
        args: &Value,
    ) -> Result<ToolResult, ToolError> {
        self.run(editor, Some(turn), name, args)
    }

    fn run(
        &self,
        editor: &mut Editor,
        turn: Option<&mut Turn>,
        name: &str,
        args: &Value,
    ) -> Result<ToolResult, ToolError> {
        let Some(tool) = self.tool(name) else {
            let names: Vec<&str> = self.tools.iter().map(|t| t.spec.name).collect();
            let name: String = name.chars().take(64).collect();
            return Err(ToolError::new(
                ErrorCode::UnknownTool,
                format!("unknown tool '{name}' (tools: {})", names.join(", ")),
            ));
        };
        let empty = json!({});
        let args = if args.is_null() { &empty } else { args };
        schema::validate(args, &tool.spec.input_schema).map_err(ToolError::invalid)?;
        let label = format!("{}: {}", self.options.label_prefix, tool.spec.title);
        let mut call = Call { set: self, editor, turn, label, changed: false, image: None };
        let data = (tool.handler)(&mut call, args)?;
        Ok(ToolResult { data, image: call.image, changed: call.changed })
    }
}

/// One running tool call: the editor, the open turn, and what the call produced.
pub(crate) struct Call<'a> {
    pub set: &'a ToolSet,
    pub editor: &'a mut Editor,
    pub turn: Option<&'a mut Turn>,
    label: String,
    pub changed: bool,
    pub image: Option<Image>,
}

impl Call<'_> {
    pub fn doc(&self) -> &Document {
        self.editor.session.document()
    }

    /// Runs `f` on a copy of the drawing and keeps the copy only when `f` succeeds: one undo step
    /// (or one step of the open turn) when it changed anything. Call it at most once per tool.
    pub fn apply<R>(&mut self, f: impl FnOnce(&mut Document) -> Result<R, ToolError>) -> Result<R, ToolError> {
        let current = self.doc().clone();
        let mut doc = current.clone();
        let result = f(&mut doc)?;
        if doc != current {
            match self.turn.as_deref_mut() {
                Some(turn) => turn.push(self.editor, current, doc),
                None => {
                    self.editor.cancel();
                    self.editor.session.edit(&self.label, move |d| *d = doc);
                }
            }
            self.changed = true;
        }
        Ok(result)
    }

    /// Shows page `index`, keeping an open turn's changes.
    pub fn show_page(&mut self, index: usize) {
        if index == self.editor.page_index() {
            return;
        }
        let doc = self.doc().clone();
        self.editor.set_page(index); // cancels a gesture, and so the turn's preview
        if self.turn.is_some() && self.doc() != &doc {
            self.editor.session.preview_replace(doc);
        }
    }
}
