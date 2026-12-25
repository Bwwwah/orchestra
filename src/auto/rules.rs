//! What the AI may do by itself: the commands and tools allowed or refused, and the same rules in
//! each agent's own words.

use super::*;

/// Commands always allowed without asking. Reading, editing and creating files inside the
/// copy needs nothing here: `acceptEdits` and Claude Code's own rules grant them for the
/// working folder only. Listing `Read`, `Edit` or `Write` here would grant them on the whole
/// disk, so they are not.
///
/// No interpreter or tool as a whole (`python`, `node`, `npm`, `make`, `cargo`, `go`): each
/// runs any code it is given (`python -c`, `node -e`, `npm exec`, `cargo install`…). Only
/// their build, check and test subcommands are allowed, so the AI can check its work; any
/// other use of them asks, and Orchestra refuses.
const ALLOWED: &[&str] = &[
    "Glob",
    "Grep",
    "TodoWrite",
    "mcp__orchestra",
    "Bash(ls:*)",
    "Bash(pwd)",
    "Bash(git status:*)",
    "Bash(git diff:*)",
    "Bash(git log:*)",
    "Bash(git show:*)",
    // Reading the repository only. Not `git grep` (`-O<cmd>` runs a command) nor `git blame`
    // (`--contents <file>` reads any file): the Grep tool searches.
    "Bash(git ls-files:*)",
    "Bash(git rev-parse:*)",
    "Bash(git submodule status:*)",
    "Bash(cargo build:*)",
    "Bash(cargo check:*)",
    "Bash(cargo test:*)",
    "Bash(cargo clippy:*)",
    "Bash(cargo fmt:*)",
    "Bash(npm test:*)",
    "Bash(npm run build:*)",
    "Bash(npm run test:*)",
    "Bash(npm run lint:*)",
    "Bash(npm run typecheck:*)",
    "Bash(pnpm test:*)",
    "Bash(pnpm build:*)",
    "Bash(pnpm run build:*)",
    "Bash(pnpm run test:*)",
    "Bash(pnpm run lint:*)",
    "Bash(yarn test:*)",
    "Bash(yarn build:*)",
    "Bash(yarn lint:*)",
    "Bash(pytest:*)",
    "Bash(make test:*)",
    "Bash(make check:*)",
    "Bash(make build:*)",
    "Bash(go build:*)",
    "Bash(go test:*)",
    "Bash(go vet:*)",
];

/// Refused even if allowed elsewhere (a deny rule wins). The real restriction is the list
/// above: Orchestra refuses every other command the AI asks for (Esc on the permission
/// screen). These rules are a second net: whole command names rather than exact forms that
/// a variant (`rm -fr`, `rm -r -f`) would get round, the shells and wrappers that run
/// another command, the network, and the secrets in the home folder.
const DENIED: &[&str] = &[
    "Bash(rm:*)",
    "Bash(sudo:*)",
    "Bash(su:*)",
    "Bash(doas:*)",
    "Bash(curl:*)",
    "Bash(wget:*)",
    "Bash(ssh:*)",
    "Bash(scp:*)",
    "Bash(sftp:*)",
    "Bash(rsync:*)",
    "Bash(nc:*)",
    "Bash(ncat:*)",
    "Bash(telnet:*)",
    "Bash(ftp:*)",
    "Bash(sh:*)",
    "Bash(bash:*)",
    "Bash(zsh:*)",
    "Bash(fish:*)",
    "Bash(dash:*)",
    "Bash(env:*)",
    "Bash(eval:*)",
    "Bash(exec:*)",
    "Bash(xargs:*)",
    "Bash(nohup:*)",
    "Bash(osascript:*)",
    "Bash(open:*)",
    "Bash(security:*)",
    "Bash(launchctl:*)",
    "Bash(crontab:*)",
    "Bash(chmod:*)",
    "Bash(chown:*)",
    "Bash(dd:*)",
    "Bash(mkfs:*)",
    "Bash(diskutil:*)",
    "Bash(git push:*)",
    "Bash(git reset:*)",
    "Bash(git checkout:*)",
    "Bash(git switch:*)",
    "Bash(git restore:*)",
    "Bash(git rebase:*)",
    "Bash(git clean:*)",
    "Bash(git branch:*)",
    "Bash(git worktree:*)",
    "Bash(git remote:*)",
    "Bash(git config:*)",
    "Bash(git filter-branch:*)",
    "Bash(git stash:*)",
    "Bash(git tag:*)",
    "Bash(git update-ref:*)",
    // A setting given on the command line runs code (`git -c alias.x='!sh …' x`, `core.sshCommand`…).
    "Bash(git -c:*)",
    "Bash(git --config-env:*)",
    "Bash(git --exec-path:*)",
    // Code given on the command line or read from the terminal: a way round every rule above.
    "Bash(python -c:*)",
    "Bash(python3 -c:*)",
    "Bash(python - :*)",
    "Bash(python3 - :*)",
    "Bash(python <<:*)",
    "Bash(python3 <<:*)",
    "Bash(node -e:*)",
    "Bash(node --eval:*)",
    "Bash(node -p:*)",
    "Bash(node --print:*)",
    "Bash(node - :*)",
    "Bash(node <<:*)",
    "Bash(perl:*)",
    "Bash(ruby:*)",
    "Bash(php:*)",
    "Bash(lua:*)",
    "Bash(tclsh:*)",
    "Bash(awk:*)",
    "Bash(gawk:*)",
    "Bash(deno:*)",
    "Bash(bun:*)",
    "Bash(npx:*)",
    "Bash(bunx:*)",
    "Bash(npm exec:*)",
    "Bash(pnpm dlx:*)",
    "Bash(pnpm exec:*)",
    "Bash(yarn dlx:*)",
    "Bash(pip install:*)",
    "Bash(pip3 install:*)",
    "Bash(npm install -g:*)",
    "Bash(cargo install:*)",
    "Bash(go run:*)",
    "WebFetch",
    "WebSearch",
    "Read(~/.ssh/**)",
    "Read(~/.aws/**)",
    "Read(~/.gnupg/**)",
    "Read(~/.config/gh/**)",
    "Read(~/.netrc)",
    "Read(~/.git-credentials)",
    "Read(~/Library/Keychains/**)",
    "Edit(~/.ssh/**)",
    "Edit(~/.zshrc)",
    "Edit(~/.bashrc)",
    "Edit(~/.profile)",
    "Edit(~/.gitconfig)",
    "Edit(~/.claude/**)",
];

