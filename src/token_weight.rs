//! How much of a session's tokens comes from what its tools answered: files read, Orchestra's
//! MCP tools, the other MCP tools, commands. Only built for the tests: a measure to decide with,
//! which the app doesn't show. To run it on this computer's own sessions (nothing is written,
//! only totals are printed):
//!
//! `cargo test -- --ignored --nocapture weight_of_the_real_sessions`
//!
//! An answer stays in the conversation, so it counts once for every later request, until the
//! conversation is compacted (as `rtk_stats::repeated_savings` does). The logs don't say how
//! many tokens an answer took, only how many a whole request did: the characters are turned
//! into tokens with the ratio seen between two requests that only one kind of answer separates.

use crate::pricing::{Counts, cost_micro};
use crate::sessions::Tool;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    /// A file read by the AI's own tool, that it never changes in the session.
    Read,
    /// The same, for a file it does change: it needs the exact text.
    ReadThenEdited,
    /// A file shown by a command (`cat`, `sed -n`…).
    ReadByCommand,
    Command,
    /// Orchestra's `get_project_state`, apart from its other tools.
    ProjectState,
    Orchestra,
    OtherMcp,
    Image,
    Other,
}

/// What a tool answered.
#[derive(Clone, Debug)]
struct Answer {
    source: Source,
    chars: u64,
    /// The characters left without colours, repeated lines and the spaces of JSON.
    light: u64,
    /// The same, with the middle cut out above `CUT`.
    cut: u64,
}

/// Longest answer kept whole by the cut, in characters.
const CUT: u64 = 12_000;

/// One call of the model: the tokens it was sent, and what the tools answered after it.
#[derive(Clone, Debug, Default)]
struct Request {
    id: String,
    model: String,
    sent: Counts,
    answers: Vec<Answer>,
    /// Something else than answers was added after it (a message, a reminder).
    mixed: bool,
    /// The conversation was compacted after it.
    compacted: bool,
}

impl Request {
    fn context(&self) -> u64 {
        self.sent.input + self.sent.cache_write + self.sent.cache_read
    }
}

fn str_of<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}

fn num_of(v: &Value, path: &str) -> u64 {
    v.pointer(path).and_then(Value::as_u64).unwrap_or(0)
}

/// Whether a command (or the program Codex runs) shows a file.
fn shows_a_file(command: &str) -> bool {
    ["cat ", "sed -n", "head ", "tail ", "nl -", "less "]
        .iter()
        .any(|c| command.starts_with(c) || command.contains(&format!("\"{c}")) || command.contains(&format!("&& {c}")))
}

/// The text without colour codes, lines repeated in a row, and spaces around JSON.
fn lightened(text: &str) -> u64 {
    if text.trim_start().starts_with(['{', '['])
        && let Ok(v) = serde_json::from_str::<Value>(text)
    {
        return v.to_string().chars().count() as u64;
    }
    let mut n = 0;
    let mut last = None;
    for line in text.lines() {
        if last == Some(line) {
            continue;
        }
        last = Some(line);
        let mut in_code = false;
        for c in line.trim_end().chars() {
            match (in_code, c) {
                (false, '\u{1b}') => in_code = true,
                (true, c) if c.is_ascii_alphabetic() => in_code = false,
                (true, _) => {}
                (false, _) => n += 1,
            }
        }
        n += 1;
    }
    n.min(text.chars().count() as u64)
}

/// The answers held by a tool's `content` or `output`: its text, and each of its images.
fn answers(source: Source, content: &Value) -> Vec<Answer> {
    let parts = match content {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) => a.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect(),
        _ => vec![],
    };
    let mut out = vec![];
    let chars = parts.iter().map(|t| t.chars().count() as u64).sum::<u64>();
    if chars > 0 {
        let light = parts.iter().map(|t| lightened(t)).sum::<u64>();
        out.push(Answer { source, chars, light, cut: light.min(CUT) });
    }
    let images = content.as_array().into_iter().flatten().filter(|p| str_of(p, "/type").contains("image"));
    out.extend(images.map(|_| Answer { source: Source::Image, chars: 1, light: 1, cut: 1 }));
    out
}

/// The requests of a Claude Code or Codex session, in order.
fn requests(tool: Tool, log: &[u8]) -> Vec<Request> {
    let lines = || log.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice::<Value>(l).ok());
    match tool {
        Tool::ClaudeCode => claude_requests(lines()),
        Tool::Codex => codex_requests(lines()),
        _ => vec![],
    }
}

