// renumber_refdes.rhai — renumbers reference designators (R?, R7, C?, U12 ...) in reading order
// (top-to-bottom, left-to-right), separately per prefix: R1, R2, ..., C1, C2, ...
// Shapes whose text is exactly a designator are renumbered; everything else is left alone.
// Works on the selection if there is one, else on the whole page.
import "ld_util" as util;

const TOLERANCE = 5; // mm: shapes whose centres differ less than this vertically share a row

/// The prefix of a designator (`R` of `R12`, `R?`, `R`), `()` for other texts: upper-case letters
/// then digits and an optional `?`, something after the letters.
fn designator(text) {
    let t = text;
    t.trim();
    let prefix = "";
    let rest = "";
    for c in t {
        if rest == "" && c >= 'A' && c <= 'Z' {
            prefix += c;
        } else {
            rest += c;
        }
    }
    if prefix == "" || rest == "" {
        return ();
    }
    if rest.ends_with("?") {
        rest.pop();
    }
    for c in rest {
        if c < '0' || c > '9' {
            return ();
        }
    }
    prefix
}

let shapes = if selection.count > 0 { selection.list() } else { app.page.list() };
let candidates = util::filter(shapes, |s| !s.is_connector && designator(s.text) != ());
let ordered = util::reading_order(candidates, TOLERANCE);

let counters = #{};
let changed = 0;
ld.transaction("Renumber Reference Designators", || {
    for s in ordered {
        let prefix = designator(s.text);
        let n = (counters[prefix] ?? 0) + 1;
        counters[prefix] = n;
        let new_text = `${prefix}${n}`;
        if s.text != new_text {
            s.text = new_text;
            changed += 1;
        }
    }
});

let parts = [];
for prefix in counters.keys() {
    parts.push(`${prefix} x${counters[prefix]}`);
}
parts.sort();
print(`Renumbered ${changed} of ${ordered.len()} designators (${util::join(parts, ", ")})`);
changed
