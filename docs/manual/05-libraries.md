# 5. Symbol libraries

## 5.1 The built-in libraries

DiagCraft ships **843 symbols in twelve libraries**. They appear in the Shapes panel in this order:

| Library | Symbols | Categories |
|---|--:|---|
| Electronics | 203 | Passives, Diodes, Transistors, Analog ICs, Logic Gates, Digital ICs, Generic ICs, Connectors, Switches & Relays, Transformers, Sources, Power & Ground, Indicators & Electromechanical |
| Electrical & Power | 96 | Switchgear, Transformers & Machines, Distribution & Protection, Control & Industrial |
| RF & Microwave | 116 | Amplifiers, Mixers & Modulators, Oscillators & Synthesizers, Filters, Attenuators, Couplers & Dividers, RF Switches, Antennas, Transmission Lines & Connectors, Converters, Transceivers & Instruments |
| Network Equipment | 117 | Endpoints, Switching & Routing, Wireless, Infrastructure, Industrial & Timing, Ports, Links & Annotations |
| Test & Measurement | 68 | Oscilloscopes & Logic Analyzers, Spectrum & Signal Analyzers, Network & Impedance Analyzers, Signal Sources, Meters, Supplies & Loads, Comms, Optical & Timing, Probes & RF Accessories, Chambers & Antenna Test |
| UML | 67 | Class, Relationships, Use Case, Sequence, Activity, Component & Deployment |
| State Machine | 20 | States, Pseudostates, Transitions & Notes |
| BPMN | 31 | Activities, Events, Gateways, Data & Artifacts, Flows, Pools & Lanes |
| Organisation Chart | 13 | Positions, Teams & Units, Reporting Lines |
| Floor Plan | 26 | Walls & Openings, Rooms & Stairs, Furniture, Kitchen & Bath |
| Timeline | 12 | Axes, Milestones & Events, Spans & Phases |
| General Shapes | 74 | Flowchart, Basic Shapes, Block Arrows, Containers & Callouts |

* **General Shapes, UML, State Machine, BPMN, Organisation Chart, Floor Plan and Timeline** are
  ready-made shapes for flowcharts, business processes, org charts, software diagrams, floor plans,
  roadmaps and general drawings. Their fill, line and text can be formatted like any other shape.
  BPMN events and gateways and timeline markers carry their label beside them. Floor plan shapes are
  sized for a page drawn at 1:50 (Page Setup → drawing scale): a 900 mm door is 18 mm on paper.
  Organisation chart positions linked with reporting lines are arranged by Arrange → Layout → Top
  to Bottom.
* **Electronics, Electrical & Power and RF & Microwave** are schematic symbols drawn on a 2.54 mm
  (100 mil) pin grid, with named and numbered pins of an electrical type, a reference-designator
  prefix and a default value. RF symbols also carry shape data such as *Gain*, *NF* or *Frequency*,
  which you can fill in for documentation.
* **Network Equipment and Test & Measurement** are line-art devices whose ports are named
  connection points (`eth0`, `CH1`, `RF_IN`, …), with data such as *Hostname*, *IP*, *Model* or
  *AssetTag*.

Some symbols are **parametric** (pin count, number of ways, ports, rack units …), and 86
electronic and electrical symbols have both an IEC 60617 and an ANSI / IEEE 315 drawing (5.3).

## 5.2 Finding and placing symbols

* **Browse** the groups of the Shapes panel: library, then category. Each tile shows a thumbnail of
  the symbol.
* **Search**: *Search symbols* matches names, keywords, category and library names, fuzzily and
  ranked. Common abbreviations and synonyms find the same symbols, for example `lna` and *low noise
  amplifier*, `opamp` and *operational amplifier*, `gnd` and *ground*, `xfmr` and *transformer*,
  `ap` and *access point*, `psu` and *power supply*, `bpf`, `band pass` and `band-pass`.
* **Place** a symbol by dragging it onto the page, by a double-click or by <kbd>Enter</kbd> (in the
  middle of the view). With *Snap to Grid* on, the position snaps to the grid.

### Reference designators {#reference-designators}

