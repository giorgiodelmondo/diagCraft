# 9. Scripting

DiagCraft can be automated with scripts written in [Rhai](https://rhai.rs), a small scripting
language with a syntax close to Rust and JavaScript. Scripts can read and build drawings, place
library symbols, connect shapes, read and write shape data, add commands to the command palette
and react to changes in the drawing.

## 9.1 Where scripts run

| Where | How |
|---|---|
| **Script Console** | *Tools → Script Console* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>J</kbd>). Type code; <kbd>Enter</kbd> runs it, <kbd>Shift</kbd>+<kbd>Enter</kbd> starts a new line. **Previous** brings back the last input, **Clear** empties the output, **Run File…** runs a script file. Printed output, results and errors (in red) are shown above the input. Variables and functions defined at the top level stay available for the next input. |
| **Run Script…** | *Tools → Run Script…* runs a `.rhai` file on the open drawing and shows the console. |
| **Startup scripts** | Every `.rhai` file in the user scripts folder ([11.4](11-reference.md#file-locations)) and in the `scripts/autoload` folder next to the program runs when DiagCraft starts. Use them to register palette commands and event handlers. *Tools → Reload Startup Scripts* runs them again after you edit them. |
| **Command line** | `diagcraft-cli script file.rhai` runs a script without a window ([9.8](#running-scripts-from-the-command-line)). |

A script run is **one undo step** (`Script: <name>`). If the script fails, everything it changed is
rolled back. A run in the app stops after **30 seconds**; while a script runs, the window waits for
it. Scripts do not run while an AI agent is changing the drawing.

When a script fails, the status bar shows the error and the console shows it in red. Failures of
startup scripts and palette actions are reported the same way.

## 9.2 Rhai in a nutshell

```rust
let n = 3;                         // variables
let names = ["R1", "R2"];          // arrays (0-based)
let opts = #{ x: 40, y: 20 };      // object maps
for s in app.page.shapes() {       // loops
    if s.text == "" { continue; }
    print(`${s.id}: ${s.text}`);   // string interpolation
}
fn double(v) { v * 2 }             // functions
let f = |s| s.w > 30;              // closures
try { ld.user_error("stop") } catch (e) { print(e.message) }
```

* `()` means "nothing" (no value).
* Functions defined with `fn` cannot see the variables around them; pass values in as parameters.
  The globals `doc`, `app`, `selection` and `ld` are visible everywhere. Closures (`|x| …`) do see
  the variables around them.
* `print` takes one argument; build text with interpolation: `` `${a} ${b}` ``.
* Arrays are 0-based, but **page numbers and pin numbers start at 1**.

## 9.3 The object model {#object-model}

All lengths are millimetres, angles are degrees, and *y* grows downwards.

### Globals

| Name | What it is |
|---|---|
| `doc` | the open drawing |
| `app` | the application: current page, actions, file dialog |
| `selection` | the selected shapes |
| `ld` | helpers: events, transactions, errors, symbol search, units, other scripts |
| `ARGS` | the arguments the script was started with (an array of strings) |

### `app`

| Member | Meaning |
|---|---|
| `app.version`, `app.headless` | the program version; `true` when there is no window (command line) |
| `app.document`, `app.selection` | the same as `doc` and `selection` |
| `app.page` | the current page (assign a page to switch) |
| `app.page_index` | the number of the current page, from 1 (assignable) |
| `app.open_file_dialog(#{ title, filter })` | asks for a file; returns its path or `()` |
| `app.actions.list()` | the DiagCraft commands scripts can trigger |
| `app.actions.trigger(id)` | runs a DiagCraft command, for example `app.actions.trigger("diag.align_left")` |
| `app.register_action(#{ … })` | adds a command to the palette (9.5) |

### `doc`

| Member | Meaning |
|---|---|
| `page_count`, `path`, `modified`, `can_undo` | facts about the drawing |
| `pages()` | all pages |
| `page(i)` / `page(name)` | a page by number (from 1) or name |
| `add_page([name])` | adds a page |
| `undo()`, `redo()` | undo and redo |
| `save([path])` | saves as `.diagcraft` |
| `export_file(path)` | writes `.diagcraft`, `.vsdx`, `.svg`, `.png`, `.jpg`, `.pdf` or `.html`, chosen by the extension |

### Pages

| Member | Meaning |
|---|---|
| `id`, `index`, `name` (assignable) | identity |
| `width`, `height`, `size()`, `set_size(w, h)` | page size |
| `count` | number of shapes |
| `activate()` | shows the page |
| `shapes()`, `list()`, `connectors()` | the shapes, all items, the connectors |
| `find(id)`, `find_text(text)` | look up a shape by id or by its text |
| `filter(\|s\| …)` | the shapes for which the function returns `true` |
| `describe([#{ cells, pins }])` | a summary of the page as a map |
| `delete(shape_or_list)` | deletes shapes |
| `add_shape(#{ … })` | adds a shape (below) |
| `add_text(x, y, text[, opts])` | adds a text shape |
| `place_symbol(id, #{ x, y, refdes, value, data, params, angle })` | places a library symbol, for example `"electronics:resistor"` |
| `add_waveform(json[, opts])` | adds a waveform ([chapter 7](07-waveforms.md)) |
| `connect(a, b[, opts])` | connects two shapes (or points) with a connector (below) |

`add_shape` keys: `kind` (`rectangle`, `ellipse`, `diamond`, `text`, `waveform`, `path`), `x`,
`y` (the centre), `w`, `h` (default 30 × 18, text 40 × 10), `angle`, `text`, `fill`, `line`,
`text_color` (colours as `"#rrggbb"`), `line_weight`, `text_size`, `line_pattern`, `fill_pattern`,
`data` (shape data), `user` (user cells), `cells` (any cells, values or `[value, formula]`),
`wavejson`, and `points` plus `closed` for paths.

`connect` options: `mode` (glue mode of both ends: `dynamic`, `perimeter`, `free` or `pinned`),
`from_mode`, `to_mode`, `t_from`, `t_to` (positions on the outline), `from_pin`, `to_pin`,
`route`, `begin_arrow`, `end_arrow`, plus the style keys of `add_shape`.

### Shapes

| Member | Meaning |
|---|---|
| `id`, `valid`, `kind`, `is_connector`, `page`, `index` | identity |
| `x`, `y`, `w`, `h`, `angle` | position (centre) and size, assignable |
| `text`, `fill`, `line`, `text_color`, `line_weight`, `text_size` | text and format, assignable |
| `data` | shape data: `s.data.Gain = 20`, `s.data.Part = ()` removes; `s.data.keys()`, `s.data.to_map()` |
| `user` | user cells, used the same way |
| `prop(name)`, `set_prop(name, value[, label])` | shape data field by name |
| `cell(name)`, `formula(name)`, `has_cell(name)`, `set_cell(name, value[, formula])`, `remove_cell(name)`, `cells()` | any cell, for example `"User.ldWaveJSON"` |
| `from`, `to`, `endpoint(which)` | for connectors: the shapes the ends are glued to |
| `glue(which, target[, opts])` | glues a connector end (`"begin"` or `"end"`) to a shape |
| `pins()` | the connection points |
| `connectors()`, `outgoing()`, `incoming()`, `neighbors()`, `downstream()`, `upstream()` | navigate the diagram |
| `bounds()`, `move(dx, dy)`, `delete()` | geometry and editing |

### `selection`

`selection.count`, `selection.list()`, `selection.set(shapes)`, `selection.add(shapes)`,
`selection.clear()`.

### `ld`

| Member | Meaning |
|---|---|
| `ld.version` | the program version |
| `ld.shape(id)` | a shape by id on any page |
| `ld.search_symbols(query[, limit])` | library search (default 20 results), each with `id`, `name`, `library`, `category`, `size` and `pins` |
| `ld.inch(v)`, `ld.pt(v)` | inches and points converted to mm |
| `ld.time()`, `ld.clock()` | the time in seconds; seconds since the run started |
| `ld.transaction([name,] \|\| { … })` | groups changes into an undo step of its own; rolled back if the function fails |
| `ld.on(event, \|…\| { … })`, `ld.off(id)` | event handlers (9.6) |
| `ld.user_error(message)` | stops with a message meant for the user |
| `ld.run_script(path[, args])` | runs another script (relative paths are looked up in the script folders) |
| `ld.trusted` | whether file access is allowed (9.7) |
| `ld.read_file(path)`, `ld.write_file(path, text)`, `ld.getenv(name)` | file and environment access (trusted scripts only) |

## 9.4 Examples

**Add two shapes and connect them**

```rust
let p = app.page;
let a = p.add_shape(#{ kind: "rectangle", x: 40, y: 40, text: "Start" });
let b = p.add_shape(#{ kind: "ellipse", x: 100, y: 40, text: "End", fill: "#dbeafe" });
p.connect(a, b);
```

**Place symbols and wire them**

```rust
let p = app.page;
let r = p.place_symbol("electronics:resistor", #{ x: 50, y: 50, value: "10k" });
let c = p.place_symbol("electronics:capacitor", #{ x: 80, y: 50, value: "100n" });
p.connect(r, c, #{ mode: "pinned", from_pin: 2, to_pin: 1 });
```

**List the shape data of the selection**

```rust
for s in selection.list() {
    for k in s.data.keys() {
        print(`${s.id} ${k} = ${s.prop(k)}`);
    }
}
```

**Find symbols**

```rust
for hit in ld.search_symbols("low noise amplifier", 5) {
    print(`${hit.id}  ${hit.name}`);
}
```

Use `ld.search_symbols` or the Shapes panel to find the id of a symbol (`library:symbol`).

### Bundled examples and the helper module

The `scripts/examples` folder next to the program contains:

| Script | What it does |
|---|---|
| `demo_network.rhai` | builds an office network from the Network Equipment library |
| `demo_testbench.rhai` | builds a test bench from the Test & Measurement library |
| `renumber_refdes.rhai` | renumbers reference designators in reading order |
| `spi_waveform.rhai` | draws an SPI transfer as a waveform |

`scripts/lib/ld_util.rhai` is a module of helpers. Import it with `import "ld_util" as util;` and
call `util::map`, `util::filter`, `util::join`, `util::reading_order`, `util::bbox`, `util::chain`
(connect shapes in order) or `util::blank_page` (the current page if empty, else a new one). Your
own modules go in a `lib` folder of a script folder.

## 9.5 Commands in the palette {#commands-in-the-palette}

A startup script can add commands to the command palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>):

```rust
app.register_action(#{
    id: "my.number_boxes",
    title: "Number the Boxes",
    category: "My Tools",
    keywords: ["count", "label"],
    shortcut: "Ctrl+Alt+N",
    run: || {
        let i = 0;
        for s in app.page.shapes() {
            if s.kind == "rectangle" { i += 1; s.text = `${i}`; }
        }
    },
});
```

Only `id` and `run` are required. In a shortcut, `Cmd` means Ctrl on Windows and Linux and Cmd on
macOS, while `Ctrl` is always the Ctrl key. A `shortcut` that a DiagCraft command already uses, that another
action took first, or that cannot be read is left out, and the status bar says so.

## 9.6 Events

```rust
let id = ld.on("shape_added", |s| {
    if s.kind == "rectangle" { s.fill = "#fef3c7"; }
});
// later: ld.off(id);
```

| Event | Called with |
|---|---|
| `document_changed` | — |
| `selection_changed` | — |
| `shape_added` | the new shape |
| `shape_removed` | the removed shape's id |
| `before_save` | the path being saved |

Events of many changes in a row are combined.

## 9.7 Sandbox and trusted scripts

Scripts cannot open files, start programs or use the network on their own, and `eval` is
disabled. `import` reads modules only from the `lib` folders of the script folders. Saving and
exporting the drawing (`doc.save`, `doc.export_file`) and running other scripts from the script
folders are always allowed.

**Trusted** scripts may also use `ld.read_file`, `ld.write_file`, `ld.getenv` and run scripts by an
absolute path. Scripts you run in the DiagCraft window (console, Run Script…, startup scripts) are
trusted, since they are your own: drawings never carry scripts. On the command line, scripts are
trusted only with `--trusted`.

Errors: `ld.user_error("message")` stops the script with a message for the user; `throw` raises
your own errors, and `try { … } catch (e) { … }` catches them (`e.message`). A stop for the time
limit cannot be caught.

## 9.8 Running scripts from the command line {#running-scripts-from-the-command-line}

```text
diagcraft-cli script build.rhai [--open drawing.diagcraft] [--save out.vsdx] [--trusted] [--timeout 60000] [args...]
```

* `--open` loads a drawing first (`.diagcraft` or a VSDX file); otherwise the script
  starts with a new one-page drawing.
* `--save` saves the result; the extension chooses the format (`.diagcraft`, `.vsdx`, `.svg`,
  `.png`, `.pdf`).
* `--timeout` sets the time limit in milliseconds.
* Remaining arguments are in `ARGS` (put `--` before them if they start with `-`). `print` output
  and the script's value go to standard output, errors to standard error. `app.headless` is
  `true`.
* Exit code 0 means success, 1 that the script failed, 2 a usage error.

Example: convert every drawing of a folder from a shell loop, or generate a drawing from a CSV file
with a trusted script that reads it with `ld.read_file`.
