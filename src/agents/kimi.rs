//! Kimi Code CLI, Moonshot AI's coding agent (`MoonshotAI/kimi-code`), which replaces Kimi
//! CLI (`kimi-cli`, archived). Checked with version 2.11.0.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::Kimi,
    key: "kimi",
    label: "Kimi Code",
    short_name: "Kimi",
    what: (
        "Agent de code de Moonshot AI, sur votre abonnement Kimi",
        "Moonshot AI's coding agent, on your Kimi subscription",
    ),
    accent: (45, 190, 180),
    holder: "kimi",
    bin: "kimi",
    install: Install::NpmOrScript(
        "@moonshot-ai/kimi-code",
        Script {
            command: "curl -fsSL https://code.kimi.com/kimi-code/install.sh | bash",
            from: (
                "installateur officiel de Moonshot AI",
                "Moonshot AI's official installer",
            ),
        },
    ),
    login: ("kimi login", ""),
    // Its only prompt option (`-p`) answers and quits.
    first_prompt: FirstPrompt::Unknown,
    one_run: Some("-p"),
    turn_by_turn: false,
    mcp: McpPlug::Json("mcp.json"),
    home: ".kimi-code",
    home_var: None,
    moved_by: Some("KIMI_CODE_HOME"),
    // `sessions/<project>/<session>/agents/main/wire.jsonl`.
    conversations: Conversations {
        place: Place::Home("sessions"),
        depth: 4,
        appended: true,
    },
    usage: UsageSource::Unreadable((
        "Quota compté par Moonshot AI, montré seulement dans Kimi Code (/usage).",
        "Quota counted by Moonshot AI, only shown in Kimi Code (/usage).",
    )),
    models: &[],
    user_skills: &[".kimi-code/skills", ".agents/skills"],
    project_skills: &[".kimi-code/skills", ".agents/skills"],
};
