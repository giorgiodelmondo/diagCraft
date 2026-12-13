//! The Anthropic API key: kept in the system keychain (service "DiagCraft"), with the
//! `ANTHROPIC_API_KEY` environment variable taking precedence. The key is an [`ApiKey`], whose
//! `Debug` shows only its last four characters; it is sent as the `x-api-key` header and nowhere
//! else, and never logged.

use std::fmt;

/// The keychain service name.
pub const KEYCHAIN_SERVICE: &str = "DiagCraft";
/// The keychain entry (user) name.
pub const KEYCHAIN_USER: &str = "anthropic-api-key";
/// The environment variable that overrides the stored key.
pub const API_KEY_ENV: &str = "ANTHROPIC_API_KEY";

/// `"sk-ant-...WXYZ"` -> `"••••WXYZ"` (last four characters only); empty stays empty.
pub fn mask_key(key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = key.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(4)..].iter().collect();
    format!("••••{tail}")
}

/// An API key. Not `Display`; `Debug` is masked; [`ApiKey::expose`] is for the auth header only.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    /// The trimmed key, or `None` when it is empty.
    pub fn new(key: &str) -> Option<ApiKey> {
        let key = key.trim();
        (!key.is_empty()).then(|| ApiKey(key.to_owned()))
    }

    /// The key itself, for the `x-api-key` header and the keychain.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// `"••••WXYZ"`.
    pub fn masked(&self) -> String {
        mask_key(&self.0)
    }

    /// `text` with every occurrence of the key masked.
    pub fn redact(&self, text: &str) -> String {
        if self.0.len() < 4 || !text.contains(&self.0) {
            return text.to_owned();
        }
        text.replace(&self.0, &self.masked())
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ApiKey({})", self.masked())
    }
}

impl Drop for ApiKey {
    fn drop(&mut self) {
        // Best effort: overwrite the bytes before the allocation is freed.
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.iter_mut().for_each(|b| *b = 0);
        std::hint::black_box(&bytes);
    }
}

/// Where a secret is stored. Implementations must not log the secret.
pub trait SecretStore: Send {
    /// The stored secret; `Ok(None)` when there is none.
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&mut self, secret: &str) -> Result<(), String>;
    /// Removes the secret; removing a missing one is not an error.
    fn remove(&mut self) -> Result<(), String>;
    /// E.g. "Windows Credential Manager", for the settings page.
    fn backend_name(&self) -> String;
    /// Whether the store encrypts at rest.
    fn is_secure(&self) -> bool {
        true
    }
}

/// The system keychain through `keyring`: Windows Credential Manager, macOS Keychain, or the
/// desktop keyring (Secret Service) on Linux and BSD.
pub struct KeyringStore {
    entry: Result<keyring::Entry, String>,
}

impl KeyringStore {
    /// The entry service "DiagCraft", user "anthropic-api-key".
    pub fn new() -> Self {
        KeyringStore::with_names(KEYCHAIN_SERVICE, KEYCHAIN_USER)
    }

    /// Another entry (tests use a mock credential builder; see `keyring::mock`).
    pub fn with_names(service: &str, user: &str) -> Self {
        KeyringStore { entry: keyring::Entry::new(service, user).map_err(|e| e.to_string()) }
    }

    fn entry(&self) -> Result<&keyring::Entry, String> {
        self.entry.as_ref().map_err(Clone::clone)
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        KeyringStore::new()
    }
}

impl fmt::Debug for KeyringStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KeyringStore({})", self.backend_name())
    }
}

impl SecretStore for KeyringStore {
    fn read(&self) -> Result<Option<String>, String> {
        match self.entry()?.get_password() {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn write(&mut self, secret: &str) -> Result<(), String> {
        self.entry()?.set_password(secret).map_err(|e| e.to_string())
    }

    fn remove(&mut self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn backend_name(&self) -> String {
        if cfg!(windows) {
            "Windows Credential Manager".into()
        } else if cfg!(target_os = "macos") {
            "macOS Keychain".into()
        } else {
            "desktop keyring (Secret Service)".into()
        }
    }
}

/// A store in memory (tests, or a session that must not persist the key).
#[derive(Default)]
pub struct MemoryStore {
    secret: Option<String>,
}

impl MemoryStore {
    pub fn new() -> Self {
        MemoryStore::default()
    }

    pub fn with_secret(secret: &str) -> Self {
        MemoryStore { secret: Some(secret.to_owned()) }
    }
}

impl fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MemoryStore({})", if self.secret.is_some() { "set" } else { "empty" })
    }
}

impl SecretStore for MemoryStore {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.secret.clone())
    }

    fn write(&mut self, secret: &str) -> Result<(), String> {
        self.secret = Some(secret.to_owned());
        Ok(())
    }

    fn remove(&mut self) -> Result<(), String> {
        self.secret = None;
        Ok(())
    }

    fn backend_name(&self) -> String {
        "memory (not saved)".into()
    }

    fn is_secure(&self) -> bool {
        false
    }
}

/// Where the key in use comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySource {
    None,
    /// `ANTHROPIC_API_KEY`.
    Environment,
    /// The secret store.
    Stored,
}

/// The key in use and where it comes from.
#[derive(Clone, Debug)]
pub struct KeyState {
    pub source: KeySource,
    pub key: Option<ApiKey>,
    /// Reading the store failed (e.g. no Secret Service running); the key may still come from
    /// the environment.
    pub store_error: Option<String>,
}

impl KeyState {
    pub fn valid(&self) -> bool {
        self.key.is_some()
    }
}

/// Reads environment variables (injectable for tests).
pub type EnvFn = dyn Fn(&str) -> Option<String> + Send + Sync;

/// The process environment.
pub fn system_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// `ANTHROPIC_API_KEY` wins over the stored key.
pub fn resolve_api_key(store: Option<&dyn SecretStore>, env: &EnvFn) -> KeyState {
    if let Some(key) = env(API_KEY_ENV).as_deref().and_then(ApiKey::new) {
        return KeyState { source: KeySource::Environment, key: Some(key), store_error: None };
    }
    let mut state = KeyState { source: KeySource::None, key: None, store_error: None };
    match store.map(SecretStore::read) {
        Some(Ok(Some(stored))) => {
            if let Some(key) = ApiKey::new(&stored) {
                state.source = KeySource::Stored;
                state.key = Some(key);
            }
        }
        Some(Err(e)) => state.store_error = Some(e),
        Some(Ok(None)) | None => {}
    }
    state
}
