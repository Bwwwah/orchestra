//! Codex, OpenAI's coding agent.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::Codex,
    key: "codex",
    label: "Codex",
    short_name: "Codex",
    what: (
        "Agent de code d'OpenAI, sur votre abonnement ChatGPT",
        "OpenAI's coding agent, on your ChatGPT subscription",
    ),
    accent: (110, 150, 230),
    holder: "codex",
    bin: "codex",
    install: Install::Npm("@openai/codex"),
    login: ("codex login", ""),
    first_prompt: FirstPrompt::Argument,
    one_run: Some("exec"),
    turn_by_turn: false,
    mcp: McpPlug::Command {
        add: &[],
        remove: &[],
        file: "config.toml",
    },
    home: ".codex",
    home_var: Some("CODEX_HOME"),
    moved_by: None,
    // `sessions/YYYY/MM/DD/rollout-….jsonl`; the project's folder is in the first record.
    conversations: Conversations {
        place: Place::Home("sessions"),
        depth: 4,
        appended: true,
    },
    usage: UsageSource::Conversations,
    // Only until Codex has written its own list (`catalog::available`).
    models: &[("gpt-5-codex", "GPT-5 Codex"), ("gpt-5", "GPT-5")],
    user_skills: &[".codex/skills", ".agents/skills"],
    project_skills: &[".agents/skills"],
};
