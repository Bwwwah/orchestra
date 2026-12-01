//! The project's own build and tests, run by Orchestra when an AI of an autonomous session
//! says a step is done, before the step is marked so: what the AI says it checked isn't
//! enough.
//!
//! The commands are a fixed list, chosen from the files at the root of the session's copy:
//! nothing the AI or a page writes becomes a command line. They run the project's code (its
//! tests, build scripts) as the person, outside any sandbox. That is what Claude Code and
//! Mistral Vibe are already allowed to do in a session (`cargo test`, `npm test`…), but not
//! an AI kept in a sandbox (`runs_for`): nothing is run after one.

use crate::auto::Agent;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// The most all the checks of one step may take together.
pub const LIMIT: Duration = Duration::from_secs(20 * 60);

/// How many times in a session the checks of one step may fail: at the last, the session
/// stops rather than go on spending on it.
pub const TRIES: u32 = 3;

/// What is kept of a failed command's output: its last lines.
const TAIL_LINES: usize = 30;
const TAIL_BYTES: u64 = 4000;

/// One command of the fixed list.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub program: &'static str,
    pub args: &'static [&'static str],
}

impl Check {
    const fn new(program: &'static str, args: &'static [&'static str]) -> Check {
        Check { program, args }
    }

    /// As typed: « cargo test ».
    pub fn label(&self) -> String {
        std::iter::once(self.program)
            .chain(self.args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// What there is to run in a folder, and what can't be and why.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub checks: Vec<Check>,
    pub skipped: Vec<String>,
    /// Variables the commands are given besides the PATH (`cargo_share::vars`).
    pub env: Vec<(&'static str, String)>,
}

/// « cargo build, cargo test ».
pub fn labels(checks: &[Check]) -> String {
    checks
        .iter()
        .map(Check::label)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether Orchestra may run the checks after this AI's work. Not after Codex or
/// Antigravity: their sandbox keeps what they write from running with the person's rights.
pub fn runs_for(agent: Agent) -> bool {
    !matches!(agent, Agent::Codex | Agent::Antigravity)
}

/// The checks for the project at the root of `dir`.
pub fn plan(dir: &Path) -> Plan {
    let mut p = Plan::default();
    let has = |f: &str| dir.join(f).is_file();
    if has("Cargo.toml") {
        p.checks.push(Check::new("cargo", &["build"]));
        p.checks.push(Check::new("cargo", &["test"]));
    }
    if has("package.json") {
        javascript(dir, &mut p);
    }
    if has("go.mod") {
        p.checks.push(Check::new("go", &["build", "./..."]));
        p.checks.push(Check::new("go", &["test", "./..."]));
    }
    let pytest = has("pytest.ini")
        || has("conftest.py")
        || has("tests/conftest.py")
        || std::fs::read_to_string(dir.join("pyproject.toml"))
            .is_ok_and(|t| t.contains("[tool.pytest"));
    if pytest {
        p.checks.push(Check::new("pytest", &[]));
    }
    // A Makefile often only wraps the commands above: only when nothing else was found.
    if p == Plan::default()
        && std::fs::read_to_string(dir.join("Makefile"))
            .is_ok_and(|t| t.lines().any(|l| l.starts_with("test:")))
    {
        p.checks.push(Check::new("make", &["test"]));
    }
    p
}

/// The « build » and « test » scripts of package.json, with the manager of its lock file.
fn javascript(dir: &Path, p: &mut Plan) {
    let Some(json) = std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        p.skipped.push(
            crate::tr!("package.json illisible", "package.json can't be read").to_string(),
        );
        return;
    };
    let script = |name: &str| {
        json["scripts"][name]
            .as_str()
            // What `npm init` writes: it always fails.
            .filter(|s| !s.contains("no test specified"))
    };
    let (build, test) = (script("build").is_some(), script("test").is_some());
    if !build && !test {
        return;
    }
    let needs = ["dependencies", "devDependencies"]
        .iter()
        .any(|k| json[*k].as_object().is_some_and(|o| !o.is_empty()));
    // A new copy of the repository has none: the scripts would fail for that alone.
    if needs && !dir.join("node_modules").is_dir() {
        p.skipped.push(
            crate::tr!(
                "scripts JavaScript : dépendances non installées dans la copie (pas de node_modules)",
                "JavaScript scripts: dependencies not installed in the copy (no node_modules)"
            )
            .to_string(),
        );
        return;
    }
    let (b, t) = if dir.join("pnpm-lock.yaml").is_file() {
        (
            Check::new("pnpm", &["run", "build"]),
            Check::new("pnpm", &["test"]),
        )
    } else if dir.join("yarn.lock").is_file() {
        (
            Check::new("yarn", &["run", "build"]),
            Check::new("yarn", &["test"]),
        )
    } else {
        (
            Check::new("npm", &["run", "build"]),
            Check::new("npm", &["test"]),
        )
    };
    if build {
        p.checks.push(b);
    }
    if test {
        p.checks.push(t);
    }
}

/// A command that failed, or didn't end in time, with the last lines it printed.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub command: String,
    pub timed_out: bool,
    pub output: String,
}

/// How the checks went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The commands that succeeded.
    pub passed: Vec<String>,
    /// The first one that didn't: the ones after it aren't run.
    pub failed: Option<Failure>,
    /// What wasn't run, and why.
    pub skipped: Vec<String>,
}

impl Outcome {
    /// One line for the card and the report.
    pub fn line(&self) -> String {
        if let Some(f) = &self.failed {
            return if f.timed_out {
                crate::trf!(
                    "échec : « {} » n'a pas fini à temps",
                    "failed: \"{}\" didn't finish in time",
                    f.command
                )
            } else {
                crate::trf!("échec : « {} »", "failed: \"{}\"", f.command)
            };
        }
        let mut s = if self.passed.is_empty() {
            crate::tr!("rien n'a été vérifié", "nothing was checked").to_string()
        } else {
            crate::trf!("réussie : {}", "passed: {}", self.passed.join(", "))
        };
        if !self.skipped.is_empty() {
            s.push_str(&crate::trf!(
                " (non lancé : {})",
                " (not run: {})",
                self.skipped.join(" ; ")
            ));
        }
        s
    }
}

/// Run the plan's commands in `dir`, one after the other, up to the first failure; all of
/// them within `limit`. `path`: the PATH they are looked up in and given. `cancel` stops the
/// one running.
pub fn run(dir: &Path, plan: &Plan, path: &str, limit: Duration, cancel: &AtomicBool) -> Outcome {
    let start = Instant::now();
    let mut out = Outcome {
        skipped: plan.skipped.clone(),
        ..Default::default()
    };
    for check in &plan.checks {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let command = check.label();
        let Some(program) = crate::sync::which(check.program, path) else {
            out.skipped.push(crate::trf!(
                "{command} : {} introuvable",
                "{command}: {} not found",
                check.program
            ));
            continue;
        };
        match run_one(dir, check, &program, path, &plan.env, start + limit, cancel) {
            Ok(()) => out.passed.push(command),
            Err((timed_out, output)) => {
                out.failed = Some(Failure {
                    command,
                    timed_out,
                    output,
                });
                break;
            }
        }
    }
    out
}

/// Err: whether it ran out of time, and the end of what it printed.
fn run_one(
    dir: &Path,
    check: &Check,
    program: &Path,
    path: &str,
    env: &[(&str, String)],
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<(), (bool, String)> {
    // A file, not a pipe: a long output never blocks the command.
    let log = log_path();
    let file = std::fs::File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&log)
        .map_err(|e| (false, e.to_string()))?;
    let result = (|| {
        let mut c = crate::proc::command(program);
        c.args(check.args)
            .current_dir(dir)
            .env("PATH", path)
            // Test runners that would otherwise wait for changes run once.
            .env("CI", "1")
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(std::process::Stdio::null())
            .stdout(file.try_clone()?)
            .stderr(file.try_clone()?);
        // As in a session's terminal: neither the marks of a Claude Code session Orchestra
        // was started from, nor stray API keys.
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
    let mut child = match result {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&log);
            return Err((false, e.to_string()));
        }
    };
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(_) => break Err(false),
        }
        let late = Instant::now() >= deadline;
        if late || cancel.load(Ordering::Relaxed) {
            break Err(late);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if ended.is_err() {
        stop_tree(child.id());
        let _ = child.kill();
        let _ = child.wait();
    }
    // pytest says 5 when it found no test.
    let ok = ended
        .as_ref()
        .is_ok_and(|s| s.success() || (check.program == "pytest" && s.code() == Some(5)));
    let result = if ok {
        Ok(())
    } else {
        Err((ended == Err(true), tail(file)))
    };
    let _ = std::fs::remove_file(&log);
    result
}

/// Stop the command and every process it started.
fn stop_tree(pid: u32) {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        const SIGKILL: i32 = 9;
        if let Ok(pid) = i32::try_from(pid)
            && pid > 1
        {
            // SAFETY: kill touches no memory; a negative pid names the process group.
            unsafe {
                kill(-pid, SIGKILL);
            }
        }
    }
    #[cfg(windows)]
    {
        let _ = crate::proc::command("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .output();
    }
}

fn log_path() -> PathBuf {
    std::env::temp_dir().join(format!("orchestra-verify-{}.log", crate::model::new_id()))
}

/// The last lines of what a command wrote, without terminal colours.
fn tail(mut file: std::fs::File) -> String {
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut bytes = vec![];
    if file
        .seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES)))
        .and_then(|_| file.read_to_end(&mut bytes))
        .is_err()
    {
        return String::new();
    }
    let text = without_colours(&String::from_utf8_lossy(&bytes));
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

