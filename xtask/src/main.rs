//! `cargo xtask gate`: the checks every change passes, in order, stopping at the first failure.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    match task.as_str() {
        "gate" => gate(),
        "egui-fork" => report("egui-fork", egui_fork()),
        _ => {
            println!("usage: cargo xtask <gate | egui-fork>");
            ExitCode::FAILURE
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_path_buf).unwrap_or_default()
}

fn cargo(args: &[&str]) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let status = Command::new(cargo).args(args).current_dir(root()).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("cargo {} failed ({status})", args.join(" "))) }
}

fn egui_fork() -> Result<(), String> {
    let lock = std::fs::read_to_string(root().join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?;
    craft::egui_fork::check_lockfile(&lock)
}

fn report(step: &str, result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => {
            println!("ok    {step}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("FAIL  {step}: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Features the gate builds with: the test-only binaries.
const TEST_FEATURES: &str = "diagcraft-agent-chat/fake-agent";

type Step<'a> = (&'a str, &'a dyn Fn() -> Result<(), String>);

fn gate() -> ExitCode {
    let steps: [Step<'_>; 4] = [
        ("fmt", &|| cargo(&["fmt", "--all", "--check"])),
        ("egui-fork", &egui_fork),
        ("clippy", &|| {
            cargo(&[
                "clippy",
                "--workspace",
                "--all-targets",
                "--locked",
                "--features",
                TEST_FEATURES,
                "--",
                "-D",
                "warnings",
            ])
        }),
        ("test", &|| cargo(&["test", "--workspace", "--locked", "--exclude", "xtask", "--features", TEST_FEATURES])),
    ];
    for (name, step) in steps {
        if report(name, step()) == ExitCode::FAILURE {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
