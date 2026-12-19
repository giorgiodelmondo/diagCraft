# 7. Timing diagrams (waveforms)

A **waveform** is a shape that draws a digital timing diagram: clocks, signals, buses with values,
groups, edge annotations, a title and cycle numbers. Its content is WaveJSON, the text format of
the WaveDrom timing-diagram tool, so you can paste diagrams written for WaveDrom and copy yours
back out.

A waveform is an ordinary shape on the page. You can move, resize, rotate, group, copy and format
it, and connectors can glue to its signal transitions, which are its connection points.

## 7.1 Creating a waveform

* **Schematic → Insert Waveform** places a default waveform (a clock, a data bus and an enable
  signal) in the middle of the view. The status bar reminds you: *double-click it to edit*.
* **Paste** WaveJSON or **Import…** a WaveJSON or WaveDrom file in the WaveJSON Source panel
  ([7.4](#wavejson-source)). Without a waveform selected, a new one is placed.
* **Scripts** create waveforms with `page.add_waveform(json, #{x, y, w, h})` (7.6).
* **AI agents** can create and change waveforms as well ([chapter 10](10-ai-agents.md)).

## 7.2 Editing in place {#editing-in-place}

**Double-click** a waveform with the Pointer tool to edit it in place. A frame and the cell grid
appear, and the ribbon shows the **Waveform** tab. The status bar shows a short
hint:

> Drag paints · 0 1 x z p = . | set values · type on a bus to label · drag a transition to retime or
> link · Esc done

Press <kbd>Esc</kbd>, click **Done** or click outside the waveform to finish. Every gesture is one
undo step.

### Mouse

| Action | Effect |
|---|---|
| Click a cell | toggle it between 0 and 1 (on a clock: between `p` and `n`) |
| Drag across cells | paint that value |
| Press on a bus cell | select it; drag to select a range |
| <kbd>Shift</kbd>+click | extend the selection |
| <kbd>Shift</kbd>+drag from inside the selection | repeat its pattern; dragged to another signal, copy it there |
| Drag a transition sideways | move it in time |
| Drag a transition to another signal (or use the Edge tool) | draw an edge annotation, then type its label |
| Click a signal name | select the signal (drag or <kbd>Shift</kbd> for several) |
| <kbd>Ctrl</kbd>+drag a signal name | reorder signals |
| Double-click a signal name | rename the signal |
| Double-click the title or an edge label | edit it |
| Right-click | context menu (below) |

### Keyboard

| Key | Effect |
|---|---|
| `0 1 x z h l u d p n P N = 2`–`9` | set the selected cells to that value (typing moves on to the next cell) |
| `.` | extend the previous value |
| `\|` | toggle a gap marker |
| Typing on a bus cell | edit its label |
| Arrow keys | move the selection |
| <kbd>Delete</kbd> | remove the selected edge or signals, or set the selected cells to `x` |
| <kbd>Enter</kbd> or <kbd>F2</kbd> | edit what is selected (name, label, title) |
| <kbd>Ctrl</kbd>+<kbd>=</kbd> / <kbd>Ctrl</kbd>+<kbd>+</kbd> | insert a cycle |
| <kbd>Ctrl</kbd>+<kbd>-</kbd> | delete a cycle |
| <kbd>Esc</kbd> | finish editing |

While a waveform is edited, these keys act on the waveform instead of zooming the view.

### Waveform tab

The ribbon's **Waveform** tab, shown while a waveform is edited: *Signals* (**+ Signal**,
**− Signal**, **Group**, **Ungroup**), *Values* (**0**, **1**, **x**, **z**, **Clock** and **Value**, a
list of all values), *Cycles* (**+ Cycle**, **− Cycle**), *Edges* (**Edge**, the Edge tool, a toggle,
and **Arrow**, the style of the selected edge), and **Source** (shows the WaveJSON Source panel) and
**Done**. With *Classic Toolbars* on, the same controls form the Waveform bar in the format bar's
place.

### Context menu

Right-click a signal or a cell for *Add Signal Below*, *Remove Signal*, *Rename Signal…*,
*Group Signals*, *Ungroup*, *Set Value*, *Edit Label…* (bus cells), *Insert Cycle* and *Delete
Cycle*. Right-click an edge for *Edit Label…*, *Arrow Style* and *Delete Edge*. The menu also offers
*Edit Title…*, *Edge Tool*, *Show WaveJSON Source* and *Done*.

## 7.3 Wave characters

| Character | Meaning |
|---|---|
| `0`, `1` | low, high |
| `l`, `h` | low, high with a sharp edge |
| `x` | undefined |
| `z` | high impedance |
| `u`, `d` | pull-up, pull-down |
| `p`, `n` | clock, positive or negative |
| `P`, `N` | clock with arrows, positive or negative |
| `=`, `2`–`9` | bus value (plain, or in one of eight colours); its label comes from `data` |
| `.` | extend the previous value |
| `\|` | gap marker |

### Edge annotations

An edge joins two named nodes (the `node` string of a signal names points in time):
`"a~>b tSU"`, `"c<->d"`, `"e-|>f"`, `"g+h 5ns"`. The arrow styles are
`<->`, `->`, `~>`, `-~>`, `<~>`, `-|>`, `|->`, `-|-` and `+`; the text after a space is the label.

### Diagram keys

| Key | Meaning |
|---|---|
| `signal` | the signals; a nested array whose first element is a string is a labelled group; `{}` is a spacer |
| signal keys | `name`, `wave`, `data` (array or space-separated string), `node`, `period`, `phase` |
| `edge` | the edge annotations |
| `head`, `foot` | `text` (title, caption), `tick` / `tock` (cycle numbering from that number), `every` |
| `config` | `hscale` (horizontal scale), `skin` |
| `config.slope` | *DiagCraft extension*: transition time in cycles (default 0.12) |
| `markers` | *DiagCraft extension*: vertical time markers, `[{ "at": 4, "label": "T0", "color": "#d00" }]` |
| `regions` | *DiagCraft extension*: highlighted time ranges, `[{ "from": 2, "to": 5, "label": "burst", "color": "#fe8" }]` |

Keys DiagCraft does not understand are kept and written back unchanged, so WaveDrom features that
DiagCraft does not draw are not lost.

## 7.4 The WaveJSON Source panel {#wavejson-source}

*Schematic → WaveJSON Source* (or **Source** in the Waveform tab) shows the WaveJSON of the
waveform being edited, or of the one waveform that is selected. Text and drawing stay in sync both
ways:

* Typing updates the waveform after a short pause. A burst of typing is one undo step.
* Both strict JSON and the relaxed JavaScript syntax WaveDrom users write (unquoted keys, single
  quotes, trailing commas, comments) are accepted.
* When the text is not valid, the error is shown with its line and column, the line is marked, and
  the waveform keeps its last valid content.

| Button | Effect |
|---|---|
| Apply | apply the text now |
| Format | rewrite the text as tidy, canonical WaveJSON |
| Copy | copy the WaveJSON to the clipboard |
| Paste | replace the waveform with WaveJSON from the clipboard (or place a new one) |
| Import… | read a WaveJSON or WaveDrom file the same way |
| Export SVG… | save the waveform alone as an SVG image |

## 7.5 Waveforms in files {#waveforms-in-files}

The WaveJSON is stored in the shape's `User.ldWaveJSON` cell. In `.diagcraft` files it is kept as
it is. When you save as a VSDX drawing (`.vsdx`), the waveform is written as ordinary drawn shapes
together with its WaveJSON, so it shows in other programs and stays editable when DiagCraft opens
the file again. Waveforms are included in PDF, SVG and PNG export and in print.

## 7.6 Waveforms from scripts

```rust
let json = `{
  "signal": [
    { "name": "CLK",  "wave": "p......." },
    { "name": "CS#",  "wave": "10.....1" },
    { "name": "DATA", "wave": "x.345.x.", "data": ["A0", "A1", "A2"] }
  ],
  "head": { "text": "Read cycle", "tick": 0 }
}`;
let wave = app.page.add_waveform(json, #{ x: 100, y: 60, w: 120 });
```

Read or change the WaveJSON of an existing waveform with `wave.cell("User.ldWaveJSON")` and
`wave.set_cell("User.ldWaveJSON", text)`. The bundled example `scripts/examples/spi_waveform.rhai`
draws an SPI transfer of one byte, with an edge annotation and a title.
