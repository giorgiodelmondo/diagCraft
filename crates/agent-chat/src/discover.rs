//! Which ACP agents are installed here. A desktop app often starts without the shell's PATH, so the
//! usual install folders are searched too. Discovery never starts a login or a session: each agent
//! found is asked for `--version` (with a time limit), and whether it looks signed in comes only
//! from whether its own credentials file exists or a key variable is set.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// An agent DiagCraft knows how to start in ACP mode.
#[derive(Debug)]
pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    /// Program names to look for, in order of preference.
    pub programs: &'static [&'static str],
    /// Arguments that put it in ACP mode.
    pub args: &'static [&'static str],
    /// Its one-line install hint.
    pub install: &'static str,
    /// Its own credentials file, relative to the home folder (`None`: can't tell).
    pub credentials: Option<&'static str>,
    /// The variable that moves its settings folder, with the credentials file's name inside it.
    pub config_dir_var: Option<(&'static str, &'static str)>,
    /// Variables holding a key it uses instead of a login.
    pub key_vars: &'static [&'static str],
    /// Retired by its maker: still used when installed, never offered for install.
    pub retired: bool,
    /// Whether `--version` prints its version (Antigravity's server prints a build date slowly).
    pub reports_version: bool,
}

/// The agents the picker knows. The first one found is the default.
pub const KNOWN: &[Known] = &[
    Known {
        id: "claude",
        name: "Claude Code",
        programs: &["claude-agent-acp", "claude-code-acp"],
        args: &[],
        install: "npm install -g @agentclientprotocol/claude-agent-acp",
        credentials: Some(".claude/.credentials.json"),
        config_dir_var: Some(("CLAUDE_CONFIG_DIR", ".credentials.json")),
        key_vars: &["ANTHROPIC_API_KEY"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "codex",
        name: "Codex",
        programs: &["codex-acp"],
        args: &[],
        install: "npm install -g @agentclientprotocol/codex-acp",
        credentials: Some(".codex/auth.json"),
        config_dir_var: Some(("CODEX_HOME", "auth.json")),
        key_vars: &["OPENAI_API_KEY", "CODEX_API_KEY"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "antigravity",
        name: "Google Antigravity",
        programs: &["agy_acp_server.par", "agy_acp_server"],
        args: &[],
        install: "download the Antigravity ACP server (agentclientprotocol.com/registry) and put it on your PATH",
        credentials: Some(".gemini/antigravity-acp/acp_token.json"),
        config_dir_var: None,
        key_vars: &["GEMINI_API_KEY"],
        retired: false,
        reports_version: false,
    },
    // Google ended it for consumer accounts in favour of Antigravity; an installed one is still
    // found (enterprise licences may keep it working), but nobody is sent to install it.
    Known {
        id: "gemini",
        name: "Gemini CLI",
        programs: &["gemini"],
        args: &["--acp"],
        install: "npm install -g @google/gemini-cli",
        credentials: Some(".gemini/oauth_creds.json"),
        config_dir_var: None,
        key_vars: &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        retired: true,
        reports_version: true,
    },
    Known {
        id: "opencode",
        name: "OpenCode",
        programs: &["opencode"],
        args: &["acp"],
        install: "npm install -g opencode-ai",
        credentials: Some(".local/share/opencode/auth.json"),
        config_dir_var: None,
        key_vars: &[],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "copilot",
        name: "GitHub Copilot CLI",
        programs: &["copilot"],
        args: &["--acp"],
        install: "npm install -g @github/copilot",
        credentials: None,
        config_dir_var: None,
        key_vars: &["GH_TOKEN", "GITHUB_TOKEN"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "qwen",
        name: "Qwen Code",
        programs: &["qwen"],
        args: &["--acp"],
        install: "npm install -g @qwen-code/qwen-code",
        credentials: Some(".qwen/oauth_creds.json"),
        config_dir_var: None,
        key_vars: &["DASHSCOPE_API_KEY"],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "goose",
        name: "goose",
        programs: &["goose"],
        args: &["acp"],
        install: "see block.github.io/goose (installer script or Homebrew)",
        credentials: None,
        config_dir_var: None,
        key_vars: &[],
        retired: false,
        reports_version: true,
    },
    Known {
        id: "vibe",
        name: "Mistral Vibe",
        programs: &["vibe-acp"],
        args: &[],
        install: "uv tool install mistral-vibe",
        credentials: None,
        config_dir_var: None,
        key_vars: &["MISTRAL_API_KEY"],
        retired: false,
        reports_version: true,
    },
];

/// Whether an agent looks signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Login {
    /// Its credentials file is there.
    LooksSignedIn,
    /// No login file, but one of its key variables is set.
    KeyInEnvironment,
    /// Its credentials file is missing (it may still take a key from the environment).
    NotSignedIn,
    /// It keeps no file DiagCraft can look at (system keychain, or unknown).
    Unknown,
}

impl Login {
    /// A few words for the picker.
    pub fn words(self) -> &'static str {
        match self {
            Login::LooksSignedIn => "signed in",
            Login::KeyInEnvironment => "key set",
            Login::NotSignedIn => "not signed in",
            Login::Unknown => "",
        }
    }
}

/// A known agent that isn't installed, with its one-line install hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub id: &'static str,
    pub name: &'static str,
    pub install: &'static str,
}

