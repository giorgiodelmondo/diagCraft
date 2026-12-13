# DiagCraft

Diagram editor for electrical and electronic engineering, a Craft app of the ArtCraft suite.
Rust rewrite of lDiagrams on the Craft framework ([storytold/craft-libs](https://github.com/storytold/craft-libs)).
RF analysis is not carried over; RF symbols are. See [PLAN.md](PLAN.md).

## Build

Rust 1.99.1 (pinned in `rust-toolchain.toml`; craft-libs needs 1.95 or later).

```sh
cargo run -p diagcraft          # the app
cargo xtask gate                # fmt, egui fork pin, clippy -D warnings, tests
```

craft-libs is pinned by rev in the root `Cargo.toml`. The `[patch.crates-io]` egui/winit entries
must equal `craft::egui_fork::{REV, WINIT_REV}` of that rev; the gate checks it. Move both together.

## Layout

| Path | Contents |
|---|---|
| `crates/model` | Document, Page, Shape, Cell — pure, no UI |
| `apps/diagcraft` | The desktop app on `craft::ui::shell` |
| `xtask` | The gate |
