//! The onboarding state machine and key validation (lDiagrams `onboardingStateMachine`).

use crate::{AUTH_ERROR, Canned, FakeTransport};
use diagcraft_assistant::{
    AssistantError, KeySource, MemoryStore, Onboarding, OnboardingEvent, OnboardingState, Outcome, PROBE_MODEL,
    SecretStore, Transport, classify,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A store the test can look into after handing it to the onboarding.
#[derive(Clone, Default)]
struct Shared(Arc<Mutex<MemoryStore>>);

impl SecretStore for Shared {
    fn read(&self) -> Result<Option<String>, String> {
        self.0.lock().unwrap().read()
    }
    fn write(&mut self, s: &str) -> Result<(), String> {
        self.0.lock().unwrap().write(s)
    }
    fn remove(&mut self) -> Result<(), String> {
        self.0.lock().unwrap().remove()
    }
    fn backend_name(&self) -> String {
        "test store".into()
    }
}

impl Shared {
    fn value(&self) -> Option<String> {
        self.0.lock().unwrap().read().unwrap()
    }
}

pub fn wait(onb: &mut Onboarding) -> OnboardingEvent {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(e) = onb.poll() {
            return e;
        }
        assert!(Instant::now() < deadline, "validation did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn onboarding(store: &Shared, http: &Arc<FakeTransport>, env: Option<&'static str>) -> Onboarding {
    let transport: Arc<dyn Transport> = http.clone();
    Onboarding::with_env(Box::new(store.clone()), transport, Box::new(move |_| env.map(str::to_owned)))
}

#[test]
fn onboarding_state_machine() {
    let http = FakeTransport::new(Vec::new());
    let store = Shared::default();
    // 1. no key -> onboarding
    let mut onb = onboarding(&store, &http, None);
    assert_eq!(onb.state(), OnboardingState::Onboarding);
    assert!(onb.api_key().is_none());
    assert!(!onb.submit_key("   "), "an empty key is not checked");
    assert_eq!(onb.last_error(), Some("Paste an API key first."));
    // invalid key: back to onboarding with a message, nothing stored
    http.push(Canned::status(401, AUTH_ERROR));
    assert!(onb.submit_key("bad-key"));
    assert_eq!(onb.state(), OnboardingState::Validating);
    assert!(!onb.submit_key("other"), "one check at a time");
    assert!(matches!(wait(&mut onb), OnboardingEvent::Failed(_)));
    assert_eq!(onb.state(), OnboardingState::Onboarding);
    assert!(onb.last_error().unwrap().contains("not valid"));
    assert_eq!(store.value(), None);
    // no credit
    http.push(Canned::status(
        402,
        r#"{"type":"error","error":{"type":"billing_error","message":"Your credit balance is too low."}}"#,
    ));
    onb.submit_key("poor-key");
    wait(&mut onb);
    assert!(onb.last_error().unwrap().contains("no credit"));
    // network
    http.push(Canned::network("Connection refused"));
    onb.submit_key("any-key");
    wait(&mut onb);
    assert!(onb.last_error().unwrap().contains("Could not reach"));
    // valid key -> chat, stored; the probe is a max_tokens 0 request
    http.push(Canned::status(
        200,
        r#"{"id":"msg_01","type":"message","role":"assistant","content":[],"stop_reason":"max_tokens","usage":{"input_tokens":8,"output_tokens":0}}"#,
    ));
    onb.submit_key("  good-key-5678 ");
    assert!(matches!(wait(&mut onb), OnboardingEvent::Validated(_)));
    assert_eq!(onb.state(), OnboardingState::Chat);
    assert_eq!(onb.last_error(), None);
    assert_eq!(store.value().as_deref(), Some("good-key-5678"));
    assert_eq!(onb.key_state().source, KeySource::Stored);
    assert!(onb.note().contains("••••5678") && onb.note().contains("test store"));
    assert!(!onb.note().contains("good-key"));
    let probe = http.json(http.requests().len() - 1);
    assert_eq!(probe["max_tokens"], 0);
    assert_eq!(probe["model"], PROBE_MODEL);
    assert!(probe.get("stream").is_none());
    assert_eq!(http.requests().last().unwrap().header("x-api-key"), Some("good-key-5678"));
    // remove -> onboarding
    onb.remove_stored_key().unwrap();
    assert_eq!(onb.state(), OnboardingState::Onboarding);
    assert_eq!(store.value(), None);

    // 2. saved key -> chat directly
    let store = Shared::default();
    store.0.lock().unwrap().write("saved-key-0001").unwrap();
    let onb = onboarding(&store, &http, None);
    assert_eq!(onb.state(), OnboardingState::Chat);
    assert_eq!(onb.api_key().map(|k| k.expose()), Some("saved-key-0001"));

    // 3. env key -> chat with a note, wins over the saved key
    let mut onb = onboarding(&store, &http, Some("env-key-4242"));
    assert_eq!(onb.state(), OnboardingState::Chat);
    assert_eq!(onb.api_key().map(|k| k.expose()), Some("env-key-4242"));
    assert!(onb.note().contains("ANTHROPIC_API_KEY") && onb.note().contains("••••4242"));
    // removing the saved key keeps chat (the environment still has one)
    onb.remove_stored_key().unwrap();
    assert_eq!(onb.state(), OnboardingState::Chat);
}

#[test]
fn validation_classification() {
    let e = |status: u16, body: &str| AssistantError::from_response(status, body.as_bytes());
    assert_eq!(classify(200, None), Outcome::Ok);
    assert_eq!(classify(401, Some(&e(401, AUTH_ERROR))), Outcome::InvalidKey);
    assert_eq!(classify(402, Some(&e(402, r#"{"error":{"type":"billing_error","message":"x"}}"#))), Outcome::NoCredit);
    assert_eq!(
        classify(403, Some(&e(403, r#"{"error":{"type":"permission_error","message":"x"}}"#))),
        Outcome::Permission
    );
    assert_eq!(classify(0, Some(&AssistantError::network("x"))), Outcome::Network);
    assert_eq!(
        classify(429, Some(&e(429, r#"{"error":{"type":"rate_limit_error","message":"x"}}"#))),
        Outcome::RateLimited
    );
    assert_eq!(classify(529, Some(&e(529, r#"{"error":{"type":"overloaded_error","message":"x"}}"#))), Outcome::Server);
    // authenticated, the probe itself refused
    assert_eq!(
        classify(400, Some(&e(400, r#"{"error":{"type":"invalid_request_error","message":"x"}}"#))),
        Outcome::Ok
    );
    assert!(Outcome::RateLimited.usable() && !Outcome::NoCredit.usable());
}