When placed, each symbol gets the next free designator for its prefix **on that page** (`R1`, `R2`,
`U1` …). The designator and the value are stored as the shape data fields `Prop.RefDes` and
`Prop.Value` and drawn as the symbol's label. *Schematic → Annotate* renumbers designators
([6.5](06-schematic.md#annotation)).

## 5.3 IEC 60617 and ANSI / IEEE 315 {#iec-and-ansi}

The symbol style is a **setting of the drawing**. *Tools → Symbol Style: IEC 60617* or *Symbol
Style: ANSI / IEEE 315* redraws every symbol on every page that has both variants (one undo step);
symbols placed afterwards use the same style, and the Shapes panel shows its thumbnails in it.
Both variants share the box and the pins, so connections are not affected.

## 5.4 Parametric symbols

Generated symbols include DIP ICs, resistor networks, pin headers and terminal blocks, switches,
splitters, busbars, protection relays, PLC I/O cards, rack-mount network devices and instruments.
Right-click the symbol in the Shapes panel → **Place with Parameters…** to enter values (for
example `pins = 16`); a double-click places it with its default parameters. Scripts and AI agents
pass parameters when they place the symbol.

## 5.5 KiCad symbol libraries

*Tools → Import KiCad Symbol Library…* converts a KiCad 6 or later `.kicad_sym` file into a user
library (a folder named after the file in the user library folder, [11.4](11-reference.md#file-locations))
and adds it to the Shapes panel. The status bar reports how many symbols were imported.

Imported: symbols (including `extends`), the Reference, Value, Description, keywords, Datasheet and
Footprint properties, rectangles, polylines, circles, arcs, Bézier curves, text, and pins (type,
orientation, length, name, number, hidden). Of multi-unit parts and De Morgan alternates, unit 1 and
the shared unit with the first body style are imported. Coordinates are converted to millimetres
with the symbol box snapped to the 1.27 mm grid, so that pins stay on the grid. Other elements are
skipped with a warning.

## 5.6 VSDX stencils {#vsdx-stencils}

*Tools → Open Stencil…* adds a `.vssx` or `.vssm` stencil as a library of the Shapes panel: each
master becomes a tile and is copied onto the page when placed. The stencil stays in the panel until
the libraries are reloaded or DiagCraft is closed.

Shapes go the other way with *File → Save as Stencil…* (the shapes of the shown page) or *Save as
Stencil…* in the right-click menu of a library heading (My Shapes and opened stencils): see
[8.4](08-vsdx-files.md#saving-stencils).

*Tools → Reload Symbol Libraries* reads the built-in and user libraries again (useful while you
edit your own library files).

### My Shapes {#my-shapes}

To keep shapes you drew for later, select them and choose *Add to My Shapes…* (in the shape's
right-click menu, the *Tools* menu and the ribbon's *Insert* tab), then give them a name; one
shape's text is offered. Copies of the shapes, with their format, shape data and the connectors
glued between them, go to the **My Shapes** library at the top of the Shapes panel, and are placed
like any symbol: dragged onto the page, double-clicked, or found by name in the search. Right-click
an entry for *Rename…* and *Delete from My Shapes*; the library goes with its last entry. My Shapes
is the `my_shapes` folder of the user library folder ([11.4](11-reference.md#file-locations)), so it
is kept from one session to the next.

## 5.7 Writing your own library {#own-library}

User libraries live in the **user library folder** ([11.4](11-reference.md#file-locations)), one
folder per library:

```text
libraries/
  mylab/
    library.json        { "id": "mylab", "name": "My Lab", "order": 90, "categories": ["fixtures"] }
    fixtures.json       { "id": "fixtures", "name": "Fixtures", "symbols": [ … ] }
    generators.rhai     optional: generators of parametric symbols
```

`order` sorts the libraries in the Shapes panel (the built-in ones use 10 to 80). Folders whose
name starts with `_` or `.` are skipped.

### Symbol JSON

Coordinates are symbol-local **millimetres**, origin at the top-left of the symbol box, *y* down.

```json
{
  "id": "amp_ext", "name": "Amplifier with bypass", "prefix": "U", "value": "AMP",
  "keywords": "amplifier bypass gain",
  "size": [10.16, 10.16], "label": "below",
  "data": { "Gain": 16, "Supply": "5 V" },
  "graphics": [
    { "d": "M0 5.08 L1.27 5.08" }, { "d": "M8.89 5.08 L10.16 5.08" },
    { "d": "M1.27 0.635 L8.89 5.08 L1.27 9.525 Z", "fill": "bg" },
    { "text": "A", "at": [3.7, 5.08], "h": 1.1 }
  ],
  "pins": [
    { "number": "1", "name": "IN",  "type": "input",  "at": [0, 5.08],     "dir": "left"  },
    { "number": "2", "name": "OUT", "type": "output", "at": [10.16, 5.08], "dir": "right" }
  ]
}
```

| Key | Meaning |
|---|---|
| `id` | unique within the library; the full id is `<library>:<id>` (for example `mylab:amp_ext`) |
| `name`, `description`, `keywords` | the tile's name, its description, search terms |
| `prefix`, `value` | designator prefix (empty: none) and default value |
| `size` | the symbol box `[w, h]` in mm |
| `label` | where the designator and value are drawn: `below`, `above`, `left`, `right`, `inside`, `none` |
| `graphics` | items drawn in every style |
| `styles` | `{ "iec": [items], "ansi": [items] }`: style-specific items (same box and pins) |
| `pins` | `number`, `name`, `type` (`passive`, `input`, `output`, `bidirectional`, `tri_state`, `power_in`, `power_out`, `open_collector`, `open_emitter`, `no_connect`, `unspecified`), `at` `[x, y]`, `dir` (`left`, `right`, `up`, `down`: the direction a wire leaves), optional `length` (a pin line drawn towards the body) |
| `data` | default shape data (`Prop.<key>`) |
| `generator`, `params` | parametric symbol: the name of a function in `generators.rhai` and its default parameters |
| `shapes` | instead of `graphics` and `pins`: ready-made shapes in the drawing's own format, copied onto the page as they are (this is how the General Shapes, UML, State Machine, BPMN, Organisation Chart, Floor Plan and Timeline libraries are built) |

Drawing items: `{ "d": "<SVG path: M L H V C Q A Z>" }`, `{ "rect": [x, y, w, h] }`,
`{ "circle": [cx, cy, r] }`, `{ "dot": [cx, cy, r] }` (filled), and
`{ "text": "…", "at": [x, y], "h": 2, "align": "c"|"l"|"r", "rot": 0 }` (single-stroke font).
`"fill"` is `"none"` (the default), `"bg"` (the shape's fill colour) or `"solid"` (the line
colour).

### Generators (parametric symbols)

`generators.rhai` defines one function per generator. Each receives the parameter map and returns
a map with `size`, `graphics` and `pins` (and optionally `value`), built with the drawing helpers
`S::…`; `G` is the 2.54 mm pin grid. Parameters typed in *Place with Parameters…* may arrive as
text, so convert them:

```rust
// generators.rhai of library "mylab": an input card with n inputs. params: n
fn card(p) {
    let n = math::max(1, math::min(32, math::floor(tonumber(p.n) ?? 4)));
    let h = (n + 1) * G;
    let g = [S::rect(G, 0, 4 * G, h, "bg"), S::text("IN", 3 * G, G * 0.6, 1.2)];
    let pins = [];
    for k in 1..=n {
        let y = k * G;
        g.push(S::line(0, y, G, y));
        pins.push(S::pin(k, "IN" + k, 0, y, "left", "input"));
    }
    #{ size: [5 * G, h], graphics: g, pins: pins }
}
```

and in the category file:
`{ "id": "card8", "name": "Input card", "prefix": "A", "generator": "card", "params": { "n": 8 } }`.

Helpers include `S::line`, `S::rect`, `S::circle`, `S::dot`, `S::text`, `S::path`, `S::pathd`,
`S::join` and `S::pin(number, name, x, y, dir, type, length)`; `math::…`, `tostring` and `tonumber`
are available. Generators run in a sandbox without file or system access.

### Checking a library

`diagcraft-cli ldlib validate <libs-folder> [grid-mm]` loads every library below the folder and
checks every symbol: ids and names, positive sizes, parseable drawing items inside the box, both or
no style variants, unique pin numbers, pin directions, pins inside the box and on the grid
(1.27 mm by default; 0 skips the grid check). See [11.3](11-reference.md#command-line).
