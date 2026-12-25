//! One sheet per AI that works in a terminal (`AgentSpec`): its name, its program, how it is
//! installed, where Orchestra's MCP server is plugged, its folders, its conversations and its
//! use of the subscription. Adding an AI starts with its sheet, in `src/agents/`.
//!
//! What an AI may do alone is not here: its permissions, its sandbox, the tools refused and
//! whether it may be started alone (`Agent::ready`) are only in `src/auto.rs` and
//! `src/auto/rules.rs`, so that they exist once.
//!
//! What takes code rather than a value (reading a conversation, a whole command line) stays in
//! the module that does it, by `Agent`; the tests below check that it agrees with the sheets.

use crate::auto::Agent;

mod antigravity;
mod claude_code;
mod codex;
mod copilot;
mod kimi;
mod kiro;
mod opencode;
mod qwen;
mod vibe;

/// A text in French and in English (`tr!` picks one when it is shown).
pub type Text = (&'static str, &'static str);

/// `text` in the language of the interface.
pub fn shown((fr, en): Text) -> &'static str {
    if crate::i18n::en() { en } else { fr }
}

/// What Orchestra knows of an AI that works in a terminal.
#[derive(Debug)]
pub struct AgentSpec {
    pub agent: Agent,
    /// Stable name, kept in the settings (`Ai::key`).
    pub key: &'static str,
    pub label: &'static str,
    /// The bare name of its maker or model, where there is little room.
    pub short_name: &'static str,
    /// One line on what it is and the subscription it uses.
    pub what: Text,
    pub accent: (u8, u8, u8),
    /// The name under which its sessions reserve steps (`Agent::holder`); empty: none.
    pub holder: &'static str,
    /// Its program. It is installed when this is on `sync::shell_path`, which adds the
    /// folders known to hold such programs to the person's own PATH.
    pub bin: &'static str,
    pub install: Install,
    /// What to type in a terminal to sign in: the command, then the text asked inside.
    pub login: (&'static str, &'static str),
    pub first_prompt: FirstPrompt,
    /// The start of its command line for one run without a window; None: not known.
    pub one_run: Option<&'static str>,
    /// In an autonomous session, each turn is such a run rather than a prompt typed into one
    /// interactive program (`Agent::headless`).
    pub turn_by_turn: bool,
    pub mcp: McpPlug,
    /// Its configuration folder, in the person's home.
    pub home: &'static str,
    /// The variable that names another one, which allows several accounts; None: only one.
    pub home_var: Option<&'static str>,
    /// The variable that moves it, for an AI Orchestra only knows one account of.
    pub moved_by: Option<&'static str>,
    pub conversations: Conversations,
    pub usage: UsageSource,
    /// The models written in Orchestra (id, name), used while it gives no list of its own.
    pub models: &'static [(&'static str, &'static str)],
    /// The folders of its skills for every project, in the person's home.
    pub user_skills: &'static [&'static str],
    /// The folders of a project's skills, in the project's.
    pub project_skills: &'static [&'static str],
}

/// How it is installed.
#[derive(Debug, PartialEq)]
pub enum Install {
    /// A package of npm, Node.js being installed first when it is missing.
    Npm(&'static str),
    /// A package of npm when npm is there, else its maker's installer.
    NpmOrScript(&'static str, Script),
    Script(Script),
    /// A Python package, through uv, installed first when it is missing.
    Uv(&'static str),
}

/// A maker's own installer, which needs nothing else.
#[derive(Debug, PartialEq)]
pub struct Script {
    pub command: &'static str,
    pub from: Text,
}

/// How it is opened with a first message.
#[derive(Debug, PartialEq)]
pub enum FirstPrompt {
    /// `<bin> <message>`
    Argument,
    /// `<bin> <option> <message>`
    Option(&'static str),
    Unknown,
}

/// Where Orchestra's MCP server is written. The files are in its configuration folder.
#[derive(Debug, PartialEq)]
pub enum McpPlug {
    /// By its own `mcp add` and `mcp remove`, with the options that mean « every project »;
    /// `file` is where they write.
    Command {
        add: &'static [&'static str],
        remove: &'static [&'static str],
        file: &'static str,
    },
    /// The `mcpServers` object of a JSON file.
    Json(&'static str),
    /// The `[[mcp_servers]]` tables of a TOML file.
    Toml(&'static str),
    /// Orchestra doesn't plug it.
    None,
}

/// Where its conversations are written.
#[derive(Debug, PartialEq)]
pub struct Conversations {
    pub place: Place,
    /// How deep the files are under that place.
    pub depth: usize,
    /// One JSON record per line, appended; else one document rewritten after each message.
    pub appended: bool,
}

#[derive(Debug, PartialEq)]
pub enum Place {
    /// A folder of its configuration folder, for every project.
    Home(&'static str),
    /// The same, with one folder per project, named after its path.
    HomeByProject(&'static str),
    /// A folder of the one Orchestra makes for the session (`Agent::config_dir`).
    Session(&'static str),
    /// One SQLite database for every project, in the person's home.
    Database(&'static str),
    /// Orchestra can't read them.
    Unread,
}

/// Where the share of the subscription already used is read.
#[derive(Debug, PartialEq)]
pub enum UsageSource {
    /// Told to Orchestra's status line after each answer, or kept by the AI in its own settings
    /// file (`cachedUsageUtilization` of `.claude.json`), whichever is newer.
    StatusLine,
    /// Written in its conversations.
    Conversations,
    /// Asked to its maker.
    Request,
    /// Nowhere, and why.
    Unreadable(Text),
}

impl McpPlug {
    /// `mcp add …` for the server `name`, up to the program it starts.
    pub fn add_args<'a>(&self, name: &'a str) -> Vec<&'a str> {
        let options: &[&'static str] = match self {
            McpPlug::Command { add, .. } => add,
            _ => &[],
        };
        [&["mcp", "add"], options, &[name, "--"]].concat()
    }

    /// `mcp remove …` for the server `name`.
    pub fn remove_args<'a>(&self, name: &'a str) -> Vec<&'a str> {
        let options: &[&'static str] = match self {
            McpPlug::Command { remove, .. } => remove,
            _ => &[],
        };
        [&["mcp", "remove", name], options].concat()
    }
}

impl AgentSpec {
    pub fn of(agent: Agent) -> &'static AgentSpec {
        match agent {
            Agent::ClaudeCode => &claude_code::SPEC,
            Agent::Codex => &codex::SPEC,
            Agent::Antigravity => &antigravity::SPEC,
            Agent::Vibe => &vibe::SPEC,
            Agent::Copilot => &copilot::SPEC,
            Agent::OpenCode => &opencode::SPEC,
            Agent::Kimi => &kimi::SPEC,
            Agent::Qwen => &qwen::SPEC,
            Agent::Kiro => &kiro::SPEC,
        }
    }
}

#[cfg(test)]
mod tests;
