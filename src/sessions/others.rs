//! The conversations of Kimi Code and Qwen Code: a JSONL file per session, as Claude Code's.
//! Checked with Kimi Code 2.11.0 and Qwen Code 0.31.1.

use super::{
    SessionInfo, Tool, Turn, Who, content_text, is_human_text, mark_internal, short, str_at, touch,
    u64_at,
};
use crate::auto::Agent;
use crate::pricing::{Counts, cost_micro};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(super) fn roots() -> impl Iterator<Item = (Tool, PathBuf)> {
    let kimi = crate::setup::current_home(Agent::Kimi).join("sessions");
    // The conversations alone may be kept elsewhere.
    let qwen = std::env::var_os("QWEN_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::setup::current_home(Agent::Qwen))
        .join("projects");
    [(Tool::Kimi, kimi), (Tool::Qwen, qwen)].into_iter()
}

/// Whether the file is a session's own conversation: not a sub-agent's, nor another record.
pub(super) fn is_conversation(tool: Tool, path: &Path) -> bool {
    let folder = path.parent().and_then(Path::file_name);
    match tool {
        Tool::Kimi => path.ends_with("agents/main/wire.jsonl"),
        Tool::Qwen => folder.is_some_and(|f| f == "chats"),
        _ => true,
    }
}

fn add_tokens(info: &mut SessionInfo, model: &str, n: Counts) {
    info.tokens.billed += n.input + n.output + n.cache_write;
    info.tokens.cached += n.cache_read;
    info.tokens.cost_micro += cost_micro(model, n);
    if !model.is_empty() {
        info.model = model.to_string();
    }
}

fn asked(info: &mut SessionInfo, text: &str) {
    mark_internal(info, text);
    info.user_messages += 1;
    if info.title.is_empty() {
        info.title = short(text, 120);
    }
}

fn answered(info: &mut SessionInfo, text: &str) {
    info.agent_messages += 1;
    if !text.trim().is_empty() {
        info.last_reply = short(text, 200);
    }
}

fn push(out: &mut Vec<Turn>, who: Who, text: &str, at: u64) {
    let text = text.trim().to_string();
    if !text.is_empty() {
        out.push(Turn { who, text, at });
    }
}

/// « Read src/a.rs »: a tool, and what it was used on.
fn tool_line(name: &str, args: &Value) -> String {
    let keys = [
        "file_path",
        "path",
        "command",
        "pattern",
        "url",
        "query",
        "description",
    ];
    let on = keys.iter().find_map(|k| args[*k].as_str()).unwrap_or("");
    format!("{name} {}", short(on, 90))
}

// ------------------------------------------------------------------ Kimi Code

/// The folder of the session whose conversation is `path`
/// (`<session>/agents/main/wire.jsonl`).
fn kimi_folder(path: &Path) -> Option<&Path> {
    path.ancestors().nth(3)
}

pub(super) fn kimi_id(path: &Path) -> String {
    let name = kimi_folder(path).and_then(Path::file_name);
    name.map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The session's folder and title, in a file beside its conversation.
pub(super) fn kimi_state(info: &mut SessionInfo) {
    let Some(state) = kimi_folder(&info.path)
        .and_then(|d| std::fs::read_to_string(d.join("state.json")).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return;
    };
    if let Some(cwd) = str_at(&state, &["cwd"]) {
        info.cwd = cwd.to_string();
    }
    if let Some(title) = str_at(&state, &["title"]).filter(|t| !t.trim().is_empty()) {
        info.title = short(title, 120);
    }
}

/// What the person typed, not what Kimi Code adds for its model.
fn kimi_prompt(v: &Value) -> Option<String> {
    (v["type"] == "turn.prompt" && v["origin"]["kind"] == "user")
        .then(|| content_text(&v["input"]))
        .filter(|t| is_human_text(t))
}

fn kimi_said(v: &Value) -> Option<&str> {
    let e = &v["event"];
    (e["type"] == "content.part" && e["part"]["type"] == "text")
        .then(|| e["part"]["text"].as_str())
        .flatten()
}

pub(super) fn kimi_line(info: &mut SessionInfo, v: &Value) {
    let at = u64_at(v, &["time"]);
    if at > 0 {
        info.started = if info.started == 0 {
            at
        } else {
            info.started.min(at)
        };
        info.last_activity = info.last_activity.max(at);
    }
    if let Some(text) = kimi_prompt(v) {
        asked(info, &text);
    } else if let Some(text) = kimi_said(v) {
        answered(info, text);
    } else if v["type"] == "usage.record" && v["usageScope"] == "turn" {
        let n = |k| u64_at(v, &["usage", k]);
        let counts = Counts {
            input: n("inputOther"),
            output: n("output"),
            cache_write: n("inputCacheCreation"),
            cache_read: n("inputCacheRead"),
        };
        add_tokens(info, v["model"].as_str().unwrap_or(""), counts);
    }
}

pub(super) fn kimi_turns(v: &Value, out: &mut Vec<Turn>) {
    let at = u64_at(v, &["time"]);
    let e = &v["event"];
    if let Some(text) = kimi_prompt(v) {
        push(out, Who::User, &text, at);
    } else if let Some(text) = kimi_said(v) {
        push(out, Who::Agent, text, at);
    } else if e["type"] == "tool.call" {
        let name = e["name"].as_str().unwrap_or("");
        push(out, Who::Tool, &tool_line(name, &e["args"]), at);
    }
}

// ------------------------------------------------------------------ Qwen Code

/// The texts of a message, without the model's thoughts.
fn qwen_text(v: &Value) -> String {
    let parts = v["message"]["parts"].as_array().into_iter().flatten();
    let texts = parts
        .filter(|p| p["thought"] != true)
        .filter_map(|p| p["text"].as_str());
    texts.collect::<Vec<_>>().join("\n")
}

fn qwen_prompt(v: &Value) -> Option<String> {
    (v["type"] == "user" && matches!(v["provenance"].as_str(), None | Some("real_user")))
        .then(|| qwen_text(v))
        .filter(|t| is_human_text(t))
}

pub(super) fn qwen_line(info: &mut SessionInfo, v: &Value) {
    touch(info, v["timestamp"].as_str());
    for (key, into) in [
        ("cwd", &mut info.cwd),
        ("sessionId", &mut info.id),
        ("gitBranch", &mut info.git_branch),
    ] {
        if let Some(x) = v[key].as_str().filter(|x| !x.is_empty()) {
            *into = x.to_string();
        }
    }
    if let Some(text) = qwen_prompt(v) {
        asked(info, &text);
    } else if v["type"] == "assistant" {
        answered(info, &qwen_text(v));
        let n = |k| u64_at(v, &["usageMetadata", k]);
        let cached = n("cachedContentTokenCount");
        let counts = Counts {
            // The prompt's count holds what was read from the cache.
            input: n("promptTokenCount").saturating_sub(cached),
            output: n("candidatesTokenCount"),
            cache_write: 0,
            cache_read: cached,
        };
        add_tokens(info, v["model"].as_str().unwrap_or(""), counts);
    }
}

pub(super) fn qwen_turns(v: &Value, at: u64, out: &mut Vec<Turn>) {
    if let Some(text) = qwen_prompt(v) {
        push(out, Who::User, &text, at);
    } else if v["type"] == "assistant" {
        push(out, Who::Agent, &qwen_text(v), at);
        for part in v["message"]["parts"].as_array().into_iter().flatten() {
            if let Some(name) = part["functionCall"]["name"].as_str() {
                let line = tool_line(name, &part["functionCall"]["args"]);
                push(out, Who::Tool, &line, at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Scanner, transcript};
    use super::*;

    fn read(tool: Tool, files: &[(&str, &str)]) -> (PathBuf, Vec<SessionInfo>) {
        let root = std::env::temp_dir().join(format!("orch-ai-{}", uuid::Uuid::new_v4().simple()));
        for (name, text) in files {
            let file = root.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let mut scanner = Scanner::new(vec![(tool, root.clone())]);
        assert!(scanner.scan());
        assert!(!scanner.scan(), "nothing written since");
        (root, scanner.sessions())
    }

    fn turns(s: &SessionInfo) -> Vec<(Who, String)> {
        let all = transcript(s.tool, &s.path, 1 << 20, 50);
        all.into_iter().map(|t| (t.who, t.text)).collect()
    }

    /// Lines Kimi Code 2.11.0 wrote, shortened.
    #[test]
    fn reads_a_session_of_kimi_code() {
        const WIRE: &str = r#"{"type":"metadata","protocol_version":"1.5","created_at":1000}
{"type":"turn.prompt","input":[{"type":"text","text":"utilise des outils"}],"origin":{"kind":"user"},"time":1000}
{"type":"context.append_message","message":{"role":"user","content":[{"type":"text","text":"utilise des outils"}]},"time":1001}
{"type":"usage.record","model":"kimi-k3","usage":{"inputOther":100,"output":20,"inputCacheRead":40,"inputCacheCreation":5},"usageScope":"turn","time":1002}
{"type":"context.append_loop_event","event":{"type":"content.part","part":{"type":"text","text":"Je regarde."}},"time":1003}
{"type":"context.append_loop_event","event":{"type":"tool.call","name":"Read","args":{"path":"a.txt"}},"time":1004}
{"type":"context.append_loop_event","event":{"type":"content.part","part":{"type":"text","text":"Fini."}},"time":2000}
"#;
        let (root, all) = read(
            Tool::Kimi,
            &[
                ("wd_x/session_1/agents/main/wire.jsonl", WIRE),
                ("wd_x/session_1/agents/agent-0/wire.jsonl", WIRE),
                (
                    "wd_x/session_1/state.json",
                    r#"{"cwd":"/x/projet","title":"Des outils"}"#,
                ),
            ],
        );
        assert_eq!(all.len(), 1, "not the sub-agent's");
        let s = &all[0];
        assert_eq!((s.id.as_str(), s.cwd.as_str()), ("session_1", "/x/projet"));
        assert_eq!(
            (s.title.as_str(), s.last_reply.as_str()),
            ("Des outils", "Fini.")
        );
        assert_eq!((s.model.as_str(), s.user_messages), ("kimi-k3", 1));
        assert_eq!((s.started, s.last_activity), (1000, 2000));
        assert_eq!((s.tokens.billed, s.tokens.cached), (125, 40));
        assert_eq!(s.resume_args().as_deref(), Some("kimi --session session_1"));
        assert_eq!(
            turns(s),
            [
                (Who::User, "utilise des outils".to_string()),
                (Who::Agent, "Je regarde.".into()),
                (Who::Tool, "Read a.txt".into()),
                (Who::Agent, "Fini.".into()),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Lines Qwen Code 0.31.1 wrote, shortened.
    #[test]
    fn reads_a_session_of_qwen_code() {
        const CHAT: &str = r#"{"sessionId":"6db3-1","timestamp":"2026-12-25T13:53:52.332Z","type":"user","provenance":"real_user","cwd":"/x/projet","message":{"role":"user","parts":[{"text":"dis bonjour"}]}}
{"sessionId":"6db3-1","timestamp":"2026-12-25T13:53:52.342Z","type":"system","provenance":"system","cwd":"/x/projet","message":{"role":"user","parts":[{"text":"<system-reminder>"}]}}
{"sessionId":"6db3-1","timestamp":"2026-12-25T13:53:53.000Z","type":"assistant","provenance":"assistant_output","cwd":"/x/projet","model":"qwen4-coder","message":{"role":"model","parts":[{"text":"hum","thought":true},{"text":"Bonjour."},{"functionCall":{"name":"read_file","args":{"file_path":"a.txt"}}}]},"usageMetadata":{"promptTokenCount":50,"candidatesTokenCount":7,"cachedContentTokenCount":30}}
"#;
        let (root, all) = read(
            Tool::Qwen,
            &[
                ("-x-projet/chats/6db3-1.jsonl", CHAT),
                ("-x-projet/autre/n.jsonl", CHAT),
            ],
        );
        assert_eq!(all.len(), 1);
        let s = &all[0];
        assert_eq!((s.id.as_str(), s.cwd.as_str()), ("6db3-1", "/x/projet"));
        assert_eq!(
            (s.title.as_str(), s.last_reply.as_str()),
            ("dis bonjour", "Bonjour.")
        );
        assert_eq!((s.user_messages, s.agent_messages), (1, 1));
        assert_eq!((s.tokens.billed, s.tokens.cached), (27, 30));
        assert_eq!(s.resume_args().as_deref(), Some("qwen --resume 6db3-1"));
        assert_eq!(
            turns(s),
            [
                (Who::User, "dis bonjour".to_string()),
                (Who::Agent, "Bonjour.".into()),
                (Who::Tool, "read_file a.txt".into()),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
