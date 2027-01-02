//! What an AI really opened to answer a question: taken from the calls its program reports as
//! it works (`claude --output-format stream-json`, `codex exec --json`) and that succeeded,
//! never from what the AI says of them.

use crate::mcp::SEARCH_HISTORY;
use crate::project_history::{self, Kind as Past};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// The most kept for one answer, and the most characters of each.
const KEPT: usize = 200;
const WHAT_MAX: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    File,
    Decision,
    Lesson,
    Report,
    Task,
    /// A web page.
    Page,
    /// A search among the project's files, or in its history.
    Search,
    WebSearch,
    Command,
    /// One this version doesn't know.
    #[default]
    Other,
}

/// One thing opened or done: a file by its path in the project, a decision by how it begins,
/// a page by its address, a search by its words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Read {
    #[serde(deserialize_with = "crate::lenient::or_default")]
    pub kind: Kind,
    pub what: String,
}

/// The reads of a run, each once.
struct Found<'a> {
    dir: &'a Path,
    images: &'a [String],
    reads: Vec<Read>,
}

impl Found<'_> {
    fn add(&mut self, kind: Kind, what: &str) {
        let what: String = what.trim().chars().take(WHAT_MAX).collect();
        let read = Read { kind, what };
        if !read.what.is_empty() && self.reads.len() < KEPT && !self.reads.contains(&read) {
            self.reads.push(read);
        }
    }

    /// A file by its path in the project; not the pictures joined to the question.
    fn file(&mut self, path: &str) {
        if self.images.iter().any(|i| i == path) {
            return;
        }
        let inside = Path::new(path).strip_prefix(self.dir);
        let shown = inside.map_or_else(|_| path.to_string(), |p| p.display().to_string());
        self.add(Kind::File, &shown);
    }

    /// A call to `search_history`, and what it gave back.
    fn history(&mut self, args: &Value, result: &str) {
        let text = |key: &str| args[key].as_str().unwrap_or("").trim();
        if text("item").is_empty() {
            self.add(Kind::Search, text("query"));
        }
        for (kind, _, said) in project_history::read_in(result) {
            let kind = match kind {
                Past::Decision => Kind::Decision,
                Past::Lesson => Kind::Lesson,
                Past::Report => Kind::Report,
                Past::Task => Kind::Task,
            };
            self.add(kind, &said);
        }
    }

    /// A shell command: the files it shows when that is all it does, else itself.
    fn command(&mut self, command: &str) {
        match shown_files(command, self.dir) {
            Some(files) => files.iter().for_each(|f| self.file(f)),
            None => self.add(Kind::Command, command),
        }
    }
}

/// The events of a run, one JSON object per line.
fn events(out: &str) -> impl Iterator<Item = Value> {
    out.lines().filter_map(|l| serde_json::from_str(l.trim()).ok())
}

/// The texts of a tool's result, given as a text or as a list of blocks.
fn text_of(content: &Value) -> String {
    let blocks = content.as_array().into_iter().flatten();
    let texts: Vec<&str> = blocks.filter_map(|b| b["text"].as_str()).collect();
    content.as_str().map_or_else(|| texts.join("\n"), str::to_string)
}

/// The last event of Claude Code's output, its answer; its whole output when that is all it
/// gives.
pub fn claude_result(out: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(out.trim()) {
        return Some(v);
    }
    events(out).filter(|v| v["type"] == "result").last()
}

/// What Claude Code opened in `dir`; `images`: the files of the pictures joined.
pub fn claude(out: &str, dir: &Path, images: &[String]) -> Vec<Read> {
    let mut found = Found { dir, images, reads: vec![] };
    let mut calls: HashMap<String, (String, Value)> = HashMap::new();
    for v in events(out) {
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_use" {
                let text = |key: &str| b[key].as_str().unwrap_or("").to_string();
                calls.insert(text("id"), (text("name"), b["input"].clone()));
            }
            // Only once it gave something back: a call refused or failed read nothing.
            if b["type"] != "tool_result" || b["is_error"] == true {
                continue;
            }
            let Some((name, input)) = b["tool_use_id"].as_str().and_then(|id| calls.remove(id)) else {
                continue;
            };
            let text = |key: &str| input[key].as_str().unwrap_or("");
            match name.as_str() {
                "Read" => found.file(text("file_path")),
                "Grep" | "Glob" => found.add(Kind::Search, text("pattern")),
                "Bash" => found.command(text("command")),
                "WebSearch" => found.add(Kind::WebSearch, text("query")),
                "WebFetch" => found.add(Kind::Page, text("url")),
                n if n.rsplit("__").next() == Some(SEARCH_HISTORY) => {
                    found.history(&input, &text_of(&b["content"]))
                }
                _ => {}
            }
        }
    }
    found.reads
}

