# 6. Schematics

DiagCraft understands the electrical connectivity of a drawing. With the symbols of the
Electronics and Electrical & Power libraries you draw wires and buses, see whole nets highlighted,
check the drawing with an electrical rules check (ERC), number the components and export netlists
and a bill of materials. All of it is in the **Schematic** menu.

None of this needs a special file type: a schematic is an ordinary drawing, and the connection
information is stored in ordinary shape cells, so it is kept in `.diagcraft` and `.vsdx` files.

## 6.1 How connectivity works

Connections are always explicit. DiagCraft never guesses them from lines that happen to cross.

* A **wire** connects whatever its two ends are glued to: symbol pins, junctions or other shapes.
* **Pins that touch**: pins of different symbols that lie exactly on top of each other are
  connected. This is how a ground symbol, a power port, a net label or a no-connect marker dropped
  onto a pin works.
* A **T-junction** is a small junction dot that every wire of the T is glued to. When you end a wire
  on another wire, the other wire is split at that point and a junction is created. **Wires that
  cross without a junction are not connected.**
* **Net labels** with the same name on the same page are the same net. **Power ports** (ground, VCC
  …) with the same name are the same net on every page of the drawing.
* A **bus** carries the members named by its label ([6.3](#buses)).

The name of a net label or power port is the first line of its text (double-click it to edit the
text). A net takes the first power-port name on it, else the first label name, else an automatic
name `N$1`, `N$2` …

## 6.2 Drawing wires {#wire-tool}

Choose *Schematic → Wire* (<kbd>Shift</kbd>+<kbd>W</kbd>). Then:

1. **Click** a pin, a junction, a wire or an empty spot to start the wire. Starting on a wire makes a
   T-junction there.
2. **Click** empty spots to place bends. The wire is routed through them. Bends snap to a 1 mm grid,
   and a click close to the horizontal or vertical line of the previous point lines up with it. Hold
   <kbd>Alt</kbd> to place a bend without snapping.
3. **Click** a pin, a junction or a wire to finish there.

| Key or action | Effect |
|---|---|
| Double-click, <kbd>Enter</kbd> or right-click | End the wire at the last point (a free end) |
| <kbd>Backspace</kbd> | Remove the last bend |
| <kbd>Esc</kbd> | Cancel the wire |

Each wire is one undo step. Wires are ordinary connectors, so everything in
[chapter 4](04-connectors.md) (re-routing, moving segments, Reset Route) applies to them.

## 6.3 Buses {#buses}

*Schematic → Bus* (<kbd>Shift</kbd>+<kbd>B</kbd>) draws a bus the same way as a wire; buses are drawn
thicker. Name a bus by placing a net label on it:

| Label | Members |
|---|---|
| `D[0..7]` | `D0` … `D7` |
| `A[3..1]` | `A3`, `A2`, `A1` |
| `{SDA SCL}` or `{SDA,SCL}` | `SDA`, `SCL` |

A **bus entry** (*Schematic → Place Bus Entry*) connects a wire to the bus. The bus entry does not
connect anything electrically by itself: the wire's net is the member named by the net label on
that wire (for example `D3`).

## 6.4 Net symbols

The *Schematic* menu places these symbols of the Electronics library in the middle of the view
(on the grid when Snap to Grid is on). Drag them onto a pin or a wire end afterwards.

| Command | Places |
|---|---|
| Place Net Label | a net label; edit its text to name the net |
| Place Ground | a ground power port |
| Place VCC | a VCC power port |
| Place No-Connect | a no-connect marker, for pins you leave open on purpose |
| Place Bus Entry | a bus entry |
| Place Junction | a junction dot |

You can also find these and more power symbols in the Shapes panel (category *Power & Ground*).

## 6.5 Seeing nets {#net-highlight}

* **Hover** over a wire or a pin: the whole net is highlighted, with its wires, pins and labels,
  across T-junctions. Hovering over a bus highlights the bus.
* **Select** one wire or net symbol: its net stays highlighted, and the status bar shows a line such
  as `Net GND: 6 pins, 4 wires` (or `Bus D[0..7] (8 members)`).
* Junction dots are drawn at T-junctions only, never at plain crossings.

### The Schematic panel

*Schematic → Schematic Panel* shows the panel with two tabs:

* **Nets**: every net with its name and its pins (`R1.2, U1.3 (IN)` …). Clicking a net selects its
  shapes and shows its page.
* **ERC**: the findings of the last electrical rules check (6.6).

## 6.6 Electrical rules check {#erc}

*Schematic → Electrical Rules Check* (or the button on the ERC tab) checks the whole drawing. The
status bar shows a summary such as `ERC: 1 error, 3 warnings`, and the findings are listed on the
ERC tab of the Schematic panel, errors first. Click a finding to show its page and select the shapes
it is about.

| Finding | Severity |
|---|---|
| Power nets shorted: GND, VCC | Error |
| Duplicate designator R3 (2x) | Error |
| Unconnected pin U1.4 (EN) | Warning |
| Net *n* has only one pin | Warning |
| Net *n* connects no pins | Warning |
| Net has several names: … | Warning |
| No-connect marker on connected net *n* | Warning |
| Wire end not connected | Warning |
| Bus without a name label | Warning |
| Net *n* is not a member of bus *b* / Bus entry wire of bus *b* has no member label | Warning |

Pins marked with a no-connect marker are not reported as unconnected.

## 6.7 Annotation {#annotation}

Each symbol gets a reference designator (`R1`, `C4`, `U2` …) when it is placed
([5.2](05-libraries.md#reference-designators)). To renumber them:

* **Annotate (Keep Existing)** keeps designators that are valid and unique, and numbers only the new
  (`R?`), unnumbered and duplicate ones, with the lowest free numbers.
* **Annotate (Renumber All)** numbers everything again from 1, per prefix.

Numbering runs in reading order: page by page, top to bottom, then left to right. Power symbols
(prefixes starting with `#`), labels, ports and junctions are left alone. The status bar reports
how many designators changed and lists any duplicates that remain. Each run is one undo step.

The bundled example script `scripts/examples/renumber_refdes.rhai` shows how to renumber with your
own rules ([chapter 9](09-scripting.md)).

## 6.8 Netlists and bill of materials

The *Schematic* menu exports:

| Command | File | Content |
|---|---|---|
| Export Netlist (KiCad)… | `.net` | KiCad netlist: components with library, value, footprint and fields; nets with their pins, pin names and types |
| Export Netlist (SPICE)… | `.cir` | one element line per component; ground nets (`GND`, `0`, `AGND`, `GNDA`) become node `0`; unconnected pins become `NC_<ref>_<pin>`; designators that do not start with a SPICE element letter become subcircuit instances `X<ref>` |
| Export Netlist (CSV)… | `<name>-netlist.csv` | one row per pin: `Net,Ref,Pin,PinName,PinType` |
| Export Bill of Materials… | `<name>-bom.csv` | components grouped by value, footprint, symbol and fields: `Item,Qty,Reference,Value,Footprint,Symbol,…` |

Components are the shapes with a reference designator (`Prop.RefDes`) that does not start with `#`.
Their value, footprint and description come from the shape data fields `Prop.Value`,
`Prop.Footprint` and `Prop.Description`; other `Prop.*` fields become extra columns or fields. Nets
without pins, and pins that only carry a no-connect marker, are left out of netlists.

## 6.9 Clean-up and display

* **Clean Up Junctions** removes junctions on the current page that join only two wires (the two
  wires become one again) or that no wire uses any more. Use it after deleting wires.
* **Line Jumps** (on by default) draws a small arc where two connectors cross without being
  connected: the connector that is later in the stacking order jumps, on its horizontal segments.
  The setting applies to every connector, not just wires, and is not saved in the drawing.