fn claude_requests(lines: impl Iterator<Item = Value>) -> Vec<Request> {
    let mut out: Vec<Request> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    // What each call asked for, and the file it read; the files changed in the session.
    let mut calls: HashMap<String, (Source, String)> = HashMap::new();
    let mut edited: HashSet<String> = HashSet::new();
    let mut read: Vec<(usize, usize, String)> = vec![];
    for v in lines {
        match str_of(&v, "/type") {
            "assistant" => {
                let id = str_of(&v, "/message/id").to_string();
                let model = str_of(&v, "/message/model");
                if model.starts_with('<') {
                    continue;
                }
                // A message is written once per block, its last line with the final counts.
                let i = *at.entry(id.clone()).or_insert_with(|| {
                    out.push(Request { id, model: model.to_string(), ..Default::default() });
                    out.len() - 1
                });
                let u = |k: &str| num_of(&v, &format!("/message/usage/{k}"));
                out[i].sent = Counts {
                    input: u("input_tokens"),
                    output: u("output_tokens"),
                    cache_write: u("cache_creation_input_tokens"),
                    cache_read: u("cache_read_input_tokens"),
                };
                for p in v.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
                    if str_of(p, "/type") != "tool_use" {
                        continue;
                    }
                    let file = str_of(p, "/input/file_path").to_string();
                    let source = match str_of(p, "/name") {
                        "Read" => Source::Read,
                        "Edit" | "Write" => {
                            edited.insert(file.clone());
                            Source::Other
                        }
                        "Bash" if shows_a_file(str_of(p, "/input/command")) => Source::ReadByCommand,
                        "Bash" => Source::Command,
                        "mcp__orchestra__get_project_state" => Source::ProjectState,
                        n if n.starts_with("mcp__orchestra__") => Source::Orchestra,
                        n if n.starts_with("mcp__") => Source::OtherMcp,
                        _ => Source::Other,
                    };
                    calls.insert(str_of(p, "/id").to_string(), (source, file));
                }
            }
            "user" => {
                let n = out.len();
                let Some(r) = out.last_mut() else { continue };
                if v.get("isCompactSummary").is_some() {
                    r.compacted = true;
                }
                let Some(parts) = v.pointer("/message/content").and_then(Value::as_array) else {
                    r.mixed = true;
                    continue;
                };
                for p in parts {
                    if str_of(p, "/type") != "tool_result" {
                        r.mixed = true;
                        continue;
                    }
                    let (source, file) =
                        calls.get(str_of(p, "/tool_use_id")).cloned().unwrap_or((Source::Other, String::new()));
                    if source == Source::Read {
                        read.push((n - 1, r.answers.len(), file));
                    }
                    r.answers.extend(answers(source, &p["content"]));
                }
            }
            "attachment" => {
                if let Some(r) = out.last_mut() {
                    r.mixed = true;
                }
            }
            "system" if str_of(&v, "/subtype") == "compact_boundary" => {
                if let Some(r) = out.last_mut() {
                    r.compacted = true;
                }
            }
            _ => {}
        }
    }
    for (i, j, file) in read {
        if edited.contains(&file)
            && let Some(a) = out[i].answers.get_mut(j).filter(|a| a.source == Source::Read)
        {
            a.source = Source::ReadThenEdited;
        }
    }
    out
}

fn codex_requests(lines: impl Iterator<Item = Value>) -> Vec<Request> {
    let mut out: Vec<Request> = vec![];
    let mut model = String::new();
    let mut calls: HashMap<String, Source> = HashMap::new();
    // Codex writes a request's counts after its calls and their answers.
    let mut next = Request::default();
    let mut total = 0;
    for v in lines {
        let p = &v["payload"];
        match (str_of(&v, "/type"), str_of(p, "/type")) {
            ("turn_context", _) => model = str_of(p, "/model").to_string(),
            ("compacted", _) => next.compacted = true,
            ("response_item", "message") => next.mixed = true,
            ("response_item", "function_call" | "custom_tool_call") => {
                let name = str_of(p, "/name");
                let asked = [name, str_of(p, "/namespace"), str_of(p, "/arguments"), str_of(p, "/input")].join(" ");
                let source = if asked.contains("mcp__orchestra") {
                    Source::Orchestra
                } else if asked.contains("mcp__") {
                    Source::OtherMcp
                } else if ["cat ", "sed -n", "head ", "tail ", "nl -"].iter().any(|c| asked.contains(c)) {
                    Source::ReadByCommand
                } else if asked.contains("exec_command") || asked.contains("shell") {
                    Source::Command
                } else {
                    Source::Other
                };
                calls.insert(str_of(p, "/call_id").to_string(), source);
            }
            ("response_item", "function_call_output" | "custom_tool_call_output") => {
                let source = calls.get(str_of(p, "/call_id")).copied().unwrap_or(Source::Other);
                next.answers.extend(answers(source, &p["output"]));
            }
            ("event_msg", "token_count") => {
                // The same counts can be written twice.
                let now = num_of(p, "/info/total_token_usage/total_tokens");
                if now <= total {
                    continue;
                }
                total = now;
                let u = |k: &str| num_of(p, &format!("/info/last_token_usage/{k}"));
                let (cached, written) = (u("cached_input_tokens"), u("cache_write_input_tokens"));
                next.sent = Counts {
                    input: u("input_tokens").saturating_sub(cached + written),
                    output: u("output_tokens"),
                    cache_write: written,
                    cache_read: cached,
                };
                next.model = model.clone();
                next.id = format!("{}{}", str_of(&v, "/timestamp"), now);
                out.push(std::mem::take(&mut next));
            }
            _ => {}
        }
    }
    out
}

