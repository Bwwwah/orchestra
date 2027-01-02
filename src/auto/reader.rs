//! Reading a session's files: when a turn is over, its last answer, what it used, what the AI
//! did. The format of each agent's files is here.

use super::*;
use std::io::{Read, Seek, SeekFrom};

/// The session files under `dir` (down to `depth` levels) changed since `since`, newest first.
pub(crate) fn session_files(dir: &Path, depth: usize, ext: &str, since: std::time::SystemTime) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, ext: &str, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                if depth > 1 {
                    walk(&p, depth - 1, ext, out);
                }
            } else if p.extension().is_some_and(|x| x == ext)
                && let Ok(m) = meta.modified()
            {
                out.push((m, p));
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, depth, ext, &mut found);
    found.retain(|(m, _)| *m >= since);
    found.sort_by_key(|(m, _)| std::cmp::Reverse(*m));
    found.into_iter().map(|(_, p)| p).collect()
}

/// The folder a Codex session works in, from its first record.
fn codex_cwd(path: &Path) -> Option<PathBuf> {
    use std::io::BufRead;
    let f = std::fs::File::open(path).ok()?;
    let mut line = String::new();
    std::io::BufReader::new(f.take(64 * 1024)).read_line(&mut line).ok()?;
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    (v["type"] == "session_meta").then(|| PathBuf::from(v["payload"]["cwd"].as_str().unwrap_or("")))
}