/// Tools that run whatever code they are given, refused as a whole in the extra rules.
const INTERPRETERS: &[&str] = &[
    "python",
    "python3",
    "node",
    "perl",
    "ruby",
    "php",
    "lua",
    "deno",
    "bun",
    "awk",
    "osascript",
    "npm",
    "pnpm",
    "yarn",
    "npx",
    "cargo",
    "make",
    "go",
    "pip",
    "pip3",
    "uv",
    "java",
    "swift",
    "sh",
    "bash",
    "zsh",
];

/// One extra rule from the settings, if it stays a restriction: a tool without a pattern
/// (`Bash`, `Read`, `Edit`…) or a pattern matching every command would open everything.
fn extra_rule_ok(rule: &str) -> bool {
    let Some(open) = rule.find('(') else {
        // A whole tool: only MCP tools, which do one thing each.
        return rule.starts_with("mcp__");
    };
    if !rule.ends_with(')') {
        return false;
    }
    let tool = &rule[..open];
    let pattern = rule[open + 1..rule.len() - 1].trim();
    let bare = pattern.trim_end_matches(":*").trim_end_matches('*').trim();
    if bare.is_empty() || bare.contains('*') || pattern.starts_with('/') || pattern.starts_with('~')
    {
        // Nothing left, or a wildcard inside (`* push`, `git * x`) that matches anything.
        return false;
    }
    // Shell operators: one rule would let a second command through (`ls && rm`, `$(…)`).
    if bare.chars().any(|c| {
        matches!(
            c,
            ';' | '&' | '|' | '`' | '$' | '<' | '>' | '(' | ')' | '\n' | '\r'
        )
    }) {
        return false;
    }
    let first = bare.split_whitespace().next().unwrap_or("");
    match tool {
        // An interpreter as a whole runs any code: only a precise use of it (`python -m pytest`).
        "Bash" if INTERPRETERS.contains(&bare) => false,
        // A refused tool, under any form (`rm -i`, `sudo -n`…), never comes back as an extra.
        "Bash" if denied_commands().any(|d| !d.contains(' ') && d == first) => false,
        "Bash" => !denied_commands().any(|d| {
            // The refused command itself or a longer form of it (`git push origin`), or a
            // shorter rule that covers it (`git` covers `git push`, and `git -c alias…` runs
            // anything).
            bare == d || bare.starts_with(&format!("{d} ")) || d.starts_with(&format!("{bare} "))
        }),
        _ => false,
    }
}

