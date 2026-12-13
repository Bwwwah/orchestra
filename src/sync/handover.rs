//! A conversation of the app carried on in a terminal. Its first message (`question_prompt`)
//! asks for the steps in a ```etapes block, which only the app reads: in a terminal they would
//! go nowhere, so the AI is told to add them with the MCP server's `add_steps` instead.
//!
//! Claude Code takes the rule as a system prompt, which stays out of the conversation: back in
//! the app, the block is the rule again. Codex ignores new `developer_instructions` on a
//! conversation it resumes (checked with 0.171.0), so it gets the rule as a message, which
//! stays: the replies sent from the app remind it of the block (`app_reply`).

use super::{shell_path, which};
use crate::sessions::{Tool, launch_quote};

/// The first Claude Code with `--system-prompt-snapshot`. From this version on, a conversation
/// resumed keeps the system prompt it was started with unless the option is « off »; the
/// versions before refuse the option, and don't need it.
const SNAPSHOT_SINCE: (u32, u32, u32) = (2, 1, 267);

/// On one line and without `"`, to stay whole on any shell's command line.
fn rule(en: bool) -> &'static str {
    if en {
        "Orchestra's instruction: this conversation now goes on in a terminal, where nobody reads the ```steps \
         blocks. This replaces the earlier instruction about that block: don't write one any more. When the person \
         asks to add or create steps or tasks, first call get_project_state of the orchestra MCP server with folder = \
         the current folder and detail = full, to check that they don't exist yet, then add the missing ones with \
         add_steps: that change is allowed. If these tools aren't available, say so plainly, and that nothing was \
         added; never send the person to the Steps box. For any other change, ask for the person's agreement first, \
         unless they clearly asked for it."
    } else {
        "Consigne d'Orchestra : cette conversation continue maintenant dans un terminal, où personne ne lit les blocs \
         ```etapes. Ceci remplace la consigne précédente sur ce bloc : n'en écris plus. Quand la personne demande \
         d'ajouter ou de créer des étapes ou des tâches, appelle d'abord get_project_state du serveur MCP orchestra \
         avec folder = le dossier courant et detail = full, pour vérifier qu'elles n'existent pas déjà, puis ajoute \
         celles qui manquent avec add_steps : cette modification-là est permise. Si ces outils ne sont pas \
         disponibles, dis-le clairement, ainsi que le fait que rien n'a été ajouté ; ne renvoie jamais la personne \
         vers l'encadré Étapes. Pour toute autre modification, demande d'abord l'accord de la personne, sauf si elle \
         l'a clairement demandée."
    }
}

/// What ends the rule sent as a message, which the AI answers.
fn acknowledge(en: bool) -> &'static str {
    if en {
        "Do nothing now: just answer « Understood. »"
    } else {
        "Ne fais rien maintenant : réponds seulement « Compris. »"
    }
}

fn block_reminder(en: bool) -> &'static str {
    if en {
        "(Orchestra's reminder: this message comes from the app, not from a terminal. If it asks for steps, \
         put them in a ```steps code block at the end of your answer, without calling add_steps.)"
    } else {
        "(Rappel d'Orchestra : ce message vient de l'application, pas d'un terminal. S'il demande des étapes, \
         mets-les dans un bloc de code ```etapes à la fin de ta réponse, sans appeler add_steps.)"
    }
}

/// `cmd`, which reopens a conversation of the app in a terminal, with the rule on the steps.
pub fn in_terminal(cmd: &str) -> String {
    with_rule(cmd, crate::i18n::en(), claude_version)
}

/// `in_terminal` for a terminal reopened at the app's start: Codex already has the rule in its
/// conversation, and a message nobody asked for would be sent at every start.
pub fn in_terminal_again(cmd: &str) -> String {
    match tool_of(cmd) {
        Some(Tool::ClaudeCode) => in_terminal(cmd),
        _ => cmd.to_string(),
    }
}

/// A reply sent from the app on a conversation that may have been carried on in a terminal.
pub fn app_reply(tool: Tool, text: &str) -> String {
    match tool {
        Tool::Codex => format!("{text}\n\n{}", block_reminder(crate::i18n::en())),
        _ => text.to_string(),
    }
}

fn tool_of(cmd: &str) -> Option<Tool> {
    match cmd.split_whitespace().next()? {
        "claude" => Some(Tool::ClaudeCode),
        "codex" => Some(Tool::Codex),
        _ => None,
    }
}

