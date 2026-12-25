//! Antigravity CLI, Google's coding agent, which replaces Gemini CLI.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::Antigravity,
    key: "antigravity",
    label: "Antigravity CLI",
    short_name: "Antigravity",
    what: (
        "Agent de code de Google (remplace Gemini CLI), sur votre compte Google",
        "Google's coding agent (replaces Gemini CLI), on your Google account",
    ),
    accent: (52, 168, 83),
    holder: "",
    bin: "agy",
    install: Install::Script(Script {
        command: "curl -fsSL https://antigravity.google/cli/install.sh | bash",
        from: (
            "installateur officiel de Google",
            "Google's official installer",
        ),
    }),
    login: ("agy", ""),
    first_prompt: FirstPrompt::Unknown,
    one_run: None,
    turn_by_turn: false,
    // It only has a global MCP configuration, where the person chose not to have Orchestra write.
    mcp: McpPlug::None,
    home: ".gemini",
    home_var: None,
    moved_by: None,
    // Named by its logs; what it writes there is not verified yet.
    conversations: Conversations {
        place: Place::Home("antigravity/conversations"),
        depth: 1,
        appended: false,
    },
    usage: UsageSource::Unreadable((
        "Quota compté par Google, jamais écrit sur cet ordinateur.",
        "Quota counted by Google, never written on this computer.",
    )),
    // Only until `agy models` has answered (`catalog::available`).
    models: &[
        ("gemini-2.5-pro", "Gemini 2.5 Pro"),
        ("gemini-2.5-flash", "Gemini 2.5 Flash"),
    ],
    user_skills: &[".gemini/skills", ".agents/skills"],
    project_skills: &[".gemini/skills", ".agents/skills"],
};
