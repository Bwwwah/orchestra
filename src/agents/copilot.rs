//! GitHub Copilot CLI, GitHub's coding agent.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::Copilot,
    key: "copilot",
    label: "GitHub Copilot CLI",
    short_name: "Copilot",
    what: (
        "Agent de code de GitHub, sur votre abonnement Copilot",
        "GitHub's coding agent, on your Copilot subscription",
    ),
    accent: (137, 87, 229),
    holder: "copilot",
    bin: "copilot",
    install: Install::Npm("@github/copilot"),
    // Opens GitHub in the browser; the account of `gh` is used too when signed in.
    login: ("copilot login", ""),
    first_prompt: FirstPrompt::Option("-i"),
    one_run: Some("-p"),
    turn_by_turn: true,
    mcp: McpPlug::Json("mcp-config.json"),
    home: ".copilot",
    // Its sign-in is GitHub's account of the computer: another folder would not be another
    // account.
    home_var: None,
    moved_by: Some("COPILOT_HOME"),
    // `session-state/<id>/events.jsonl`.
    conversations: Conversations {
        place: Place::Session("session-state"),
        depth: 2,
        appended: true,
    },
    usage: UsageSource::Request,
    // « auto » by default: Copilot picks per request, and keeps no list on the computer.
    models: &[],
    user_skills: &[".copilot/skills"],
    project_skills: &[".github/skills"],
};
