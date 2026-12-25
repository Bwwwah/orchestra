//! Each sheet says the same as the code it will replace.

use super::*;
use crate::sessions::Tool;
use crate::setup::Ai;
use std::path::Path;

fn specs() -> impl Iterator<Item = &'static AgentSpec> {
    Agent::ALL.into_iter().map(AgentSpec::of)
}

/// The text shown in the language of the moment.
fn shown((fr, en): Text) -> &'static str {
    if crate::i18n::en() { en } else { fr }
}

/// The AI as `sync` and `sessions` name it; None: they don't know it.
fn tool(agent: Agent) -> Option<Tool> {
    [Tool::ClaudeCode, Tool::Codex, Tool::Vibe, Tool::Copilot]
        .into_iter()
        .find(|t| crate::sync::agent_of(*t) == agent)
}

#[test]
fn names_and_sign_in_match() {
    for s in specs() {
        let ai = s.agent.ai();
        assert_eq!(s.key, ai.key());
        assert_eq!(s.label, ai.label());
        assert_eq!(s.short_name, s.agent.short_name());
        assert_eq!(shown(s.what), ai.what());
        assert_eq!(s.accent, ai.accent());
        assert_eq!(s.holder, s.agent.holder());
        assert_eq!(s.bin, s.agent.bin());
        assert_eq!(Some(s.login), ai.login());
    }
}

