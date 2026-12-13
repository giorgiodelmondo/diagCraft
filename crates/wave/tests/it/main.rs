//! diagcraft-wave integration tests (ported from lDiagrams tests/test_waveform.cpp).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test helpers fail loudly")]

mod edit;
mod ldiagrams;
mod model;
mod render;
mod shape;

use diagcraft_wave::{WaveDiagram, parse_wave_json};
use std::path::{Path, PathBuf};

pub fn parsed(text: &str) -> WaveDiagram {
    parse_wave_json(text).unwrap_or_else(|e| panic!("parse failed: {e}"))
}

pub fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

pub fn read_data(name: &str) -> String {
    std::fs::read_to_string(data(name)).unwrap()
}