/// Characters and tokens seen for each source, to know how many characters make a token.
type Ratios = BTreeMap<Source, (u64, u64)>;

fn add_ratios(requests: &[Request], ratios: &mut Ratios) {
    for w in requests.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let Some(first) = a.answers.first().map(|x| x.source) else { continue };
        let added = b.context().saturating_sub(a.context() + a.sent.output);
        let chars: u64 = a.answers.iter().map(|x| x.chars).sum();
        // Short answers are lost in what surrounds them.
        let enough = if first == Source::Image { chars > 0 } else { chars > 2000 };
        if a.mixed || a.compacted || added == 0 || !enough || a.answers.iter().any(|x| x.source != first) {
            continue;
        }
        let r = ratios.entry(first).or_default();
        r.0 += chars;
        r.1 += added;
    }
}

/// Tokens counted at every request, and what they would cost at API prices (micro-dollars).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Weight {
    once: f64,
    tokens: f64,
    cost: f64,
    /// Of `tokens` and `cost`, what the light version saves, then the cut one.
    light: (f64, f64),
    cut: (f64, f64),
}

#[derive(Clone, Debug, Default)]
struct Session {
    total: Weight,
    by: BTreeMap<Source, Weight>,
}

fn weigh(requests: &[Request], tokens_per_char: &dyn Fn(Source) -> f64) -> Session {
    let mut s = Session::default();
    // The answers in the conversation, with where each one starts in the context.
    let mut live: Vec<(f64, &Answer)> = vec![];
    let mut before = 0;
    for r in requests {
        // Shrunk without a word in the log: compacted too.
        if (r.context() as f64) < before as f64 * 0.7 {
            live.clear();
        }
        before = r.context();
        s.total.tokens += (r.context() + r.sent.output) as f64;
        s.total.cost += cost_micro(&r.model, r.sent) as f64;
        let price = |c: Counts| cost_micro(&r.model, c) as f64 / 1e6;
        let million = Counts { input: 0, output: 0, cache_write: 0, cache_read: 0 };
        let read = price(Counts { cache_read: 1_000_000, ..million });
        let written = if r.sent.cache_write > 0 {
            price(Counts { cache_write: 1_000_000, ..million })
        } else {
            price(Counts { input: 1_000_000, ..million })
        };
        for (start, a) in &live {
            let per_char = tokens_per_char(a.source);
            let tokens = a.chars as f64 * per_char;
            // What the cache held is a prefix of the context.
            let each = if *start < r.sent.cache_read as f64 { read } else { written };
            let light = (a.chars - a.light) as f64 * per_char;
            let cut = (a.chars - a.cut) as f64 * per_char;
            let w = s.by.entry(a.source).or_default();
            w.tokens += tokens;
            w.cost += tokens * each;
            w.light = (w.light.0 + light, w.light.1 + light * each);
            w.cut = (w.cut.0 + cut, w.cut.1 + cut * each);
        }
        if r.compacted {
            live.clear();
            before = 0;
        }
        let mut start = (r.context() + r.sent.output) as f64;
        for a in &r.answers {
            live.push((start, a));
            let tokens = a.chars as f64 * tokens_per_char(a.source);
            s.by.entry(a.source).or_default().once += tokens;
            start += tokens;
        }
    }
    s
}

/// `read` run on every file, on half of the cores: the computer stays usable.
fn on_every_file<T: Send>(files: &[(Tool, PathBuf)], read: impl Fn(Tool, &Path) -> T + Sync) -> Vec<T> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    std::thread::scope(|s| {
        let worker = || {
            let mut out = vec![];
            while let Some((tool, path)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                out.push(read(*tool, path));
            }
            out
        };
        let workers: Vec<_> = (0..threads).map(|_| s.spawn(worker)).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    })
}

