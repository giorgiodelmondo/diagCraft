//! Ranked fuzzy symbol search: names, ids, keywords, category and library names, synonyms
//! (`LNA` <-> `low noise amplifier`) and typo tolerance.

use crate::symbol::Symbol;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

const SYNONYMS: &[&str] = &[
    "lna|low noise amplifier",
    "pa|power amplifier",
    "vga|variable gain amplifier",
    "amp|amplifier",
    "lo|local oscillator",
    "vco|voltage controlled oscillator",
    "pll|phase locked loop|synthesizer",
    "dds|direct digital synthesizer",
    "adc|analog to digital converter|a/d",
    "dac|digital to analog converter|d/a",
    "bpf|band pass filter|bandpass filter",
    "lpf|low pass filter|lowpass filter",
    "hpf|high pass filter|highpass filter",
    "bsf|band stop filter|notch filter|bandstop filter",
    "att|attenuator|pad",
    "ant|antenna|aerial",
    "opamp|op amp|operational amplifier",
    "res|resistor",
    "cap|capacitor",
    "ind|inductor|coil|choke",
    "xtal|crystal|quartz",
    "gnd|ground|earth",
    "fet|mosfet",
    "bjt|bipolar transistor",
    "led|light emitting diode",
    "tvs|transient voltage suppressor",
    "scr|thyristor",
    "ic|integrated circuit|chip",
    "sw|switch",
    "spdt|changeover",
    "cb|circuit breaker|breaker",
    "ct|current transformer",
    "vt|voltage transformer|pt|potential transformer",
    "xfmr|transformer|trafo",
    "plc|programmable logic controller",
    "vna|vector network analyzer|network analyser",
    "sa|spectrum analyzer|spectrum analyser",
    "siggen|sg|signal generator",
    "scope|oscilloscope",
    "awg|arbitrary waveform generator",
    "dmm|multimeter",
    "psu|power supply",
    "smu|source measure unit",
    "bert|bit error rate tester",
    "ap|access point|wap",
    "wifi|wi-fi|wlan|wireless lan",
    "fw|firewall",
    "ngfw|next generation firewall",
    "tor|top of rack",
    "lb|load balancer",
    "poe|power over ethernet",
    "ups|uninterruptible power supply",
    "pdu|power distribution unit",
    "dbm|double balanced mixer",
    "ff|flip flop|flipflop",
    "mux|multiplexer",
    "demux|demultiplexer",
    "conn|connector",
    "hdr|header|pin header",
    "batt|battery|cell",
    "pot|potentiometer",
    "ntc|thermistor",
    "estop|emergency stop|e-stop",
    "vcc|supply|power rail",
    "tx|transmitter",
    "rx|receiver",
    "trx|transceiver",
    "coax|coaxial cable",
    "splitter|divider|combiner",
    "hybrid|quadrature coupler",
];

/// Lowercase; letters, digits and `/ + -` kept, everything else a blank; blanks collapsed.
pub(crate) fn normalize(s: &str) -> String {
    let mapped: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '/' | '+' | '-') { c } else { ' ' })
        .collect();
    simplified(&mapped)
}

fn simplified(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Filter responses written in many ways (`band pass`, `band-pass`, `bandpass`, `BPF`) become one
/// canonical word on both sides of the comparison. Input is normalized text.
static CANONICAL: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"(?-u:\b)(?:band[ -]?pass|bpf)(?-u:\b)", "bandpass"),
        (r"(?-u:\b)(?:low[ -]?pass|lpf)(?-u:\b)", "lowpass"),
        (r"(?-u:\b)(?:high[ -]?pass|hpf)(?-u:\b)", "highpass"),
        (r"(?-u:\b)(?:band[ -]?(?:stop|reject)|notch|bsf|brf)(?-u:\b)", "bandstop"),
    ]
    .into_iter()
    .filter_map(|(re, to)| Regex::new(re).ok().map(|re| (re, to)))
    .collect()
});

fn canonical_terms(normalized: &str) -> String {
    let mut out = normalized.to_owned();
    for (re, to) in CANONICAL.iter() {
        if re.is_match(&out) {
            out = re.replace_all(&out, *to).into_owned();
        }
    }
    out
}

/// The canonical response word of an RF block's shape data (`Response` = BP / LP / HP / BS).
fn response_term(s: &Symbol) -> &'static str {
    let r = match s.data.get("Response") {
        Some(Value::String(t)) => t.trim().to_uppercase(),
        _ => String::new(),
    };
    match r.as_str() {
        "BP" => "bandpass",
        "LP" => "lowpass",
        "HP" => "highpass",
        "BS" => "bandstop",
        _ => "",
    }
}

