//! OpenCode (version 2), an open source coding agent that works on the subscriptions and the
//! local models the person connects in it.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::OpenCode,
    key: "opencode",
    label: "OpenCode",
    short_name: "OpenCode",
    what: (
        "Agent de code libre, sur les abonnements et les modèles locaux que vous y connectez",
        "Open source coding agent, on the subscriptions and local models you connect in it",
    ),
    accent: (214, 188, 120),
    holder: "opencode",
    bin: "opencode",
    // Version 2; `opencode-ai` is the package of version 1.
    install: Install::NpmOrScript(
        "@opencode/cli",
        Script {
            command: "curl -fsSL https://opencode.ai/v2/install | bash",
            from: (
                "installateur officiel d'OpenCode",
                "OpenCode's official installer",
            ),
        },
    ),
    // Lists the services to connect.
    login: ("opencode auth login", ""),
    first_prompt: FirstPrompt::Option("--prompt"),
    one_run: Some("run"),
    turn_by_turn: false,
    // It has no `mcp remove`: `setup::opencode` takes the entry out of the file.
    mcp: McpPlug::Command {
        add: &["--global"],
        remove: &[],
        file: "opencode.json",
    },
    home: ".config/opencode",
    home_var: None,
    moved_by: None,
    conversations: Conversations {
        place: Place::Database(".local/share/opencode/opencode.db"),
        depth: 0,
        appended: false,
    },
    usage: UsageSource::Unreadable((
        "OpenCode n'a pas de quota à lui : il utilise les abonnements que vous y connectez.",
        "OpenCode has no quota of its own: it uses the subscriptions you connect in it.",
    )),
    // It gives its own list, which depends on what is connected in it.
    models: &[],
    user_skills: &[
        ".config/opencode/skills",
        ".claude/skills",
        ".agents/skills",
    ],
    project_skills: &[".opencode/skills", ".claude/skills", ".agents/skills"],
};