/// `text` without its escape sequences (ESC[…m) nor other control characters.
fn without_colours(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next_if_eq(&'[').is_some() {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
        } else if c == '\n' || c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// The checks running on their own thread; dropping it stops them.
pub struct Job {
    done: Receiver<Outcome>,
    cancel: Arc<AtomicBool>,
}

impl Job {
    /// `wake`: called once the outcome is ready.
    pub fn start(dir: PathBuf, plan: Plan, wake: impl FnOnce() + Send + 'static) -> Job {
        let (tx, done) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        std::thread::spawn(move || {
            let outcome = run(&dir, &plan, &crate::sync::terminal_path(), LIMIT, &stop);
            let _ = tx.send(outcome);
            wake();
        });
        Job { done, cancel }
    }

    /// The outcome, once there is one.
    pub fn poll(&self) -> Option<Outcome> {
        match self.done.try_recv() {
            Ok(o) => Some(o),
            Err(TryRecvError::Empty) => None,
            // The thread died without an answer: nothing was checked.
            Err(TryRecvError::Disconnected) => Some(Outcome {
                skipped: vec![
                    crate::tr!("la vérification s'est arrêtée", "the check stopped").into(),
                ],
                ..Default::default()
            }),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orch-verify-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            let file = dir.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        dir
    }

    fn planned(files: &[(&str, &str)]) -> (String, usize) {
        let dir = folder(files);
        let p = plan(&dir);
        let _ = std::fs::remove_dir_all(dir);
        (labels(&p.checks), p.skipped.len())
    }

    #[test]
    fn plan_follows_the_project_files() {
        assert_eq!(planned(&[]), (String::new(), 0));
        assert_eq!(
            planned(&[("Cargo.toml", ""), ("Makefile", "test:\n\ttrue\n")]),
            ("cargo build, cargo test".into(), 0)
        );
        assert_eq!(
            planned(&[("go.mod", "")]),
            ("go build ./..., go test ./...".into(), 0)
        );
        assert_eq!(planned(&[("tests/conftest.py", "")]), ("pytest".into(), 0));
        assert_eq!(
            planned(&[("pyproject.toml", "[tool.pytest.ini_options]\n")]),
            ("pytest".into(), 0)
        );
        assert_eq!(planned(&[("pyproject.toml", "[project]\n")]).0, "");
        assert_eq!(
            planned(&[("Makefile", "all:\n\ttrue\ntest:\n\ttrue\n")]),
            ("make test".into(), 0)
        );
        assert_eq!(planned(&[("Makefile", "all:\n\ttrue\n")]).0, "");
    }

    #[test]
    fn plan_reads_the_javascript_scripts() {
        let scripts = r#"{"scripts":{"build":"tsc","test":"vitest"}}"#;
        assert_eq!(
            planned(&[("package.json", scripts)]),
            ("npm run build, npm test".into(), 0)
        );
        assert_eq!(
            planned(&[("package.json", scripts), ("pnpm-lock.yaml", "")]).0,
            "pnpm run build, pnpm test"
        );
        // What `npm init` writes isn't a test.
        let empty = r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#;
        assert_eq!(planned(&[("package.json", empty)]), (String::new(), 0));
        // Dependencies not installed: said, not failed.
        let deps = r#"{"scripts":{"test":"jest"},"devDependencies":{"jest":"1"}}"#;
        assert_eq!(planned(&[("package.json", deps)]), (String::new(), 1));
        assert_eq!(
            planned(&[("package.json", deps), ("node_modules/jest/x", "")]),
            ("npm test".into(), 0)
        );
    }

    #[test]
    fn only_unsandboxed_ais_have_their_work_run() {
        assert!(runs_for(Agent::ClaudeCode));
        assert!(!runs_for(Agent::Codex));
        assert!(!runs_for(Agent::Antigravity));
    }

    #[cfg(unix)]
    fn sh(args: &'static [&'static str]) -> Check {
        Check::new("sh", args)
    }

    #[cfg(unix)]
    fn run_in(checks: Vec<Check>, limit: Duration) -> Outcome {
        let dir = folder(&[]);
        let plan = Plan {
            checks,
            ..Default::default()
        };
        let o = run(&dir, &plan, "/bin:/usr/bin", limit, &AtomicBool::new(false));
        let _ = std::fs::remove_dir_all(dir);
        o
    }

    #[cfg(unix)]
    #[test]
    fn stops_at_the_first_failure_and_keeps_the_end_of_its_output() {
        let o = run_in(
            vec![
                sh(&["-c", "true"]),
                sh(&[
                    "-c",
                    "seq 1 100; printf '\\033[31mrouge\\033[0m\\n' >&2; exit 3",
                ]),
                sh(&["-c", "touch never"]),
            ],
            Duration::from_secs(30),
        );
        assert_eq!(o.passed, ["sh -c true"]);
        let f = o.failed.clone().unwrap();
        assert!(!f.timed_out);
        assert_eq!(f.output.lines().count(), TAIL_LINES);
        assert!(f.output.ends_with("100\nrouge"), "{}", f.output);
        assert!(o.line().contains("exit 3"));
    }

    #[cfg(unix)]
    #[test]
    fn a_command_too_long_is_stopped_with_what_it_started() {
        let start = Instant::now();
        let o = run_in(
            vec![sh(&["-c", "sleep 30 & sleep 30"])],
            Duration::from_millis(500),
        );
        assert!(o.failed.unwrap().timed_out);
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_program_is_said_and_the_rest_runs() {
        let o = run_in(
            vec![
                Check::new("orchestra-no-such-program", &[]),
                sh(&["-c", "true"]),
            ],
            Duration::from_secs(30),
        );
        assert_eq!(o.passed, ["sh -c true"]);
        assert!(o.failed.is_none());
        assert_eq!(o.skipped.len(), 1);
    }
}