fn print_group(name: &str, sessions: &[&Session]) {
    let mut total = Weight::default();
    let mut by: BTreeMap<Source, Weight> = BTreeMap::new();
    for s in sessions {
        total.tokens += s.total.tokens;
        total.cost += s.total.cost;
        for (k, w) in &s.by {
            let t = by.entry(*k).or_default();
            t.once += w.once;
            t.tokens += w.tokens;
            t.cost += w.cost;
            t.light = (t.light.0 + w.light.0, t.light.1 + w.light.1);
            t.cut = (t.cut.0 + w.cut.0, t.cut.1 + w.cut.1);
        }
    }
    println!(
        "\n== {name}: {} sessions, {:.0} M tokens, {:.0} $ at API prices",
        sessions.len(),
        total.tokens / 1e6,
        total.cost / 1e6
    );
    println!("source            once(k)  %tokens  median%   %cost | light: %tok %cost | cut: %tok %cost");
    for (k, w) in &by {
        let mut shares: Vec<f64> = sessions
            .iter()
            .filter(|s| s.total.tokens > 0.0)
            .map(|s| 100.0 * s.by.get(k).map_or(0.0, |w| w.tokens) / s.total.tokens)
            .collect();
        shares.sort_by(f64::total_cmp);
        let (t, c) = (total.tokens / 100.0, total.cost / 100.0);
        println!(
            "{:<16} {:>8.0} {:>8.2} {:>8.2} {:>7.2} | {:>10.2} {:>5.2} | {:>9.2} {:>5.2}",
            format!("{k:?}"),
            w.once / 1e3,
            w.tokens / t,
            shares.get(shares.len() / 2).copied().unwrap_or(0.0),
            w.cost / c,
            w.light.0 / t,
            w.light.1 / c,
            w.cut.0 / t,
            w.cut.1 / c,
        );
    }
}

