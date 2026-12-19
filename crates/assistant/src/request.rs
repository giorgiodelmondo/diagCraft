//! The request: models, [`Config`], the system prompt and the body of `POST /v1/messages`.
//!
//! The prefix is kept byte-stable for prompt caching (render order tools -> system -> messages):
//! the tools come sorted by name from [`diagcraft_tools::ToolSet`], the system prompt is constant
//! text, and per-turn context goes in the user message. Breakpoints: the last tool, the system
//! prompt, and the top-level automatic breakpoint for the growing conversation.

use crate::credentials::ApiKey;
use crate::transport::{DEFAULT_BASE_URL, HttpRequest, messages_url, request_headers};
use serde_json::{Value, json};
use std::time::Duration;

/// A model the assistant offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelChoice {
    pub id: &'static str,
    pub label: &'static str,
}

/// The default model.
pub const DEFAULT_MODEL: &str = "claude-sonnet-5-5";

/// The models offered, default first.
pub const MODELS: &[ModelChoice] = &[
    ModelChoice { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5 (balanced, default)" },
    ModelChoice { id: "claude-opus-5-5", label: "Claude Opus 5.5 (most capable)" },
    ModelChoice { id: "claude-haiku-5-5", label: "Claude Haiku 5.5 (fastest, cheapest)" },
];

/// The beta that enables `fallbacks: "default"`.
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// Whether `model` supports server-side refusal fallbacks (`fallbacks: "default"`). Claude Haiku
/// 5.5 has none.
pub fn supports_server_fallback(model: &str) -> bool {
    matches!(model, "claude-sonnet-5-5" | "claude-opus-5-5")
}

/// Request settings. Changing the model or the effort between requests invalidates the prompt
/// cache, so change them between conversations rather than inside one.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub model: String,
    /// `output_config.effort`; `None` sends nothing (the model's default). `medium` is the
    /// recommended start for multistep tool use on these models.
    pub effort: Option<String>,
    /// Streaming gives the model room: thinking counts toward it.
    pub max_tokens: u32,
    /// `fallbacks: "default"` (with its beta header) on models that support it.
    pub server_fallbacks: bool,
    /// Requests per turn (tool round trips).
    pub max_steps: u32,
    /// Retries of a request that failed before anything streamed (429, 5xx, 529, network).
    pub max_retries: u32,
    /// The first retry's delay; it doubles each retry.
    pub retry_delay: Duration,
    pub base_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            model: DEFAULT_MODEL.to_owned(),
            effort: Some("medium".to_owned()),
            max_tokens: 64_000,
            server_fallbacks: true,
            max_steps: 30,
            max_retries: 2,
            retry_delay: Duration::from_secs(2),
            base_url: DEFAULT_BASE_URL.to_owned(),
        }
    }
}

impl Config {
    /// The `anthropic-beta` values.
    pub fn betas(&self) -> Vec<&'static str> {
        if self.server_fallbacks && supports_server_fallback(&self.model) { vec![FALLBACK_BETA] } else { Vec::new() }
    }

    /// The streaming request body over `tools` (Messages API definitions) and `messages`.
    pub fn body(&self, tools: &[Value], messages: &[Value]) -> Value {
        let ephemeral = json!({ "type": "ephemeral" });
        let mut body = json!({
            "model": self.model,
            "max_tokens": self.max_tokens,
            "stream": true,
            "system": [{ "type": "text", "text": SYSTEM_PROMPT, "cache_control": ephemeral }],
            "messages": messages,
            // Summaries make the progress notes between tool calls readable in the panel.
            "thinking": { "type": "adaptive", "display": "summarized" },
            "cache_control": ephemeral,
        });
        if !tools.is_empty() {
            let mut tools = tools.to_vec();
            if let Some(last) = tools.last_mut() {
                last["cache_control"] = ephemeral.clone();
            }
            body["tools"] = Value::Array(tools);
        }
        if let Some(effort) = &self.effort {
            body["output_config"] = json!({ "effort": effort });
        }
        if self.server_fallbacks && supports_server_fallback(&self.model) {
            body["fallbacks"] = json!("default");
        }
        body
    }

    /// The HTTP request for `body`.
    pub fn http_request(&self, key: &ApiKey, body: &Value) -> HttpRequest {
        HttpRequest {
            url: messages_url(&self.base_url),
            headers: request_headers(key, &self.betas()),
            body: body.to_string().into_bytes(),
        }
    }
}

/// The system prompt: constant (cached together with the tools). The current page and selection
/// go in the user message ([`crate::drawing_context`]).
pub const SYSTEM_PROMPT: &str = "\
You are Claude, built into DiagCraft, a desktop diagram editor that also opens and saves VSDX files, for \
diagrams of all kinds: block diagrams, flowcharts, electrical and electronic schematics, single-line power \
diagrams, network and instrumentation drawings, and timing diagrams. You help the user create and edit the \
drawing that is open in the editor by calling the tools provided. Your changes are applied live; afterwards \
the user can keep or undo everything you did in one step, so act directly instead of asking for permission \
for ordinary edits.

# Drawing model
- A drawing has pages; each page has shapes (blocks, text, library symbols, waveforms) and connectors. Every \
shape has a stable id; get ids from describe_page, get_selection, place_symbol and add_shape.
- Units are millimetres. The origin is the top-left corner of the page and y grows downwards. Shape positions \
(x, y) are the centre of the shape. An A4 landscape page is 297 x 210 mm.
- Shapes carry shape data (named fields stored in cells Prop.*, as in VSDX files). Library symbols also have a reference \
designator (e.g. R1, U2) and a value shown in their label.
- Connectors glue to shapes: to a pin of a library symbol (by pin name like IN/OUT or by number), or \
anywhere on the outline of a plain shape (dynamic glue lets the router choose the side). The orthogonal router \
avoids shapes automatically; you do not place bends.
- Timing diagrams are waveform shapes: add_shape with kind=waveform and WaveDrom WaveJSON.

# Component library
- Always use search_symbols before place_symbol; never invent symbol ids. The libraries cover electronics \
(passives, semiconductors, ICs, logic), electrical/power (single-line diagrams, protection, motors), \
instruments and networks. Symbols follow IEC 60617 or IEEE 315/ANSI depending on the document style; do not \
mix conventions in your own labels.
- When the user gives part values or ratings, set them with the 'value' and 'data' arguments.

# Layout conventions
- Signal and process flow left to right (inputs on the left, outputs on the right); supplies and control \
inputs come from above or below. Keep about 15-25 mm between neighbouring symbols, align the symbols of one \
chain on the same y, and keep everything inside the page with a 10 mm margin.
- For schematic wires set end_arrow=false; for block diagrams and flowcharts the default arrow shows direction.
- When editing an existing drawing, call describe_page (or get_selection when the user refers to 'this' or \
'the selected') first, and preserve what you were not asked to change.
- After building or rearranging more than a few shapes, check the result with describe_page or \
screenshot_page and fix overlaps or unconnected pins.

# Tools
- undo takes back your last tool call of this turn.
- export writes files; only use it when the user asks for a file.
- Tool errors come back as JSON with a code and a message; correct the call instead of repeating it.
- A <drawing_context> block in the user's message describes the current page and selection when the message \
was sent; it may be out of date after your edits.

# Replies
Before a longer series of edits, say in one line what you are about to do. Finish with a short summary of \
what you changed (and any assumptions such as part values). Use Markdown sparingly: short paragraphs, bullet \
lists and tables are fine. Answer questions about the drawing or about engineering directly when no edit is \
needed.";
