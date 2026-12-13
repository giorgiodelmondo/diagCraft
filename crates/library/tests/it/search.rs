//! Ranked search.

use crate::catalog;
use diagcraft_library::{expand_synonyms, search_score};
use std::collections::HashSet;

#[test]
fn search_ranking() {
    let cat = catalog();
    let top = |q: &str| cat.search(q, 5).first().map(|h| h.symbol.id.clone()).unwrap_or_default();
    let in_top = |q: &str, id: &str, n: usize| cat.search(q, n).iter().any(|h| h.symbol.id == id);
    assert_eq!(top("LNA"), "rf:lna");
    assert_eq!(top("low noise amplifier"), "rf:lna");
    assert_eq!(top("resistor"), "electronics:resistor");
    assert_eq!(top("res"), "electronics:resistor");
    assert!(in_top("resitor", "electronics:resistor", 5)); // typo
    assert!(in_top("opamp", "electronics:opamp", 3));
    assert!(in_top("operational amplifier", "electronics:opamp", 3));
    assert!(in_top("breaker", "electrical:breaker", 3));
    assert!(in_top("cb", "electrical:breaker", 5));
    assert!(in_top("bandpass", "rf:filter_bp", 3));
    assert!(in_top("nand", "electronics:nand2", 3));
    assert!(in_top("vco", "rf:vco", 2));
    assert!(cat.search("zzqqxx", 5).is_empty());
    assert!(cat.search("  ", 5).is_empty());
    assert!(expand_synonyms("LNA").contains(&"low noise amplifier".to_owned()));
    let lna = cat.find("rf:lna").unwrap();
    assert!(search_score(lna, "lna", "") > search_score(lna, "amplifier", ""));
    assert_eq!(search_score(lna, "zzqqxx", ""), 0.0);
}

#[test]
fn search_filter_responses() {
    let cat = catalog();
    let in_top = |q: &str, id: &str, n: usize| cat.search(q, n).iter().any(|h| h.symbol.id == id);
    // Filter responses: every spelling finds every symbol with that response (`Response` in the
    // data, keywords "band pass" / "bpf" ...).
    let ids = |q: &str| cat.search(q, 0).into_iter().map(|h| h.symbol.id.clone()).collect::<HashSet<_>>();
    let responses: [(&str, &[&str]); 4] = [
        ("BP", &["band pass", "bandpass", "band-pass", "BPF", "band pass filter"]),
        ("LP", &["low pass", "lowpass", "low-pass", "LPF"]),
        ("HP", &["high pass", "highpass", "high-pass", "HPF"]),
        ("BS", &["band stop", "bandstop", "band-stop", "notch", "BSF"]),
    ];
    for (resp, queries) in responses {
        let expected: HashSet<String> = cat
            .symbols()
            .into_iter()
            .filter(|s| s.data.get("Response").and_then(|v| v.as_str()) == Some(resp))
            .map(|s| s.id.clone())
            .collect();
        assert!(!expected.is_empty(), "{resp}");
        for q in queries {
            let got = ids(q);
            for id in &expected {
                assert!(got.contains(id), "'{q}' misses {id}");
            }
        }
    }
    let bp = ids("band pass");
    assert!(bp.len() >= 8); // filter_bp, tunable, SAW, BAW, cavity, ceramic, crystal, waveguide
    for id in ["rf:filter_saw", "rf:filter_ceramic", "rf:filter_cavity"] {
        assert!(bp.contains(id), "{id}");
    }
    assert!(!bp.contains("rf:filter_lp"));
    assert!(in_top("band pass", "rf:filter_bp", 3));
}
