//! Kiro CLI, AWS's coding agent (formerly Amazon Q Developer CLI). Written from its
//! documentation (kiro.dev/docs): it does nothing without an account, so it wasn't tried.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::Kiro,
    key: "kiro",
    label: "Kiro CLI",
    short_name: "Kiro",
    what: (
        "Agent de code d'AWS, sur votre abonnement Kiro",
        "AWS's coding agent, on your Kiro subscription",
    ),
    accent: (236, 120, 190),
    holder: "kiro",
    bin: "kiro-cli",
    install: Install::Script(Script {
        command: "curl -fsSL https://cli.kiro.dev/install | bash",
        from: ("installateur officiel de Kiro", "Kiro's official installer"),
    }),
    login: ("kiro-cli login", ""),
    first_prompt: FirstPrompt::Option("chat"),
    // With `--no-interactive`.
    one_run: Some("chat"),
    turn_by_turn: false,
    // Shared with the Kiro editor.
    mcp: McpPlug::Json("settings/mcp.json"),
    home: ".kiro",
    home_var: None,
    moved_by: None,
    // In a database whose form isn't documented: not read.
    conversations: Conversations {
        place: Place::Unread,
        depth: 0,
        appended: false,
    },
    usage: UsageSource::Unreadable((
        "Crédits comptés par AWS, montrés seulement dans Kiro (/usage).",
        "Credits counted by AWS, only shown in Kiro (/usage).",
    )),
    models: &[],
    user_skills: &[".kiro/skills"],
    project_skills: &[".kiro/skills"],
};