/// The refused shell commands, without `Bash(` and `:*)`: `rm`, `git push`…
fn denied_commands() -> impl Iterator<Item = &'static str> {
    DENIED
        .iter()
        .filter_map(|d| d.strip_prefix("Bash(").and_then(|d| d.strip_suffix(":*)")))
        .map(str::trim)
        .filter(|d| !d.is_empty())
}

/// The extra rules of the settings that are dropped (they would lift the restriction), to
/// show the person.
pub fn rejected_extra(extra: &str) -> Vec<String> {
    extra
        .split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty() && !extra_rule_ok(x))
        .map(String::from)
        .collect()
}

/// The allowed and refused rules of an autonomous session. `extra`: rules the person adds
/// in the settings (comma separated); those that would lift the restriction are dropped.
pub fn permissions(allow_commits: bool, extra: &str) -> (Vec<String>, Vec<String>) {
    let mut allowed: Vec<String> = ALLOWED.iter().map(|s| s.to_string()).collect();
    if allow_commits {
        allowed.push("Bash(git add:*)".into());
        allowed.push("Bash(git commit:*)".into());
    }
    for x in extra.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        if extra_rule_ok(x) && !allowed.iter().any(|a| a == x) {
            allowed.push(x.to_string());
        }
    }
    let mut denied: Vec<String> = DENIED.iter().map(|s| s.to_string()).collect();
    denied.extend(crate::accounts::denied_rules());
    (allowed, denied)
}

/// The rules of `permissions`, written for an agent other than Claude Code. The list above is
/// written in Claude Code's words (`Bash(git status:*)`, `Grep`, `Read(~/.ssh/**)`); the other
/// agents only know command prefixes and their own tool names, so each rule becomes:
///
/// - a shell command (`Bash(x:*)` or `Bash(x)`): the prefix `x`, allowed or refused;
/// - a tool of Claude Code (`Grep`, `WebFetch`…): the agent's tool doing the same, if it has
///   one; a tool it has not is left out (nothing to allow or refuse);
/// - a path (`Read(~/.ssh/**)`, `Edit(~/.zshrc)`): none of the three filters its file tools by
///   path, so these are kept apart (`paths`) for the sandbox (Codex) or the agent's own
///   restriction to the working folder (Vibe);
/// - Orchestra's MCP server (`mcp__orchestra`): wired with the MCP configuration of each agent.
///
/// The person's extra rules go through the same filter as for Claude Code first.
#[allow(dead_code)]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AgentRules {
    /// Shell command prefixes run without asking (`git status`, `cargo test`).
    pub allowed_commands: Vec<String>,
    /// Shell command prefixes always refused (`rm`, `git push`).
    pub denied_commands: Vec<String>,
    /// The agent's own tools run without asking (`glob`, `grep`…).
    pub allowed_tools: Vec<String>,
    /// The agent's own tools always refused (`web_fetch`…).
    pub denied_tools: Vec<String>,
    /// Paths refused to reading or editing (`~/.ssh/**`), for the sandbox.
    pub denied_paths: Vec<String>,
}

/// A shell rule of Claude Code (`Bash(git status:*)`, `Bash(pwd)`) as a command prefix.
fn command_prefix(rule: &str) -> Option<String> {
    let inner = rule.strip_prefix("Bash(")?.strip_suffix(')')?;
    let p = inner.strip_suffix(":*").unwrap_or(inner).trim();
    (!p.is_empty()).then(|| p.to_string())
}

/// The agent's tool doing what a tool of Claude Code does, if it has one.
fn agent_tool(agent: Agent, claude_tool: &str) -> Option<&'static str> {
    match (agent, claude_tool) {
        (Agent::Vibe, "Grep") => Some("grep"),
        (Agent::Vibe, "TodoWrite") => Some("todo"),
        (Agent::Vibe, "WebFetch") => Some("web_fetch"),
        (Agent::Vibe, "WebSearch") => Some("web_search"),
        // Codex has no tool list: only shell commands, and the sandbox.
        _ => None,
    }
}

