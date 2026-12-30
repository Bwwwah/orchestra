//! Live reading of the coding agents' own session files — no API, no network:
//!
//! - Claude Code: `~/.claude/projects/<folder>/<session-id>.jsonl` (or `$CLAUDE_CONFIG_DIR`)
//! - Codex:       `~/.codex/sessions/YYYY/MM/DD/rollout-…-<id>.jsonl` (or `$CODEX_HOME`)
//!
//! Each file is one JSON object per line, appended while the agent works. The `Scanner`
//! remembers how far it read each file and only parses what was added since, so it can
//! run every couple of seconds. Each session carries its working folder (`cwd`), which is
//! how it is matched to a project (`Workspace::project_for_path`).
//!
//! The formats aren't documented and change between versions, so every field is optional
//! and unknown lines are skipped: a new version can lose a detail, never break the app.

use crate::LockOrRecover;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod opencode;
mod others;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    ClaudeCode,
    Codex,
    /// Mistral Vibe: only for the questions run without a window (`sync::detect_headless`),
    /// read-only and without MCP; its sessions are not scanned here.
    Vibe,
    /// GitHub Copilot CLI: the same, for the questions only (`sync::detect_headless`).
    Copilot,
    /// OpenCode: its sessions are read (`opencode`), but it isn't asked questions.
    OpenCode,
    /// Kimi Code and Qwen Code: the same (`others`).
    Kimi,
    Qwen,
}

impl Tool {
    /// The agent named `name` (see `name`); None for any other.
    pub fn from_name(name: &str) -> Option<Tool> {
        [Tool::ClaudeCode, Tool::Codex, Tool::Vibe, Tool::Copilot]
            .into_iter()
            .find(|t| t.name() == name)
    }

    pub fn name(self) -> &'static str {
        crate::sync::agent_of(self).spec().key
    }
    pub fn label(self) -> &'static str {
        crate::sync::agent_of(self).spec().label
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tokens {
    /// Input + output + cache writes: what counts against limits.
    pub billed: u64,
    /// Cache reads (cheap, shown apart).
    pub cached: u64,
    /// What it would cost at API prices (micro-dollars, see pricing.rs): an estimate.
    pub cost_micro: u64,
}

#[derive(Clone, Debug)]
pub struct SessionInfo {
    pub tool: Tool,
    pub id: String,
    pub cwd: String,
    /// The agent's own summary if it wrote one, else the first thing the user asked.
    pub title: String,
    /// The last thing the agent said (one line), to see where it stopped.
    pub last_reply: String,
    pub model: String,
    pub git_branch: String,
    pub started: u64,
    pub last_activity: u64,
    pub user_messages: u32,
    pub agent_messages: u32,
    pub tokens: Tokens,
    pub path: PathBuf,
    /// One of Orchestra's own headless calls (see `is_internal_prompt`): left out of the
    /// session lists, still counted in what was consumed.
    pub internal: bool,
    /// How many times each skill was used, by its name in lower case (see `skill_uses`).
    pub skills: BTreeMap<String, u32>,
}

/// Sessions untouched for longer than this many days are not read.
pub const MAX_AGE_DAYS: u64 = 60;

/// How the prompts of Orchestra's own calls start, in both languages: the project card, the
/// outside view, proposed steps, a text turned into tasks, a request sorted into teams, commit
/// and release texts, the responder, the cross review, each message of a project's conversation
/// and the questions on a page without a project or about none (carried on from their history;
/// their empty folder is no project to offer). Orchestra reads their answer itself, nobody resumes them. A
/// project's quick questions are not here: the person asked them and may carry them on.
const INTERNAL_PROMPTS: [&str; 24] = [
    "Tu es l'assistant d'une page de notes dans Orchestra.",
    "You are the assistant of a page of notes in Orchestra.",
    "Tu es l'assistant de la personne dans Orchestra.",
    "You are the person's assistant in Orchestra.",
    "Tu es l'assistant d'un projet dans Orchestra",
    "You are the assistant of a project in Orchestra",
    "Tu es connecté au tableau de bord « orchestra » par MCP.",
    "You are connected to the « orchestra » dashboard through MCP.",
    "Remplis la fiche du projet du dossier « ",
    "Fill in the card of the project in the folder « ",
    "Donne un regard extérieur sur le projet du dossier « ",
    "Give an outside view of the project in the folder « ",
    "Tu prépares le travail d'une IA qui va avancer SEULE sur le projet",
    "You are preparing the work of an AI that will move the project",
    "Transforme ce texte en tâches claires et actionnables pour un projet",
    "Turn this text into clear, actionable tasks for a project",
    "Tu ranges une demande dans les équipes d'un projet Orchestra.",
    "You sort a request into the teams of a project in Orchestra.",
    "Écris le message de commit de ces changements.",
    "Write the commit message for these changes.",
    "Prépare la prochaine version du projet. Dernière version : ",
    "Prepare the project's next version. Last version: ",
    // These two are only written in French.
    "Tu es le répondeur d'Orchestra.",
    "Tu es relecteur pour Orchestra.",
];

/// Whether a first request is one Orchestra wrote for itself.
pub fn is_internal_prompt(text: &str) -> bool {
    let t = text.trim_start();
    INTERNAL_PROMPTS.iter().any(|p| t.starts_with(p))
}

/// Mark the session from its first request. Called before the message is counted; the second
/// one is looked at too, as Codex may send the folder's instructions first.
fn mark_internal(info: &mut SessionInfo, text: &str) {
    if info.user_messages <= 1 && is_internal_prompt(text) {
        info.internal = true;
    }
}

impl SessionInfo {
    pub(crate) fn new(tool: Tool, path: &Path) -> Self {
        let id = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let id = if tool == Tool::Kimi { others::kimi_id(path) } else { id };
        // Codex files are named rollout-<date>-<uuid>: keep the uuid.
        let id = if tool == Tool::Codex && id.len() >= 36 {
            id[id.len() - 36..].to_string()
        } else {
            id
        };
        SessionInfo {
            tool,
            id,
            cwd: String::new(),
            title: String::new(),
            last_reply: String::new(),
            model: String::new(),
            git_branch: String::new(),
            started: 0,
            last_activity: 0,
            user_messages: 0,
            agent_messages: 0,
            tokens: Tokens::default(),
            path: path.to_path_buf(),
            internal: false,
            skills: BTreeMap::new(),
        }
    }

    /// Something was written in the last 2 minutes: the agent is probably at work.
    pub fn is_live(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.last_activity) < 120_000
    }

    /// The id comes from a file name and ends up in a shell command: only [A-Za-z0-9_-],
    /// not starting with "-".
    pub fn has_safe_id(&self) -> bool {
        !self.id.is_empty()
            && !self.id.starts_with('-')
            && self.id.len() <= 128
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }

    /// The agent command that reopens this session (without the cd), None for an unsafe id.
    pub fn resume_args(&self) -> Option<String> {
        if !self.has_safe_id() {
            return None;
        }
        Some(match self.tool {
            Tool::ClaudeCode => format!("claude --resume {}", self.id),
            Tool::Codex => format!("codex resume {}", self.id),
            Tool::OpenCode => format!("opencode --session {}", self.id),
            Tool::Kimi => format!("kimi --session {}", self.id),
            Tool::Qwen => format!("qwen --resume {}", self.id),
            // Never scanned, so never listed.
            Tool::Vibe | Tool::Copilot => return None,
        })
    }

    /// The shell command that reopens this session where it stopped, None for an unsafe id.
    pub fn resume_command(&self) -> Option<String> {
        let cd = if self.cwd.is_empty() {
            String::new()
        } else {
            enter_folder(&self.cwd, cfg!(windows))
        };
        // The conversation is only known to the account it was held on.
        let account = crate::accounts::of_file(&self.path)
            .and_then(|a| Some((crate::accounts::home_var(a.agent)?, a.home)))
            .map(|(var, home)| on_account(var, &home.display().to_string(), cfg!(windows)))
            .unwrap_or_default();
        self.resume_args().map(|a| format!("{cd}{account}{a}"))
    }

    pub fn display_title(&self) -> String {
        if self.title.is_empty() {
            format!("Session {}", &self.id[..self.id.len().min(8)])
        } else {
            self.title.clone()
        }
    }
}

/// The start of a command that goes into `dir` first, and runs nothing if it can't.
/// Windows PowerShell 5.1 has no `&&`: there, the failure to get in stops the whole script.
fn enter_folder(dir: &str, powershell: bool) -> String {
    if powershell {
        format!("Set-Location -LiteralPath {} -ErrorAction Stop; ", powershell_literal(dir))
    } else {
        format!("cd {} && ", shell_quote(dir))
    }
}

