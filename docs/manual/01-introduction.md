# 1. Introduction

DiagCraft is a diagram editor for anyone who needs clear, tidy diagrams: business analysts,
teachers, software developers, network administrators, and electrical and electronic engineers.
Typical drawings are:

* flowcharts and process maps;
* organisation charts;
* block, architecture and network diagrams;
* UML diagrams (class, use case, sequence, activity, component) and state machines;
* floor plans and layouts;
* electrical and electronic schematics, RF block diagrams and timing diagrams.

You work the way most diagram editors work: pick a shape from the **Shapes** panel, drop it on a
page, type its text, and connect it to other shapes. DiagCraft adds a few things that make larger
diagrams easier to keep in order:

* **Connectors that stay connected.** A connector end can be glued to a connection point, to any
  point of a shape's outline, or to the shape as a whole. An obstacle-avoiding router draws
  right-angle routes, keeps unrelated routes still when you move a shape, separates parallel lines
  and draws small jumps where lines cross ([chapter 4](04-connectors.md)).
* **843 built-in symbols** in twelve libraries: General Shapes (flowchart, basic shapes, block
  arrows, containers and callouts), UML, State Machine, BPMN, Organisation Chart, Floor Plan,
  Timeline, Electronics, Electrical & Power, RF &
  Microwave, Network Equipment and Test & Measurement. Electronic symbols come in IEC 60617 and
  ANSI / IEEE 315 styles; KiCad symbol libraries and VSDX stencils can be added
  ([chapter 5](05-libraries.md)).
* A **net-aware schematic mode** with an electrical rules check and KiCad, SPICE and CSV netlist
  and bill-of-materials export ([chapter 6](06-schematic.md)).
* A **timing diagram** object compatible with WaveDrom's WaveJSON, edited directly on the page
  ([chapter 7](07-waveforms.md)).
* **VSDX files**: DiagCraft opens `.vsdx` drawings, templates and stencils and saves `.vsdx`
  drawings, `.vstx` templates and `.vssx` stencils ([chapter 8](08-vsdx-files.md)).
* **Scripting** in Rhai, with a console in the app and a command-line runner
  ([chapter 9](09-scripting.md)).
* **AI agents**: the Assistant panel lets a coding agent you already use (Claude Code, Codex and
  others) draw and edit the open drawing, and agents can also reach DiagCraft over MCP
  ([chapter 10](10-ai-agents.md)).

## 1.1 Installing DiagCraft

- **Windows:** run `diagcraft-<version>-win64-setup.exe`. It installs DiagCraft for all users in
  `Program Files\DiagCraft` (Windows asks for administrator rights), adds it to the Start menu,
  makes it the program for `.diagcraft` drawings and adds it to *Open with* for `.vsdx`, `.vsdm`
  and `.vstx` files without taking them over. To run DiagCraft without installing it,
  unpack `diagcraft-<version>-win64-portable.zip` into any folder. Uninstalling leaves your
  settings, libraries and scripts in place.
- **Linux:** make `DiagCraft-<version>-x86_64.AppImage` executable and run it.

## 1.2 Starting DiagCraft

DiagCraft consists of two programs:

