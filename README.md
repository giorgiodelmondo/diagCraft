# DiagCraft

DiagCraft is a desktop diagramming application. You place shapes on a page, connect them with
connectors that stay glued when shapes move, and lay out the result. It is meant for the everyday
diagrams of technical and business work:

- flowcharts and process maps
- organisation charts
- block, architecture and network diagrams
- floor plans and layouts
- electrical and electronic schematics, RF block diagrams and timing diagrams

Diagrams are built from shapes with editable data cells, formulas, connection points and
reusable symbol libraries. There are also groups, alignment, layering and paged documents that
can grow to fit their content.

DiagCraft is written in Rust. The project is under active development and many features are not
there yet.

![A network diagram in DiagCraft: the ribbon's Home tab above, the symbol tree on the left and the Inspector showing the selected switch's shape data on the right](docs/images/network.png)

| Electronic schematic | Timing diagrams |
|---|---|
| ![An op-amp schematic with net labels, power symbols and a bus, with the Schematic tab of the ribbon open](docs/images/schematic.png) | ![SPI and I²C timing diagrams drawn from WaveJSON, one being edited with the contextual Waveform tab](docs/images/waveforms.png) |

## Independence

DiagCraft is developed independently. It is **not affiliated with, endorsed by or part of
ArtCraft** or its authors. It uses the open-source Craft libraries
([storytold/craft-libs](https://github.com/storytold/craft-libs)) as a dependency, as any third-party
project may.

## Install

Release builds come as:

- Windows: `diagcraft-<version>-win64-setup.exe` installs for all users in `Program Files\DiagCraft`,
  opens `.diagcraft` drawings and adds DiagCraft to "Open with" for `.vsdx`, `.vsdm` and `.vstx`
  files. `diagcraft-<version>-win64-portable.zip` holds the same files to run from a folder.
- Linux: `DiagCraft-<version>-x86_64.AppImage`.

Both bring the app (`diagcraft`), the command line (`diagcraft-cli`), the symbol libraries, the
example scripts and the user manual. How to build them is in [docs/packaging.md](docs/packaging.md).

The interface is in English and Italian (View › Language; Automatic follows the system).

## Build

The Rust toolchain is pinned in `rust-toolchain.toml` (1.99.1; the Craft libraries need 1.95 or
later).

```sh
cargo run -p diagcraft          # the app
cargo run -p diagcraft-cli      # the command line: convert, export, script, mcp, ldlib
cargo xtask gate                # format check, egui fork pin, clippy -D warnings, tests
```

The Craft libraries are pinned by git revision in the root `Cargo.toml`. The egui and winit entries
under `[patch.crates-io]` must match `craft::egui_fork::{REV, WINIT_REV}` at that revision; the gate
checks this. Update them together.

## File formats

- `.diagcraft`: the native, versioned format.
- `.vsdx`: opened and saved; `.vsdm`, `.vstx`, `.vstm` drawings and `.vssx`, `.vssm` stencils are opened.
- Export: SVG, PDF and PNG; netlists (KiCad, SPICE, CSV) and BOM from schematics.

`.vsdx` compatibility was developed with clean-room methods: the file format was analysed from its
public documentation and from sample files, without access to or use of any third-party source code.

## Layout

| Path | Contents |
|---|---|
| `crates/model` | Document, page, shape, cell, geometry and glue. Pure data, no UI |
| `crates/formula` | Cell formula parser and evaluator |
| `crates/io` | `.diagcraft` read/write, import, clipboard payload |
| `crates/engine` | Edit operations, session with undo/redo, command registry |
| `crates/routing`, `crates/labels` | Connector routing, label layout |
| `crates/scene`, `crates/export` | The display list shared by the canvas and the SVG/PDF/PNG export |
| `crates/library`, `crates/symgen`, `crates/kicad` | Symbol libraries, parametric generators, KiCad import |
| `crates/vsdx` | `.vsdx` and stencil interchange |
| `crates/schematic`, `crates/wave` | Schematic mode (nets, ERC, netlists, BOM), timing diagrams |
| `crates/ops`, `crates/tools`, `crates/script` | Shared model operations, the AI tools, Rhai scripting |
| `crates/mcp`, `crates/agents`, `crates/agent-chat`, `crates/assistant` | AI agents: MCP server, attach mode, agent chat, API-key assistant |
| `apps/diagcraft` | The desktop app; its interface catalogs are in `apps/diagcraft/i18n` |
| `apps/diagcraft-cli` | The command line |
| `libs`, `scripts` | Built-in symbol libraries (and their generator sources in `libs/_src`), bundled scripts |
| `docs/manual` | The user manual |
| `packaging` | Icons, the Windows installer, the AppImage |
| `xtask` | The gate |

## License

DiagCraft is licensed under either of the [MIT license](LICENSE-MIT) or the
[Apache License, Version 2.0](LICENSE-APACHE), at your option.