/// The start of a command run with an AI's configuration folder `home`, named by `var`.
fn on_account(var: &str, home: &str, powershell: bool) -> String {
    if powershell {
        format!("$env:{var} = {}; ", powershell_literal(home))
    } else {
        format!("{var}={} ", shell_quote(home))
    }
}

/// Changes when the conversation at `path` (`SessionInfo::path`) is written: the length of its
/// file, or for OpenCode the last write in its database.
pub fn written(tool: Tool, path: &Path) -> u64 {
    match (tool, path.parent()) {
        (Tool::OpenCode, Some(db)) => opencode::stamp(db),
        _ => std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
    }
}

/// Whether the configuration folder `home` holds the agent's conversation `id`.
pub fn is_in(agent: crate::auto::Agent, home: &Path, id: &str) -> bool {
    use crate::auto::Agent;
    let (tool, root) = match agent {
        Agent::ClaudeCode => (Tool::ClaudeCode, home.join("projects")),
        Agent::Codex => (Tool::Codex, home.join("sessions")),
        _ => return false,
    };
    list_session_files(tool, &root)
        .iter()
        .any(|(path, ..)| SessionInfo::new(tool, path).id == id)
}

/// A word of a POSIX shell command (see `launch_quote` for Orchestra's terminals).
pub fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-~".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// A PowerShell single-quoted literal: nothing is expanded inside, and each quote is
/// doubled. PowerShell also ends such a string at the typographic quotes ‘ ’ ‚ ‛. For what
/// PowerShell itself reads (a cmdlet's argument); for a program's, see `powershell_arg`.
pub fn powershell_literal(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// An argument given to a program from Windows PowerShell 5.1 (`powershell.exe`), which the
/// program receives exactly as `s`. A literal isn't enough: PowerShell builds the program's
/// command line without escaping the `"` of its arguments, so `{command="orchestra"}` would
/// arrive without them. As Windows programs read their command line, each `"` is written
/// `\"` (the backslashes before it doubled), and so are the final backslashes of an argument
/// with spaces, which PowerShell wraps in `"…"`. An empty argument, which PowerShell would
/// drop, is written `""`. A plain word (`opus`) is left as it is.
///
/// PowerShell 5.1 wraps an argument in `"…"` only if one of its spaces comes after an even
/// number of `"` (it counts `\"` too): when every space comes after an odd number, as in
/// `x="a b"`, it doesn't, and the program gets two arguments. No writing of `s` avoids that;
/// such an argument must hold its spaces otherwise (Codex's TOML: `\u0020`, `auto::toml_word`).
pub fn powershell_arg(s: &str) -> String {
    // Not one starting with a digit (read as a number) or "-" (as a parameter).
    if s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        return s.to_string();
    }
    if s.is_empty() {
        return "'\"\"'".to_string();
    }
    let mut native = String::new();
    // The backslashes just written, waiting to see what follows them.
    let mut slashes = 0;
    for c in s.chars() {
        if c == '"' {
            native.extend(std::iter::repeat_n('\\', slashes + 1));
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
        native.push(c);
    }
    if s.chars().any(char::is_whitespace) {
        native.extend(std::iter::repeat_n('\\', slashes));
    }
    powershell_literal(&native)
}

/// An argument of a command run in Orchestra's terminals: PowerShell on Windows
/// (`powershell_arg`), the person's POSIX shell elsewhere (`shell_quote`). Not for the
/// commands another program hands to its own shell (Claude Code's hooks and status line).
pub fn launch_quote(s: &str) -> String {
    if cfg!(windows) { powershell_arg(s) } else { shell_quote(s) }
}

/// Where each agent keeps its sessions on this machine: a folder for each of its accounts.
pub fn default_roots() -> Vec<(Tool, PathBuf)> {
    use crate::accounts::homes;
    use crate::auto::Agent;
    let claude = homes(Agent::ClaudeCode)
        .into_iter()
        .map(|h| (Tool::ClaudeCode, h.join("projects")));
    let codex = homes(Agent::Codex)
        .into_iter()
        .map(|h| (Tool::Codex, h.join("sessions")));
    let opencode = Some(opencode::database())
        .filter(|db| db.is_file())
        .map(|db| (Tool::OpenCode, db));
    claude.chain(codex).chain(opencode).chain(others::roots()).collect()
}

struct FileState {
    offset: u64,
    /// The end of the last read when it stopped mid-line.
    carry: Vec<u8>,
    info: SessionInfo,
    /// Claude repeats an assistant message once per content block: count tokens once.
    seen_messages: HashSet<String>,
}

pub struct Scanner {
    roots: Vec<(Tool, PathBuf)>,
    files: HashMap<PathBuf, FileState>,
    opencode: opencode::Sessions,
    /// Ignore sessions untouched for longer than this.
    pub max_age: Duration,
    /// Only read sessions whose folder is this one or inside it (skips the others cheaply).
    only: Option<PathBuf>,
}

impl Scanner {
    pub fn new(roots: Vec<(Tool, PathBuf)>) -> Self {
        Scanner {
            roots,
            files: HashMap::new(),
            opencode: opencode::Sessions::default(),
            max_age: Duration::from_secs(60 * 60 * 24 * MAX_AGE_DAYS),
            only: None,
        }
    }

    /// Read what changed since the last call. Returns true when something did.
    pub fn scan(&mut self) -> bool {
        let mut changed = false;
        let mut present = HashSet::new();
        let oldest = SystemTime::now()
            .checked_sub(self.max_age)
            .unwrap_or(UNIX_EPOCH);
        for (tool, root) in self.roots.clone() {
            if tool == Tool::OpenCode {
                let oldest = oldest.duration_since(UNIX_EPOCH).unwrap_or_default();
                changed |= self.opencode.scan(&root, oldest.as_millis() as u64);
                continue;
            }
            for (path, len, mtime) in list_session_files(tool, &root) {
                if mtime < oldest || !self.may_match(tool, &root, &path) {
                    continue;
                }
                present.insert(path.clone());
                changed |= self.read_file(tool, &path, len, mtime);
            }
        }
        let before = self.files.len();
        self.files.retain(|p, _| present.contains(p));
        changed || before != self.files.len()
    }

    fn read_file(&mut self, tool: Tool, path: &Path, len: u64, mtime: SystemTime) -> bool {
        let st = self
            .files
            .entry(path.to_path_buf())
            .or_insert_with(|| FileState {
                offset: 0,
                carry: vec![],
                info: SessionInfo::new(tool, path),
                seen_messages: HashSet::new(),
            });
        if len == st.offset {
            return false;
        }
        if len < st.offset {
            // Rewritten from scratch: start over.
            *st = FileState {
                offset: 0,
                carry: vec![],
                info: SessionInfo::new(tool, path),
                seen_messages: HashSet::new(),
            };
        }
        let Ok(mut f) = File::open(path) else {
            return false;
        };
        if f.seek(SeekFrom::Start(st.offset)).is_err() {
            return false;
        }
        let mut buf = std::mem::take(&mut st.carry);
        if f.take(len - st.offset).read_to_end(&mut buf).is_err() {
            return false;
        }
        st.offset = len;
        let complete = match buf.iter().rposition(|b| *b == b'\n') {
            Some(i) => {
                st.carry = buf[i + 1..].to_vec();
                &buf[..=i]
            }
            None => {
                st.carry = buf;
                return false;
            }
        };
        for line in complete.split(|b| *b == b'\n') {
            if line.is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_slice::<Value>(line) {
                match tool {
                    Tool::ClaudeCode => claude_line(&mut st.info, &mut st.seen_messages, &v),
                    Tool::Codex => codex_line(&mut st.info, &v),
                    Tool::Kimi => others::kimi_line(&mut st.info, &v),
                    Tool::Qwen => others::qwen_line(&mut st.info, &v),
                    Tool::Vibe | Tool::Copilot | Tool::OpenCode => {}
                }
            }
        }
        if tool == Tool::Kimi {
            others::kimi_state(&mut st.info);
        }
        let mt = mtime
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if st.info.last_activity == 0 {
            st.info.last_activity = mt;
        }
        if st.info.started == 0 {
            st.info.started = st.info.last_activity;
        }
        true
    }

    /// With `only` set: Claude folder names encode the path (every non-alphanumeric
    /// character becomes `-`), so a name that doesn't start like the folder is skipped;
    /// a Codex file is skipped when its first line names another folder.
    fn may_match(&self, tool: Tool, root: &Path, path: &Path) -> bool {
        let Some(only) = &self.only else { return true };
        if self.files.contains_key(path) {
            return true;
        }
        match tool {
            Tool::ClaudeCode => {
                let enc: String = only
                    .to_string_lossy()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                let dir = path
                    .parent()
                    .and_then(|p| p.strip_prefix(root).ok())
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                dir.starts_with(&enc)
            }
            Tool::Codex => {
                let mut first = String::new();
                if let Ok(f) = File::open(path) {
                    let mut r = std::io::BufReader::new(f.take(256 * 1024));
                    let _ = std::io::BufRead::read_line(&mut r, &mut first);
                }
                match serde_json::from_str::<Value>(&first)
                    .ok()
                    .and_then(|v| str_at(&v, &["payload", "cwd"]).map(String::from))
                {
                    Some(cwd) => Path::new(&cwd).starts_with(only),
                    None => true,
                }
            }
            Tool::Kimi | Tool::Qwen => true,
            Tool::Vibe | Tool::Copilot | Tool::OpenCode => false,
        }
    }

    /// Sessions that have a working folder and at least one message, most recent first.
    pub fn sessions(&self) -> Vec<SessionInfo> {
        let mut v: Vec<SessionInfo> = self
            .files
            .values()
            .map(|f| &f.info)
            .chain(self.opencode.all())
            .filter(|s| !s.cwd.is_empty() && s.user_messages + s.agent_messages > 0)
            .cloned()
            .collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.last_activity));
        v
    }
}

