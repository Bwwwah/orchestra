//! The project's own build and tests, run by Orchestra when an AI of an autonomous session
//! says a step is done, before the step is marked so: what the AI says it checked isn't
//! enough. Before a session's branch is merged, the whole suite runs once more on it
//! (`before_merge`).
//!
//! The commands are a fixed list, chosen from the files at the root of the session's copy:
//! nothing the AI or a page writes becomes a command line. The one exception is made harmless:
//! `cargo test` is limited to the modules of the files changed (`narrow`), whose names are
//! passed as test filters only when they are plain Rust identifiers. They run the project's code (its
//! tests, build scripts) as the person, outside any sandbox. That is what Claude Code and
//! Mistral Vibe are already allowed to do in a session (`cargo test`, `npm test`…), but not
//! an AI kept in a sandbox (`runs_for`): nothing is run after one.

use crate::LockOrRecover;
use crate::auto::Agent;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The most all the checks of one step may take together.
pub const LIMIT: Duration = Duration::from_secs(20 * 60);

/// The most added to `LIMIT` for the time Cargo waits its turn: another session building in
/// the shared folder (`cargo_share`) is no fault of the step being checked.
pub const MAX_QUEUE: Duration = Duration::from_secs(30 * 60);

/// What Cargo writes when another Cargo holds a lock it needs, then nothing until it has it.
const BLOCKED: &str = "Blocking waiting for file lock on ";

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
    pub args: Vec<String>,
}