/// The text of a message whose content is a string or a list of parts with a `text`.
fn content_text(c: &Value) -> String {
    match c {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// What the session file says so far.
#[derive(Default)]
pub struct Reader {
    /// The configuration folder of the account the session runs on; None: the usual one.
    pub(super) home: Option<PathBuf>,
    pub(super) path: Option<PathBuf>,
    pub(super) offset: u64,
    /// The end of the last read that isn't a whole line yet (bytes: a character may be cut).
    pub(super) carry: Vec<u8>,
    pub(super) seen: HashSet<String>,
    /// Billed tokens (input, output, cache writes).
    pub tokens: u64,
    /// The last record is an answer that ended its turn.
    pub turn_over: bool,
    /// Text of the last answer.
    pub last_text: String,
    /// When Claude last answered (real clock, ms), as its session file dates it; its errors
    /// and its sub-agents' answers don't count. Claude Code only.
    pub answered_at: Option<u64>,
    /// When the file last grew.
    pub last_growth: Option<std::time::Instant>,
    pub records: usize,
    /// Claude Code answered with its own "usage limit reached" message: no more turn will
    /// go through before the quota resets. Its text, to read the reset time from.
    pub limit_hit: Option<String>,
    /// A headless agent's last turn is over (`Agent::headless`): its exit code (None while
    /// it runs, or unreadable).
    pub exit_code: Option<i32>,
    /// The stamp of that turn's end, so it is read once.
    pub(super) turn_stamp: u64,
    /// GitHub Copilot CLI's last message of the running turn, from its session's events: its
    /// answer, where its terminal's output also shows the commands it ran (`COPILOT_TURNS`).
    pub(super) copilot_answer: Option<String>,
    /// The model Vibe said it runs in place of the one set, as of its latest turn.
    pub model_swap: Option<crate::model::ModelSwap>,
    /// Vibe's log when last read (its size and date), and what it said then.
    pub(super) log_stamp: Option<(u64, Option<std::time::SystemTime>)>,
    pub(super) log_swap: Option<crate::model::ModelSwap>,
    /// Tokens of the session's earlier conversations (`new_conversation`): the agents that
    /// give a conversation's total add theirs to it.
    pub(super) tokens_before: u64,
    /// What the session would cost at API prices so far (micro-dollars), and the part that
    /// belongs to its earlier conversations.
    pub cost_micro: u64,
    pub(super) cost_before: u64,
    /// The earlier conversations of the session (their file, or for Vibe their folder):
    /// never read again.
    pub(super) old: Vec<PathBuf>,
    /// When the current conversation began (`new_conversation`): a file left still since
    /// then isn't its own, even when the new one isn't written yet.
    pub(super) conversation_since: Option<std::time::SystemTime>,
    /// Claude Code's calls to a Crafting App still without their result: call id, app.
    pub(super) craft_calls: std::collections::HashMap<String, &'static str>,
    /// The pictures the Crafting Apps sent back, not yet kept (`previews::save`). Claude
    /// Code only: the other AIs' session files aren't read for them.
    pub previews: Vec<crate::previews::Image>,
    /// What the AI did, each action with its risk, over the whole session. Read from the
    /// tool calls of Claude Code, Codex and Mistral Vibe's older sessions; Vibe 3's public
    /// state and Antigravity don't give theirs.
    pub risks: crate::risk::Log,
    /// The models that answered, as the session files name them, each with how much it
    /// wrote (output tokens, plus one per answer): Claude Code's answers, Codex's turns,
    /// Copilot's calls. Over the whole session.
    pub(super) served: std::collections::HashMap<String, u64>,
}

impl Reader {
    /// For a session on the account whose configuration folder is `home` (None: the usual one).
    pub fn on(home: Option<PathBuf>) -> Reader {
        Reader { home, ..Default::default() }
    }

    /// The model that did most of the session's work (`calib::StepResult::served`): a
    /// smaller one may answer a side task. Empty: the files named none.
    pub fn served(&self) -> String {
        self.served
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(m, _)| m.clone())
            .unwrap_or_default()
    }

    /// The file of the conversation being read, once found.
    pub fn file(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn note_served(&mut self, model: &str, output: u64) {
        let model = model.trim();
        if !model.is_empty() && model != "<synthetic>" {
            *self.served.entry(model.to_string()).or_default() += output + 1;
        }
    }

    /// The session goes on in a new conversation of the agent (short sessions: one per step
    /// done): its file is a new one, to be found again; the tokens already used still count.
    pub fn new_conversation(&mut self) {
        if let Some(p) = self.path.take() {
            self.old.push(conversation_root(&p));
        }
        self.tokens_before = self.tokens;
        self.cost_before = self.cost_micro;
        self.conversation_since = Some(std::time::SystemTime::now());
        self.offset = 0;
        self.carry.clear();
        self.turn_over = false;
        self.last_text.clear();
        self.records = 0;
        self.copilot_answer = None;
    }

    /// Read what was added; `since`: session files older than this are not ours.
    pub fn poll(&mut self, agent: Agent, cwd: &Path, since: std::time::SystemTime) {
        self.poll_files(agent, cwd, since);
        if agent.headless() {
            let home = agent.config_dir(cwd);
            self.headless_turn(&home.join("turn"));
            if agent == Agent::Vibe {
                self.read_model_swap(&home.join(VIBE_LOG));
            }
        }
    }

    /// `model_swap` from Vibe's log, emptied before each turn: said as soon as the turn
    /// starts; no longer true only once a whole turn went by without it.
    pub(super) fn read_model_swap(&mut self, log: &Path) {
        let stamp = std::fs::metadata(log).ok().map(|m| (m.len(), m.modified().ok()));
        if stamp != self.log_stamp {
            self.log_stamp = stamp;
            // Said when the run starts: its beginning is enough.
            let mut head = Vec::new();
            if let Ok(f) = std::fs::File::open(log) {
                let _ = f.take(512 * 1024).read_to_end(&mut head);
            }
            self.log_swap = vibe_model_swap(&String::from_utf8_lossy(&head));
        }
        if self.log_swap.is_some() || self.exit_code.is_some() {
            self.model_swap = self.log_swap.clone();
        }
    }

    /// A headless agent's turn (`VIBE_TURNS`): over once its exit code is written, its answer
    /// beside it. Its session file says what it used and whether its maker refused it, but
    /// not when the run ends (it may look idle between two steps) nor, for Vibe 3.1, the text
    /// of its answers (left out of its public state).
    fn headless_turn(&mut self, dir: &Path) {
        let exit = dir.join("exit");
        let Ok(code) = std::fs::read_to_string(&exit) else {
            self.turn_over = self.limit_hit.is_some();
            self.exit_code = None;
            self.turn_stamp = 0;
            return;
        };
        let stamp = std::fs::metadata(&exit)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        if stamp != self.turn_stamp {
            self.turn_stamp = stamp;
            self.last_growth = Some(std::time::Instant::now());
            self.exit_code = code.trim().parse().ok();
            let answer = std::fs::read_to_string(dir.join("answer.txt")).unwrap_or_default();
            self.last_text = match self.copilot_answer.take() {
                Some(t) => t.trim().to_string(),
                None => answer.trim().to_string(),
            };
            if self.exit_code != Some(0) && self.limit_hit.is_none() && is_limit_message(&answer) {
                self.limit_hit = Some(self.last_text.clone());
            }
        }
        self.turn_over = true;
    }

    fn poll_files(&mut self, agent: Agent, cwd: &Path, since: std::time::SystemTime) {
        if self.path.is_none() {
            let ext = if agent.appends() { "jsonl" } else { "json" };
            let since = self.conversation_since.map_or(since, |c| c.max(since));
            let dir = match &self.home {
                Some(home) => agent.session_dir_in(cwd, home),
                None => agent.session_dir(cwd),
            };
            let files = session_files(&dir, agent.session_depth(), ext, since)
                .into_iter()
                .filter(|p| !self.old.iter().any(|o| p.starts_with(o)))
                // Orchestra's own `claude -p` (commit message, small tasks…) run in the same
                // folder and write their conversation beside the session's: never ours.
                .filter(|p| agent != Agent::ClaudeCode || !claude_print_file(p));
            self.path = match agent {
                // One folder of sessions for every project: only one working in `cwd`.
                Agent::Codex => files.into_iter().find(|p| codex_cwd(p).as_deref() == Some(cwd)),
                // Vibe: the public state of a session (`vibe_state_file`), or the one document
                // of its older versions; never its other files (journal, chunks, meta…).
                Agent::Vibe => files.into_iter().find(|p| {
                    p.file_name().is_some_and(|n| {
                        n == VIBE_STATE || n.to_string_lossy().starts_with("session_")
                    })
                }),
                // Copilot: a session's event log, never its other files.
                Agent::Copilot => files
                    .into_iter()
                    .find(|p| p.file_name().is_some_and(|n| n == "events.jsonl")),
                _ => files.into_iter().next(),
            };
        }
        // Vibe writes each new state in a new generation folder: follow the newest.
        if agent == Agent::Vibe
            && let Some(p) = &self.path
            && p.file_name().is_some_and(|n| n == VIBE_STATE)
            && let Some(newest) = p.ancestors().nth(2).and_then(vibe_state_file)
        {
            self.path = Some(newest);
        }
        let Some(path) = self.path.clone() else { return };
        if !agent.appends() {
            self.poll_document(agent, &path, cwd);
            return;
        }
        let Ok(mut f) = std::fs::File::open(&path) else {
            return;
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            // Shorter than what was read: rewritten from scratch, read it again from the start
            // (records already counted are recognised by their ids).
            self.offset = 0;
            self.carry.clear();
        }
        if len == self.offset {
            return;
        }
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        // Only up to the length seen: what the AI writes meanwhile is read next time, not
        // twice. As bytes: a character cut at the end waits in `carry` for its other half.
        let mut buf = std::mem::take(&mut self.carry);
        if f.take(len - self.offset).read_to_end(&mut buf).is_err() {
            return;
        }
        self.offset = len;
        self.last_growth = Some(std::time::Instant::now());
        let cut = buf.iter().rposition(|b| *b == b'\n').map(|i| i + 1).unwrap_or(0);
        self.carry = buf.split_off(cut);
        let text = String::from_utf8_lossy(&buf);
        for l in text.split('\n').filter(|l| !l.trim().is_empty()) {
            let Ok(v) = serde_json::from_str::<Value>(l) else {
                continue;
            };
            self.records += 1;
            if agent == Agent::Codex {
                self.codex_record(&v, cwd);
                continue;
            }
            if agent == Agent::Copilot {
                self.copilot_record(&v, cwd);
                continue;
            }
            match v["type"].as_str() {
                Some("assistant") => {
                    let m = &v["message"];
                    let id = m["id"].as_str().unwrap_or("").to_string();
                    if !id.is_empty() && self.seen.insert(id) {
                        let u = &m["usage"];
                        let n = |k: &str| u[k].as_u64().unwrap_or(0);
                        self.note_served(m["model"].as_str().unwrap_or(""), n("output_tokens"));
                        self.cost_micro += crate::pricing::cost_micro(
                            m["model"].as_str().unwrap_or(""),
                            crate::pricing::Counts {
                                input: n("input_tokens"),
                                output: n("output_tokens"),
                                cache_write: n("cache_creation_input_tokens"),
                                cache_read: n("cache_read_input_tokens"),
                            },
                        );
                        self.tokens += [
                            "input_tokens",
                            "output_tokens",
                            "cache_creation_input_tokens",
                        ]
                        .iter()
                        .map(|k| u[k].as_u64().unwrap_or(0))
                        .sum::<u64>();
                    }
                    let text: String = m["content"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter(|c| c["type"] == "text")
                                .filter_map(|c| c["text"].as_str())
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_default();
                    for c in m["content"].as_array().into_iter().flatten() {
                        if c["type"] == "tool_use"
                            && let Some(id) = c["id"].as_str()
                            && let Some(name) = c["name"].as_str()
                        {
                            self.act(id, name, &c["input"], cwd);
                        }
                        if c["type"] == "tool_use"
                            && let Some(app) = c["name"].as_str().and_then(crate::previews::craft_app_of)
                            && let Some(id) = c["id"].as_str()
                            // Not again when the file is read again from the start.
                            && !self.seen.contains(&format!("preview:{id}"))
                        {
                            self.craft_calls.insert(id.to_string(), app);
                        }
                    }
                    // Claude Code writes its errors as answers of its own (not the model's).
                    let error = v["isApiErrorMessage"].as_bool() == Some(true)
                        || m["model"].as_str() == Some("<synthetic>");
                    let limit = error && is_limit_message(&text);
                    if !error && v["isSidechain"].as_bool() != Some(true) {
                        let at = v["timestamp"].as_str().and_then(crate::sessions::parse_iso_ms);
                        let at = at.unwrap_or_else(crate::model::wall_ms);
                        self.answered_at = self.answered_at.max(Some(at));
                    }
                    if limit {
                        self.limit_hit = Some(text.clone());
                    }
                    if !text.trim().is_empty() {
                        self.last_text = text;
                    }
                    self.turn_over = m["stop_reason"].as_str() == Some("end_turn") || limit;
                }
                Some("user") => {
                    // A tool result or a new message: the turn goes on.
                    self.turn_over = false;
                    for c in v["message"]["content"].as_array().into_iter().flatten() {
                        let Some(id) = c["tool_use_id"].as_str() else {
                            continue;
                        };
                        if c["is_error"].as_bool() == Some(true) {
                            self.risks.failed(id);
                        }
                        if let Some(app) = self.craft_calls.remove(id) {
                            self.seen.insert(format!("preview:{id}"));
                            self.previews.extend(
                                crate::previews::pngs_in(&c["content"])
                                    .into_iter()
                                    .map(|png| crate::previews::Image { app, png }),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Rate a tool call of the session, once: a file read again from the start, or a
    /// document rewritten after each message, shows it again. A call without an id can't be
    /// told apart from another: it counts each time it is read.
    fn act(&mut self, id: &str, tool: &str, input: &Value, cwd: &Path) {
        if id.is_empty() || self.seen.insert(format!("risk:{id}")) {
            self.risks.add(id, tool, input, cwd);
        }
    }

    /// A tool call of Codex or Mistral Vibe, its arguments given as JSON text.
    fn act_with_text(&mut self, id: &str, tool: &str, arguments: &Value, cwd: &Path) {
        let parsed = arguments.as_str().and_then(|a| serde_json::from_str::<Value>(a).ok());
        self.act(id, tool, parsed.as_ref().unwrap_or(arguments), cwd);
    }

    /// One event of a GitHub Copilot CLI session (`{"type", "id", "data": {…}}`): its answers
    /// and tool calls (`assistant.message`), the tokens of each call to the model
    /// (`session.usage_record`: input not read from the cache, and output) and the tool calls
    /// that failed or were refused (`tool.execution_complete`). The end of a turn is the end
    /// of its run (`headless_turn`).
    fn copilot_record(&mut self, v: &Value, cwd: &Path) {
        let d = &v["data"];
        match v["type"].as_str() {
            Some("assistant.message") => {
                if let Some(t) = d["content"].as_str()
                    && !t.trim().is_empty()
                {
                    self.last_text = t.to_string();
                    self.copilot_answer = Some(t.to_string());
                }
                for t in d["toolRequests"].as_array().into_iter().flatten() {
                    let id = t["toolCallId"].as_str().unwrap_or("");
                    if let Some(name) = t["name"].as_str() {
                        self.act_with_text(id, name, &t["arguments"], cwd);
                    }
                }
            }
            Some("session.usage_record") => {
                let id = v["id"].as_str().unwrap_or("").to_string();
                if !id.is_empty() && self.seen.insert(id) {
                    let u = &d["usage"];
                    let n = |k: &str| u[k].as_u64().unwrap_or(0);
                    self.note_served(u["model"].as_str().unwrap_or(""), n("outputTokens"));
                    self.tokens +=
                        n("inputTokens").saturating_sub(n("cacheReadTokens")) + n("outputTokens");
                    self.cost_micro += crate::pricing::cost_micro(
                        u["model"].as_str().unwrap_or(""),
                        crate::pricing::Counts {
                            input: n("inputTokens")
                                .saturating_sub(n("cacheReadTokens") + n("cacheWriteTokens")),
                            output: n("outputTokens"),
                            cache_write: n("cacheWriteTokens"),
                            cache_read: n("cacheReadTokens"),
                        },
                    );
                }
            }
            Some("tool.execution_complete") if d["success"].as_bool() == Some(false) => {
                if let Some(id) = d["toolCallId"].as_str() {
                    self.risks.failed(id);
                }
            }
            _ => {}
        }
    }

    /// One record of a Codex session (`{"type": …, "payload": {…}}`).
    fn codex_record(&mut self, v: &Value, cwd: &Path) {
        let p = &v["payload"];
        if v["type"] == "response_item" {
            let id = p["call_id"].as_str().unwrap_or("");
            let name = p["name"].as_str().unwrap_or("");
            match p["type"].as_str() {
                Some("function_call") if !name.is_empty() => {
                    self.act_with_text(id, name, &p["arguments"], cwd)
                }
                Some("custom_tool_call") if !name.is_empty() => self.act(id, name, &p["input"], cwd),
                Some("local_shell_call") => self.act(id, "local_shell", &p["action"], cwd),
                Some("web_search_call") => {
                    self.act(p["id"].as_str().unwrap_or(""), "web_search", &p["action"], cwd)
                }
                _ => {}
            }
        }
        if v["type"] == "turn_context" {
            // Each turn names its model; its tokens aren't told apart by model.
            self.note_served(p["model"].as_str().unwrap_or(""), 0);
        }
        match (v["type"].as_str(), p["type"].as_str()) {
            (Some("event_msg"), Some("token_count")) => {
                // Totals of the session so far; cached input is not billed in full.
                let u = &p["info"]["total_token_usage"];
                let n = |k: &str| u[k].as_u64().unwrap_or(0);
                let total = n("input_tokens").saturating_sub(n("cached_input_tokens")) + n("output_tokens");
                self.tokens = self.tokens.max(self.tokens_before + total);
                // Codex doesn't name its model here: priced as an intermediate one.
                let cost = crate::pricing::cost_micro(
                    "",
                    crate::pricing::Counts {
                        input: n("input_tokens").saturating_sub(n("cached_input_tokens")),
                        output: n("output_tokens"),
                        cache_write: 0,
                        cache_read: n("cached_input_tokens"),
                    },
                );
                self.cost_micro = self.cost_micro.max(self.cost_before + cost);
            }
            (Some("event_msg"), Some("agent_message")) => {
                let text = p["message"].as_str().unwrap_or("");
                if !text.trim().is_empty() {
                    self.last_text = text.to_string();
                }
            }
            (Some("event_msg"), Some("task_complete")) => {
                if let Some(text) = p["last_agent_message"].as_str().filter(|t| !t.trim().is_empty()) {
                    self.last_text = text.to_string();
                }
                self.turn_over = true;
            }
            (Some("event_msg"), Some("error")) => {
                let text = p["message"].as_str().unwrap_or("").to_string();
                if is_limit_message(&text) {
                    self.limit_hit = Some(text);
                    self.turn_over = true;
                }
            }
            (Some("event_msg"), Some("task_started" | "user_message")) => self.turn_over = false,
            // An answer of the model: the end of the turn unless a tool call follows.
            (Some("response_item"), Some("message")) if p["role"] == "assistant" => {
                let text = content_text(&p["content"]);
                if !text.trim().is_empty() {
                    self.last_text = text;
                }
                self.turn_over = true;
            }
            (Some("response_item"), Some("function_call" | "function_call_output" | "custom_tool_call" | "local_shell_call")) => {
                self.turn_over = false
            }
            _ => {}
        }
    }

    /// A session written as one JSON document, rewritten after each message (Vibe):
    /// read again whole whenever it changes.
    fn poll_document(&mut self, agent: Agent, path: &Path, cwd: &Path) {
        let Ok(meta) = std::fs::metadata(path) else { return };
        let stamp = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64 ^ meta.len().rotate_left(40))
            .unwrap_or(meta.len());
        if stamp == self.offset {
            return;
        }
        let Ok(text) = std::fs::read_to_string(path) else { return };
        // Caught while being rewritten: read it at the next poll.
        let Ok(v) = serde_json::from_str::<Value>(&text) else { return };
        // Vibe 3.1 wraps its public state: `{projection_state_version, snapshot: {format, …}}`.
        let v = if v["snapshot"].is_object() { v["snapshot"].clone() } else { v };
        self.offset = stamp;
        self.last_growth = Some(std::time::Instant::now());
        let empty = Vec::new();
        let messages = v["messages"].as_array().unwrap_or(&empty);
        self.records = messages.len();
        self.turn_over = false;
        match agent {
            Agent::Vibe if v["format"].as_str().is_some_and(|f| f.starts_with("harness.public-session-state/")) => {
                self.vibe_state(&v);
            }
            Agent::Vibe => {
                // Messages {role: user|assistant|tool, content, tool_calls}; totals in metadata.
                for m in messages {
                    match m["role"].as_str() {
                        Some("assistant") => {
                            let text = content_text(&m["content"]);
                            let calls = m["tool_calls"].as_array().is_some_and(|a| !a.is_empty());
                            for c in m["tool_calls"].as_array().into_iter().flatten() {
                                let f = &c["function"];
                                if let Some(name) = f["name"].as_str() {
                                    let id = c["id"].as_str().unwrap_or("");
                                    self.act_with_text(id, name, &f["arguments"], cwd);
                                }
                            }
                            if !text.trim().is_empty() {
                                self.last_text = text.clone();
                            }
                            self.turn_over = !calls && !text.trim().is_empty();
                        }
                        Some("user" | "tool") => self.turn_over = false,
                        _ => {}
                    }
                }
                let s = &v["metadata"]["stats"];
                let n = |k: &str| s[k].as_u64().unwrap_or(0);
                self.tokens = self
                    .tokens
                    .max(self.tokens_before + n("session_prompt_tokens") + n("session_completion_tokens"));
            }
            // Antigravity's session format is not known yet (nothing to read).
            Agent::ClaudeCode
            | Agent::Codex
            | Agent::Antigravity
            | Agent::Copilot
            | Agent::OpenCode
            | Agent::Kimi
            | Agent::Qwen
            | Agent::Kiro => {}
        }
    }

    /// Mistral Vibe's public state of a session (`harness.public-session-state/v1`, as its
    /// `session_protocol.py` defines it): `session.status.type` (idle, running, blocked,
    /// failed), `session.tokenUsage`, `latestTurn` (completed, failed with its `error`,
    /// interrupted, in_progress) and `history.entries`, oldest first, whose answers are
    /// `{type: "message", role: "assistant", content: [{type: "text", text}]}`.
    pub(super) fn vibe_state(&mut self, v: &Value) {
        let empty = Vec::new();
        let entries = v["history"]["entries"].as_array().unwrap_or(&empty);
        self.records = entries.len();
        for e in entries {
            if e["type"] == "message"
                && e["role"] == "assistant"
                && e["outcome"]["type"] != "discarded"
            {
                let text = content_text(&e["content"]);
                if !text.trim().is_empty() {
                    self.last_text = text;
                }
            }
        }
        let u = &v["session"]["tokenUsage"];
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        self.tokens = self
            .tokens
            .max(self.tokens_before + n("inputTokens").saturating_sub(n("cachedInputTokens")) + n("outputTokens"));
        let turn = &v["latestTurn"];
        if turn["status"] == "failed" {
            let error = &turn["error"];
            let text = error["message"].as_str().unwrap_or("").to_string();
            let code = error["code"].as_str().unwrap_or("").to_lowercase();
            // Mistral refuses past the plan's budget or rate: no more turn goes through.
            if is_limit_message(&text)
                || ["billing_denied", "rate_limited", "usage_limited", "budget"].iter().any(|c| code.contains(c))
            {
                self.limit_hit = Some(if text.is_empty() { code } else { text });
            }
        }
        let idle = matches!(v["session"]["status"]["type"].as_str(), Some("idle" | "failed"));
        let ended = matches!(turn["status"].as_str(), Some("completed" | "failed" | "interrupted"));
        self.turn_over = (idle && ended) || self.limit_hit.is_some();
    }
}

/// The file of Mistral Vibe's public state of a session, in each generation folder:
/// `logs/session/unified/<session>/generations/<n>/projection-state.json`.
pub(super) const VIBE_STATE: &str = "projection-state.json";

/// What holds one conversation of an agent: its file, or for Mistral Vibe's public state
/// (`unified/<session>/generations/<n>/projection-state.json`) the session's folder.
/// A Claude Code conversation written by `claude -p` (its records say `"entrypoint":"sdk-cli"`),
/// not by the terminal the session drives (`"cli"`).
fn claude_print_file(path: &Path) -> bool {
    use std::io::BufRead;
    let Ok(f) = std::fs::File::open(path) else {
        return false;
    };
    std::io::BufReader::new(f.take(256 * 1024))
        .lines()
        .map_while(Result::ok)
        .take(40)
        .filter_map(|l| serde_json::from_str::<Value>(&l).ok())
        .find_map(|v| v["entrypoint"].as_str().map(|e| e.starts_with("sdk")))
        .unwrap_or(false)
}

fn conversation_root(path: &Path) -> PathBuf {
    if path.file_name().is_some_and(|n| n == VIBE_STATE)
        && let Some(root) = path.ancestors().nth(3)
    {
        return root.to_path_buf();
    }
    path.to_path_buf()
}

/// The newest state file under a session's `generations` folder.
fn vibe_state_file(generations: &Path) -> Option<PathBuf> {
    session_files(generations, 2, "json", std::time::UNIX_EPOCH)
        .into_iter()
        .find(|p| p.file_name().is_some_and(|n| n == VIBE_STATE))
}