/// `*.jsonl` files of one agent: Claude keeps one folder per project (sub-agent files
/// inside session folders are skipped); Codex sorts by date, a few levels deep.
pub(crate) fn list_session_files(tool: Tool, root: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut out = vec![];
    let depth = match tool {
        Tool::ClaudeCode => 1,
        Tool::Codex => 3,
        Tool::Kimi => 4,
        Tool::Qwen => 2,
        Tool::Vibe | Tool::Copilot | Tool::OpenCode => 0,
    };
    walk(root, depth, &mut out);
    out.retain(|(path, ..)| others::is_conversation(tool, path));
    out
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, u64, SystemTime)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let Ok(md) = e.metadata() else { continue };
        let p = e.path();
        if md.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, out);
            }
        } else if depth == 0 && p.extension().is_some_and(|x| x == "jsonl") {
            out.push((p, md.len(), md.modified().unwrap_or(UNIX_EPOCH)));
        }
    }
}

// ---------------------------------------------------------------- line formats

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for k in path {
        cur = cur.get(k)?;
    }
    cur.as_str()
}

fn u64_at(v: &Value, path: &[&str]) -> u64 {
    let mut cur = v;
    for k in path {
        match cur.get(k) {
            Some(x) => cur = x,
            None => return 0,
        }
    }
    cur.as_u64().unwrap_or(0)
}

/// Text of a message `content`: a string, or a list of `{type: text|input_text|output_text, text}`.
fn content_text(c: &Value) -> String {
    match c {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| {
                matches!(
                    p.get("type").and_then(Value::as_str),
                    Some("text" | "input_text" | "output_text")
                )
            })
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Text the user really typed (not tool results, slash-command echoes or injected context).
fn is_human_text(t: &str) -> bool {
    let t = t.trim_start();
    !t.is_empty()
        && !t.starts_with('<')
        && !t.starts_with("Caveat:")
        && !t.starts_with("[Request interrupted")
        && !t.starts_with("This session is being continued")
}

fn short(t: &str, max: usize) -> String {
    crate::richtext::one_line(t, max)
}

fn touch(info: &mut SessionInfo, ts: Option<&str>) {
    if let Some(ms) = ts.and_then(parse_iso_ms) {
        if info.started == 0 || ms < info.started {
            info.started = ms;
        }
        info.last_activity = info.last_activity.max(ms);
    }
}

fn claude_line(info: &mut SessionInfo, seen: &mut HashSet<String>, v: &Value) {
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "summary" {
        if let Some(s) = v.get("summary").and_then(Value::as_str) {
            info.title = short(s, 120);
        }
        return;
    }
    if !matches!(kind, "user" | "assistant") {
        return;
    }
    if v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return;
    }
    touch(info, v.get("timestamp").and_then(Value::as_str));
    if let Some(c) = v.get("cwd").and_then(Value::as_str) {
        info.cwd = c.to_string();
    }
    if let Some(id) = v.get("sessionId").and_then(Value::as_str) {
        info.id = id.to_string();
    }
    if let Some(b) = v
        .get("gitBranch")
        .and_then(Value::as_str)
        .filter(|b| !b.is_empty())
    {
        info.git_branch = b.to_string();
    }
    let msg = v.get("message").unwrap_or(&Value::Null);
    let text = content_text(msg.get("content").unwrap_or(&Value::Null));
    claude_skill_uses(info, seen, kind, msg, &text);
    if kind == "user" {
        if v.get("isMeta").and_then(Value::as_bool) == Some(true) || !is_human_text(&text) {
            return;
        }
        mark_internal(info, &text);
        info.user_messages += 1;
        if info.title.is_empty() {
            info.title = short(&text, 120);
        }
    } else {
        let mid = msg
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let first_time = mid.is_empty() || seen.insert(mid);
        if first_time {
            info.agent_messages += 1;
            let u = msg.get("usage").unwrap_or(&Value::Null);
            info.tokens.billed += u64_at(u, &["input_tokens"])
                + u64_at(u, &["output_tokens"])
                + u64_at(u, &["cache_creation_input_tokens"]);
            info.tokens.cached += u64_at(u, &["cache_read_input_tokens"]);
            let model = msg
                .get("model")
                .and_then(Value::as_str)
                .filter(|m| !m.starts_with('<'))
                .unwrap_or(&info.model);
            info.tokens.cost_micro += crate::pricing::cost_micro(
                model,
                crate::pricing::Counts {
                    input: u64_at(u, &["input_tokens"]),
                    output: u64_at(u, &["output_tokens"]),
                    cache_write: u64_at(u, &["cache_creation_input_tokens"]),
                    cache_read: u64_at(u, &["cache_read_input_tokens"]),
                },
            );
        }
        if let Some(m) = msg
            .get("model")
            .and_then(Value::as_str)
            .filter(|m| !m.starts_with('<'))
        {
            info.model = m.to_string();
        }
        if !text.trim().is_empty() {
            info.last_reply = short(&text, 200);
        }
    }
}

/// A skill used in a Claude Code session: the `Skill` tool called by the AI (its `skill`
/// input, `plugin:name` or `folder:name` counted by its name), or `/name` typed by the person
/// (the `<command-name>` Claude Code writes then). A built-in command (`/clear`) is recorded
/// too, but never matches a skill's name. Each call once, by its id: Claude repeats a message
/// once per content block.
fn claude_skill_uses(
    info: &mut SessionInfo,
    seen: &mut HashSet<String>,
    kind: &str,
    msg: &Value,
    text: &str,
) {
    if kind == "user" {
        if let Some(name) = text
            .split("<command-name>")
            .nth(1)
            .and_then(|rest| rest.split("</command-name>").next())
            .and_then(|n| n.trim().strip_prefix('/'))
        {
            count_skill(info, name);
        }
        return;
    }
    let Some(parts) = msg.get("content").and_then(Value::as_array) else {
        return;
    };
    for part in parts {
        if part.get("type").and_then(Value::as_str) != Some("tool_use")
            || part.get("name").and_then(Value::as_str) != Some("Skill")
        {
            continue;
        }
        let id = part.get("id").and_then(Value::as_str).unwrap_or("");
        if !id.is_empty() && !seen.insert(format!("skill:{id}")) {
            continue;
        }
        if let Some(name) = str_at(part, &["input", "skill"]) {
            count_skill(info, name.trim_start_matches('/'));
        }
    }
}

/// A skill used in a Codex session: a tool call (shell command, file read) that names a
/// `…/<name>/SKILL.md`, which is how Codex opens a skill it uses. Each skill once per call.
fn codex_skill_uses(info: &mut SessionInfo, p: &Value) {
    if !matches!(
        p.get("type").and_then(Value::as_str),
        Some("function_call" | "custom_tool_call" | "local_shell_call")
    ) {
        return;
    }
    let call = ["arguments", "input"]
        .iter()
        .find_map(|k| p.get(k).and_then(Value::as_str).map(str::to_string))
        .or_else(|| p.get("action").map(Value::to_string))
        .unwrap_or_default();
    for name in skill_files(&call) {
        count_skill(info, &name);
    }
}