impl Check {
    fn new(program: &'static str, args: &[&str]) -> Check {
        Check {
            program,
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }

    /// As typed: « cargo test ».
    pub fn label(&self) -> String {
        std::iter::once(self.program)
            .chain(self.args.iter().map(String::as_str))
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

/// Whether the project in `dir` has tests: a test command among its checks. A package.json
/// « test » script counts even when its dependencies aren't installed (`plan` skips it then).
fn has_tests(dir: &Path) -> bool {
    plan(dir)
        .checks
        .iter()
        .any(|c| c.program == "pytest" || c.args.first().is_some_and(|a| a == "test"))
        || package_json(dir).is_some_and(|json| script(&json, "test"))
}

/// `has_tests` for a project's folder, remembered for a few seconds: asked at every frame,
/// and it reads the disk.
pub fn detected_tests(folder: &str) -> bool {
    type Seen = std::collections::HashMap<String, (Instant, bool)>;
    static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Default::default);
    let folder = folder.trim();
    if folder.is_empty() {
        return false;
    }
    if let Some((at, tests)) = SEEN.lock_or_recover().get(folder)
        && at.elapsed() < Duration::from_secs(5)
    {
        return *tests;
    }
    // Looked at without the lock: a slow disk holds up this folder only.
    let tests = has_tests(&crate::project::normalize_folder(folder));
    SEEN.lock_or_recover()
        .insert(folder.to_string(), (Instant::now(), tests));
    tests
}

/// What `cargo test` has to run after some files changed.
#[derive(Debug, PartialEq)]
enum Tests {
    /// The whole suite: what changed can't be tied to modules.
    All,
    /// The tests whose name holds one of these (« app::orch_ui:: »); none: nothing to test.
    Modules(Vec<String>),
}

/// While a step is worked on, only the tests of the modules it touched: `cargo test` in the
/// plan is limited to the modules of the files `changed` (paths from the root of `dir`;
/// None: not known, the whole suite stays). `cargo build` and other languages' commands are
/// left as they are.
pub fn narrow(dir: &Path, plan: &mut Plan, changed: Option<&[String]>) {
    let Some(at) = plan
        .checks
        .iter()
        .position(|c| c.program == "cargo" && c.args == ["test"])
    else {
        return;
    };
    let Some(changed) = changed else {
        return;
    };
    match tests_for(dir, changed) {
        Tests::All => {}
        Tests::Modules(m) if m.is_empty() => {
            plan.checks.remove(at);
            plan.skipped.push(
                crate::tr!(
                    "cargo test : aucun module Rust touché",
                    "cargo test: no Rust module touched"
                )
                .to_string(),
            );
        }
        Tests::Modules(m) => {
            let args = &mut plan.checks[at].args;
            args.push("--".into());
            args.extend(m);
        }
    }
}

fn tests_for(dir: &Path, changed: &[String]) -> Tests {
    let mut filters = vec![];
    for path in changed {
        // Neither compiled nor read by tests.
        if path.ends_with(".md") || path.starts_with(".github/") {
            continue;
        }
        match module_filters(dir, path) {
            Some(f) => filters.extend(f),
            None => return Tests::All,
        }
    }
    filters.sort();
    filters.dedup();
    // A filter also runs what is under it: « app:: » covers « app::settings:: ».
    let all = filters.clone();
    filters.retain(|f| !all.iter().any(|o| o != f && f.starts_with(o.as_str())));
    Tests::Modules(filters)
}

/// The test filters for one changed file; None when only the whole suite will do: not a
/// module under src/ (manifest, embedded file, integration test…), the crate's root, a
/// program of its own, or a name that isn't a plain identifier.
fn module_filters(dir: &Path, path: &str) -> Option<Vec<String>> {
    let inner = path.strip_prefix("src/")?.strip_suffix(".rs")?;
    let mut names: Vec<&str> = inner.split('/').collect();
    if names.last() == Some(&"mod") {
        names.pop();
    }
    let identifier = |n: &&str| {
        n.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if names.is_empty()
        || !names.iter().all(identifier)
        || matches!(names[0], "main" | "lib" | "bin")
    {
        return None;
    }
    let filter = |names: &[&str]| format!("{}::", names.join("::"));
    let text = std::fs::read_to_string(dir.join(path));
    let parent = &names[..names.len() - 1];
    if parent.is_empty() {
        // A deleted file at the top: what used it is anywhere in the crate.
        return text.ok().map(|_| vec![filter(&names)]);
    }
    // The tests of a folder's modules are often next to them, in its tests.rs.
    let beside = dir
        .join("src")
        .join(parent.join("/"))
        .join("tests.rs")
        .is_file();
    let own = text.is_ok_and(|t| t.contains("#[test]"));
    Some(match (own, beside) {
        (true, false) => vec![filter(&names)],
        (true, true) => vec![filter(&names), filter(&[parent, &["tests"]].concat())],
        (false, true) => vec![filter(&[parent, &["tests"]].concat())],
        // No test of its own: those of the module it belongs to.
        (false, false) => vec![filter(parent)],
    })
}

fn package_json(dir: &Path) -> Option<serde_json::Value> {
    std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

/// Whether package.json has a script of this name that does something.
fn script(json: &serde_json::Value, name: &str) -> bool {
    json["scripts"][name]
        .as_str()
        // What `npm init` writes: it always fails.
        .is_some_and(|s| !s.contains("no test specified"))
}

/// The « build » and « test » scripts of package.json, with the manager of its lock file.
fn javascript(dir: &Path, p: &mut Plan) {
    let Some(json) = package_json(dir) else {
        p.skipped
            .push(crate::tr!("package.json illisible", "package.json can't be read").to_string());
        return;
    };
    let (build, test) = (script(&json, "build"), script(&json, "test"));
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

/// The time spent behind another Cargo, over all the commands of one run.
pub struct Queue<'a> {
    /// The most of it that doesn't count against the run's limit.
    pub max: Duration,
    /// Whether the command running is waiting right now.
    pub now: &'a AtomicBool,
    spent: Duration,
}

impl<'a> Queue<'a> {
    pub fn new(max: Duration, now: &'a AtomicBool) -> Queue<'a> {
        Queue {
            max,
            now,
            spent: Duration::ZERO,
        }
    }
}

/// Run the plan's commands in `dir`, one after the other, up to the first failure; all of
/// them within `limit`, not counting what `queue` allows for waiting. `path`: the PATH they
/// are looked up in and given. `cancel` stops the one running.
pub fn run(
    dir: &Path,
    plan: &Plan,
    path: &str,
    limit: Duration,
    mut queue: Queue,
    cancel: &AtomicBool,
) -> Outcome {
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
        let result = run_one(
            dir,
            check,
            &program,
            path,
            &plan.env,
            start + limit,
            &mut queue,
            cancel,
        );
        queue.now.store(false, Ordering::Relaxed);
        match result {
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
#[allow(clippy::too_many_arguments)]
fn run_one(
    dir: &Path,
    check: &Check,
    program: &Path,
    path: &str,
    env: &[(&str, String)],
    deadline: Instant,
    queue: &mut Queue,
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
        c.args(&check.args)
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
    let mut looked = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(_) => break Err(false),
        }
        let since = looked.elapsed();
        // Also before saying time is up, which a wait not yet counted may deny.
        if since >= Duration::from_millis(500) || Instant::now() >= deadline + queue.spent {
            looked = Instant::now();
            let blocked = waits_for_lock(&log);
            queue.now.store(blocked, Ordering::Relaxed);
            if blocked {
                queue.spent = (queue.spent + since).min(queue.max);
            }
        }
        let late = Instant::now() >= deadline + queue.spent;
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
pub(crate) fn stop_tree(pid: u32) {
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

/// Whether the last thing a command wrote is Cargo saying it waits for another one. Read
/// through its own handle: the command writes at the position of the one it was given.
fn waits_for_lock(log: &Path) -> bool {
    std::fs::File::open(log).is_ok_and(|f| {
        tail(f)
            .lines()
            .next_back()
            .is_some_and(|l| l.trim_start().starts_with(BLOCKED))
    })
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

/// The whole suite on the work about to be merged (`plan`, not narrowed), run on the thread
/// that merges it. Err: don't merge, and why: a command failed or didn't end in time, or
/// `cancel` stopped the run before its end. What can't be run (a program not found,
/// JavaScript dependencies missing) holds no merge back. The outcome goes to the report.
pub fn before_merge(
    dir: &Path,
    plan: &Plan,
    path: &str,
    cancel: &AtomicBool,
) -> (Outcome, Result<(), String>) {
    let waiting = AtomicBool::new(false);
    let queue = Queue::new(MAX_QUEUE, &waiting);
    let outcome = run(dir, plan, path, LIMIT, queue, cancel);
    let gate = if cancel.load(Ordering::Relaxed) {
        Err(crate::tr!(
            "suite complète interrompue avant la fin : rien n'a été fusionné",
            "full suite cut short: nothing was merged"
        )
        .to_string())
    } else if outcome.failed.is_some() {
        Err(crate::trf!(
            "suite complète avant la fusion, {} ; rien n'a été fusionné (sortie dans le rapport de la session)",
            "full suite before the merge, {}; nothing was merged (output in the session's report)",
            outcome.line()
        ))
    } else {
        Ok(())
    };
    (outcome, gate)
}

/// The section added to the session's report: how the suite run before the merge went, with
/// the end of a failed command's output.
pub fn merge_section(o: &Outcome) -> String {
    let mut s = crate::trf!(
        "## Suite complète avant la fusion\n\n{}\n",
        "## Full suite before the merge\n\n{}\n",
        o.line()
    );
    if let Some(f) = &o.failed
        && !f.output.is_empty()
    {
        // The output is only quoted: none of its lines closes the block.
        s.push_str(&format!("\n```\n{}\n```\n", f.output.replace("```", "'''")));
    }
    s
}

/// The checks running on their own thread; dropping it stops them.
pub struct Job {
    done: Receiver<Outcome>,
    cancel: Arc<AtomicBool>,
    queued: Arc<AtomicBool>,
}

impl Job {
    /// `wake`: called once the outcome is ready.
    pub fn start(dir: PathBuf, plan: Plan, wake: impl FnOnce() + Send + 'static) -> Job {
        let (tx, done) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let queued = Arc::new(AtomicBool::new(false));
        let waiting = queued.clone();
        std::thread::spawn(move || {
            let path = crate::sync::terminal_path();
            let queue = Queue::new(MAX_QUEUE, &waiting);
            let outcome = run(&dir, &plan, &path, LIMIT, queue, &stop);
            let _ = tx.send(outcome);
            wake();
        });
        Job {
            done,
            cancel,
            queued,
        }
    }

    /// One already over, with this outcome.
    #[cfg(test)]
    pub fn over(outcome: Outcome) -> Job {
        let (tx, done) = std::sync::mpsc::channel();
        let _ = tx.send(outcome);
        Job { done, cancel: Default::default(), queued: Default::default() }
    }

    /// Whether the command running waits for another Cargo to be done.
    pub fn queued(&self) -> bool {
        self.queued.load(Ordering::Relaxed)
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
    fn tests_are_found_from_the_project_files() {
        let found = |files: &[(&str, &str)]| {
            let dir = folder(files);
            let found = has_tests(&dir);
            let _ = std::fs::remove_dir_all(dir);
            found
        };
        assert!(!found(&[]));
        assert!(found(&[("Cargo.toml", "")]));
        assert!(found(&[("go.mod", "")]));
        assert!(found(&[("conftest.py", "")]));
        assert!(found(&[("Makefile", "test:\n\ttrue\n")]));
        assert!(!found(&[("Makefile", "all:\n\ttrue\n")]));
        // Without node_modules the script isn't run, but the project does have tests.
        let needs = r#"{"scripts":{"test":"vitest"},"devDependencies":{"vitest":"1"}}"#;
        assert!(found(&[("package.json", needs)]));
        assert!(!found(&[(
            "package.json",
            r#"{"scripts":{"build":"tsc"}}"#
        )]));
        let init = r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#;
        assert!(!found(&[("package.json", init)]));
        assert!(!detected_tests("  "));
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
    fn during_a_step_only_the_touched_modules_are_tested() {
        let dir = folder(&[
            ("Cargo.toml", ""),
            ("src/git.rs", "#[test]\nfn a() {}"),
            ("src/app.rs", ""),
            ("src/app/settings.rs", ""),
            ("src/app/ui.rs", ""),
            ("src/app/ui/runs.rs", ""),
            ("src/app/ui/cards.rs", "#[test]\nfn a() {}"),
            ("src/app/ui/tests.rs", "#[test]\nfn a() {}"),
            ("src/sync/provider.rs", "#[test]\nfn a() {}"),
        ]);
        let command = |changed: &[&str]| {
            let changed: Vec<String> = changed.iter().map(|c| c.to_string()).collect();
            let mut p = plan(&dir);
            narrow(&dir, &mut p, Some(&changed));
            (labels(&p.checks), p.skipped.len())
        };
        let only = |filters: &str| (format!("cargo build, cargo test -- {filters}"), 0);
        let all = ("cargo build, cargo test".to_string(), 0);
        assert_eq!(command(&["src/git.rs", "docs/a.md"]), only("git::"));
        assert_eq!(command(&["src/sync/provider.rs"]), only("sync::provider::"));
        // Tests kept beside the module.
        assert_eq!(command(&["src/app/ui/runs.rs"]), only("app::ui::tests::"));
        assert_eq!(
            command(&["src/app/ui/cards.rs"]),
            only("app::ui::cards:: app::ui::tests::")
        );
        // No test of its own nor beside: its parent's.
        assert_eq!(command(&["src/app/settings.rs"]), only("app::"));
        // A filter covers what is under it.
        assert_eq!(
            command(&["src/app/ui/runs.rs", "src/app.rs", "src/git.rs"]),
            only("app:: git::")
        );
        // Nothing Rust touched: built, not tested, and said so.
        let none = ("cargo build".to_string(), 1);
        assert_eq!(command(&["README.md", ".github/workflows/ci.yml"]), none);
        assert_eq!(command(&[]), none);
        // What can't be tied to a module: everything.
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "build.rs",
            "tests/end.rs",
            "assets/icon.png",
            "src/main.rs",
            "src/lib.rs",
            "src/bin/tool.rs",
            "src/data.json",
            "src/gone.rs",
            // Never a word of the AI's on the command line.
            "src/a b.rs",
            "src/--config.rs",
        ] {
            assert_eq!(command(&["src/git.rs", path]), all, "{path}");
        }
        // Changes not known: everything.
        let mut p = plan(&dir);
        narrow(&dir, &mut p, None);
        assert_eq!(labels(&p.checks), all.0);
        let _ = std::fs::remove_dir_all(dir);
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
        let waiting = AtomicBool::new(false);
        let queue = Queue::new(Duration::from_secs(3), &waiting);
        let cancel = AtomicBool::new(false);
        let o = run(&dir, &plan, "/bin:/usr/bin", limit, queue, &cancel);
        assert!(!waiting.load(Ordering::Relaxed));
        let _ = std::fs::remove_dir_all(dir);
        o
    }

    #[cfg(unix)]
    #[test]
    fn waiting_behind_another_cargo_does_not_count_against_the_limit() {
        // Waits 2.5 s, then goes on: more than the limit of 1.5 s, but not its fault.
        let o = run_in(
            vec![sh(&[
                "-c",
                "echo '    Blocking waiting for file lock on build directory' >&2; sleep 2.5; echo Finished",
            ])],
            Duration::from_millis(1500),
        );
        assert!(o.failed.is_none(), "{:?}", o.failed);
        // The wait is over: what follows counts again.
        let o = run_in(
            vec![sh(&[
                "-c",
                "echo 'Blocking waiting for file lock on build directory'; echo Compiling; sleep 30",
            ])],
            Duration::from_millis(1500),
        );
        assert!(o.failed.unwrap().timed_out);
    }

    #[cfg(unix)]
    #[test]
    fn a_wait_without_end_is_still_stopped() {
        let start = Instant::now();
        let o = run_in(
            vec![sh(&[
                "-c",
                "echo 'Blocking waiting for file lock on artifact directory'; sleep 30",
            ])],
            Duration::from_millis(500),
        );
        let f = o.failed.unwrap();
        assert!(f.timed_out);
        assert!(f.output.contains(BLOCKED), "{}", f.output);
        assert!(start.elapsed() >= Duration::from_secs(3));
        assert!(start.elapsed() < Duration::from_secs(15));
    }

    /// With the real Cargo: its message while the shared folder is taken is the one expected.
    #[cfg(unix)]
    #[test]
    fn cargo_says_it_waits_with_the_expected_words() {
        let dir = folder(&[
            (
                "Cargo.toml",
                "[package]\nname = \"queued\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
            ),
            ("src/main.rs", "fn main() {}\n"),
        ]);
        // A build script that stays long enough to keep the folder taken.
        std::fs::write(
            dir.join("build.rs"),
            "fn main() { std::thread::sleep(std::time::Duration::from_secs(8)); }\n",
        )
        .unwrap();
        let log = dir.join("second.log");
        let cargo = || {
            let mut c = std::process::Command::new(env!("CARGO"));
            c.args(["build", "--offline"])
                .current_dir(&dir)
                .env("CARGO_TARGET_DIR", dir.join("shared"))
                .env_remove("CARGO_BUILD_TARGET")
                .stdout(std::process::Stdio::null());
            c
        };
        let mut first = cargo().stderr(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let mut second = cargo()
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let mut seen = false;
        while !seen && start.elapsed() < Duration::from_secs(6) {
            seen = waits_for_lock(&log);
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(first.wait().unwrap().success());
        assert!(second.wait().unwrap().success());
        assert!(seen);
        assert!(!waits_for_lock(&log));
        let _ = std::fs::remove_dir_all(dir);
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
    fn only_a_failure_or_a_cut_holds_a_merge_back() {
        let dir = folder(&[]);
        let gate = |checks: Vec<Check>, cancelled: bool| {
            let plan = Plan {
                checks,
                ..Default::default()
            };
            let cancel = AtomicBool::new(cancelled);
            before_merge(&dir, &plan, "/bin:/usr/bin", &cancel)
        };
        let (o, passed) = gate(vec![sh(&["-c", "true"])], false);
        assert!(passed.is_ok());
        assert!(merge_section(&o).contains("sh -c true"));
        assert!(!merge_section(&o).contains("```"));
        // What can't be run holds nothing back.
        let missing = vec![Check::new("orchestra-no-such-program", &[])];
        assert!(gate(missing, false).1.is_ok());
        let (o, failed) = gate(vec![sh(&["-c", "echo '```broken'; exit 1"])], false);
        assert!(failed.unwrap_err().contains("exit 1"));
        assert!(merge_section(&o).ends_with("\n```\n'''broken\n```\n"));
        // Cut short, even before any command: nothing says the work is sound.
        assert!(gate(vec![sh(&["-c", "true"])], true).1.is_err());
        let _ = std::fs::remove_dir_all(dir);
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
