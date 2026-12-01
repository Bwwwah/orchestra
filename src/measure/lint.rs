//! The warnings of the language's own linter, collected without AI: Clippy (Cargo), ESLint
//! (installed in the project) and Ruff.
//!
//! Unlike the other measures, which only read text, this runs programs, and some run the
//! project's code as the person (Clippy: build scripts and macros; ESLint: its
//! configuration). So it is started by a click only, never on its own. Nothing is fixed:
//! no linter is asked to change a file, and none is downloaded. The command lines are fixed,
//! chosen from the files at the root of the project.

use crate::LockOrRecover;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The most one linter may take.
const LIMIT: Duration = Duration::from_secs(10 * 60);
/// The most read of what a linter writes: past it, its list can't be read.
const MAX_OUTPUT: u64 = 50_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Linter {
    Clippy,
    Eslint,
    Ruff,
}

impl Linter {
    pub fn name(self) -> &'static str {
        match self {
            Linter::Clippy => "Clippy",
            Linter::Eslint => "ESLint",
            Linter::Ruff => "Ruff",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    /// Relative to the project's folder when inside it, with `/`.
    pub path: String,
    /// From 1; 0 when the linter gives none.
    pub line: usize,
    /// The linter's name for it (`clippy::needless_return`); may be empty.
    pub rule: String,
    pub message: String,
    /// An error rather than a warning.
    pub error: bool,
}

/// How one linter went.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub linter: Linter,
    /// Errors first, then by file and line.
    pub warnings: Vec<Warning>,
    /// Why the list is missing or may be incomplete.
    pub failure: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub runs: Vec<Run>,
    /// What wasn't run, and why.
    pub skipped: Vec<String>,
}

/// A linter to run: the program (a name looked up on the PATH, or a file of the project)
/// and its arguments.
#[derive(Debug, PartialEq)]
struct Command {
    linter: Linter,
    program: PathBuf,
    args: Vec<&'static str>,
}

/// The linters of the project at the root of `dir`, and those that can't be run.
fn plan(dir: &Path, path: &str) -> (Vec<Command>, Vec<String>) {
    let mut commands = Vec::new();
    let mut skipped = Vec::new();
    let has = |f: &str| dir.join(f).is_file();
    let missing = |linter: Linter, why: &str| format!("{} : {why}", linter.name());
    if has("Cargo.toml") {
        match crate::sync::which("cargo", path) {
            Some(program) => {
                let mut args = vec![
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--message-format=json",
                ];
                // Else Cargo would rewrite an outdated lock file.
                if has("Cargo.lock") {
                    args.push("--locked");
                }
                commands.push(Command {
                    linter: Linter::Clippy,
                    program,
                    args,
                });
            }
            None => skipped.push(missing(
                Linter::Clippy,
                crate::tr!("cargo introuvable", "cargo not found"),
            )),
        }
    }
    if has("package.json") {
        let local = dir.join("node_modules").join(".bin");
        if !eslint_configured(dir) {
            skipped.push(missing(
                Linter::Eslint,
                crate::tr!(
                    "pas de configuration à la racine du projet",
                    "no configuration at the project's root"
                ),
            ));
        } else if let Some(program) = crate::sync::which("eslint", &local.to_string_lossy()) {
            commands.push(Command {
                linter: Linter::Eslint,
                program,
                args: vec![".", "--format", "json"],
            });
        } else {
            skipped.push(missing(
                Linter::Eslint,
                crate::tr!(
                    "pas installé dans le projet (node_modules)",
                    "not installed in the project (node_modules)"
                ),
            ));
        }
    }
    let python = [
        "pyproject.toml",
        "ruff.toml",
        ".ruff.toml",
        "setup.py",
        "requirements.txt",
    ];
    if python.iter().any(|f| has(f)) {
        let venv = dir
            .join(".venv")
            .join(if cfg!(windows) { "Scripts" } else { "bin" });
        let found = crate::sync::which("ruff", &venv.to_string_lossy())
            .or_else(|| crate::sync::which("ruff", path));
        match found {
            Some(program) => commands.push(Command {
                linter: Linter::Ruff,
                program,
                // `--no-fix`: a configuration may ask for fixes.
                args: vec![
                    "check",
                    "--no-fix",
                    "--no-cache",
                    "--output-format",
                    "json",
                    ".",
                ],
            }),
            None => skipped.push(missing(
                Linter::Ruff,
                crate::tr!("introuvable", "not found"),
            )),
        }
    }
    (commands, skipped)
}

