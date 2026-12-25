//! Claude Code, Anthropic's coding agent.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::ClaudeCode,
    key: "claude-code",
    label: "Claude Code",
    short_name: "Claude",
    what: (
        "Agent de code d'Anthropic, sur votre abonnement Claude",
        "Anthropic's coding agent, on your Claude subscription",
    ),
    accent: (204, 120, 92),
    holder: "claude-code",
    bin: "claude",
    install: Install::NpmOrScript(
        "@anthropic-ai/claude-code",
        Script {
            command: "curl -fsSL https://claude.ai/install.sh | bash",
            from: (
                "installateur officiel d'Anthropic",
                "Anthropic's official installer",
            ),
        },
    ),
    // A version that tells its account has a command of its own (`AiState::login`).
    login: ("claude", "/login"),
    first_prompt: FirstPrompt::Argument,
    one_run: Some("-p"),
    turn_by_turn: false,
    mcp: McpPlug::Command {
        add: &["--scope", "user"],
        remove: &["-s", "user"],
        // Beside its configuration folder, not inside, unless `home_var` names one
        // (`usage::claude_json`).
        file: ".claude.json",
    },
    home: ".claude",
    home_var: Some("CLAUDE_CONFIG_DIR"),
    moved_by: None,
    conversations: Conversations {
        place: Place::HomeByProject("projects"),
        depth: 1,
        appended: true,
    },
    usage: UsageSource::StatusLine,
    // Aliases, which follow the latest model of each family.
    models: &[
        ("fable", "Claude Fable"),
        ("opus", "Claude Opus"),
        ("sonnet", "Claude Sonnet"),
        ("haiku", "Claude Haiku"),
    ],
    user_skills: &[".claude/skills"],
    project_skills: &[".claude/skills"],
};
