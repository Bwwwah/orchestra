//! Qwen Code, Alibaba's coding agent. Checked with version 0.31.1.

use super::*;

pub static SPEC: AgentSpec = AgentSpec {
    agent: Agent::Qwen,
    key: "qwen",
    label: "Qwen Code",
    short_name: "Qwen",
    what: (
        "Agent de code d'Alibaba, sur votre abonnement Qwen",
        "Alibaba's coding agent, on your Qwen subscription",
    ),
    accent: (150, 130, 250),
    holder: "qwen",
    bin: "qwen",
    install: Install::NpmOrScript(
        "@qwen-code/qwen-code",
        Script {
            command: "curl -fsSL https://qwen-code-assets.oss-cn-hangzhou.aliyuncs.com/installation/install-qwen-standalone.sh | bash",
            from: (
                "installateur officiel de Qwen Code",
                "Qwen Code's official installer",
            ),
        },
    ),
    login: ("qwen", "/auth"),
    first_prompt: FirstPrompt::Option("-i"),
    one_run: Some("-p"),
    turn_by_turn: false,
    mcp: McpPlug::Json("settings.json"),
    home: ".qwen",
    home_var: None,
    moved_by: Some("QWEN_HOME"),
    // `projects/<project>/chats/<session>.jsonl`.
    conversations: Conversations {
        place: Place::Home("projects"),
        depth: 2,
        appended: true,
    },
    usage: UsageSource::Unreadable((
        "Quota compté par Alibaba, jamais écrit sur cet ordinateur.",
        "Quota counted by Alibaba, never written on this computer.",
    )),
    models: &[],
    user_skills: &[".qwen/skills", ".agents/skills"],
    project_skills: &[".qwen/skills", ".agents/skills"],
};
