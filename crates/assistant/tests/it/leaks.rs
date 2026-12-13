//! The API key never leaks (lDiagrams `apiKeyNeverLeaks`): not in request bodies, the
//! conversation, events, errors, `Debug` output, the log, the onboarding's messages or the
//! document; only in the `x-api-key` header.

use crate::onboarding::wait;
use crate::{AUTH_ERROR, Canned, FakeTransport, U0, run_until_done, sse, tool_use, tools};
use diagcraft_assistant::{ApiKey, AssistantSession, MemoryStore, Onboarding, Transport, mask_key};
use diagcraft_engine::Editor;
use serde_json::json;
use std::sync::{Arc, Mutex, OnceLock};

const SECRET: &str = "sk-ant-api03-TESTSECRET-abcdefghijklmnop-WXYZ";

/// Every log record of the test binary.
struct Capture(Mutex<Vec<String>>);

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        self.0.lock().unwrap().push(format!("{}", record.args()));
    }
    fn flush(&self) {}
}

fn capture() -> &'static Capture {
    static CAPTURE: OnceLock<&'static Capture> = OnceLock::new();
    CAPTURE.get_or_init(|| {
        let c: &'static Capture = Box::leak(Box::new(Capture(Mutex::new(Vec::new()))));
        let _ = log::set_logger(c);
        log::set_max_level(log::LevelFilter::Trace);
        c
    })
}

#[test]
fn api_key_never_leaks() {
    let log = capture();
    let tools = tools();
    let mut ed = Editor::default();
    // A server echoing the key in an error message (it never should) is redacted too.
    let echo = format!(r#"{{"type":"error","error":{{"type":"api_error","message":"bad key {SECRET}"}}}}"#);
    let http = FakeTransport::new(vec![
        Canned::ok(sse("tool_use", &[tool_use("t1", "add_shape", json!({"text": "box"}))], U0)),
        Canned::status(401, AUTH_ERROR),
        Canned::status(500, &echo),
    ]);
    let key = ApiKey::new(SECRET).unwrap();
    let mut s = AssistantSession::new(http.clone(), &tools);
    s.assistant.set_config(diagcraft_assistant::Config { max_retries: 0, ..Default::default() });
    s.send(&mut ed, &key, "draw", None).unwrap();
    let (mut events, _) = run_until_done(&mut s, &mut ed, &tools);
    s.send(&mut ed, &key, "again", None).unwrap();
    events.extend(run_until_done(&mut s, &mut ed, &tools).0);
    assert!(events.iter().any(|e| format!("{e:?}").contains("••••WXYZ")), "the echoed key arrives masked");

    // The key validation path too.
    let transport: Arc<dyn Transport> = http.clone();
    let mut onb = Onboarding::with_env(Box::new(MemoryStore::new()), transport, Box::new(|_| None));
    http.push(Canned::status(401, AUTH_ERROR));
    onb.submit_key(SECRET);
    let outcome = wait(&mut onb);

    for r in http.requests() {
        assert!(!String::from_utf8_lossy(&r.body).contains(SECRET), "key in a body");
        assert_eq!(r.header("x-api-key"), Some(SECRET), "only in the auth header");
        assert!(!format!("{r:?}").contains(SECRET), "key in a request's Debug");
    }
    let texts = [
        serde_json::to_string(s.assistant.conversation().messages()).unwrap(),
        format!("{events:?}"),
        format!("{s:?}"),
        format!("{onb:?}"),
        format!("{key:?}"),
        format!("{outcome:?}"),
        onb.note(),
        onb.last_error().unwrap_or_default().to_owned(),
        format!("{:?}", ed.session.document()),
        log.0.lock().unwrap().join("\n"),
    ];
    for t in &texts {
        assert!(!t.contains(SECRET), "key leaked: {t}");
    }
    assert!(onb.api_key().is_none(), "a rejected key is not stored");
    assert_eq!(mask_key(SECRET), "••••WXYZ");
}