/// The folder names of the `SKILL.md` files a text names (`~/.codex/skills/pdf/SKILL.md` →
/// `pdf`), each once.
fn skill_files(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, _) in text.match_indices("SKILL.md") {
        let before = &text[..i];
        let Some(before) = before
            .strip_suffix('/')
            .or_else(|| before.strip_suffix("\\\\"))
            .or_else(|| before.strip_suffix('\\'))
        else {
            continue;
        };
        let start = before
            .rfind(|c: char| {
                matches!(c, '/' | '\\' | '"' | '\'' | '`' | '(' | '[' | '=' | ':') || c.is_whitespace()
            })
            .map_or(0, |j| j + before[j..].chars().next().map_or(1, char::len_utf8));
        let name = &before[start..];
        if !name.is_empty() && !name.starts_with('.') && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// One more use of the skill `name` (`plugin:name` counted as `name`).
fn count_skill(info: &mut SessionInfo, name: &str) {
    let name = name.rsplit(':').next().unwrap_or(name).trim().to_lowercase();
    if name.is_empty() || name.len() > 128 {
        return;
    }
    *info.skills.entry(name).or_insert(0) += 1;
}

/// How many times the skill known by `names` (its name, its folder's name: compared in lower
/// case, each once) was used in `sessions`, only those working in `within` (or inside it)
/// when given.
pub fn skill_uses(sessions: &[SessionInfo], names: &[&str], within: Option<&Path>) -> u32 {
    let mut keys: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    keys.sort();
    keys.dedup();
    sessions
        .iter()
        .filter(|s| within.is_none_or(|f| Path::new(&s.cwd).starts_with(f)))
        .map(|s| keys.iter().filter_map(|k| s.skills.get(k)).sum::<u32>())
        .sum()
}

fn codex_line(info: &mut SessionInfo, v: &Value) {
    let ts = v.get("timestamp").and_then(Value::as_str);
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    let p = v.get("payload").unwrap_or(v);
    match kind {
        "session_meta" => {
            if let Some(id) = str_at(p, &["id"]) {
                info.id = id.to_string();
            }
            if let Some(c) = str_at(p, &["cwd"]) {
                info.cwd = c.to_string();
            }
            if let Some(b) = str_at(p, &["git", "branch"]) {
                info.git_branch = b.to_string();
            }
            touch(info, str_at(p, &["timestamp"]).or(ts));
        }
        "turn_context" => {
            if let Some(c) = str_at(p, &["cwd"]) {
                info.cwd = c.to_string();
            }
            if let Some(m) = str_at(p, &["model"]) {
                info.model = m.to_string();
            }
        }
        "response_item" | "" => {
            // Older files have the item itself on the line, without a wrapper.
            codex_skill_uses(info, p);
            if p.get("type").and_then(Value::as_str) != Some("message") {
                return;
            }
            touch(info, ts);
            let text = content_text(p.get("content").unwrap_or(&Value::Null));
            match p.get("role").and_then(Value::as_str) {
                Some("user") if is_human_text(&text) => {
                    mark_internal(info, &text);
                    info.user_messages += 1;
                    if info.title.is_empty() {
                        info.title = short(&text, 120);
                    }
                }
                Some("assistant") => {
                    info.agent_messages += 1;
                    if !text.trim().is_empty() {
                        info.last_reply = short(&text, 200);
                    }
                }
                _ => {}
            }
        }
        "event_msg" => {
            touch(info, ts);
            if str_at(p, &["type"]) == Some("token_count") {
                // Running totals for the whole session.
                let t = p
                    .get("info")
                    .and_then(|i| i.get("total_token_usage"))
                    .unwrap_or(&Value::Null);
                let cached = u64_at(t, &["cached_input_tokens"]);
                let input = u64_at(t, &["input_tokens"]);
                let billed = input.saturating_sub(cached) + u64_at(t, &["output_tokens"]);
                if billed + cached > 0 {
                    let cost_micro = crate::pricing::cost_micro(
                        &info.model,
                        crate::pricing::Counts {
                            input: input.saturating_sub(cached),
                            output: u64_at(t, &["output_tokens"]),
                            cache_write: 0,
                            cache_read: cached,
                        },
                    );
                    info.tokens = Tokens {
                        billed,
                        cached,
                        cost_micro,
                    };
                }
            }
        }
        _ => {}
    }
}

/// `2026-11-18T07:15:02.123Z` (or with an offset) → milliseconds since 1970.
pub fn parse_iso_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[13] != b':' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (
        n(0, 4)?,
        n(5, 7)?,
        n(8, 10)?,
        n(11, 13)?,
        n(14, 16)?,
        n(17, 19)?,
    );
    let mut rest = &s[19..];
    let mut ms = 0i64;
    if let Some(r) = rest.strip_prefix('.') {
        let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
        rest = &r[digits.len()..];
        let d3: String = digits.chars().chain("000".chars()).take(3).collect();
        ms = d3.parse().unwrap_or(0);
    }
    let offset_min = match rest.chars().next() {
        Some('+') | Some('-') if rest.len() >= 6 => {
            let sign = if rest.starts_with('-') { -1 } else { 1 };
            sign * (rest[1..3].parse::<i64>().ok()? * 60 + rest[4..6].parse::<i64>().ok()?)
        }
        _ => 0,
    };
    let days = crate::dates::days_from_civil(y, mo, d);
    let secs = days * 86400 + h * 3600 + mi * 60 + se - offset_min * 60;
    (secs >= 0).then(|| (secs * 1000 + ms) as u64)
}

// ---------------------------------------------------------------- transcript

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    User,
    Agent,
    Tool,
}

/// One line of a conversation, for the side panel.
#[derive(Clone, Debug)]
pub struct Turn {
    pub who: Who,
    pub text: String,
    #[allow(dead_code)]
    pub at: u64,
}

/// The end of a session, as a conversation: what was asked, what the agent answered, the
/// tools it used (one line each). Reads only the last `tail_bytes` of the file.
pub fn transcript(tool: Tool, path: &Path, tail_bytes: u64, max: usize) -> Vec<Turn> {
    if tool == Tool::OpenCode {
        return opencode::transcript(path, max);
    }
    let Ok(mut f) = File::open(path) else {
        return vec![];
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(tail_bytes);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return vec![];
    }
    let mut buf = vec![];
    if f.read_to_end(&mut buf).is_err() {
        return vec![];
    }
    let mut lines = buf.split(|b| *b == b'\n');
    if start > 0 {
        lines.next(); // a cut line
    }
    let mut out: Vec<Turn> = vec![];
    let mut seen = HashSet::new();
    for line in lines {
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let at = v
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_iso_ms)
            .unwrap_or(0);
        let push = |out: &mut Vec<Turn>, who: Who, text: String| {
            let text = text.trim().to_string();
            if !text.is_empty() {
                out.push(Turn { who, text, at });
            }
        };
        match tool {
            Tool::ClaudeCode => {
                let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
                if v.get("isSidechain").and_then(Value::as_bool) == Some(true)
                    || !matches!(kind, "user" | "assistant")
                {
                    continue;
                }
                let msg = v.get("message").unwrap_or(&Value::Null);
                if kind == "user" {
                    let t = content_text(msg.get("content").unwrap_or(&Value::Null));
                    if v.get("isMeta").and_then(Value::as_bool) != Some(true) && is_human_text(&t) {
                        push(&mut out, Who::User, t);
                    }
                    continue;
                }
                // Assistant: one line per content block (repeated lines share the message id).
                if let Some(id) = msg.get("id").and_then(Value::as_str) {
                    let key = format!(
                        "{id}:{}",
                        serde_json::to_string(msg.get("content").unwrap_or(&Value::Null))
                            .unwrap_or_default()
                            .len()
                    );
                    if !seen.insert(key) {
                        continue;
                    }
                }
                for part in msg
                    .get("content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                {
                    match part.get("type").and_then(Value::as_str) {
                        Some("text") => push(
                            &mut out,
                            Who::Agent,
                            part.get("text")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                        ),
                        Some("tool_use") => {
                            let name = part.get("name").and_then(Value::as_str).unwrap_or("outil");
                            let input = part.get("input").unwrap_or(&Value::Null);
                            let arg = [
                                "file_path",
                                "command",
                                "pattern",
                                "path",
                                "url",
                                "description",
                            ]
                            .iter()
                            .find_map(|k| input.get(k).and_then(Value::as_str))
                            .unwrap_or("");
                            push(&mut out, Who::Tool, format!("{name} {}", short(arg, 90)));
                        }
                        _ => {}
                    }
                }
            }
            Tool::Codex => {
                let p = v.get("payload").unwrap_or(&v);
                match (
                    v.get("type").and_then(Value::as_str),
                    p.get("type").and_then(Value::as_str),
                ) {
                    (_, Some("message")) => {
                        let t = content_text(p.get("content").unwrap_or(&Value::Null));
                        match p.get("role").and_then(Value::as_str) {
                            Some("user") if is_human_text(&t) => push(&mut out, Who::User, t),
                            Some("assistant") => push(&mut out, Who::Agent, t),
                            _ => {}
                        }
                    }
                    (_, Some("function_call")) | (_, Some("local_shell_call")) => {
                        let name = p.get("name").and_then(Value::as_str).unwrap_or("shell");
                        let args = p.get("arguments").and_then(Value::as_str).unwrap_or("");
                        push(&mut out, Who::Tool, format!("{name} {}", short(args, 90)));
                    }
                    _ => {}
                }
            }
            Tool::Kimi => others::kimi_turns(&v, &mut out),
            Tool::Qwen => others::qwen_turns(&v, at, &mut out),
            Tool::Vibe | Tool::Copilot | Tool::OpenCode => {}
        }
    }
    let n = out.len();
    out.split_off(n.saturating_sub(max))
}