#[test]
#[ignore = "reads this computer's own session files"]
fn weight_of_the_real_sessions() {
    let recent = std::time::SystemTime::now() - std::time::Duration::from_secs(14 * 24 * 3600);
    let mut files = vec![];
    let mut new = HashSet::new();
    for (tool, root) in crate::sessions::default_roots() {
        for (path, _, changed) in crate::sessions::list_session_files(tool, &root) {
            if changed > recent {
                new.insert(path.clone());
            }
            files.push((tool, path));
        }
    }
    let read = on_every_file(&files, |tool, path| {
        let log = std::fs::read(path).unwrap_or_default();
        // The working folder is in the first lines of a Codex log, and names Claude Code's folder.
        let head = String::from_utf8_lossy(&log[..log.len().min(4000)]).to_string();
        let own = path.to_string_lossy().contains("-worktrees-")
            || (tool == Tool::Codex && head.contains("orchestra/worktrees/"));
        (tool, path.to_path_buf(), own, requests(tool, &log))
    });
    let mut seen = HashSet::new();
    let mut twice = 0;
    let mut ratios: HashMap<Tool, Ratios> = HashMap::new();
    for (tool, _, _, requests) in &read {
        twice += requests.iter().filter(|r| !seen.insert(r.id.clone())).count();
        add_ratios(requests, ratios.entry(*tool).or_default());
    }
    println!("{} requests, {twice} written in two files", seen.len());
    for (tool, r) in &ratios {
        for (k, (chars, tokens)) in r {
            println!("{tool:?} {k:?}: {:.2} characters per token ({tokens} tokens seen)", *chars as f64 / *tokens as f64);
        }
    }
    let weighed: Vec<_> = read
        .iter()
        .filter(|(.., r)| !r.is_empty())
        .map(|(tool, path, own, requests)| {
            let r = &ratios[tool];
            let all = r.iter().filter(|(k, _)| **k != Source::Image).fold((0, 0), |a, (_, b)| (a.0 + b.0, a.1 + b.1));
            let per_char = |k: Source| match r.get(&k).filter(|x| x.1 > 20_000) {
                Some((chars, tokens)) => *tokens as f64 / *chars as f64,
                None if k == Source::Image => 1500.0,
                None if all.0 > 0 => all.1 as f64 / all.0 as f64,
                None => 0.25,
            };
            (*tool, new.contains(path), *own, weigh(requests, &per_char))
        })
        .collect();
    for tool in [Tool::ClaudeCode, Tool::Codex] {
        for own in [true, false] {
            for only_new in [false, true] {
                let group: Vec<&Session> = weighed
                    .iter()
                    .filter(|(t, new, o, _)| *t == tool && *o == own && (*new || !only_new))
                    .map(|x| &x.3)
                    .collect();
                let who = if own { "autonomous" } else { "other" };
                let when = if only_new { "14 days" } else { "all" };
                print_group(&format!("{tool:?}, {who}, {when}"), &group);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn log(lines: &[Value]) -> Vec<u8> {
        lines.iter().map(|l| format!("{l}\n")).collect::<String>().into_bytes()
    }

    fn called(id: &str, context: u64, tool: &str, input: Value) -> Value {
        json!({"type": "assistant", "message": {"id": id, "model": "claude-opus-5-6",
            "usage": {"cache_read_input_tokens": context, "output_tokens": 10},
            "content": [{"type": "tool_use", "id": format!("call-{id}"), "name": tool, "input": input}]}})
    }

    fn answered(id: &str, text: &str) -> Value {
        json!({"type": "user", "message": {"content": [
            {"type": "tool_result", "tool_use_id": format!("call-{id}"), "content": text}]}})
    }

    #[test]
    fn an_answer_counts_for_every_later_request_until_the_compaction() {
        let text = "é".repeat(100);
        let log = log(&[
            called("1", 1000, "Read", json!({"file_path": "/a"})),
            // The same message, written again for its second block.
            called("1", 1000, "Read", json!({"file_path": "/a"})),
            answered("1", &text),
            called("2", 1110, "mcp__orchestra__read_page", json!({})),
            answered("2", &text),
            called("3", 1220, "Bash", json!({"command": "ls"})),
            json!({"type": "system", "subtype": "compact_boundary"}),
            called("4", 1100, "Bash", json!({"command": "cat a"})),
        ]);
        let r = requests(Tool::ClaudeCode, &log);
        assert_eq!(r.len(), 4);
        let s = weigh(&r, &|_| 1.0);
        assert_eq!(s.by[&Source::Read].tokens, 200.0);
        assert_eq!(s.by[&Source::Read].once, 100.0);
        assert_eq!(s.by[&Source::Orchestra].tokens, 100.0);
        assert_eq!(s.total.tokens, (1000 + 1110 + 1220 + 1100 + 4 * 10) as f64);
        let mut ratios = Ratios::new();
        add_ratios(&r, &mut ratios);
        assert!(ratios.is_empty(), "too short to tell");
    }

    #[test]
    fn a_file_changed_later_is_set_apart_and_images_too() {
        let log = log(&[
            called("1", 1000, "Read", json!({"file_path": "/a"})),
            answered("1", "text"),
            called("2", 1000, "Read", json!({"file_path": "/b"})),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "call-2",
                "content": [{"type": "image", "source": {}}]}]}}),
            called("3", 1000, "Edit", json!({"file_path": "/a"})),
        ]);
        let sources: Vec<Source> =
            requests(Tool::ClaudeCode, &log).iter().flat_map(|r| &r.answers).map(|a| a.source).collect();
        assert_eq!(sources, [Source::ReadThenEdited, Source::Image]);
    }

    #[test]
    fn a_codex_answer_belongs_to_the_request_written_after_it() {
        let count = |total: u64, input: u64| {
            json!({"timestamp": "t", "type": "event_msg", "payload": {"type": "token_count", "info": {
                "total_token_usage": {"total_tokens": total},
                "last_token_usage": {"input_tokens": input, "cached_input_tokens": 50, "output_tokens": 5}}}})
        };
        let item = |payload: Value| json!({"type": "response_item", "payload": payload});
        let log = log(&[
            item(json!({"type": "custom_tool_call", "name": "exec", "call_id": "c",
                "input": "await tools.exec_command({cmd: \"sed -n 1,9p a\"})"})),
            item(json!({"type": "custom_tool_call_output", "call_id": "c",
                "output": [{"type": "input_text", "text": "0123456789"}]})),
            count(105, 100),
            count(105, 100),
            count(230, 120),
        ]);
        let r = requests(Tool::Codex, &log);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].context(), r[0].sent.cache_read), (100, 50));
        assert_eq!(weigh(&r, &|_| 1.0).by[&Source::ReadByCommand].tokens, 10.0);
    }

    #[test]
    fn what_can_be_shortened() {
        assert_eq!(lightened("\u{1b}[31mrouge\u{1b}[0m\nmême\nmême\nmême"), 6 + 5);
        assert_eq!(lightened("{\n  \"a\": 1\n}"), 7);
        assert_eq!(lightened("abc"), 3);
    }
}
