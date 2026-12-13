//! Key storage, masking and the per-document opt-in (lDiagrams `credentialsAndMask`).

use diagcraft_assistant::{
    ApiKey, CONSENT_KEY, KeySource, KeyringStore, MemoryStore, SecretStore, assistant_allowed, document_consent,
    mask_key, resolve_api_key, set_document_consent,
};
use diagcraft_model::Document;

fn no_env(_: &str) -> Option<String> {
    None
}

#[test]
fn credentials_and_mask() {
    let mut store = MemoryStore::new();
    assert_eq!(resolve_api_key(Some(&store), &no_env).source, KeySource::None);
    store.write("stored-key-1234").unwrap();
    let k = resolve_api_key(Some(&store), &no_env);
    assert_eq!(k.source, KeySource::Stored);
    assert_eq!(k.key.as_ref().map(ApiKey::expose), Some("stored-key-1234"));
    let env = |n: &str| (n == "ANTHROPIC_API_KEY").then(|| " env-key-9999 ".to_owned());
    let k = resolve_api_key(Some(&store), &env);
    assert_eq!(k.source, KeySource::Environment);
    assert_eq!(k.key.as_ref().map(ApiKey::expose), Some("env-key-9999"));
    // a blank variable does not count
    let blank = |_: &str| Some("   ".to_owned());
    assert_eq!(resolve_api_key(Some(&store), &blank).source, KeySource::Stored);
    assert_eq!(mask_key("abcdefgh"), "••••efgh");
    assert_eq!(mask_key("ab"), "••••ab");
    assert_eq!(mask_key(""), "");
    let key = ApiKey::new("  sk-ant-secret-WXYZ ").unwrap();
    assert_eq!(format!("{key:?}"), "ApiKey(••••WXYZ)");
    assert_eq!(key.redact("bad key sk-ant-secret-WXYZ here"), "bad key ••••WXYZ here");
    store.remove().unwrap();
    assert_eq!(resolve_api_key(Some(&store), &no_env).source, KeySource::None);
    assert!(!store.is_secure());
}

#[test]
fn keyring_store_round_trip_with_the_mock() {
    // The mock credential store: the real keychain is never touched.
    keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
    let mut store = KeyringStore::new();
    assert_eq!(store.read().unwrap(), None);
    store.write("test-secret-0000").unwrap();
    assert_eq!(store.read().unwrap().as_deref(), Some("test-secret-0000"));
    let k = resolve_api_key(Some(&store), &no_env);
    assert_eq!((k.source, k.key.map(|k| k.masked())), (KeySource::Stored, Some("••••0000".to_owned())));
    store.remove().unwrap();
    assert_eq!(store.read().unwrap(), None);
    store.remove().unwrap(); // removing nothing is fine
    assert!(store.is_secure());
    assert!(!format!("{store:?}").contains("test-secret"));
}

#[test]
fn per_document_opt_in() {
    let mut doc = Document::default();
    assert_eq!(document_consent(&doc), None);
    assert!(!assistant_allowed(&doc, false), "off unless allowed");
    assert!(assistant_allowed(&doc, true), "the app's default applies when the drawing never chose");
    set_document_consent(&mut doc, Some(true));
    assert_eq!(doc.pass_through[CONSENT_KEY], true);
    assert!(assistant_allowed(&doc, false));
    set_document_consent(&mut doc, Some(false));
    assert!(!assistant_allowed(&doc, true), "an explicit refusal wins over the default");
    set_document_consent(&mut doc, None);
    assert_eq!(document_consent(&doc), None);
}
