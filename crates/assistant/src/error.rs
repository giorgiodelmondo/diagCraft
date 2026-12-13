//! Why a request or a turn failed: the HTTP status and the API's `error.type` classified into an
//! [`ErrorKind`], with a message for the user. Classification branches on the status, `error.type`
//! and `error.details.error_code`, never on the message text (it may change).

use crate::credentials::ApiKey;
use serde_json::Value;
use std::fmt;

/// What went wrong, for the app to choose a reaction (e.g. back to onboarding on
/// [`ErrorKind::Authentication`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// No API key is configured.
    NoApiKey,
    /// The server could not be reached, or the connection broke.
    Network,
    /// 401 `authentication_error`: invalid or revoked key.
    Authentication,
    /// 402 `billing_error`.
    Billing,
    /// 403 `permission_error`.
    Permission,
    /// 404 `not_found_error` (e.g. a model not available to the organization).
    NotFound,
    /// 400 `invalid_request_error`.
    InvalidRequest,
    /// 413 `request_too_large`.
    RequestTooLarge,
    /// 429 `rate_limit_error`.
    RateLimited,
    /// 529 `overloaded_error`.
    Overloaded,
    /// 504 `timeout_error`.
    Timeout,
    /// 500 `api_error` and other 5xx.
    Server,
    /// The stream ended before `message_stop`.
    Incomplete,
    /// The response hit `max_tokens` with a tool call cut off.
    MaxTokens,
    /// The turn made more tool round trips than [`crate::Config::max_steps`].
    MaxSteps,
    /// Stopped by the user.
    Cancelled,
    /// Anything else.
    Other,
}

/// A failed request or turn. Never carries the API key: messages are redacted before they are
/// stored.
#[derive(Clone, PartialEq, Eq)]
pub struct AssistantError {
    pub kind: ErrorKind,
    /// The HTTP status; 0 when there was no HTTP response.
    pub status: u16,
    /// The API's `error.type` (`authentication_error`, ...); empty when not from the API.
    pub error_type: String,
    /// The API's (or the transport's) message.
    pub message: String,
}

impl fmt::Debug for AssistantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssistantError")
            .field("kind", &self.kind)
            .field("status", &self.status)
            .field("error_type", &self.error_type)
            .field("message", &self.message)
            .finish()
    }
}

impl fmt::Display for AssistantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.user_message())
    }
}

impl std::error::Error for AssistantError {}

fn kind_of(status: u16, error_type: &str) -> ErrorKind {
    match (status, error_type) {
        (_, "authentication_error") | (401, _) => ErrorKind::Authentication,
        (_, "billing_error") | (402, _) => ErrorKind::Billing,
        (_, "permission_error") | (403, _) => ErrorKind::Permission,
        (_, "not_found_error") | (404, _) => ErrorKind::NotFound,
        (_, "request_too_large") | (413, _) => ErrorKind::RequestTooLarge,
        (_, "rate_limit_error") | (429, _) => ErrorKind::RateLimited,
        (_, "overloaded_error") | (529, _) => ErrorKind::Overloaded,
        (_, "timeout_error") | (504, _) => ErrorKind::Timeout,
        (_, "api_error") => ErrorKind::Server,
        (_, "invalid_request_error") | (400, _) => ErrorKind::InvalidRequest,
        (500..=599, _) => ErrorKind::Server,
        _ => ErrorKind::Other,
    }
}

impl AssistantError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        AssistantError { kind, status: 0, error_type: String::new(), message: message.into() }
    }

    /// A transport failure (no HTTP response).
    pub fn network(message: impl Into<String>) -> Self {
        AssistantError { error_type: "network_error".into(), ..AssistantError::new(ErrorKind::Network, message) }
    }

    /// An HTTP error response: `{"type": "error", "error": {"type", "message", "details"}}`.
    pub fn from_response(status: u16, body: &[u8]) -> Self {
        let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let error = &json["error"];
        let error_type = error["type"].as_str().unwrap_or_default().to_owned();
        let mut message = error["message"].as_str().unwrap_or_default().to_owned();
        if message.is_empty() {
            message = String::from_utf8_lossy(&body[..body.len().min(300)]).trim().to_owned();
        }
        let mut kind = kind_of(status, &error_type);
        // A spend cap is a 429 whose error code says so: the user must act, waiting does not help.
        if error["details"]["error_code"].as_str() == Some("enforced_spend_limit_reached") {
            kind = ErrorKind::Billing;
        }
        AssistantError { kind, status, error_type, message }
    }

    /// An `event: error` inside a 200 stream (`overloaded_error`, `api_error`, ...).
    pub fn from_stream(error_type: &str, message: &str) -> Self {
        let status = match error_type {
            "overloaded_error" => 529,
            "rate_limit_error" => 429,
            "timeout_error" => 504,
            _ => 500,
        };
        AssistantError {
            kind: kind_of(status, error_type),
            status,
            error_type: error_type.to_owned(),
            message: message.to_owned(),
        }
    }

    /// Whether the same request may succeed when sent again (rate limit, overload, server error,
    /// network).
    pub fn retryable(&self) -> bool {
        matches!(
            self.kind,
            ErrorKind::Network
                | ErrorKind::RateLimited
                | ErrorKind::Overloaded
                | ErrorKind::Timeout
                | ErrorKind::Server
        )
    }

    /// A message for the user.
    pub fn user_message(&self) -> String {
        let m = &self.message;
        match self.kind {
            ErrorKind::NoApiKey => "No API key configured.".to_owned(),
            ErrorKind::Network => format!("Network error: {m}"),
            ErrorKind::Authentication => "The API key was rejected (invalid or revoked).".to_owned(),
            ErrorKind::Billing => format!("Billing problem: the account has no usable credit ({m})."),
            ErrorKind::Permission => format!("Permission denied for this API key: {m}"),
            ErrorKind::NotFound => format!("Not found (is the model available to your organization?): {m}"),
            ErrorKind::RateLimited => "Rate limited - try again in a moment.".to_owned(),
            ErrorKind::Overloaded => "The API is overloaded - try again shortly.".to_owned(),
            ErrorKind::Timeout => "The request timed out on the server - try again.".to_owned(),
            ErrorKind::RequestTooLarge => format!("The request is too large: {m}"),
            ErrorKind::Server => format!("Anthropic API error ({}): {m}", self.status),
            ErrorKind::Incomplete => format!("The response ended early: {m}"),
            ErrorKind::MaxTokens => "The response hit the output limit before a tool call was complete.".to_owned(),
            ErrorKind::MaxSteps | ErrorKind::Cancelled => m.clone(),
            ErrorKind::InvalidRequest | ErrorKind::Other => {
                format!("Request failed ({} {}): {m}", self.status, self.error_type)
            }
        }
    }

    /// The error with every occurrence of `key` masked (a server or transport message never
    /// should contain it, but nothing that leaves this crate may).
    pub(crate) fn redacted(mut self, key: &ApiKey) -> Self {
        self.message = key.redact(&self.message);
        self
    }
}
