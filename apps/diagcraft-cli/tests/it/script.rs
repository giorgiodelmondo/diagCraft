//! `diagcraft-cli script` (lDiagrams `cli_script_generate`, `cli_script_error`,
//! `cli_script_roundtrip` of tests/scripting_tests.cmake; the RF examples replaced by non-RF ones).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CLI: &str = env!("CARGO_BIN_EXE_diagcraft-cli");

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/examples")
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("diagcraft-cli-script-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn script(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(CLI).arg("script").args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn generate_then_roundtrip() {
    let dir = temp("generate");
    let drawing = dir.join("network.diagcraft");
    let generated = script(&[examples().join("demo_network.rhai").as_os_str(), "--save".as_ref(), drawing.as_os_str()]);
    assert!(generated.status.success(), "{}", text(&generated.stderr));
    assert!(drawing.is_file());

    let roundtrip =
        script(&[examples().join("renumber_refdes.rhai").as_os_str(), "--open".as_ref(), drawing.as_os_str()]);
    assert!(roundtrip.status.success(), "{}", text(&roundtrip.stderr));
    assert!(text(&roundtrip.stdout).contains("Renumbered"), "{}", text(&roundtrip.stdout));
}

#[test]
fn error_exits_non_zero() {
    let dir = temp("error");
    let file = dir.join("cli_error.rhai");
    std::fs::write(&file, "throw \"intentional failure\";\n").unwrap();
    let run = script(&[file.as_os_str()]);
    assert!(!run.status.success());
    assert!(text(&run.stderr).contains("intentional failure"), "{}", text(&run.stderr));
}

#[test]
fn args_values_and_save() {
    let dir = temp("args");
    let file = dir.join("args.rhai");
    std::fs::write(
        &file,
        "app.page.add_shape(#{ kind: \"rectangle\", x: 20, y: 20, text: ARGS[0] });\n\
         print(`args ${ARGS.len()}`);\n\
         app.page.count\n",
    )
    .unwrap();
    let saved = dir.join("out.diagcraft");
    let run = script(&[file.as_os_str(), "--save".as_ref(), saved.as_os_str(), "first".as_ref(), "second".as_ref()]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    let stdout = text(&run.stdout);
    assert!(stdout.contains("args 2"), "{stdout}");
    assert!(stdout.lines().any(|l| l.trim() == "1"), "{stdout}");

    let check = dir.join("check.rhai");
    std::fs::write(&check, "if app.page.find_text(\"first\") == () { throw \"missing\" }\n").unwrap();
    let reopened = script(&[check.as_os_str(), "--open".as_ref(), saved.as_os_str()]);
    assert!(reopened.status.success(), "{}", text(&reopened.stderr));
}

#[test]
fn sandbox_without_trusted() {
    let dir = temp("sandbox");
    let file = dir.join("read.rhai");
    std::fs::write(&file, "ld.read_file(\"x.txt\")\n").unwrap();
    assert!(!script(&[file.as_os_str()]).status.success());
    let usage = Command::new(CLI).arg("script").output().unwrap();
    assert!(!usage.status.success());
}
