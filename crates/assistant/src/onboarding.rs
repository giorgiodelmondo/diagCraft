//! First-run onboarding of the assistant panel and API key validation.
//!
//! States: no key -> [`OnboardingState::Onboarding`]; [`Onboarding::submit_key`] ->
//! [`OnboardingState::Validating`] -> (usable) key saved, [`OnboardingState::Chat`] / (not
//! usable) back to Onboarding with a message; a key from `ANTHROPIC_API_KEY` -> Chat (with a
//! note); removing the stored key -> Onboarding unless the environment has one.

use crate::credentials::{ApiKey, EnvFn, KeySource, KeyState, SecretStore, resolve_api_key, system_env};
use crate::error::{AssistantError, ErrorKind};
use crate::transport::{DEFAULT_BASE_URL, HttpRequest, Transport, messages_url, request_headers};
use std::fmt;
use std::io::Read;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The model of the validation probe.
pub const PROBE_MODEL: &str = "claude-haiku-5-5";

/// What a validation request found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    InvalidKey,
    NoCredit,
    Permission,
    /// The key works (rate limited right now).
    RateLimited,
    Network,
    Server,
    Other,
}

impl Outcome {
    /// Whether the key can be used (and saved).
    pub fn usable(self) -> bool {
        matches!(self, Outcome::Ok | Outcome::RateLimited)
    }
}

/// Classifies a validation response (status 200 or an error).
pub fn classify(status: u16, error: Option<&AssistantError>) -> Outcome {
    if status == 200 {
        return Outcome::Ok;
    }
    match error.map(|e| e.kind) {
        Some(ErrorKind::Network) => Outcome::Network,
        Some(ErrorKind::Authentication) => Outcome::InvalidKey,
        Some(ErrorKind::Billing) => Outcome::NoCredit,
        Some(ErrorKind::Permission) => Outcome::Permission,
        Some(ErrorKind::RateLimited) => Outcome::RateLimited,
        Some(ErrorKind::Overloaded | ErrorKind::Server | ErrorKind::Timeout) => Outcome::Server,
        // Authenticated: the probe request itself was refused.
        Some(ErrorKind::InvalidRequest | ErrorKind::NotFound) => Outcome::Ok,
        _ => Outcome::Other,
    }
}

/// A message for the user.
pub fn describe(outcome: Outcome, error: Option<&AssistantError>) -> String {
    let message = error.map(|e| e.message.as_str()).unwrap_or_default();
    let status = error.map_or(0, |e| e.status);
    match outcome {
        Outcome::Ok => "Connected - the key works.".to_owned(),
        Outcome::InvalidKey => {
            "This API key is not valid (check that you copied all of it, or create a new one).".to_owned()
        }
        Outcome::NoCredit => {
            "The key is valid but the account has no credit. Add credit in the Claude Console (Billing).".to_owned()
        }
        Outcome::Permission => format!("The key is not allowed to use the Messages API: {message}"),
        Outcome::RateLimited => "The key is valid (rate limited right now).".to_owned(),
        Outcome::Network => format!("Could not reach api.anthropic.com: {message}"),
        Outcome::Server => format!("Anthropic API error ({status}); try again in a moment."),
        Outcome::Other => format!("Unexpected response ({status}): {message}"),
    }
}

/// Checks `key` with one minimal request: `POST /v1/messages` with `max_tokens: 0` (no output
/// tokens) on [`PROBE_MODEL`]. Blocking.
pub fn validate_key(http: &dyn Transport, base_url: &str, key: &ApiKey) -> (Outcome, String) {
    let body = serde_json::json!({
        "model": PROBE_MODEL,
        "max_tokens": 0,
        "messages": [{ "role": "user", "content": "ping" }],
    });
    let request = HttpRequest {
        url: messages_url(base_url),
        headers: request_headers(key, &[]),
        body: body.to_string().into_bytes(),
    };
    let (status, error) = match http.post(&request) {
        Err(e) => (0, Some(AssistantError::network(e))),
        Ok(r) if r.status == 200 => (200, None),
        Ok(r) => {
            let mut body = Vec::new();
            let _ = r.body.take(64 * 1024).read_to_end(&mut body);
            (r.status, Some(AssistantError::from_response(r.status, &body)))
        }
    };
    let error = error.map(|e| e.redacted(key));
    let outcome = classify(status, error.as_ref());
    (outcome, key.redact(&describe(outcome, error.as_ref())))
}

/// The panel's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnboardingState {
    /// Ask for a key.
    Onboarding,
    /// A submitted key is being checked.
    Validating,
    /// A key is configured.
    Chat,
}

/// What [`Onboarding::poll`] reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnboardingEvent {
    /// The key works and was saved.
    Validated(String),
    /// The key was not saved; the message says why.
    Failed(String),
}

struct Pending {
    key: ApiKey,
    result: Receiver<(Outcome, String)>,
}