#[allow(dead_code)]
impl Agent {
    /// The rules of an autonomous session in this agent's words (see `AgentRules`).
    pub fn rules(self, allow_commits: bool, extra: &str) -> AgentRules {
        let (allowed, denied) = permissions(allow_commits, extra);
        let mut r = AgentRules::default();
        fn push(v: &mut Vec<String>, x: String) {
            if !v.contains(&x) {
                v.push(x);
            }
        }
        for (rules, allow) in [(&allowed, true), (&denied, false)] {
            for rule in rules.iter() {
                if let Some(cmd) = command_prefix(rule) {
                    let v = if allow { &mut r.allowed_commands } else { &mut r.denied_commands };
                    push(v, cmd);
                } else if let Some(path) = rule
                    .strip_prefix("Read(")
                    .or_else(|| rule.strip_prefix("Edit("))
                    .and_then(|p| p.strip_suffix(')'))
                {
                    if !allow {
                        push(&mut r.denied_paths, path.to_string());
                    }
                } else if rule == "mcp__orchestra" && self == Agent::Vibe {
                    // Vibe 3 allows an MCP tool by its exact name only; left to ask, each
                    // call is refused, nobody answers a headless run.
                    let v = if allow { &mut r.allowed_tools } else { &mut r.denied_tools };
                    for n in crate::mcp::tool_names() {
                        push(v, format!("orchestra_{n}"));
                    }
                } else if rule.starts_with("mcp__") {
                    // Wired with each agent's MCP configuration.
                } else if let Some(t) = agent_tool(self, rule) {
                    let v = if allow { &mut r.allowed_tools } else { &mut r.denied_tools };
                    push(v, t.to_string());
                }
            }
        }
        r
    }

    /// The rules as the agent reads them: Mistral Vibe's `config.toml`
    /// (`[tools.bash]` allowlist and denylist, `permission = "always"` for the allowed tools,
    /// `"never"` for the refused ones), Codex's execution policy (`prefix_rule` lines of a
    /// `.rules` file, `allow` or `forbidden`). Empty for Claude Code, whose rules are passed
    /// on its command line.
    pub fn rules_config(self, allow_commits: bool, extra: &str) -> String {
        self.rules_config_rtk(allow_commits, extra, rtk_binary().is_some())
    }

    /// `rules_config`, with `rtk` telling whether RTK shortens the shell outputs: Codex's
    /// commands are then rewritten behind `rtk` and checked as rewritten, so every shell rule is
    /// given twice, as written and behind `rtk` (as for Claude Code, see `claude_command`), and
    /// RTK's own ways of running any command are refused.
    pub(super) fn rules_config_rtk(self, allow_commits: bool, extra: &str, rtk: bool) -> String {
        let mut r = self.rules(allow_commits, extra);
        if rtk && self == Agent::Codex {
            let twins = |v: &[String]| -> Vec<String> {
                let mut out = Vec::with_capacity(v.len() * 2);
                for c in v {
                    out.push(c.clone());
                    let twin = format!("rtk {c}");
                    if !c.starts_with("rtk ") && !v.contains(&twin) {
                        out.push(twin);
                    }
                }
                out
            };
            r.allowed_commands = twins(&r.allowed_commands);
            r.denied_commands = twins(&r.denied_commands);
            for c in ["rtk proxy", "rtk run", "rtk init"] {
                if !r.denied_commands.iter().any(|x| x == c) {
                    r.denied_commands.push(c.to_string());
                }
            }
        }
        match self {
            // No per-session rules file known for Antigravity: its sandbox and mode do the work.
            // GitHub Copilot CLI's rules are options of each run (`copilot_options`).
            Agent::ClaudeCode | Agent::Antigravity | Agent::Copilot => String::new(),
            Agent::OpenCode | Agent::Kimi | Agent::Qwen | Agent::Kiro => {
                String::new()
            }
            Agent::Vibe => {
                let list = |v: &[String]| -> String {
                    let items: Vec<String> = v.iter().map(|s| toml_string(s)).collect();
                    format!("[{}]", items.join(", "))
                };
                let mut s = format!(
                    "[tools.bash]\nallowlist = {}\ndenylist = {}\n",
                    list(&r.allowed_commands),
                    list(&r.denied_commands)
                );
                for t in &r.allowed_tools {
                    s.push_str(&format!("\n[tools.{t}]\npermission = \"always\"\n"));
                }
                for t in &r.denied_tools {
                    s.push_str(&format!("\n[tools.{t}]\npermission = \"never\"\n"));
                }
                s
            }
            Agent::Codex => {
                let mut s = String::new();
                for (cmds, decision) in [(&r.allowed_commands, "allow"), (&r.denied_commands, "forbidden")] {
                    for c in cmds.iter() {
                        let words: Vec<String> = c
                            .split_whitespace()
                            .map(|w| serde_json::Value::String(w.into()).to_string())
                            .collect();
                        s.push_str(&format!(
                            "prefix_rule(pattern=[{}], decision=\"{decision}\")\n",
                            words.join(", ")
                        ));
                    }
                }
                s
            }
        }
    }
}