/// Found by its program on the PATH, and by nothing else.
#[test]
fn detection_matches() {
    let dir = std::env::temp_dir().join(format!("orch-agents-{}", uuid::Uuid::new_v4().simple()));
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
fn installation_matches() {
    use crate::setup::{Install as Plan, install_plan};
    for s in specs() {
        let plan = |tools: &[&str]| install_plan(s.agent.ai(), |c| tools.contains(&c)).unwrap();
        let command = |tools: &[&str]| match plan(tools) {
            Plan::Run(c, _) => c,
            Plan::Download(..) => String::new(),
        };
        let is_npm = |package: &str| {
            let c = command(&["npm"]);
            assert!(
                c.starts_with("npm install -g ") && c.ends_with(&format!(" {package}")),
                "{c}"
            );
        };
        let is_script = |x: &Script| {
            assert_eq!(plan(&[]), Plan::Run(x.command.into(), shown(x.from)));
        };
        match &s.install {
            Install::Npm(package) => {
                is_npm(package);
                assert!(command(&["brew"]).starts_with("brew install node && npm install -g "));
                assert!(matches!(plan(&[]), Plan::Download(..)));
            }
            Install::NpmOrScript(package, script) => {
                is_npm(package);
                is_script(script);
            }
            Install::Script(script) => {
                is_script(script);
                assert_eq!(plan(&["npm", "brew", "uv"]), plan(&[]));
            }
            Install::Uv(package) => {
                assert_eq!(command(&["uv"]), format!("uv tool install {package}"));
                for tools in [&["brew"][..], &[]] {
                    assert!(command(tools).ends_with(&format!("uv tool install {package}")));
                }
            }
        }
    }
}

#[test]
fn command_lines_match() {
    for s in specs() {
        let q = crate::sessions::launch_quote("bonjour à tous");
        let want = match s.first_prompt {
            FirstPrompt::Argument => Some(format!("{} {q}", s.bin)),
            FirstPrompt::Option(o) => Some(format!("{} {o} {q}", s.bin)),
            FirstPrompt::Unknown => None,
        };
        assert_eq!(want, s.agent.with_first_prompt("bonjour à tous"));
        assert_eq!(s.turn_by_turn, s.agent.headless());
        let run = tool(s.agent).map(|t| {
            let request = crate::sync::provider::Request::new("/x", "bonjour");
            crate::sync::cli_args(t, &request, None).unwrap().remove(0)
        });
        assert_eq!(s.one_run, run.as_deref(), "{}", s.key);
    }
}

#[test]
fn mcp_files_match() {
    for s in specs() {
        let ai = s.agent.ai();
        let (toml, json) = (ai.toml_file(), ai.json_file());
        match s.mcp {
            McpPlug::Command { file, .. } => {
                assert!(toml.is_none() && json.is_none());
                let used = match s.agent {
                    Agent::ClaudeCode => crate::usage::claude_json(None),
                    _ => crate::setup::codex_config(),
                };
                assert!(used.ends_with(file), "{}", used.display());
            }
            McpPlug::Json(file) => assert!(toml.is_none() && json.unwrap().ends_with(file)),
            McpPlug::Toml(file) => assert!(json.is_none() && toml.unwrap().ends_with(file)),
            McpPlug::None => assert!(toml.is_none() && json.is_none() && tool(s.agent).is_none()),
        }
    }
}

/// The options of `mcp add` and `mcp remove`, seen by a program standing for the AI's.
#[cfg(unix)]
#[test]
fn mcp_commands_match() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("orch-agents-{}", uuid::Uuid::new_v4().simple()));
    for s in specs() {
        let McpPlug::Command { add, remove, .. } = &s.mcp else {
            continue;
        };
        let d = dir.join(s.key);
        std::fs::create_dir_all(&d).unwrap();
        let bin = d.join(s.bin);
        // It knows no server yet: `mcp get` fails, `mcp list` says nothing.
        std::fs::write(
            &bin,
            "#!/bin/sh\necho \"$*\" >> \"${0%/*}/log\"\n[ \"$2\" != get ]\n",
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let agent = crate::sync::Agent {
            tool: tool(s.agent).unwrap(),
            bin,
        };
        let done = crate::setup::plug_cli(&agent, Path::new("/apps/orchestra"), "/usr/bin:/bin");
        assert_eq!(done, crate::setup::Outcome::Added);
        let log = std::fs::read_to_string(d.join("log")).unwrap();
        let line = |parts: &[&[&str]]| parts.concat().join(" ");
        let name = crate::setup::NAME;
        let added = line(&[
            &["mcp", "add"],
            add,
            &[name, "--", "/apps/orchestra", "mcp"],
        ]);
        assert_eq!(log.lines().last(), Some(added.as_str()));
        let removed = line(&[&["mcp", "remove", "tableau-ia"], remove]);
        assert_eq!(log.lines().next(), Some(removed.as_str()));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn folders_and_conversations_match() {
    crate::store::test_data_dir();
    let (cwd, home) = (Path::new("/x/mon projet"), Path::new("/comptes/a"));
    for s in specs() {
        assert_eq!(s.home_var, crate::accounts::home_var(s.agent));
        // Elsewhere when the person's own variable names another folder.
        if s.home_var.is_none_or(|v| std::env::var_os(v).is_none()) {
            let usual = dirs::home_dir().unwrap_or_default().join(s.home);
            assert_eq!(crate::accounts::usual_home(s.agent), usual);
        }
        let c = &s.conversations;
        let place = match c.place {
            Place::Home(f) => home.join(f),
            Place::HomeByProject(f) => home.join(f).join("-x-mon-projet"),
            Place::Session(f) => s.agent.config_dir(cwd).join(f),
        };
        assert_eq!(place, s.agent.session_dir_in(cwd, home));
        assert_eq!(c.depth, s.agent.session_depth(), "{}", s.key);
        assert_eq!(c.appended, s.agent.appends(), "{}", s.key);
    }
}

#[test]
fn usage_and_models_match() {
    for s in specs() {
        let why = match s.usage {
            UsageSource::Unreadable(why) => Some(shown(why)),
            _ => None,
        };
        assert_eq!(why, crate::usage::unreadable_reason(s.agent));
        assert_eq!(why.is_none(), crate::usage::reports_usage(s.agent));
        let written = crate::catalog::builtin(s.agent);
        let written: Vec<_> = written
            .iter()
            .map(|m| (m.id.as_str(), m.label.as_str()))
            .collect();
        assert_eq!(s.models, written);
    }
}

#[test]
fn skill_folders_match() {
    use crate::skills::Agent as Reader;
    let home = Path::new("/maison");
    for s in specs() {
        let reader = match s.agent {
            Agent::ClaudeCode => Some(Reader::ClaudeCode),
            Agent::Codex => Some(Reader::Codex),
            Agent::Antigravity => Some(Reader::Gemini),
            Agent::Copilot => Some(Reader::Copilot),
            Agent::Vibe => None,
        };
        let user: Vec<_> = s.user_skills.iter().map(|f| home.join(f)).collect();
        assert_eq!(
            user,
            reader
                .map(|r| r.user_roots(home, &|_| None))
                .unwrap_or_default()
        );
        assert_eq!(
            s.project_skills,
            reader.map(|r| r.project_roots()).unwrap_or_default()
        );
    }
}

/// The AIs of the setup list without a sheet are the desktop apps.
#[test]
fn every_ai_in_a_terminal_has_a_sheet() {
    for ai in Ai::ALL {
        let sheet = specs().find(|s| s.key == ai.key());
        assert_eq!(sheet.map(|s| s.bin), ai.launch());
    }
}