/// The onboarding state machine. Owned by the UI thread; validation runs on a thread.
pub struct Onboarding {
    store: Box<dyn SecretStore>,
    http: Arc<dyn Transport>,
    env: Box<EnvFn>,
    base_url: String,
    key: KeyState,
    state: OnboardingState,
    error: Option<String>,
    pending: Option<Pending>,
}

impl fmt::Debug for Onboarding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Onboarding")
            .field("state", &self.state)
            .field("key", &self.key)
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl Onboarding {
    /// Reads the key from the environment and `store`.
    pub fn new(store: Box<dyn SecretStore>, http: Arc<dyn Transport>) -> Self {
        Onboarding::with_env(store, http, Box::new(system_env))
    }

    /// With an injected environment (tests).
    pub fn with_env(store: Box<dyn SecretStore>, http: Arc<dyn Transport>, env: Box<EnvFn>) -> Self {
        let mut o = Onboarding {
            store,
            http,
            env,
            base_url: DEFAULT_BASE_URL.to_owned(),
            key: KeyState { source: KeySource::None, key: None, store_error: None },
            state: OnboardingState::Onboarding,
            error: None,
            pending: None,
        };
        o.refresh();
        o
    }

    pub fn set_base_url(&mut self, url: &str) {
        url.clone_into(&mut self.base_url);
    }

    /// Resolves the key again (environment first, then the store).
    pub fn refresh(&mut self) {
        self.key = resolve_api_key(Some(&*self.store), &*self.env);
        if self.pending.is_none() {
            self.state = if self.key.valid() { OnboardingState::Chat } else { OnboardingState::Onboarding };
        }
    }

    pub fn state(&self) -> OnboardingState {
        self.state
    }

    pub fn key_state(&self) -> &KeyState {
        &self.key
    }

    /// The key to send requests with.
    pub fn api_key(&self) -> Option<&ApiKey> {
        self.key.key.as_ref()
    }

    /// Where the key comes from, masked: e.g. "Using ANTHROPIC_API_KEY from the environment (••••1234)".
    pub fn note(&self) -> String {
        let masked = self.key.key.as_ref().map(ApiKey::masked).unwrap_or_default();
        match self.key.source {
            KeySource::Environment => format!(
                "Using ANTHROPIC_API_KEY from the environment ({masked}); it takes precedence over a saved key."
            ),
            KeySource::Stored => format!("Using the saved API key {masked} ({}).", self.store.backend_name()),
            KeySource::None => match &self.key.store_error {
                Some(e) => format!("No API key configured (the {} could not be read: {e}).", self.store.backend_name()),
                None => "No API key configured.".to_owned(),
            },
        }
    }

    /// The last validation or storage error.
    pub fn last_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The store's name, e.g. "Windows Credential Manager".
    pub fn store_name(&self) -> String {
        self.store.backend_name()
    }

    /// Starts checking `key` (on a thread); it is saved only if it works. False when nothing
    /// was started (empty key, or a check already running).
    pub fn submit_key(&mut self, key: &str) -> bool {
        let Some(key) = ApiKey::new(key) else {
            self.error = Some("Paste an API key first.".to_owned());
            return false;
        };
        if self.pending.is_some() {
            return false;
        }
        let (tx, result) = channel();
        let http = self.http.clone();
        let base = self.base_url.clone();
        let probe = key.clone();
        let spawned = std::thread::Builder::new().name("diagcraft-key-check".into()).spawn(move || {
            let _ = tx.send(validate_key(&*http, &base, &probe));
        });
        if let Err(e) = spawned {
            self.error = Some(format!("Could not check the key: {e}"));
            return false;
        }
        self.pending = Some(Pending { key, result });
        self.state = OnboardingState::Validating;
        true
    }

    /// Finishes a validation that has completed.
    pub fn poll(&mut self) -> Option<OnboardingEvent> {
        let pending = self.pending.as_ref()?;
        let (outcome, message) = match pending.result.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => (Outcome::Other, "The key check stopped unexpectedly.".to_owned()),
        };
        let pending = self.pending.take()?;
        if !outcome.usable() {
            return Some(self.fail(message));
        }
        if let Err(e) = self.store.write(pending.key.expose()) {
            let e = pending.key.redact(&e);
            return Some(
                self.fail(format!("The key works but could not be saved in the {}: {e}", self.store.backend_name())),
            );
        }
        self.error = None;
        self.refresh();
        Some(OnboardingEvent::Validated(message))
    }

    /// A failed check: nothing saved; back to the form (or to the chat with the key in use).
    fn fail(&mut self, message: String) -> OnboardingEvent {
        self.error = Some(message.clone());
        self.refresh();
        OnboardingEvent::Failed(message)
    }

    /// Removes the stored key.
    pub fn remove_stored_key(&mut self) -> Result<(), String> {
        let r = self.store.remove();
        self.refresh();
        r
    }
}
