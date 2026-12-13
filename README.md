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

DiagCraft is a Rust rewrite of lDiagrams, an earlier C++/Qt editor. The project is under active
development and many features are not there yet.

## Independence

DiagCraft is developed independently. It is **not affiliated with, endorsed by or part of
ArtCraft** or its authors. It uses the open-source Craft libraries
([storytold/craft-libs](https://github.com/storytold/craft-libs)) as a dependency, as any third-party
project may.

## Build

The Rust toolchain is pinned in `rust-toolchain.toml` (1.99.1; the Craft libraries need 1.95 or
later).

```sh
cargo run -p diagcraft          # the app
cargo xtask gate                # format check, egui fork pin, clippy -D warnings, tests
```

The Craft libraries are pinned by git revision in the root `Cargo.toml`. The egui and winit entries
under `[patch.crates-io]` must match `craft::egui_fork::{REV, WINIT_REV}` at that revision; the gate
checks this. Update them together.

## File formats

- `.diagcraft`: the native, versioned format.
- `.ldgt`: lDiagrams files; opened read-only and saved as `.diagcraft`.

## Layout

| Path | Contents |
|---|---|
| `crates/model` | Document, page, shape, cell, geometry and glue. Pure data, no UI |
| `crates/formula` | Cell formula parser and evaluator |
| `crates/io` | `.diagcraft` read/write, `.ldgt` import, clipboard payload |
| `crates/engine` | Edit operations, session with undo/redo, command registry |
| `apps/diagcraft` | The desktop app |
| `xtask` | The gate |