/// An installed agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: &'static str,
    pub name: &'static str,
    /// The full command: the program's path and its ACP arguments.
    pub argv: Vec<String>,
    pub version: Option<String>,
    pub login: Login,
    /// Why its program doesn't start: asked for `--version`, it failed without printing one.
    pub problem: Option<String>,
    /// Its install hint, to reinstall it with.
    pub install: &'static str,
}

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detection {
    pub found: Vec<Found>,
    /// Known agents not found (retired ones left out).
    pub missing: Vec<Missing>,
    pub took_ms: u64,
}

fn home_in(var: &dyn Fn(&str) -> Option<OsString>, windows: bool) -> Option<PathBuf> {
    var(if windows { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// PATH, then the usual places npm, Homebrew, nvm, Volta, bun and pipx put commands, and on
/// Windows Node's own install folders: a launcher can start DiagCraft with a PATH that lacks them.
pub fn search_dirs() -> Vec<PathBuf> {
    search_dirs_in(&|name| std::env::var_os(name), cfg!(windows))
}

/// `v22.14.0` (or `22.14.0`) as (major, minor, patch); `None` when the name isn't a version.
fn node_version(name: &str) -> Option<(u64, u64, u64)> {
    let mut parts = name.strip_prefix('v').unwrap_or(name).split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// nvm's installed Node versions' `bin` folders, newest first.
fn nvm_dirs(home: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) else { return Vec::new() };
    type Version = Option<(u64, u64, u64)>;
    let mut v: Vec<(Version, PathBuf)> =
        rd.flatten().map(|e| (e.file_name().to_str().and_then(node_version), e.path().join("bin"))).collect();
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter().take(64).map(|(_, p)| p).collect()
}

/// [`search_dirs`] in the environment `var` reads, on Windows or not.
pub fn search_dirs_in(var: &dyn Fn(&str) -> Option<OsString>, windows: bool) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = var("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(prefix) = var("NPM_CONFIG_PREFIX").map(PathBuf::from) {
        dirs.push(if windows { prefix.clone() } else { prefix.join("bin") });
    }
    if let Some(h) = home_in(var, windows) {
        for d in [".local/bin", ".npm-global/bin", ".npm-packages/bin", ".volta/bin", ".bun/bin", ".cargo/bin", "bin"] {
            dirs.push(h.join(d));
        }
        dirs.extend(nvm_dirs(&h));
    }
    if windows {
        dirs.extend(var("APPDATA").map(|a| PathBuf::from(a).join("npm")));
        for program_files in ["ProgramFiles", "ProgramFiles(x86)"] {
            dirs.extend(var(program_files).map(|d| PathBuf::from(d).join("nodejs")));
        }
        dirs.extend(var("NVM_SYMLINK").map(PathBuf::from));
    } else {
        for d in ["/opt/homebrew/bin", "/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin", "/usr/bin"] {
            dirs.push(PathBuf::from(d));
        }
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| d.is_absolute() && seen.insert(d.clone()));
    dirs
}

/// The file names `program` can have. On Windows only ones it can run: npm puts a Unix shell
/// script with the bare name next to the `.cmd` shim, and starting that fails.
fn names_for(program: &str, windows: bool) -> Vec<String> {
    if windows {
        [".exe", ".cmd", ".bat"].iter().map(|e| format!("{program}{e}")).collect()
    } else {
        vec![program.to_owned()]
    }
}

/// The first `program` in `dirs` (on Windows with `.exe` / `.cmd` / `.bat`).
pub fn find_in(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let names = names_for(program, cfg!(windows));
    dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// The command that starts `program` with the PATH discovery used (desktop launchers often omit
/// Node's folder, which an npm adapter's shim needs). A Windows `.cmd` / `.bat` runs through `cmd /C`.
pub fn command_for(program: &Path) -> Command {
    let batch = program.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    let mut cmd = if cfg!(windows) && batch {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(program);
        c
    } else {
        Command::new(program)
    };
    if let Ok(path) = std::env::join_paths(search_dirs()) {
        cmd.env("PATH", path);
    }
    cmd
}

/// What `program --version` showed.
#[derive(Debug, Default, PartialEq, Eq)]
struct Probe {
    version: Option<String>,
    /// Why it can't start: the system refused to start it, or it failed and printed nothing but an
    /// error. A probe that runs out of time says nothing either way.
    problem: Option<String>,
}

/// How long an agent is given to answer `--version`.
const PROBE_LIMIT: Duration = Duration::from_secs(3);
/// The longest reason kept from a failed probe.
const PROBLEM_CHARS: usize = 300;

fn cut(text: &str) -> String {
    text.chars().take(PROBLEM_CHARS).collect()
}

/// What a finished probe wrote on a pipe, up to 64 KiB.
fn read_capped(pipe: Option<impl std::io::Read>) -> String {
    let mut bytes = Vec::new();
    if let Some(p) = pipe {
        let _ = std::io::Read::read_to_end(&mut p.take(64 * 1024), &mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Asks `program --version`; it is stopped after `limit`.
fn probe(program: &Path, limit: Duration) -> Probe {
    let mut cmd = command_for(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let spawned = cmd.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            return Probe {
                problem: Some(cut(&e.to_string().replace("%1", &program.display().to_string()))),
                ..Probe::default()
            };
        }
    };
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Probe::default();
            }
        }
    };
    let out = read_capped(child.stdout.take());
    if let Some(line) = out.lines().map(str::trim).find(|l| !l.is_empty()) {
        return Probe { version: Some(version_of(line)), problem: None };
    }
    if status.success() {
        return Probe::default();
    }
    let err = read_capped(child.stderr.take());
    let reason = err.lines().map(str::trim).find(|l| !l.is_empty()).map_or_else(|| status.to_string(), str::to_owned);
    Probe { version: None, problem: Some(cut(&reason)) }
}

/// The version number in a `--version` line (`codex-cli 0.162.1`, `2.1.295 (Claude Code)`,
/// `@scope/pkg 2.2.2`), else the line itself, cut short.
pub fn version_of(line: &str) -> String {
    let v = line
        .split_whitespace()
        .find(|w| w.trim_start_matches('v').starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(line);
    v.chars().take(40).collect()
}

/// Whether `k` looks signed in, from files and variables only: nothing is started or asked.
fn login_of(k: &Known, home: Option<&Path>, var: &dyn Fn(&str) -> Option<OsString>) -> Login {
    let moved = k
        .config_dir_var
        .and_then(|(name, file)| var(name).filter(|v| !v.is_empty()).map(|d| PathBuf::from(d).join(file)));
    let file = moved.or_else(|| k.credentials.zip(home).map(|(rel, h)| h.join(rel)));
    if file.as_ref().is_some_and(|f| f.is_file()) {
        return Login::LooksSignedIn;
    }
    if k.key_vars.iter().any(|v| var(v).is_some_and(|x| !x.is_empty())) {
        return Login::KeyInEnvironment;
    }
    match file {
        // Claude Code keeps its login in the keychain on macOS: the file says nothing there.
        _ if cfg!(target_os = "macos") && k.id == "claude" => Login::Unknown,
        Some(_) => Login::NotSignedIn,
        None => Login::Unknown,
    }
}

/// Looks for every known agent. Blocking (each probe has a time limit): run it off the UI thread.
pub fn detect() -> Detection {
    let var = |name: &str| std::env::var_os(name);
    detect_in(&search_dirs(), home_in(&var, cfg!(windows)).as_deref(), &var, PROBE_LIMIT)
}

/// [`detect`] over `dirs`, `home` and the environment `var` reads.
pub fn detect_in(
    dirs: &[PathBuf],
    home: Option<&Path>,
    var: &dyn Fn(&str) -> Option<OsString>,
    limit: Duration,
) -> Detection {
    let t0 = Instant::now();
    let mut d = Detection::default();
    for k in KNOWN {
        let Some(path) = k.programs.iter().find_map(|p| find_in(p, dirs)) else {
            if !k.retired {
                d.missing.push(Missing { id: k.id, name: k.name, install: k.install });
            }
            continue;
        };
        let mut argv = vec![path.to_string_lossy().into_owned()];
        argv.extend(k.args.iter().map(|a| (*a).to_owned()));
        let Probe { version, problem } = if k.reports_version { probe(&path, limit) } else { Probe::default() };
        d.found.push(Found {
            id: k.id,
            name: k.name,
            version,
            argv,
            login: login_of(k, home, var),
            problem,
            install: k.install,
        });
    }
    d.took_ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let pairs: Vec<(String, String)> = pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        move |name| pairs.iter().find(|(k, _)| k == name).map(|(_, v)| OsString::from(v))
    }

    #[test]
    fn versions_are_read_from_what_the_agents_print() {
        assert_eq!(version_of("codex-cli 0.162.1"), "0.162.1");
        assert_eq!(version_of("2.1.295 (Claude Code)"), "2.1.295");
        assert_eq!(version_of("@scope/pkg v2.2.2"), "v2.2.2");
        assert_eq!(version_of("no number"), "no number");
    }

    #[test]
    fn windows_looks_only_for_programs_it_can_start() {
        assert_eq!(names_for("codex-acp", true), ["codex-acp.exe", "codex-acp.cmd", "codex-acp.bat"]);
        assert_eq!(names_for("codex-acp", false), ["codex-acp"]);
    }

    #[test]
    fn the_usual_install_folders_follow_path_once_each() {
        let home = if cfg!(windows) { r"C:\Users\u" } else { "/home/u" };
        let path = std::env::join_paths([PathBuf::from(home).join("bin"), PathBuf::from("relative")]).unwrap();
        let var = env(&[
            ("PATH", path.to_str().unwrap()),
            ("HOME", home),
            ("USERPROFILE", home),
            ("APPDATA", r"C:\Users\u\AppData\Roaming"),
        ]);
        let dirs = search_dirs_in(&var, cfg!(windows));
        assert_eq!(dirs[0], PathBuf::from(home).join("bin"));
        assert!(!dirs.iter().any(|d| d == Path::new("relative")), "relative folders are never searched");
        assert_eq!(dirs.iter().filter(|d| **d == PathBuf::from(home).join("bin")).count(), 1);
        assert!(dirs.contains(&PathBuf::from(home).join(".local/bin")));
        if cfg!(windows) {
            assert!(dirs.contains(&PathBuf::from(r"C:\Users\u\AppData\Roaming\npm")));
        }
    }

    #[test]
    fn nvm_versions_are_searched_newest_first() {
        assert_eq!(node_version("v22.14.0"), Some((22, 14, 0)));
        assert_eq!(node_version("v8.1.2"), Some((8, 1, 2)));
        assert_eq!(node_version("system"), None);
    }

    #[test]
    fn the_login_comes_from_the_agents_own_file_or_a_key() {
        let dir = std::env::temp_dir().join(format!("dc-discover-login-{}", std::process::id()));
        let claude = KNOWN.iter().find(|k| k.id == "claude").unwrap();
        let codex = KNOWN.iter().find(|k| k.id == "codex").unwrap();
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        let nothing = env(&[]);
        if !cfg!(target_os = "macos") {
            assert_eq!(login_of(claude, Some(&dir), &nothing), Login::NotSignedIn);
        }
        std::fs::write(dir.join(".claude/.credentials.json"), "{}").unwrap();
        assert_eq!(login_of(claude, Some(&dir), &nothing), Login::LooksSignedIn);
        assert_eq!(login_of(codex, Some(&dir), &env(&[("OPENAI_API_KEY", "x")])), Login::KeyInEnvironment);
        let moved = dir.join("codex-home");
        std::fs::create_dir_all(&moved).unwrap();
        std::fs::write(moved.join("auth.json"), "{}").unwrap();
        assert_eq!(login_of(codex, None, &env(&[("CODEX_HOME", moved.to_str().unwrap())])), Login::LooksSignedIn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_search_finds_nothing_and_lists_what_to_install() {
        let d = detect_in(&[], None, &env(&[]), Duration::from_millis(10));
        assert!(d.found.is_empty());
        assert!(d.missing.iter().any(|m| m.id == "claude"));
        assert!(!d.missing.iter().any(|m| m.id == "gemini"), "a retired agent is not offered for install");
    }

    #[test]
    fn an_installed_agent_is_found_with_its_acp_arguments() {
        let dir = std::env::temp_dir().join(format!("dc-discover-found-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join(names_for("opencode", cfg!(windows))[0].clone());
        // Not a runnable program: the probe reports why, nothing else runs.
        std::fs::write(&program, "not a program").unwrap();
        let d = detect_in(std::slice::from_ref(&dir), None, &env(&[]), Duration::from_secs(5));
        let found = d.found.iter().find(|f| f.id == "opencode").unwrap();
        assert_eq!(found.argv, [program.to_string_lossy().into_owned(), "acp".to_owned()]);
        assert_eq!(found.version, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
