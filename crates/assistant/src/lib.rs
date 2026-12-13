//! DiagCraft's in-app AI assistant core (no UI): the Anthropic Messages API over raw HTTP
//! (streaming SSE), the conversation and its tool-use loop over [`diagcraft_tools`], the API key
//! in the system keychain, the onboarding state machine and the per-document opt-in.
//!
//! Ported from lDiagrams `src/ai/Anthropic`, `Assistant` and `Credentials` (without RF content).
//!
//! Threading: the editor lives on the UI thread, the network work on a thread per turn.
//! [`Assistant::send`] starts a turn; [`Assistant::poll`] returns [`Event`]s; tool calls arrive as
//! [`Event::ToolCalls`] and go back with [`Assistant::submit_tool_results`];
//! [`Event::TurnDone`] ends the turn. [`AssistantSession`] does the editor part (one [`diagcraft_tools::Turn`]
//! per assistant turn = one undo step); [`HeadlessAssistant`] runs a whole turn synchronously.
//!
//! The network is behind the [`Transport`] trait ([`UreqTransport`] for real), so tests replay
//! recorded streams. The API key is an [`ApiKey`]: masked in `Debug`, sent only as `x-api-key`.

mod assistant;
mod consent;
mod conversation;
mod credentials;
mod error;
mod onboarding;
mod request;
mod session;
pub mod sse;
mod stream;
mod transport;
mod turn_loop;

pub use assistant::{Assistant, SendError, Waker};
pub use consent::{CONSENT_KEY, assistant_allowed, document_consent, set_document_consent};
pub use conversation::{Conversation, MAX_IMAGES, MAX_MESSAGES, Refusal, StopReason, ToolOutcome, ToolUse, TurnEnd};
pub use credentials::{
    API_KEY_ENV, ApiKey, EnvFn, KEYCHAIN_SERVICE, KEYCHAIN_USER, KeySource, KeyState, KeyringStore, MemoryStore,
    SecretStore, mask_key, resolve_api_key, system_env,
};
pub use error::{AssistantError, ErrorKind};
pub use onboarding::{
    Onboarding, OnboardingEvent, OnboardingState, Outcome, PROBE_MODEL, classify, describe, validate_key,
};
pub use request::{Config, DEFAULT_MODEL, FALLBACK_BETA, MODELS, ModelChoice, SYSTEM_PROMPT, supports_server_fallback};
pub use session::{
    AssistantSession, HeadlessAssistant, assistant_toolset, drawing_context, run_tool_calls, turn_label,
};
pub use stream::{Accumulator, Step, Usage, stream_message};
pub use transport::{
    API_VERSION, DEFAULT_BASE_URL, HttpRequest, HttpResponse, Transport, UreqTransport, messages_url, request_headers,
};
pub use turn_loop::Event;