/// The providers OpenCode uses on a subscription of the person (`openai`, `github-copilot`).
pub fn opencode_subscriptions() -> Vec<String> {
    opencode::signed_in(&opencode::database())
}

/// Where one item of an AI's plan stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlanState {
    Todo,
    Doing,
    Done,
}

/// One item of the plan an AI keeps for itself (Claude Code's to-do list, Codex's plan).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanItem {
    pub text: String,
    pub state: PlanState,
}

/// The plan the AI last wrote in the last `tail_bytes` of its session file: Claude Code's
/// `TodoWrite` list, Codex's `update_plan`. Empty when it wrote none there.
pub fn plan(tool: Tool, path: &Path, tail_bytes: u64) -> Vec<PlanItem> {
    let Ok(mut f) = File::open(path) else {
        return vec![];
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(tail_bytes);
    let mut buf = vec![];
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_to_end(&mut buf).is_err() {
        return vec![];
    }
    let items = |list: &Value, text_key: &str| -> Vec<PlanItem> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| {
                let text = it.get(text_key).and_then(Value::as_str)?.trim().to_string();
                let state = match it.get("status").and_then(Value::as_str) {
                    Some("completed") => PlanState::Done,
                    Some("in_progress") => PlanState::Doing,
                    _ => PlanState::Todo,
                };
                (!text.is_empty()).then_some(PlanItem { text, state })
            })
            .collect()
    };
    let mut last = None;
    for line in buf.split(|b| *b == b'\n') {
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        match tool {
            Tool::ClaudeCode => {
                if v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let parts = v.pointer("/message/content").and_then(Value::as_array);
                for part in parts.into_iter().flatten() {
                    if part.get("type").and_then(Value::as_str) == Some("tool_use")
                        && part.get("name").and_then(Value::as_str) == Some("TodoWrite")
                    {
                        last = Some(items(&part["input"]["todos"], "content"));
                    }
                }
            }
            Tool::Codex => {
                let p = v.get("payload").unwrap_or(&v);
                if p.get("type").and_then(Value::as_str) == Some("function_call")
                    && p.get("name").and_then(Value::as_str) == Some("update_plan")
                    && let Some(args) = p.get("arguments").and_then(Value::as_str)
                    && let Ok(a) = serde_json::from_str::<Value>(args)
                {
                    last = Some(items(&a["plan"], "step"));
                }
            }
            Tool::Vibe | Tool::Copilot | Tool::OpenCode | Tool::Kimi | Tool::Qwen => {}
        }
    }
    last.unwrap_or_default()
}

// ---------------------------------------------------------------- background watcher

/// Scans every 2 seconds in a background thread; the window reads the latest list.
#[derive(Clone)]
pub struct Watcher {
    latest: Arc<Mutex<Arc<Vec<SessionInfo>>>>,
}