/// What came out of a run of Codex.
#[derive(Debug, Default, PartialEq)]
pub struct CodexRun {
    pub answer: String,
    pub session: Option<String>,
    pub error: Option<String>,
    pub reads: Vec<Read>,
}

/// Codex's run in `dir`, from its events; None when it gave none.
pub fn codex(out: &str, dir: &Path) -> Option<CodexRun> {
    let mut run = CodexRun::default();
    let mut found = Found { dir, images: &[], reads: vec![] };
    let mut any = false;
    for v in events(out) {
        let item = &v["item"];
        let text = |key: &str| item[key].as_str().unwrap_or("");
        match v["type"].as_str() {
            Some("thread.started") => run.session = v["thread_id"].as_str().map(str::to_string),
            Some("turn.failed") => run.error = v["error"]["message"].as_str().map(str::to_string),
            Some("error") => run.error = v["message"].as_str().map(str::to_string),
            Some("turn.completed") => run.error = None,
            Some("item.completed") => match text("type") {
                "agent_message" => run.answer = text("text").to_string(),
                "command_execution" if item["exit_code"] == 0 => found.command(text("command")),
                "mcp_tool_call" if text("tool") == SEARCH_HISTORY && item["error"].is_null() => {
                    found.history(&item["arguments"], &text_of(&item["result"]["content"]))
                }
                "web_search" => match item["action"]["url"].as_str() {
                    Some(url) => found.add(Kind::Page, url),
                    None => found.add(Kind::WebSearch, text("query")),
                },
                _ => {}
            },
            Some("turn.started" | "item.started" | "item.updated") => {}
            _ => continue,
        }
        any = true;
    }
    run.reads = found.reads;
    any.then_some(run)
}

/// The command a shell was given (« bash -lc '…' »), else the command itself.
fn inner(command: &str) -> &str {
    let Some((shell, line)) = command.split_once("-lc ").or_else(|| command.split_once("-c ")) else {
        return command;
    };
    if !shell.trim().ends_with("sh") {
        return command;
    }
    let line = line.trim();
    ['\'', '"']
        .into_iter()
        .find_map(|q| line.strip_prefix(q)?.strip_suffix(q))
        .unwrap_or(line)
}

/// The files of `dir` a command shows (« sed -n 1,80p src/a.rs », « cat a | head »), when each
/// of its parts only shows some; None for any other command.
fn shown_files(command: &str, dir: &Path) -> Option<Vec<String>> {
    let line = inner(command).replace("&&", "\n").replace([';', '|'], "\n");
    let mut files = vec![];
    for part in line.lines().map(str::trim).filter(|p| !p.is_empty()) {
        let mut words = part.split_whitespace().map(|w| w.trim_matches(['\'', '"', '\\']));
        if !matches!(words.next(), Some("cat" | "sed" | "head" | "tail" | "nl")) {
            return None;
        }
        files.extend(words.filter(|w| dir.join(w).is_file()).map(str::to_string));
    }
    (!files.is_empty()).then_some(files)
}