| Program | Use it for |
|---|---|
| `diagcraft` | the editor |
| `diagcraft-cli` | the command line: converting and exporting drawings, running scripts, the MCP server for AI agents, and the library tool ([11.3](11-reference.md#command-line)) |

Start the editor from its icon, or from a terminal with an optional drawing to open:

```sh
diagcraft                      # a new, empty drawing
diagcraft plan.diagcraft       # open a drawing
diagcraft office.vsdx          # open a VSDX drawing
```

The built-in symbol libraries and scripts are read from the `libs` and `scripts` folders next to
the program (on Linux, from `share/diagcraft` beside its `bin` folder).

One window holds one drawing. A new drawing has one A4 landscape page (297 × 210 mm).

*File → New from Template* starts a drawing from a small example made of library shapes, to edit
rather than draw from nothing:

| Template | What it holds |
|---|---|
| Flowchart | a process with a decision, on an A4 portrait page |
| BPMN Process | a pool with start and end events, tasks and an exclusive gateway |
| Organisation Chart | an executive with an assistant, three managers and their staff |
| Floor Plan | two rooms with walls, doors, windows, furniture and dimension lines, on an A3 page at 1:50 (lengths in metres) |
| Roadmap | a year in months with three phases, an event and two milestones |

Like *New Drawing*, it opens the new drawing next to the ones already open
([2.11](02-workspace.md#drawing-tabs)).

**Your own templates.** *File → Save as Template…* saves a copy of the drawing in your templates
folder (`templates` in the DiagCraft data folder: `%LOCALAPPDATA%\diagcraft\templates` on Windows,
`~/.local/share/diagcraft/templates` on Linux, `~/Library/Application Support/diagcraft/templates`
on macOS); the drawing you are working on keeps its own file. Every drawing in that folder, VSDX
templates (`.vstx`) included, is listed under the built-in ones in *File → New from Template*, by
file name. Picking one starts a new, untitled drawing that is a copy of it, so the template itself
is never changed; to change a `.diagcraft` template, open it with *File → Open…* and save it (a
`.vstx` template opens as a new drawing too: save it over the template with *Save As…*). To remove
one, delete its file from the folder.

You can also drag drawings from the file manager onto the window to open them (a VSDX stencil
dropped there is added to the Shapes panel). Each drawing opens in a tab of its own; opening a
drawing that is already open shows its tab. *File → Open Recent* lists the last ten drawings you opened or
saved.

## 1.3 File formats

| Extension | Open | Save | Notes |
|---|:-:|:-:|---|
| `.diagcraft` | ✓ | ✓ | **Native format.** A JSON text file with pages, shapes and their cells, geometry, glue, shape data and waveforms. Saves are atomic: a failed save never leaves a truncated file. |
| `.vsdx` | ✓ | ✓ | VSDX drawing. DiagCraft data that the VSDX format has no place for is kept in extra cells, so a re-opened file stays fully editable ([chapter 8](08-vsdx-files.md)). |
| `.vsdm` | ✓ | — | Macro-enabled VSDX drawing: opened like `.vsdx`; macros are not run. |
| `.vstx`, `.vstm` | ✓ | `.vstx` | VSDX templates: opening one starts a new, untitled drawing made from it. *Save As…* writes `.vstx`. |
| `.vssx`, `.vssm` | ✓ | `.vssx` | VSDX stencils. A stencil has no pages, so *File → Open…* gives an empty drawing; use *Tools → Open Stencil…* to add its masters to the Shapes panel. *File → Save as Stencil…* writes one ([8.4](08-vsdx-files.md#saving-stencils)). |
| `.kicad_sym` | import | — | KiCad symbol libraries become user libraries (*Tools → Import KiCad Symbol Library…*). |
| WaveJSON (`.json`, `.json5`, `.js`, `.txt`) | import | — | Timing diagrams ([chapter 7](07-waveforms.md)). A waveform can also be exported as SVG. |
| `.pdf`, `.svg`, `.png`, `.jpg`, `.html` | — | export | *File → Export…* (current page or all pages, [3.10](03-drawing.md#print-export)). |
| `.net`, `.cir`, `.csv` | — | export | KiCad and SPICE netlists, CSV netlist and bill of materials ([chapter 6](06-schematic.md)). |

!!! note "Which files Save writes in place"
    *File → Save* writes back to `.diagcraft`, `.vsdx` and `.vstx` files. Any other file you
    opened (`.vsdm`, stencils) is an import: the first *Save* opens *Save As*, which offers
    *DiagCraft drawing* (`.diagcraft`), *VSDX drawing* (`.vsdx`) and *VSDX template* (`.vstx`).
    A name typed without an extension gets `.diagcraft`. A template you open starts an untitled
    drawing, so its first *Save* asks for a name too.