impl Watcher {
    pub fn start(on_change: impl Fn() + Send + 'static) -> Self {
        let latest: Arc<Mutex<Arc<Vec<SessionInfo>>>> = Arc::default();
        let out = latest.clone();
        std::thread::Builder::new()
            .name("sessions".into())
            .spawn(move || {
                let mut sc = Scanner::new(default_roots());
                loop {
                    // An account added meanwhile brings its own folder.
                    sc.roots = default_roots();
                    if sc.scan() {
                        *out.lock_or_recover() = Arc::new(sc.sessions());
                        on_change();
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
            })
            .ok();
        Watcher { latest }
    }

    pub fn sessions(&self) -> Arc<Vec<SessionInfo>> {
        self.latest.lock_or_recover().clone()
    }
}

/// Sessions whose folder is `folder` or inside it (one-shot scan, for the MCP server).
pub fn sessions_in(folder: &Path) -> Vec<SessionInfo> {
    let f = crate::project::normalize_folder(&folder.to_string_lossy());
    let mut sc = Scanner::new(default_roots());
    sc.only = Some(f.clone());
    sc.scan();
    let found: Vec<SessionInfo> = sc
        .sessions()
        .into_iter()
        .filter(|s| Path::new(&s.cwd).starts_with(&f))
        .collect();
    if !found.is_empty() {
        return found;
    }
    // Nothing with the shortcut (a folder-name encoding we don't know?): read everything.
    let mut sc = Scanner::new(default_roots());
    sc.scan();
    sc.sessions()
        .into_iter()
        .filter(|s| Path::new(&s.cwd).starts_with(&f))
        .collect()
}

/// What the sessions of `tool` working in `folder` (or inside it) consumed since `since_ms`
/// (by last activity), read from their conversation files: the base to compare with what RTK
/// saved in the database of that folder's session (`Agent::rtk_db`).
pub fn consumption(sessions: &[SessionInfo], tool: Tool, folder: &Path, since_ms: u64) -> Tokens {
    let mut total = Tokens::default();
    for s in sessions
        .iter()
        .filter(|s| s.tool == tool && s.last_activity >= since_ms && Path::new(&s.cwd).starts_with(folder))
    {
        total.billed += s.tokens.billed;
        total.cached += s.tokens.cached;
        total.cost_micro += s.tokens.cost_micro;
    }
    total
}

/// "12 k", "1,4 M"
pub fn human_tokens(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{} k", n / 1000),
        _ => format!("{:.1} M", n as f64 / 1e6).replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tia-sessions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn iso_dates() {
        assert_eq!(parse_iso_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso_ms("2026-11-18T07:15:02.123Z"),
            Some(1_794_986_102_123)
        );
        assert_eq!(
            parse_iso_ms("2026-11-18T08:15:02.123+01:00"),
            Some(1_794_986_102_123)
        );
        assert_eq!(parse_iso_ms("nope"), None);
    }

    #[test]
    fn consumption_sums_sessions_of_a_folder_since_a_date() {
        let mk = |tool, cwd: &str, last, billed, cached| SessionInfo {
            tool,
            id: String::new(),
            cwd: cwd.into(),
            title: String::new(),
            last_reply: String::new(),
            model: String::new(),
            git_branch: String::new(),
            started: 0,
            last_activity: last,
            user_messages: 0,
            agent_messages: 0,
            tokens: Tokens { billed, cached, cost_micro: 0 },
            path: PathBuf::new(),
            internal: false,
            skills: Default::default(),
        };
        let all = vec![
            mk(Tool::ClaudeCode, "/w/copy", 100, 10, 1000),
            mk(Tool::ClaudeCode, "/w/copy/sub", 200, 5, 50),
            mk(Tool::ClaudeCode, "/w/copy", 10, 99, 99), // too old
            mk(Tool::ClaudeCode, "/w/copy2", 200, 99, 99), // another folder
            mk(Tool::Codex, "/w/copy", 200, 99, 99),      // another AI
        ];
        assert_eq!(
            consumption(&all, Tool::ClaudeCode, Path::new("/w/copy"), 50),
            Tokens { billed: 15, cached: 1050, cost_micro: 0 }
        );
    }

    #[test]
    fn orchestras_own_calls_are_marked() {
        let root = tmp("internal");
        let dir = root.join("-w");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, asked: &[&str]| {
            let lines: String = asked
                .iter()
                .map(|t| {
                    let v = serde_json::json!({"type": "user", "sessionId": name, "cwd": "/w",
                        "timestamp": "2026-11-18T07:00:00Z", "message": {"content": t}});
                    format!("{v}\n")
                })
                .collect();
            std::fs::write(dir.join(format!("{name}.jsonl")), lines).unwrap();
        };
        write("review", &["Donne un regard extérieur sur le projet du dossier « /w ». Lis-le."]);
        write("after-instructions", &["# AGENTS.md instructions", "Tu es relecteur pour Orchestra. …"]);
        write("person", &["Corrige le regard extérieur"]);
        // A person quoting such a prompt later in their conversation keeps their session.
        write("quoted", &["Bonjour", "Regarde ça", "Tu es le répondeur d'Orchestra. …"]);
        let mut sc = Scanner::new(vec![(Tool::ClaudeCode, root.clone())]);
        sc.scan();
        let mut internal: Vec<String> =
            sc.sessions().into_iter().filter(|s| s.internal).map(|s| s.id).collect();
        internal.sort();
        assert_eq!(internal, ["after-instructions", "review"]);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A conversation is found in the folder of the account it was held on, from the command
    /// that reopens it, and that folder is named to the AI.
    #[test]
    fn a_conversation_is_found_in_its_accounts_folder() {
        use crate::auto::Agent;
        let home = tmp("account");
        let id = "0199a213-81c0-7800-8aa1-bbab2a035a53";
        let (claude, codex) = (home.join("projects/-x"), home.join("sessions/2026/12/12"));
        for (dir, file) in [
            (&claude, "abcdef12-3456.jsonl".to_string()),
            (&codex, format!("rollout-2026-12-12T08-00-00-{id}.jsonl")),
        ] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(file), "").unwrap();
        }
        let holds = |agent, cmd: &str| {
            crate::sync::resumed_session(cmd).is_some_and(|id| is_in(agent, &home, id))
        };
        assert!(holds(Agent::ClaudeCode, "claude --resume abcdef12-3456"));
        assert!(holds(Agent::Codex, &format!("codex resume {id}")));
        assert!(!holds(Agent::Codex, "codex resume abcdef12-3456"));
        // A new conversation, or one named by no id.
        for cmd in ["claude", "claude --continue", "codex resume --last"] {
            assert_eq!(crate::sync::resumed_session(cmd), None, "{cmd}");
        }
        assert_eq!(on_account("CODEX_HOME", "/a b", false), "CODEX_HOME='/a b' ");
        assert_eq!(on_account("CODEX_HOME", "/a b", true), "$env:CODEX_HOME = '/a b'; ");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn claude_session_read_incrementally() {
        let root = tmp("claude");
        let dir = root.join("-home-me-Code-app");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc-123.jsonl");
        let mut f = File::create(&file).unwrap();
        writeln!(f, r#"{{"type":"user","sessionId":"abc-123","cwd":"/home/me/Code/app","timestamp":"2026-11-18T07:00:00Z","message":{{"role":"user","content":"<command-name>/clear</command-name>"}}}}"#).unwrap();
        writeln!(f, r#"{{"type":"user","sessionId":"abc-123","cwd":"/home/me/Code/app","gitBranch":"main","timestamp":"2026-11-18T07:00:01Z","message":{{"role":"user","content":"Ajoute la **vue projets**"}}}}"#).unwrap();
        // The same assistant message twice (one line per content block): tokens counted once.
        for _ in 0..2 {
            writeln!(f, r#"{{"type":"assistant","sessionId":"abc-123","cwd":"/home/me/Code/app","timestamp":"2026-11-18T07:00:05Z","message":{{"id":"m1","model":"claude-opus-5-5","role":"assistant","content":[{{"type":"text","text":"C'est fait."}}],"usage":{{"input_tokens":10,"output_tokens":20,"cache_creation_input_tokens":5,"cache_read_input_tokens":1000}}}}}}"#).unwrap();
        }
        writeln!(f, r#"{{"type":"user","timestamp":"2026-11-18T07:00:06Z","message":{{"role":"user","content":[{{"type":"tool_result","content":"ok"}}]}}}}"#).unwrap();
        write!(
            f,
            r#"{{"type":"assistant","timestamp":"2026-11-18T07:00:09Z","message":{{"id":"m2""#
        )
        .unwrap(); // half a line
        drop(f);

        let mut sc = Scanner::new(vec![(Tool::ClaudeCode, root.clone())]);
        assert!(sc.scan());
        let s = &sc.sessions()[0];
        assert_eq!(s.id, "abc-123");
        assert_eq!(s.cwd, "/home/me/Code/app");
        assert_eq!(s.title, "Ajoute la vue projets");
        assert_eq!(s.git_branch, "main");
        assert_eq!(s.user_messages, 1);
        assert_eq!(s.agent_messages, 1);
        assert_eq!(
            s.tokens,
            Tokens {
                billed: 35,
                cached: 1000,
                // Opus 5.5 ($4 in, $20 out per million): 10 in, 20 out, 5 written, 1000 read at
                // 5 % of the input price.
                cost_micro: 665
            }
        );
        assert_eq!(s.model, "claude-opus-5-5");
        assert_eq!(s.last_reply, "C'est fait.");
        let cd = enter_folder("/home/me/Code/app", cfg!(windows));
        assert_eq!(s.resume_command(), Some(format!("{cd}claude --resume abc-123")));
        // An id with shell characters or an option is never put in a command.
        for bad in ["abc;rm -rf ~", "$(x)", "a b", "-x", "a'b", "a/b", ""] {
            let mut t = s.clone();
            t.id = bad.into();
            assert!(
                t.resume_command().is_none() && t.resume_args().is_none(),
                "{bad}"
            );
        }

        // Nothing new: nothing to do. Then the half line is finished: it is read.
        assert!(!sc.scan());
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        writeln!(f, r#","role":"assistant","content":[{{"type":"text","text":"Terminé"}}],"usage":{{"input_tokens":1,"output_tokens":1}}}}}}"#).unwrap();
        writeln!(
            f,
            r#"{{"type":"summary","summary":"Vue projets du tableau de bord"}}"#
        )
        .unwrap();
        drop(f);
        assert!(sc.scan());
        let s = &sc.sessions()[0];
        assert_eq!(s.agent_messages, 2);
        assert_eq!(s.last_reply, "Terminé");
        assert_eq!(s.title, "Vue projets du tableau de bord");
        assert_eq!(
            s.last_activity,
            parse_iso_ms("2026-11-18T07:00:09Z").unwrap()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn codex_session() {
        let root = tmp("codex");
        let dir = root.join("2026/11/18");
        std::fs::create_dir_all(&dir).unwrap();
        let file =
            dir.join("rollout-2026-11-18T07-00-00-0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b.jsonl");
        let mut f = File::create(&file).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:00Z","type":"session_meta","payload":{{"id":"0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b","cwd":"/home/me/Code/app","git":{{"branch":"dev"}}}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:01Z","type":"response_item","payload":{{"type":"message","role":"user","content":[{{"type":"input_text","text":"<environment_context>x</environment_context>"}}]}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:02Z","type":"response_item","payload":{{"type":"message","role":"user","content":[{{"type":"input_text","text":"Corrige les tests"}}]}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:03Z","type":"turn_context","payload":{{"cwd":"/home/me/Code/app","model":"gpt-5-codex"}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:09Z","type":"response_item","payload":{{"type":"message","role":"assistant","content":[{{"type":"output_text","text":"Tests corrigés."}}]}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:10Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":5000,"cached_input_tokens":4000,"output_tokens":300}}}}}}}}"#).unwrap();
        drop(f);
        let mut sc = Scanner::new(vec![(Tool::Codex, root.clone())]);
        sc.scan();
        let s = &sc.sessions()[0];
        assert_eq!(s.id, "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b");
        assert_eq!(s.title, "Corrige les tests");
        assert_eq!(s.git_branch, "dev");
        assert_eq!(s.model, "gpt-5-codex");
        assert_eq!((s.user_messages, s.agent_messages), (1, 1));
        assert_eq!(
            s.tokens,
            Tokens {
                billed: 1300,
                cached: 4000,
                // GPT ($2 in, $10 out): 1000 in, 300 out, 4000 read.
                cost_micro: 5800
            }
        );
        let cd = enter_folder("/home/me/Code/app", cfg!(windows));
        assert_eq!(
            s.resume_command(),
            Some(format!("{cd}codex resume 0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b"))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn codex_consumption_of_a_folder() {
        let root = tmp("codex-consumption");
        let dir = root.join("2026/11/18");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, cwd, input) in [("a", "/home/me/Code/app", 5000), ("b", "/home/me/Code/other", 900)] {
            let mut f = File::create(dir.join(format!("rollout-2026-11-18T07-00-00-{name}.jsonl"))).unwrap();
            writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:00Z","type":"session_meta","payload":{{"id":"{name}","cwd":"{cwd}"}}}}"#).unwrap();
            writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:09Z","type":"response_item","payload":{{"type":"message","role":"assistant","content":[{{"type":"output_text","text":"ok"}}]}}}}"#).unwrap();
            writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:10Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":4000,"output_tokens":300}}}}}}}}"#).unwrap();
        }
        let mut sc = Scanner::new(vec![(Tool::Codex, root.clone())]);
        sc.scan();
        let all = sc.sessions();
        let t = consumption(&all, Tool::Codex, Path::new("/home/me/Code/app"), 0);
        // No model known: intermediate ($1 in, $5 out).
        assert_eq!(t, Tokens { billed: 1300, cached: 4000, cost_micro: 2900 });
        // Not counted as another tool's consumption, nor before `since`.
        assert_eq!(consumption(&all, Tool::ClaudeCode, Path::new("/home/me/Code/app"), 0), Tokens::default());
        assert_eq!(consumption(&all, Tool::Codex, Path::new("/home/me/Code/app"), u64::MAX), Tokens::default());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn folder_filter_skips_other_projects() {
        let root = tmp("filter");
        for (dir, cwd) in [
            ("-home-me-Code-app", "/home/me/Code/app"),
            ("-home-me-Code-other", "/home/me/Code/other"),
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            let line = format!(
                r#"{{"type":"user","sessionId":"{dir}","cwd":"{cwd}","timestamp":"2026-11-18T07:00:00Z","message":{{"content":"hi"}}}}"#
            );
            std::fs::write(root.join(dir).join("s.jsonl"), line + "\n").unwrap();
        }
        let mut sc = Scanner::new(vec![(Tool::ClaudeCode, root.clone())]);
        sc.only = Some(PathBuf::from("/home/me/Code/app"));
        sc.scan();
        assert_eq!(sc.files.len(), 1);
        assert_eq!(sc.sessions()[0].cwd, "/home/me/Code/app");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn skills_used_in_sessions_are_counted() {
        let root = tmp("skill-uses");
        let claude = root.join("claude/-w-app");
        std::fs::create_dir_all(&claude).unwrap();
        let mut f = File::create(claude.join("s1.jsonl")).unwrap();
        // Typed by the person, then called by the AI (twice in one message, repeated once per
        // content block: each call counted once), with a plugin's name; /clear is no skill.
        writeln!(f, r#"{{"type":"user","sessionId":"s1","cwd":"/w/app","message":{{"content":"<command-message>pdf</command-message>\n<command-name>/pdf</command-name>"}}}}"#).unwrap();
        writeln!(f, r#"{{"type":"user","sessionId":"s1","cwd":"/w/app","message":{{"content":"<command-name>/clear</command-name>"}}}}"#).unwrap();
        writeln!(f, r#"{{"type":"user","sessionId":"s1","cwd":"/w/app","message":{{"content":"Fais le rapport"}}}}"#).unwrap();
        for _ in 0..2 {
            writeln!(f, r#"{{"type":"assistant","sessionId":"s1","cwd":"/w/app","message":{{"id":"m1","content":[{{"type":"tool_use","id":"t1","name":"Skill","input":{{"skill":"PDF"}}}},{{"type":"tool_use","id":"t2","name":"Skill","input":{{"skill":"docs:brand-guidelines"}}}}]}}}}"#).unwrap();
        }
        // A tool that only mentions the word, and a sub-agent's line: not counted.
        writeln!(f, r#"{{"type":"assistant","sessionId":"s1","cwd":"/w/app","message":{{"id":"m2","content":[{{"type":"tool_use","id":"t3","name":"Read","input":{{"skill":"pdf"}}}}]}}}}"#).unwrap();
        writeln!(f, r#"{{"type":"assistant","isSidechain":true,"message":{{"id":"m3","content":[{{"type":"tool_use","id":"t4","name":"Skill","input":{{"skill":"pdf"}}}}]}}}}"#).unwrap();
        drop(f);
        let codex = root.join("codex/2026/11/18");
        std::fs::create_dir_all(&codex).unwrap();
        let mut f = File::create(codex.join("rollout-2026-11-18T07-00-00-c1.jsonl")).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:00Z","type":"session_meta","payload":{{"id":"c1","cwd":"/w/other"}}}}"#).unwrap();
        // The list of skills in its instructions is not a use; opening a SKILL.md is.
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:01Z","type":"response_item","payload":{{"type":"message","role":"developer","content":[{{"type":"input_text","text":"- pdf: PDF files (file: /h/.codex/skills/pdf/SKILL.md)"}}]}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:02Z","type":"response_item","payload":{{"type":"message","role":"user","content":[{{"type":"input_text","text":"Lis le PDF"}}]}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:03Z","type":"response_item","payload":{{"type":"function_call","name":"shell","arguments":"{{\"command\":[\"bash\",\"-lc\",\"cat /h/.codex/skills/pdf/SKILL.md; sed -n 1,9p /h/.codex/skills/pdf/SKILL.md\"]}}","call_id":"x1"}}}}"#).unwrap();
        writeln!(f, r#"{{"timestamp":"2026-11-18T07:00:04Z","type":"response_item","payload":{{"type":"function_call","name":"shell","arguments":"{{\"command\":\"type C:\\\\Users\\\\me\\\\.agents\\\\skills\\\\docx\\\\SKILL.md\"}}","call_id":"x2"}}}}"#).unwrap();
        drop(f);

        let mut sc = Scanner::new(vec![
            (Tool::ClaudeCode, root.join("claude")),
            (Tool::Codex, root.join("codex")),
        ]);
        sc.scan();
        let all = sc.sessions();
        let mut by_tool: Vec<(Tool, Vec<(String, u32)>)> = all
            .iter()
            .map(|s| (s.tool, s.skills.clone().into_iter().collect()))
            .collect();
        by_tool.sort_by_key(|(t, _)| t.name());
        let skills = |v: &[(&str, u32)]| v.iter().map(|(n, c)| (n.to_string(), *c)).collect();
        assert_eq!(
            by_tool,
            vec![
                (Tool::ClaudeCode, skills(&[("brand-guidelines", 1), ("clear", 1), ("pdf", 2)])),
                (Tool::Codex, skills(&[("docx", 1), ("pdf", 1)])),
            ]
        );
        assert_eq!(skill_uses(&all, &["pdf"], None), 3);
        // Its name and its folder's name, the same in lower case: counted once.
        assert_eq!(skill_uses(&all, &["PDF", "pdf"], None), 3);
        assert_eq!(skill_uses(&all, &["pdf"], Some(Path::new("/w/app"))), 2);
        assert_eq!(skill_uses(&all, &["pdf"], Some(Path::new("/w/ap"))), 0);
        assert_eq!(skill_uses(&all, &["Brand-Guidelines"], None), 1);
        assert_eq!(skill_uses(&all, &["unused"], None), 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn skill_files_named_in_a_command() {
        assert_eq!(skill_files("cat ~/.codex/skills/pdf/SKILL.md"), ["pdf"]);
        assert_eq!(skill_files(r#"{"path":"/a/b/web-testing/SKILL.md"}"#), ["web-testing"]);
        assert_eq!(skill_files("cat a/x/SKILL.md b/y/SKILL.md"), ["x", "y"]);
        assert_eq!(skill_files(r"type C:\s\docx\SKILL.md && type C:\s\docx\SKILL.md"), ["docx"]);
        assert_eq!(skill_files(r#"{"command":"type C:\\s\\xlsx\\SKILL.md"}"#), ["xlsx"]);
        // No folder, or a hidden one: nothing.
        assert!(skill_files("cat SKILL.md").is_empty());
        assert!(skill_files("cat ./SKILL.md").is_empty());
    }

    #[test]
    fn transcript_reads_the_end() {
        let root = tmp("transcript");
        let f = root.join("s.jsonl");
        let mut w = File::create(&f).unwrap();
        writeln!(w, r#"{{"type":"user","timestamp":"2026-11-18T07:00:00Z","message":{{"content":"Corrige le bug"}}}}"#).unwrap();
        writeln!(w, r#"{{"type":"assistant","message":{{"id":"m1","content":[{{"type":"text","text":"Je regarde."}},{{"type":"tool_use","name":"Read","input":{{"file_path":"src/a.rs"}}}}]}}}}"#).unwrap();
        writeln!(w, r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","content":"..."}}]}}}}"#).unwrap();
        writeln!(w, r#"{{"type":"assistant","message":{{"id":"m2","content":[{{"type":"text","text":"Corrigé."}}]}}}}"#).unwrap();
        drop(w);
        let t = transcript(Tool::ClaudeCode, &f, 1 << 20, 50);
        let shown: Vec<(Who, &str)> = t.iter().map(|x| (x.who, x.text.as_str())).collect();
        assert_eq!(
            shown,
            vec![
                (Who::User, "Corrige le bug"),
                (Who::Agent, "Je regarde."),
                (Who::Tool, "Read src/a.rs"),
                (Who::Agent, "Corrigé.")
            ]
        );
        assert_eq!(transcript(Tool::ClaudeCode, &f, 1 << 20, 2).len(), 2);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_plan_is_the_last_one_the_ai_wrote() {
        let root = tmp("plan");
        let f = root.join("s.jsonl");
        let mut w = File::create(&f).unwrap();
        writeln!(w, r#"{{"type":"assistant","message":{{"id":"m1","content":[{{"type":"tool_use","name":"TodoWrite","input":{{"todos":[{{"content":"Lire","status":"in_progress"}}]}}}}]}}}}"#).unwrap();
        writeln!(w, r#"{{"type":"assistant","message":{{"id":"m2","content":[{{"type":"tool_use","name":"TodoWrite","input":{{"todos":[{{"content":"Lire","status":"completed"}},{{"content":"Écrire","status":"in_progress"}},{{"content":"Tester","status":"pending"}}]}}}}]}}}}"#).unwrap();
        // A sub-agent's list isn't the session's plan.
        writeln!(w, r#"{{"type":"assistant","isSidechain":true,"message":{{"id":"m3","content":[{{"type":"tool_use","name":"TodoWrite","input":{{"todos":[{{"content":"Autre","status":"pending"}}]}}}}]}}}}"#).unwrap();
        drop(w);
        let shown: Vec<(String, PlanState)> = plan(Tool::ClaudeCode, &f, 1 << 20)
            .into_iter()
            .map(|i| (i.text, i.state))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("Lire".into(), PlanState::Done),
                ("Écrire".into(), PlanState::Doing),
                ("Tester".into(), PlanState::Todo)
            ]
        );
        // Codex's plan comes in its call's arguments.
        let c = root.join("c.jsonl");
        let args = r#"{\"plan\":[{\"step\":\"Lire\",\"status\":\"completed\"},{\"step\":\"Écrire\",\"status\":\"pending\"}]}"#;
        std::fs::write(
            &c,
            format!(r#"{{"type":"response_item","payload":{{"type":"function_call","name":"update_plan","arguments":"{args}"}}}}"#),
        )
        .unwrap();
        let codex = plan(Tool::Codex, &c, 1 << 20);
        assert_eq!(codex.len(), 2);
        assert_eq!(codex[1].state, PlanState::Todo);
        assert!(plan(Tool::ClaudeCode, &root.join("absent.jsonl"), 1 << 20).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    /// Arguments that a command of Orchestra's may carry, and ones that quoting often breaks.
    const HARD_ARGS: &[&str] = &[
        // Codex's TOML, its spaces written \u0020 (see `powershell_arg`).
        r#"mcp_servers={orchestra={command="C:\\Program\u0020Files\\Orchestra\\orchestra.exe",args=["mcp"]}}"#,
        r#"model_reasoning_effort="high""#,
        r#"sandbox_workspace_write.writable_roots=["C:\\a\u0020b\\.git"]"#,
        "Bash(git commit:*),Bash(npm test)",
        "Qu'est-ce que l’IA « fait » ?\nUne \"seconde\" ligne.",
        r"C:\Users\Jean Dupont\",
        r"C:\sans-espace\",
        r#"a\"b \\" c\\"#,
        "$env:PATH `n @x ; & | % > <",
        "-c.x",
        "1.0",
        "",
    ];

    /// What Windows PowerShell 5.1 hands to a program for the argument `quoted`: the
    /// literal read, then put on the command line, `"` and `\` left as they are, in `"…"`
    /// if a space comes after an even number of `"` (seen on a Windows runner: with
    /// `command="C:\Program Files\…"` it doesn't add them).
    fn through_powershell(quoted: &str) -> String {
        let Some(inner) = quoted.strip_prefix('\'').and_then(|q| q.strip_suffix('\'')) else {
            return quoted.to_string();
        };
        let mut value = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if "'\u{2018}\u{2019}\u{201a}\u{201b}".contains(c) {
                let next = chars.next().expect("a quote alone ends the literal");
                assert!("'\u{2018}\u{2019}\u{201a}\u{201b}".contains(next), "{quoted}");
                value.push(next);
            } else {
                value.push(c);
            }
        }
        let mut quotes = 0;
        let wrapped = value.chars().any(|c| {
            quotes += usize::from(c == '"');
            c.is_whitespace() && quotes % 2 == 0
        });
        match wrapped {
            true => format!("\"{value}\""),
            false => value,
        }
    }

    /// The one argument a Windows program reads from this piece of its command line (the
    /// rules of its C runtime).
    fn windows_argv(line: &str) -> String {
        let (mut arg, mut quoted, mut slashes) = (String::new(), false, 0);
        for c in line.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    arg.extend(std::iter::repeat_n('\\', slashes / 2));
                    if slashes % 2 == 1 {
                        arg.push('"');
                    } else {
                        quoted = !quoted;
                    }
                    slashes = 0;
                }
                c => {
                    assert!(quoted || !c.is_whitespace(), "split in two: {line}");
                    arg.extend(std::iter::repeat_n('\\', slashes));
                    slashes = 0;
                    arg.push(c);
                }
            }
        }
        arg.extend(std::iter::repeat_n('\\', slashes));
        assert!(!quoted, "never closed: {line}");
        arg
    }

    #[test]
    fn powershell_arguments_reach_the_program_unchanged() {
        for arg in HARD_ARGS {
            let quoted = powershell_arg(arg);
            assert_eq!(windows_argv(&through_powershell(&quoted)), *arg, "{quoted}");
        }
        // Written out, so the two readers above can't agree on a wrong form.
        assert_eq!(powershell_arg(r#"a="b""#), r#"'a=\"b\"'"#);
        assert_eq!(powershell_arg(r#"x\"y"#), r#"'x\\\"y'"#);
        assert_eq!(powershell_arg(r"C:\a b\"), r"'C:\a b\\'");
        assert_eq!(powershell_arg(r"C:\a\"), r"'C:\a\'");
        assert_eq!(powershell_arg("l'a"), "'l''a'");
        assert_eq!(powershell_arg(""), "'\"\"'");
        // A plain word is left alone; not one PowerShell would read otherwise.
        assert_eq!(powershell_arg("claude-opus-5-5"), "claude-opus-5-5");
        assert_eq!(powershell_arg("-x"), "'-x'");
        assert_eq!(powershell_arg("1kb"), "'1kb'");
    }

    /// The same with the real PowerShell, and Node as the program that says what it got.
    #[cfg(windows)]
    #[test]
    fn real_powershell_hands_the_arguments_unchanged() {
        if crate::proc::command("node").arg("--version").output().is_err() {
            return;
        }
        let args: Vec<String> = HARD_ARGS.iter().map(|a| powershell_arg(a)).collect();
        // In base64: the console's code page would spoil the accents of the output.
        let script = "Buffer.from(JSON.stringify(process.argv.slice(1))).toString('base64')";
        let cmd = format!("node -p {} -- {}", powershell_arg(script), args.join(" "));
        let out = crate::proc::command("powershell.exe")
            .args(["-NoProfile", "-Command", &cmd])
            .output()
            .unwrap();
        use base64::Engine;
        let said = String::from_utf8_lossy(&out.stdout);
        let json = base64::engine::general_purpose::STANDARD.decode(said.trim()).unwrap_or_else(
            |e| panic!("{e}: {said} {}", String::from_utf8_lossy(&out.stderr)),
        );
        let got: Vec<String> = serde_json::from_slice(&json).unwrap();
        assert_eq!(got, HARD_ARGS);
    }

    #[test]
    fn a_command_enters_its_folder_first() {
        assert_eq!(enter_folder("/a b", false), "cd '/a b' && ");
        assert_eq!(
            enter_folder(r"C:\l'app [1]", true),
            r"Set-Location -LiteralPath 'C:\l''app [1]' -ErrorAction Stop; "
        );
    }

    #[test]
    fn quoting_and_numbers() {
        assert_eq!(shell_quote("/a/b c/d'e"), "'/a/b c/d'\\''e'");
        assert_eq!(human_tokens(950), "950");
        assert_eq!(human_tokens(12_400), "12 k");
        assert_eq!(human_tokens(1_400_000), "1,4 M");
    }
}