/// « A lu 3 fichiers et 1 décision · 1 recherche web »; empty when there is nothing to say.
pub fn said(reads: &[Read]) -> String {
    let count = |kind: Kind| reads.iter().filter(|r| r.kind == kind).count();
    let counted = |kind: Kind, name: &dyn Fn(&str) -> String| {
        let n = count(kind);
        (n > 0).then(|| format!("{n} {}", name(crate::i18n::plural(n))))
    };
    let read: Vec<String> = [
        counted(Kind::File, &|s| crate::trf!("fichier{s}", "file{s}")),
        counted(Kind::Decision, &|s| crate::trf!("décision{s}", "decision{s}")),
        counted(Kind::Lesson, &|s| crate::trf!("leçon{s}", "lesson{s}")),
        counted(Kind::Report, &|s| crate::trf!("rapport{s} de session", "session report{s}")),
        counted(Kind::Task, &|s| crate::trf!("tâche{s} finie{s}", "finished task{s}")),
        counted(Kind::Page, &|s| crate::trf!("page{s} web", "web page{s}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut parts = vec![];
    if let Some((last, first)) = read.split_last() {
        let and = crate::tr!("et", "and");
        let all = match first {
            [] => last.clone(),
            first => format!("{} {and} {last}", first.join(", ")),
        };
        parts.push(crate::trf!("A lu {all}", "Read {all}"));
    }
    let es = |s: &str| if s.is_empty() { "" } else { "es" };
    parts.extend(
        [
            counted(Kind::Search, &|s| {
                let es = es(s);
                crate::trf!("recherche{s} dans le projet", "project search{es}")
            }),
            counted(Kind::WebSearch, &|s| {
                let es = es(s);
                crate::trf!("recherche{s} web", "web search{es}")
            }),
            counted(Kind::Command, &|s| crate::trf!("commande{s}", "command{s}")),
        ]
        .into_iter()
        .flatten(),
    );
    parts.join(" · ")
}

impl Kind {
    /// Its name before what was read, in the list.
    pub fn label(self) -> &'static str {
        match self {
            Kind::File => crate::tr!("Fichier", "File"),
            Kind::Decision => crate::tr!("Décision", "Decision"),
            Kind::Lesson => crate::tr!("Leçon", "Lesson"),
            Kind::Report => crate::tr!("Rapport de session", "Session report"),
            Kind::Task => crate::tr!("Tâche finie", "Finished task"),
            Kind::Page => crate::tr!("Page web", "Web page"),
            Kind::Search => crate::tr!("Recherche dans le projet", "Project search"),
            Kind::WebSearch => crate::tr!("Recherche web", "Web search"),
            Kind::Command => crate::tr!("Commande", "Command"),
            Kind::Other => crate::tr!("Autre", "Other"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(events: &[Value]) -> String {
        events.iter().map(|e| format!("{e}\n")).collect()
    }

    fn list(reads: &[Read]) -> Vec<(Kind, &str)> {
        reads.iter().map(|r| (r.kind, r.what.as_str())).collect()
    }

    /// A call of Claude Code and its result, as its stream gives them.
    fn called(id: &str, name: &str, input: Value, result: Value, failed: bool) -> [Value; 2] {
        [
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}}),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": result, "is_error": failed}]}}),
        ]
    }

    const HISTORY: &str = "Information.\n\n- [decision:d1] (2026-06-15) Cache en mémoire.\n- [report:r1, excerpt] (2026-06-15) … un bout …\n";

    #[test]
    fn claude_code_s_reads_come_from_its_calls_that_succeeded() {
        let mut all = vec![json!({"type": "system", "subtype": "init"})];
        for call in [
            called("1", "Read", json!({"file_path": "/p/src/a.rs"}), json!("fn a"), false),
            called("2", "Read", json!({"file_path": "/p/src/a.rs", "offset": 90}), json!("fn b"), false),
            called("3", "Read", json!({"file_path": "/p/absent.rs"}), json!("no such file"), true),
            called("4", "Read", json!({"file_path": "/images/x.png"}), json!([]), false),
            called("5", "Grep", json!({"pattern": "cache"}), json!("src/a.rs"), false),
            called("6", "mcp__orchestra__search_history", json!({"query": "cache"}), json!([{"type": "text", "text": HISTORY}]), false),
            called("7", "WebSearch", json!({"query": "egui"}), json!("…"), false),
            called("8", "WebFetch", json!({"url": "https://a.b/?sk=1"}), json!("refused"), true),
            called("9", "WebFetch", json!({"url": "https://docs.rs/egui"}), json!("…"), false),
            called("10", "Bash", json!({"command": "git log -3"}), json!("…"), false),
        ] {
            all.extend(call);
        }
        // What the AI says it read counts for nothing.
        all.push(json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "J'ai lu src/z.rs"}]}}));
        all.push(json!({"type": "result", "result": "Oui.", "session_id": "s"}));
        let out = lines(&all);
        let reads = claude(&out, Path::new("/p"), &["/images/x.png".into()]);
        assert_eq!(
            list(&reads),
            [
                (Kind::File, "src/a.rs"),
                (Kind::Search, "cache"),
                (Kind::Decision, "Cache en mémoire."),
                (Kind::WebSearch, "egui"),
                (Kind::Page, "https://docs.rs/egui"),
                (Kind::Command, "git log -3"),
            ]
        );
        assert_eq!(claude_result(&out).unwrap()["result"], "Oui.");
        // The one object of `--output-format json`.
        assert_eq!(claude_result("{\"result\":\"ok\"}\n").unwrap()["result"], "ok");
        assert!(claude_result("panne").is_none());
    }

    #[test]
    fn codex_s_answer_session_and_reads_come_from_its_events() {
        let dir = std::env::temp_dir().join(format!("orchestra-reads-{}", crate::model::new_id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        for f in ["src/a.rs", "b.md"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let item = |v: Value| json!({"type": "item.completed", "item": v});
        let ran = |command: &str, code: i32| item(json!({"type": "command_execution", "command": command, "exit_code": code}));
        let out = lines(&[
            json!({"type": "thread.started", "thread_id": "0199a213-81c0"}),
            json!({"type": "turn.started"}),
            item(json!({"type": "agent_message", "text": "Je regarde."})),
            ran("/bin/zsh -lc \"sed -n '1,20p' src/a.rs | head -5\"", 0),
            ran("bash -lc 'cat b.md absent.md'", 1),
            ran("bash -lc 'rg cache && cat b.md'", 0),
            item(json!({"type": "mcp_tool_call", "server": "orchestra", "tool": "search_history", "arguments": {"item": "decision:d1"},
                "result": {"content": [{"type": "text", "text": "Info.\n\n[decision:d1] (2026-06-15) Cache.\n\nCache."}]}, "error": null, "status": "completed"})),
            item(json!({"type": "web_search", "query": "egui", "action": {"type": "search", "query": "egui"}})),
            item(json!({"type": "web_search", "query": "", "action": {"type": "open_page", "url": "https://docs.rs"}})),
            item(json!({"type": "agent_message", "text": "Oui."})),
            json!({"type": "turn.completed", "usage": {}}),
        ]);
        let run = codex(&out, &dir).unwrap();
        assert_eq!((run.answer.as_str(), run.session.as_deref(), &run.error), ("Oui.", Some("0199a213-81c0"), &None));
        assert_eq!(
            list(&run.reads),
            [
                (Kind::File, "src/a.rs"),
                (Kind::Command, "bash -lc 'rg cache && cat b.md'"),
                (Kind::Decision, "Cache."),
                (Kind::WebSearch, "egui"),
                (Kind::Page, "https://docs.rs"),
            ]
        );
        let failed = lines(&[json!({"type": "turn.failed", "error": {"message": "limite atteinte"}})]);
        assert_eq!(codex(&failed, &dir).unwrap().error.as_deref(), Some("limite atteinte"));
        assert!(codex("Oui.\n", &dir).is_none(), "no event");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_was_read_is_said_in_a_few_words() {
        let reads = |kinds: &[(Kind, usize)]| -> Vec<Read> {
            let some = |&(kind, n): &(Kind, usize)| (0..n).map(move |i| Read { kind, what: i.to_string() });
            kinds.iter().flat_map(some).collect()
        };
        assert_eq!(said(&reads(&[(Kind::Decision, 1), (Kind::File, 3)])), "A lu 3 fichiers et 1 décision");
        assert_eq!(
            said(&reads(&[(Kind::File, 1), (Kind::Task, 2), (Kind::Page, 1), (Kind::WebSearch, 2), (Kind::Command, 1)])),
            "A lu 1 fichier, 2 tâches finies et 1 page web · 2 recherches web · 1 commande"
        );
        assert_eq!(said(&reads(&[(Kind::Search, 1)])), "1 recherche dans le projet");
        assert_eq!(said(&[]), "");
        // One of a newer version: kept apart, and the rest is read.
        let list: Vec<Read> = serde_json::from_str(r#"[{"kind":"hologram","what":"x"},{"kind":"web_search","what":"y"}]"#).unwrap();
        assert_eq!((list[0].kind, list[1].kind), (Kind::Other, Kind::WebSearch));
    }
}
