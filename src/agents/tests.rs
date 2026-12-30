//! What the sheets make the rest of the program do, against values written here.

use super::*;
use crate::sessions::Tool;
use crate::setup::Ai;
use std::path::Path;

fn specs() -> impl Iterator<Item = &'static AgentSpec> {
    Agent::ALL.into_iter().map(AgentSpec::of)
}

fn temp() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("orch-agents-{}", uuid::Uuid::new_v4().simple()))
}

#[test]
fn each_sheet_is_its_own() {
    for s in specs() {
        assert_eq!(AgentSpec::of(s.agent).key, s.key);
        for (what, of) in [
            ("key", (|s| s.key) as fn(&AgentSpec) -> &str),
            ("label", |s| s.label),
            ("bin", |s| s.bin),
            ("home", |s| s.home),
        ] {
            let same = specs().filter(|o| of(o) == of(s)).count();
            assert_eq!(same, 1, "{what} of {}", s.key);
        }
    }
    // Kept in the settings and in the reservations: never to change.
    let kept: Vec<_> = specs().map(|s| (s.key, s.holder)).collect();
    assert_eq!(
        kept,
        [
            ("claude-code", "claude-code"),
            ("codex", "codex"),
            ("antigravity", ""),
            ("vibe", "vibe"),
            ("copilot", "copilot"),
            ("opencode", "opencode"),
            ("kimi", "kimi"),
            ("qwen", "qwen"),
            ("kiro", "kiro"),
        ]
    );
}

/// The AIs of the setup list without a sheet are the desktop apps.
#[test]
fn every_ai_in_a_terminal_has_a_sheet() {
    let without: Vec<_> = Ai::ALL
        .into_iter()
        .filter(|a| a.launch().is_none())
        .collect();
    assert_eq!(without, [Ai::ClaudeDesktop, Ai::Cursor]);
    for ai in without {
        assert!(ai.login().is_none() && ai.download_page().is_some());
        assert!(specs().all(|s| s.key != ai.key()));
    }
}

/// Found by its program on the PATH, and by nothing else.
#[test]
fn an_ai_is_found_by_its_program() {
    let dir = temp();
    for s in specs() {
        let d = dir.join(s.key);
        std::fs::create_dir_all(&d).unwrap();
        let path = d.display().to_string();
        assert!(!crate::setup::installed(s.agent.ai(), &path), "{}", s.key);
        std::fs::write(d.join(s.bin), "").unwrap();
        assert!(crate::setup::installed(s.agent.ai(), &path), "{}", s.key);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn command_lines() {
    let q = crate::sessions::launch_quote("bonjour à tous");
    let first = |a: Agent| a.with_first_prompt("bonjour à tous");
    assert_eq!(first(Agent::ClaudeCode), Some(format!("claude {q}")));
    assert_eq!(first(Agent::Codex), Some(format!("codex {q}")));
    assert_eq!(first(Agent::Vibe), Some(format!("vibe {q}")));
    assert_eq!(first(Agent::Copilot), Some(format!("copilot -i {q}")));
    assert_eq!(
        first(Agent::OpenCode),
        Some(format!("opencode --prompt {q}"))
    );
    assert_eq!(first(Agent::Qwen), Some(format!("qwen -i {q}")));
    assert_eq!(first(Agent::Kiro), Some(format!("kiro-cli chat {q}")));
    assert_eq!(first(Agent::Kimi), None);
    assert_eq!(first(Agent::Antigravity), None);
    let turns: Vec<_> = Agent::ALL.into_iter().filter(|a| a.headless()).collect();
    assert_eq!(turns, [Agent::Vibe, Agent::Copilot]);
    for (tool, run) in [
        (Tool::ClaudeCode, "-p"),
        (Tool::Codex, "exec"),
        (Tool::Vibe, "-p"),
        // Its `-p` wants the prompt on the command line: it reads its input without it.
        (Tool::Copilot, "-s"),
    ] {
        let request = crate::sync::provider::Request::new("/x", "bonjour");
        let args = crate::sync::cli_args(tool, &request, None).unwrap();
        assert_eq!(args[0], run, "{tool:?}");
        assert!(!args.iter().any(|a| a.contains("bonjour")), "{args:?}");
    }
}

/// The options of `mcp add` and `mcp remove`, seen by a program standing for the AI's.
#[cfg(unix)]
#[test]
fn mcp_commands() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp();
    for (tool, removed, added) in [
        (
            Tool::ClaudeCode,
            "mcp remove tableau-ia -s user",
            "mcp add --scope user orchestra -- /apps/orchestra mcp",
        ),
        (
            Tool::Codex,
            "mcp remove tableau-ia",
            "mcp add orchestra -- /apps/orchestra mcp",
        ),
    ] {
        let d = dir.join(tool.name());
        std::fs::create_dir_all(&d).unwrap();
        let bin = d.join("cli");
        // It knows no server yet: `mcp get` fails, `mcp list` says nothing.
        let script = "#!/bin/sh\necho \"$*\" >> \"${0%/*}/log\"\n[ \"$2\" != get ]\n";
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let agent = crate::sync::Agent { tool, bin };
        let done = crate::setup::plug_cli(&agent, Path::new("/apps/orchestra"), "/usr/bin:/bin");
        assert_eq!(done, crate::setup::Outcome::Added);
        let log = std::fs::read_to_string(d.join("log")).unwrap();
        assert_eq!(log.lines().next(), Some(removed));
        assert_eq!(log.lines().last(), Some(added));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The settings of the computer hold an AI under its old name, or its serialized one.
#[test]
fn serialized_names_still_read() {
    for (text, agent) in [
        ("claude_code", Agent::ClaudeCode),
        ("codex", Agent::Codex),
        ("antigravity", Agent::Antigravity),
        ("gemini", Agent::Antigravity),
        ("vibe", Agent::Vibe),
        ("copilot", Agent::Copilot),
        ("opencode", Agent::OpenCode),
        ("kimi", Agent::Kimi),
        ("qwen", Agent::Qwen),
        ("kiro", Agent::Kiro),
    ] {
        let read: Agent = serde_json::from_value(text.into()).unwrap();
        assert_eq!(read, agent);
        if text != "gemini" {
            assert_eq!(serde_json::to_value(agent).unwrap(), text);
        }
    }
}
