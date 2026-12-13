//! diagcraft-symgen integration tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod build;
mod compare;
mod generators;
mod helpers;
mod sandbox;

use std::path::PathBuf;

/// The crate directory.
pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The workspace `libs` directory.
pub fn libs_dir() -> PathBuf {
    crate_dir().join("..").join("..").join("libs")
}

/// A file of tests/data.
pub fn data(name: &str) -> String {
    std::fs::read_to_string(crate_dir().join("tests").join("data").join(name)).unwrap()
}