fn edit_distance(a: &[char], b: &[char], cap: usize) -> usize {
    if a.len().abs_diff(b.len()) > cap {
        return cap + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(cur[j]);
        }
        if row_min > cap {
            return cap + 1;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut it = needle.chars().peekable();
    for c in hay.chars() {
        if it.peek() == Some(&c) {
            it.next();
        }
    }
    it.peek().is_none()
}

/// The words a symbol is matched against.
struct Words<'a> {
    name: &'a str,
    name_words: Vec<&'a str>,
    keywords: &'a [String],
    other: &'a [String],
}

fn token_score(tok: &str, w: &Words<'_>) -> f64 {
    let tok_len = tok.chars().count();
    let mut best: f64 = 0.0;
    for nw in &w.name_words {
        if *nw == tok {
            best = best.max(10.0);
        } else if nw.starts_with(tok) {
            best = best.max(7.0);
        } else if tok_len >= 3 && nw.contains(tok) {
            best = best.max(4.0);
        }
    }
    for k in w.keywords {
        if k == tok {
            best = best.max(6.0);
        } else if k.starts_with(tok) {
            best = best.max(4.0);
        }
    }
    for o in w.other {
        if o == tok {
            best = best.max(3.0);
        } else if o.starts_with(tok) {
            best = best.max(2.0);
        }
    }
    if best > 0.0 {
        return best;
    }
    if tok_len >= 4 {
        // Typo tolerance.
        let t: Vec<char> = tok.chars().collect();
        let near = |word: &str| {
            let wc: Vec<char> = word.chars().collect();
            wc.len() >= 4 && edit_distance(&t, &wc, 1) <= 1
        };
        if w.name_words.iter().copied().chain(w.keywords.iter().map(String::as_str)).any(near) {
            return 2.5;
        }
    }
    if tok_len >= 3 && is_subsequence(tok, &w.name.replace(' ', "")) {
        return 1.0;
    }
    0.0
}

fn score_one(s: &Symbol, query: &str, category_name: &str) -> f64 {
    let q = canonical_terms(query);
    let toks: Vec<&str> = q.split(' ').filter(|t| !t.is_empty()).collect();
    if toks.is_empty() {
        return 0.0;
    }
    let name = canonical_terms(&normalize(&s.name));
    let keywords: Vec<String> = s
        .keywords
        .iter()
        .flat_map(|k| {
            canonical_terms(&normalize(k)).split(' ').filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>()
        })
        .collect();
    // Other words: category and library names, prefix, id, value and the filter response.
    let other_text = format!(
        "{category_name} {} {} {} {} {}",
        s.library,
        s.prefix,
        s.local_id.replace('_', " "),
        s.value,
        response_term(s)
    );
    let other: Vec<String> =
        canonical_terms(&normalize(&other_text)).split(' ').filter(|w| !w.is_empty()).map(str::to_owned).collect();
    let words = Words {
        name: &name,
        name_words: name.split(' ').filter(|w| !w.is_empty()).collect(),
        keywords: &keywords,
        other: &other,
    };
    let mut total = 0.0;
    for t in toks {
        let sc = token_score(t, &words);
        if sc <= 0.0 {
            return 0.0;
        }
        total += sc;
    }
    if name == q {
        total += 20.0;
    } else if name.starts_with(&q) {
        total += 8.0;
    }
    total -= 0.02 * name.chars().count() as f64; // prefer the plain / short symbol among equals
    total.max(0.01)
}

/// Query variants with synonyms substituted, the normalized query itself first.
pub fn expand_synonyms(query: &str) -> Vec<String> {
    let q = normalize(query);
    let padded = format!(" {q} ");
    let mut out = vec![q];
    for group in SYNONYMS {
        let members: Vec<&str> = group.split('|').collect();
        for m in &members {
            let pm = format!(" {m} ");
            if !padded.contains(&pm) {
                continue;
            }
            for o in &members {
                if o == m {
                    continue;
                }
                let v = simplified(&padded.replace(&pm, &format!(" {o} ")));
                if !out.contains(&v) {
                    out.push(v);
                }
            }
        }
        if out.len() > 24 {
            break;
        }
    }
    out
}

/// The best score of `s` over the query variants (synonym variants count 0.95).
pub(crate) fn score_variants(s: &Symbol, variants: &[String], category_name: &str) -> f64 {
    variants
        .iter()
        .enumerate()
        .map(|(i, v)| score_one(s, v, category_name) * if i == 0 { 1.0 } else { 0.95 })
        .fold(0.0, f64::max)
}

/// Search score of one symbol against `query` (0 = no match). `category_name` adds the category
/// and library names to the words matched.
pub fn search_score(s: &Symbol, query: &str, category_name: &str) -> f64 {
    score_variants(s, &expand_synonyms(query), category_name)
}
