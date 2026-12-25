//! Mistral Vibe, Mistral's coding agent.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::Vibe,
    key: "vibe",
    label: "Mistral Vibe",
    short_name: "Mistral",
    what: (
        "Agent de code de Mistral, sur votre compte Mistral",
        "Mistral's coding agent, on your Mistral account",
    ),
    accent: (250, 82, 15),
    holder: "vibe",
    bin: "vibe",
    install: Install::Uv("mistral-vibe"),
    // Its first start asks for the Mistral key.
    login: ("vibe", ""),
    first_prompt: FirstPrompt::Argument,
    one_run: Some("-p"),
    turn_by_turn: true,
    mcp: McpPlug::Toml("config.toml"),
    home: ".vibe",
    home_var: Some("VIBE_HOME"),
    moved_by: None,
    // `unified/<session>/generations/<n>/projection-state.json` (older versions: 1 deep).
    conversations: Conversations {
        place: Place::Session("logs/session"),
        depth: 5,
        appended: false,
    },
    usage: UsageSource::Request,
    // Without a list of its own, a name written here would only replace the person's default.
    models: &[],
    user_skills: &[],
    project_skills: &[],
};