fn with_rule(cmd: &str, en: bool, claude_version: impl FnOnce() -> Option<String>) -> String {
    match tool_of(cmd) {
        Some(Tool::ClaudeCode) => {
            let fresh = if claude_version().is_some_and(|v| has_snapshot(&v)) {
                " --system-prompt-snapshot off"
            } else {
                ""
            };
            format!("{cmd}{fresh} --append-system-prompt {}", launch_quote(rule(en)))
        }
        Some(Tool::Codex) => {
            let message = format!("{} {}", rule(en), acknowledge(en));
            format!("{cmd} {}", launch_quote(&message))
        }
        _ => cmd.to_string(),
    }
}

/// What `claude --version` prints (« 2.1.346 (Claude Code) »).
fn claude_version() -> Option<String> {
    let path = shell_path();
    let out = crate::proc::command(which("claude", &path)?)
        .arg("--version")
        .env("PATH", &path)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn has_snapshot(version: &str) -> bool {
    let mut parts = version
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .split('.')
        .map(|n| n.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten()) {
        (Some(a), Some(b), Some(c)) => (a, b, c) >= SNAPSHOT_SINCE,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::{resume_command, resumed_session};

    const ID: &str = "0199a2b3-c4d5-7e6f-8a9b-0c1d2e3f4a5b";

    fn told(tool: Tool, en: bool, version: &str) -> String {
        let version = version.to_string();
        with_rule(&resume_command(tool, ID).unwrap(), en, || Some(version))
    }

    #[test]
    fn claude_code_gets_the_rule_as_a_system_prompt() {
        for en in [false, true] {
            let cmd = told(Tool::ClaudeCode, en, "2.1.346 (Claude Code)");
            let start = format!("claude --resume {ID} --system-prompt-snapshot off --append-system-prompt ");
            assert_eq!(cmd, format!("{start}{}", launch_quote(rule(en))));
            assert_eq!(resumed_session(&cmd), Some(ID));
        }
    }

    #[test]
    fn an_older_claude_code_is_not_given_an_option_it_refuses() {
        for old in ["2.1.266 (Claude Code)", "1.9.999", "", "inconnue"] {
            let cmd = told(Tool::ClaudeCode, false, old);
            assert!(cmd.starts_with(&format!("claude --resume {ID} --append-system-prompt ")), "{old:?}: {cmd}");
        }
        assert!(["2.1.267", "2.2.0", "3.0.0"].into_iter().all(has_snapshot));
    }

    #[test]
    fn codex_gets_the_rule_as_a_message() {
        for en in [false, true] {
            let cmd = told(Tool::Codex, en, "");
            let message = format!("{} {}", rule(en), acknowledge(en));
            assert_eq!(cmd, format!("codex resume {ID} {}", launch_quote(&message)));
            assert_eq!(resumed_session(&cmd), Some(ID));
        }
    }

    #[test]
    fn the_rule_names_the_tools_and_fits_on_a_command_line() {
        for en in [false, true] {
            let r = rule(en);
            let at = |s: &str| r.find(s).unwrap_or_else(|| panic!("{s} missing from {r}"));
            assert!(at("get_project_state") < at("add_steps"), "{r}");
            for text in [r, acknowledge(en)] {
                assert!(!text.contains(['"', '\n']) && !text.contains("  "), "{text}");
            }
        }
        assert!(rule(false).contains("```etapes") && rule(true).contains("```steps"));
    }

    /// The shell hands the rule over whole, whatever its quotes and backquotes.
    #[cfg(unix)]
    #[test]
    fn the_shell_passes_the_rule_as_one_argument() {
        for en in [false, true] {
            let cmd = told(Tool::Codex, en, "");
            let script = format!("codex() {{ printf '%s|' \"$@\"; }}; {cmd}");
            let out = std::process::Command::new("sh").args(["-c", &script]).output().unwrap();
            let expected = format!("resume|{ID}|{} {}|", rule(en), acknowledge(en));
            assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
        }
    }

    #[test]
    fn a_terminal_reopened_at_the_start_sends_codex_nothing() {
        let codex = resume_command(Tool::Codex, ID).unwrap();
        assert_eq!(in_terminal_again(&codex), codex);
        assert_eq!(in_terminal_again("zsh"), "zsh");
    }

    #[test]
    fn a_reply_from_the_app_keeps_the_block() {
        assert_eq!(app_reply(Tool::ClaudeCode, "Et ensuite ?"), "Et ensuite ?");
        let codex = app_reply(Tool::Codex, "Et ensuite ?");
        assert!(codex.starts_with("Et ensuite ?\n\n"), "{codex}");
        assert!(block_reminder(false).contains("```etapes") && block_reminder(true).contains("```steps"));
    }
}
