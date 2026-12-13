// ld_util.rhai — small helpers for DiagCraft scripts (port of lDiagrams' ld_util.lua).
//   import "ld_util" as util;   util::filter(list, |s| ...)

/// `list` mapped through `f(v, i)` (`i` counts from 1, as in lDiagrams).
fn map(list, f) {
    let out = [];
    for (v, i) in list {
        out.push(f.call(v, i + 1));
    }
    out
}

/// The items of `list` for which `f(v)` is neither `()` nor `false`.
fn filter(list, f) {
    let out = [];
    for v in list {
        let keep = f.call(v);
        if keep != () && keep != false {
            out.push(v);
        }
    }
    out
}

/// The items of `list` as text, separated by `sep`.
fn join(list, sep) {
    let out = "";
    for (v, i) in list {
        if i > 0 {
            out += sep;
        }
        out += `${v}`;
    }
    out
}

/// Reading order: rows top-to-bottom (shapes within `tolerance` mm share a row), then
/// left-to-right.
fn reading_order(shapes) {
    reading_order(shapes, 5)
}

fn reading_order(shapes, tolerance) {
    let sorted = shapes;
    sorted.sort(|a, b| if a.y < b.y { -1 } else if a.y > b.y { 1 } else { 0 });
    let rows = [];
    let row = [];
    let row_y = ();
    for s in sorted {
        if row_y == () || (s.y - row_y).abs() > tolerance {
            if row.len() > 0 {
                rows.push(row);
            }
            row = [];
            row_y = s.y;
        }
        row.push(s);
    }
    if row.len() > 0 {
        rows.push(row);
    }
    let out = [];
    for r in rows {
        r.sort(|a, b| if a.x < b.x { -1 } else if a.x > b.x { 1 } else { 0 });
        out += r;
    }
    out
}

/// Bounding box `#{x, y, w, h}` of a list of shapes (`()` when empty).
fn bbox(shapes) {
    if shapes.len() == 0 {
        return ();
    }
    let x0 = 1e300;
    let y0 = 1e300;
    let x1 = -1e300;
    let y1 = -1e300;
    for s in shapes {
        let b = s.bounds();
        x0 = min(x0, b.x);
        y0 = min(y0, b.y);
        x1 = max(x1, b.x + b.w);
        y1 = max(y1, b.y + b.h);
    }
    #{ x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// Connects shapes in order (a -> b -> c ...); returns the connectors.
fn chain(page, shapes) {
    chain(page, shapes, #{})
}

fn chain(page, shapes, opts) {
    let out = [];
    for i in 0..shapes.len() - 1 {
        out.push(page.connect(shapes[i], shapes[i + 1], opts));
    }
    out
}

/// A page to draw on: the current one if it is empty, else a new page named `name`.
fn blank_page(name) {
    let page = app.page;
    if page != () && page.count == 0 {
        if name != () {
            page.name = name;
        }
        return page;
    }
    page = doc.add_page(name);
    page.activate();
    page
}
