//! « Demander à l'IA » changes no file. Codex runs in its read-only sandbox; Claude Code has the
//! person's own settings, which may allow it to edit or to run commands, and `git log --output=x`
//! writes a file. So a question has no tool but `TOOLS`, and each command is checked before it
//! runs (`orchestra garde-commande`): only those that show something go through.

use serde_json::Value;

/// All that Claude Code may have to look at a project, besides the web and its history.
pub const TOOLS: [&str; 4] = ["Read", "Glob", "Grep", "Bash"];

/// The program's argument that starts the check.
pub const GUARD: &str = "garde-commande";

/// The commands that only show something, whatever they are given.
const SHOW: [&str; 10] = ["ls", "cat", "head", "tail", "wc", "nl", "grep", "cut", "pwd", "echo"];

/// Why `command` must not run.
fn refusal(command: &str) -> Option<&'static str> {
    let quiet = command.replace("2>/dev/null", " ").replace("2>&1", " ");
    if quiet.trim().is_empty() {
        return Some("there is nothing to check in this call");
    }
    // What the shell would turn into something else than what is read here.
    if quiet.contains(['>', '<', '$', '`', '{']) {
        return Some("no redirection, variable, substitution nor braces");
    }
    // Cut inside quotes too: that only leaves more to refuse.
    let parts = quiet.split(['|', ';', '&', '\n', '\r']).map(str::trim);
    for part in parts.filter(|p| !p.is_empty()) {
        // As the shell reads them: « --out"put"=x » is « --output=x ».
        let bare = part.replace(['"', '\'', '\\'], "");
        let words: Vec<&str> = bare.split_whitespace().collect();
        let ok = match words.as_slice() {
            ["git", "log", rest @ ..] => !rest.iter().any(|w| writes(w)),
            [first, ..] => SHOW.contains(first),
            [] => false,
        };
        if !ok {
            return Some("only `git log` (without --output), `ls` and commands that show a file may run");
        }
    }
    None
}

/// Whether this word of `git log` is `--output`, which Git also takes cut short.
fn writes(word: &str) -> bool {
    let name = word.split('=').next().unwrap_or(word);
    name.starts_with("--output") || name.len() > 2 && "--output".starts_with(name)
}

/// The hook of Claude Code's settings that has the check run.
pub fn hook() -> Value {
    super::web::own_hook("Bash", GUARD)
}

/// `orchestra garde-commande`: reads the call Claude Code is about to make on the standard input.
/// Exit code 2 refuses it, and the AI is told why.
pub fn guard_main() -> i32 {
    let call = super::web::call_read();
    match refusal(call["tool_input"]["command"].as_str().unwrap_or("")) {
        Some(why) => {
            eprintln!(
                "Orchestra refused this command, a question changes nothing: {why}. Use Read, Grep or Glob instead."
            );
            2
        }
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_commands_that_show_something_run() {
        for command in [
            "git log --oneline -20",
            "git log -p --follow -- src/app.rs | head -80",
            "git log --since='2 days ago' --format=%h 2>/dev/null",
            "ls -la src && cat README.md",
            "grep -rn \"fn main\" src 2>&1 | wc -l",
        ] {
            assert_eq!(refusal(command), None, "{command}");
        }
        for command in [
            "",
            "git log --output=x",
            "git log --output x",
            "git log --out=x",
            "git log --o\"utp\"ut=x",
            "git log --outp\\ut=x",
            "git log --{output=x,oneline}",
            "git log $'--output=x'",
            "git log > x",
            "git log -1 | tee x",
            "ls; touch x",
            "ls\ntouch x",
            "ls & rm x",
            "ls `touch x`",
            "echo $(touch x)",
            "git commit -am x",
            "git -c core.pager=x log",
            "sed -i s/a/b/ x",
            "find . -delete",
            "sort -o x y",
            "curl https://example.com",
            "GIT_TRACE=/tmp/x git log",
            "/tmp/ls",
        ] {
            assert!(refusal(command).is_some(), "{command}");
        }
    }

    #[test]
    fn the_check_runs_before_each_command() {
        let hook = hook();
        assert_eq!(hook["matcher"], "Bash");
        assert!(hook["hooks"][0]["command"].as_str().unwrap().ends_with(" garde-commande"));
    }
}
