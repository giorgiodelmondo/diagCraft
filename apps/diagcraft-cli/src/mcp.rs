//! `diagcraft-cli mcp [--open <drawing>] [--automation-read-root <dir>...] [--automation-write-root
//! <dir>...] [--when-closed launch|headless|error] [--headless]`: the MCP server on stdin / stdout
//! (lDiagrams `ldiagrams --mcp`). Each tool call goes to the open DiagCraft window when it lets AI
//! agents in (attach mode, `diagcraft_mcp::attach`), otherwise to a drawing without a window inside
//! the roots, which are then required. Stdout carries JSON-RPC only; problems go to stderr.

use diagcraft_library::Catalog;
use diagcraft_mcp::attach::{AttachOptions, serve_attached_stdio};
use std::process::ExitCode;
use std::sync::Arc;

/// Runs the server with the arguments after `mcp`.
pub fn run(args: &[&str]) -> ExitCode {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let options = match AttachOptions::parse(&args) {
        Ok(options) => options,
        Err(error) => {
            crate::err(&format!("mcp: {error}"));
            return ExitCode::from(2);
        }
    };
    let (catalog, problems) = Catalog::load_default();
    for p in problems.iter().take(crate::MAX_LISTED) {
        crate::err(&format!("warning: {p}"));
    }
    match serve_attached_stdio(&options, Arc::new(catalog)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            crate::err(&format!("mcp: {error}"));
            ExitCode::FAILURE
        }
    }
}