fn eslint_configured(dir: &Path) -> bool {
    let flat = ["js", "mjs", "cjs", "ts", "mts", "cts"]
        .iter()
        .map(|ext| format!("eslint.config.{ext}"));
    let old = ["", ".js", ".cjs", ".json", ".yml", ".yaml"]
        .iter()
        .map(|ext| format!(".eslintrc{ext}"));
    flat.chain(old).any(|f| dir.join(f).is_file())
        || std::fs::read_to_string(dir.join("package.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|json| json.get("eslintConfig").is_some())
}

/// `path` as given by a linter, relative to the project's folder when inside it.
fn relative(dir: &Path, path: &str) -> String {
    let file = Path::new(path);
    // A linter may give the real path of a folder reached through a link.
    let inside = file.strip_prefix(dir).ok().map(Path::to_path_buf);
    let inside = inside.or_else(|| {
        let real = std::fs::canonicalize(dir).ok()?;
        file.strip_prefix(real).ok().map(Path::to_path_buf)
    });
    let shown = inside.map_or(path.to_string(), |p| p.to_string_lossy().into_owned());
    shown.replace('\\', "/")
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn number(value: &Value) -> usize {
    value.as_u64().unwrap_or(0) as usize
}

/// One JSON object per line: the compiler's messages among Cargo's own.
fn clippy_warnings(dir: &Path, output: &str) -> Vec<Warning> {
    output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|v| v["reason"] == "compiler-message")
        .filter_map(|v| {
            let m = &v["message"];
            let error = match m["level"].as_str()? {
                "warning" => false,
                "error" => true,
                _ => return None,
            };
            // « 3 warnings emitted » points nowhere.
            let span = m["spans"]
                .as_array()?
                .iter()
                .find(|s| s["is_primary"] == true)?;
            Some(Warning {
                path: relative(dir, span["file_name"].as_str()?),
                line: number(&span["line_start"]),
                rule: string(&m["code"]["code"]),
                message: string(&m["message"]),
                error,
            })
        })
        .collect()
}

/// A list of files, each with its messages. None when it isn't that.
fn eslint_warnings(dir: &Path, output: &str) -> Option<Vec<Warning>> {
    let files: Vec<Value> = serde_json::from_str(output.trim()).ok()?;
    let mut found = Vec::new();
    for file in &files {
        let path = relative(dir, file["filePath"].as_str()?);
        for m in file["messages"].as_array()? {
            found.push(Warning {
                path: path.clone(),
                line: number(&m["line"]),
                rule: string(&m["ruleId"]),
                message: string(&m["message"]),
                error: m["severity"] == 2,
            });
        }
    }
    Some(found)
}

/// A flat list. Ruff has no levels: all are warnings, but a file it can't parse.
fn ruff_warnings(dir: &Path, output: &str) -> Option<Vec<Warning>> {
    let found: Vec<Value> = serde_json::from_str(output.trim()).ok()?;
    found
        .iter()
        .map(|m| {
            let rule = string(&m["code"]);
            Some(Warning {
                path: relative(dir, m["filename"].as_str()?),
                line: number(&m["location"]["row"]),
                error: rule.is_empty() || rule == "invalid-syntax" || rule == "E999",
                rule,
                message: string(&m["message"]),
            })
        })
        .collect()
}

/// What a linter's output and end say. `ok`: it ended with success. `said`: the end of
/// what it wrote beside its list.
fn read(dir: &Path, linter: Linter, output: &str, code: Option<i32>, said: &str) -> Run {
    let ok = code == Some(0);
    // The two others end with 1 when they found something, 2 when they couldn't run.
    let ran = ok || code == Some(1);
    let parsed = match linter {
        Linter::Clippy => Some(clippy_warnings(dir, output)),
        Linter::Eslint => eslint_warnings(dir, output).filter(|_| ran),
        Linter::Ruff => ruff_warnings(dir, output).filter(|_| ran),
    };
    let unread = parsed.is_none();
    let mut warnings = parsed.unwrap_or_default();
    warnings.sort_by(|a, b| {
        (!a.error, &a.path, a.line, &a.rule, &a.message)
            .cmp(&(!b.error, &b.path, b.line, &b.rule, &b.message))
    });
    // Clippy says the same of a file built twice, as a program and for its tests.
    warnings.dedup();
    let failure = if linter == Linter::Clippy && !ok {
        Some(if warnings.iter().any(|w| w.error) {
            crate::tr!(
                "des erreurs arrêtent la compilation : la liste peut être incomplète",
                "errors stop the build: the list may be incomplete"
            )
            .to_string()
        } else {
            failed(said)
        })
    } else {
        unread.then(|| failed(said))
    };
    Run {
        linter,
        warnings,
        failure,
    }
}

/// The last lines of what a linter said when it couldn't give its list.
fn failed(said: &str) -> String {
    let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
    let end = lines[lines.len().saturating_sub(8)..].join("\n");
    if end.is_empty() {
        crate::tr!("il n'a pas pu s'exécuter", "it couldn't run").to_string()
    } else {
        end
    }
}

/// Run one linter in `dir`, its list and the rest of what it says in two files: a long
/// output never blocks it.
fn run_one(dir: &Path, command: &Command, path: &str, limit: Duration) -> Run {
    let broken = |why: String| Run {
        linter: command.linter,
        warnings: Vec::new(),
        failure: Some(why),
    };
    let log = |kind: &str| {
        std::env::temp_dir().join(format!("orchestra-lint-{}.{kind}", crate::model::new_id()))
    };
    let (out_file, err_file) = (log("out"), log("err"));
    let remove = || {
        let _ = std::fs::remove_file(&out_file);
        let _ = std::fs::remove_file(&err_file);
    };
    let spawned = (|| {
        let create = |f: &Path| {
            std::fs::File::options()
                .write(true)
                .create_new(true)
                .open(f)
        };
        let mut c = crate::proc::command(&command.program);
        c.args(&command.args)
            .current_dir(dir)
            .env("PATH", path)
            .stdin(std::process::Stdio::null())
            .stdout(create(&out_file)?)
            .stderr(create(&err_file)?);
        for k in crate::sync::HOST_SESSION_VARS
            .iter()
            .chain(crate::sync::API_KEY_VARS.iter())
        {
            c.env_remove(k);
        }
        // Its own process group, to stop what it starts along with it.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            c.process_group(0);
        }
        c.spawn()
    })();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            remove();
            return broken(e.to_string());
        }
    };
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            _ => break None,
        }
    };
    let Some(status) = status else {
        crate::verify::stop_tree(child.id());
        let _ = child.kill();
        let _ = child.wait();
        remove();
        return broken(crate::trf!(
            "arrêté après {} s sans avoir fini",
            "stopped after {} s without finishing",
            limit.as_secs()
        ));
    };
    let text = |f: &Path| {
        let mut bytes = Vec::new();
        if let Ok(f) = std::fs::File::open(f) {
            let _ = f.take(MAX_OUTPUT).read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let (output, said) = (text(&out_file), text(&err_file));
    remove();
    read(dir, command.linter, &output, status.code(), &said)
}

/// Run every linter of the project in `dir`, one after the other.
pub fn collect(dir: &Path, path: &str) -> Report {
    if !dir.is_dir() {
        return Report::default();
    }
    let (commands, skipped) = plan(dir, path);
    Report {
        runs: commands
            .iter()
            .map(|c| run_one(dir, c, path, LIMIT))
            .collect(),
        skipped,
    }
}

/// Where the linters of a folder stand.
#[derive(Clone, Debug)]
pub enum State {
    NotRun,
    Running,
    Done(Arc<Report>),
}

static SEEN: LazyLock<Mutex<HashMap<String, State>>> = LazyLock::new(Default::default);

pub fn state(folder: &str) -> State {
    let seen = SEEN.lock_or_recover();
    seen.get(folder.trim()).cloned().unwrap_or(State::NotRun)
}

/// Run the linters of a project's folder on a thread, unless they are running already.
/// The report is kept until the next start. `done` is called from the thread.
pub fn start(folder: &str, done: impl FnOnce() + Send + 'static) {
    let folder = folder.trim().to_string();
    {
        let mut seen = SEEN.lock_or_recover();
        if matches!(seen.get(&folder), Some(State::Running)) {
            return;
        }
        seen.insert(folder.clone(), State::Running);
    }
    std::thread::spawn(move || {
        // A panic on an odd output must not leave the page waiting for ever.
        let report = std::panic::catch_unwind(|| {
            let dir = crate::project::normalize_folder(&folder);
            collect(&dir, &crate::sync::terminal_path())
        })
        .unwrap_or_default();
        SEEN.lock_or_recover()
            .insert(folder, State::Done(Arc::new(report)));
        done();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orch-lint-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            let file = dir.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        dir
    }

    fn warning(path: &str, line: usize, rule: &str, message: &str, error: bool) -> Warning {
        Warning {
            path: path.into(),
            line,
            rule: rule.into(),
            message: message.into(),
            error,
        }
    }

    #[test]
    fn clippy_messages_are_read_once_and_errors_come_first() {
        let message = |level: &str, file: &str, line: u32, rule: &str| {
            serde_json::json!({"reason": "compiler-message", "message": {
                "level": level, "message": "m", "code": {"code": rule},
                "spans": [
                    {"is_primary": false, "file_name": "other.rs", "line_start": 9},
                    {"is_primary": true, "file_name": file, "line_start": line},
                ],
            }})
            .to_string()
        };
        let summary = r#"{"reason":"compiler-message","message":{"level":"warning","message":"1 warning emitted","code":null,"spans":[]}}"#;
        let output = [
            r#"{"reason":"compiler-artifact"}"#.to_string(),
            message("warning", "src/a.rs", 3, "clippy::x"),
            message("warning", "src/a.rs", 3, "clippy::x"),
            message("error", "src/b.rs", 1, "E0001"),
            message("note", "src/a.rs", 1, "n"),
            summary.to_string(),
            "not json".to_string(),
        ]
        .join("\n");
        let dir = Path::new("/p");
        let run = read(dir, Linter::Clippy, &output, Some(101), "");
        assert_eq!(
            run.warnings,
            [
                warning("src/b.rs", 1, "E0001", "m", true),
                warning("src/a.rs", 3, "clippy::x", "m", false),
            ]
        );
        assert!(run.failure.is_some());
        // Clippy not installed: its own words are shown.
        let run = read(dir, Linter::Clippy, "", Some(101), "no such command\n\n");
        assert!(run.warnings.is_empty());
        assert_eq!(run.failure.as_deref(), Some("no such command"));
        assert_eq!(read(dir, Linter::Clippy, "", Some(0), "").failure, None);
    }

    #[test]
    fn eslint_and_ruff_lists_are_read_with_paths_in_the_project() {
        let dir = Path::new("/p");
        let eslint = r#"[{"filePath":"/p/src/a.js","messages":[
            {"ruleId":"no-unused-vars","severity":1,"message":"u","line":2},
            {"ruleId":null,"severity":2,"message":"Parsing error","line":7}]},
            {"filePath":"/p/b.js","messages":[]}]"#;
        let run = read(dir, Linter::Eslint, eslint, Some(1), "");
        assert_eq!(
            run.warnings,
            [
                warning("src/a.js", 7, "", "Parsing error", true),
                warning("src/a.js", 2, "no-unused-vars", "u", false),
            ]
        );
        assert_eq!(run.failure, None);
        let ruff = r#"[{"code":"F401","filename":"/p/a.py","location":{"row":1,"column":8},"message":"os"}]"#;
        let run = read(dir, Linter::Ruff, ruff, Some(1), "");
        assert_eq!(run.warnings, [warning("a.py", 1, "F401", "os", false)]);
        assert_eq!(run.failure, None);
        // A broken configuration is said, never taken for a clean project.
        for linter in [Linter::Eslint, Linter::Ruff] {
            let run = read(dir, linter, "[]", Some(2), "bad config");
            assert_eq!(run.failure.as_deref(), Some("bad config"));
            assert!(read(dir, linter, "oops", Some(0), "").failure.is_some());
            assert_eq!(read(dir, linter, "[]", Some(0), "").failure, None);
        }
    }

    #[test]
    fn only_linters_the_project_has_are_planned_and_none_may_fix() {
        let named = |files: &[(&str, &str)]| {
            let dir = folder(files);
            let (commands, skipped) = plan(&dir, "");
            let _ = std::fs::remove_dir_all(dir);
            let linters: Vec<Linter> = commands.iter().map(|c| c.linter).collect();
            assert!(commands.iter().all(|c| !c.args.contains(&"--fix")));
            (linters, skipped.len())
        };
        assert_eq!(named(&[]), (vec![], 0));
        // Nothing on the PATH: said.
        assert_eq!(named(&[("Cargo.toml", "")]), (vec![], 1));
        assert_eq!(named(&[("requirements.txt", "")]), (vec![], 1));
        // ESLint is never fetched: installed and configured, or said.
        assert_eq!(named(&[("package.json", "{}")]), (vec![], 1));
        assert_eq!(
            named(&[("package.json", "{}"), ("eslint.config.js", "")]),
            (vec![], 1)
        );
        let bin = if cfg!(windows) {
            "node_modules/.bin/eslint.cmd"
        } else {
            "node_modules/.bin/eslint"
        };
        assert_eq!(
            named(&[("package.json", r#"{"eslintConfig":{}}"#), (bin, "")]),
            (vec![Linter::Eslint], 0)
        );
    }

    #[test]
    fn the_lock_file_is_never_rewritten_by_clippy() {
        let exe = if cfg!(windows) { "cargo.exe" } else { "cargo" };
        let dir = folder(&[("Cargo.toml", ""), ("Cargo.lock", ""), (exe, "")]);
        let (commands, _) = plan(&dir, &dir.to_string_lossy());
        assert!(commands[0].args.contains(&"--locked"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_linter_is_run_in_the_folder_and_stopped_when_too_long() {
        let dir = folder(&[("a.py", "")]);
        let command = |script: &'static str| Command {
            linter: Linter::Ruff,
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c", script],
        };
        let script = r#"test -f a.py && echo "[{\"code\":\"X\",\"filename\":\"$PWD/a.py\",\"location\":{\"row\":1},\"message\":\"m\"}]"; exit 1"#;
        let run = run_one(&dir, &command(script), "/bin:/usr/bin", LIMIT);
        assert_eq!(run.warnings, [warning("a.py", 1, "X", "m", false)]);
        assert_eq!(run.failure, None);
        let start = Instant::now();
        let limit = Duration::from_millis(500);
        let run = run_one(&dir, &command("sleep 30"), "/bin:/usr/bin", limit);
        assert!(run.failure.is_some());
        assert!(start.elapsed() < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// With the real Clippy, on a tiny project with one thing to simplify.
    #[test]
    fn the_real_clippy_gives_its_warnings() {
        let dir = folder(&[
            (
                "Cargo.toml",
                "[package]\nname = \"linted\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
            ),
            (
                "src/main.rs",
                "fn one() -> u8 {\n    return 1;\n}\nfn main() {\n    one();\n}\n",
            ),
        ]);
        let report = collect(&dir, &crate::sync::terminal_path());
        let _ = std::fs::remove_dir_all(dir);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let run = &report.runs[0];
        assert_eq!(run.failure, None);
        let first = &run.warnings[0];
        assert_eq!(
            (first.path.as_str(), first.line, first.rule.as_str()),
            ("src/main.rs", 2, "clippy::needless_return")
        );
        assert_eq!(run.warnings.len(), 1, "{:?}", run.warnings);
    }
}
