//! What a skill holds, shown before it is added to Orchestra: its files, and what it can run.
//!
//! Read from the copy staged for installation, so what is shown is exactly what would be
//! installed. Nothing is run: files are told apart by their name, their first bytes and their
//! permissions, and `SKILL.md` by its text.
//!
//! What a skill can run, as far as can be seen without running it:
//! - its scripts (`.sh`, `.py`, `.js`…, a `#!` first line) and programs (a compiled binary,
//!   a file marked executable);
//! - `allowed-tools` in its front matter: the tools the AI uses without asking while the
//!   skill is on (Claude Code);
//! - « !`command` » in `SKILL.md`: run as soon as the skill is loaded, before the AI reads it
//!   (Claude Code);
//! - the commands written in the shell blocks of its Markdown files, which the AI is told to
//!   run;
//! - `hooks` in its front matter: commands run on the AI's events.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::Path;

/// At most this many commands of each kind are kept.
const MAX_COMMANDS: usize = 20;
/// Markdown files larger than this aren't searched for commands.
const MAX_MD_BYTES: u64 = 1024 * 1024;

/// What kind of file, as far as running it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// Instructions, references, images…: read, not run.
    Other,
    /// A script an interpreter runs (`.sh`, `.py`, `#!`…).
    Script,
    /// A compiled program, or a file marked executable that is neither a script nor text.
    Program,
}

/// One file of a skill.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    /// Inside the skill's folder, `/`-separated.
    pub path: String,
    pub bytes: u64,
    pub kind: Kind,
    /// Marked executable (Unix permissions).
    pub executable: bool,
}

impl File {
    /// A script or program.
    pub fn runs(&self) -> bool {
        self.kind != Kind::Other || self.executable
    }
}

/// What a skill holds and what it can run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Contents {
    /// `SKILL.md` first, then by path.
    pub files: Vec<File>,
    pub bytes: u64,
    /// `allowed-tools` of the front matter.
    pub allowed_tools: Vec<String>,
    /// « !`command` » of `SKILL.md`, run when the skill is loaded.
    pub load_commands: Vec<String>,
    /// The commands written in shell blocks of its Markdown files (their first word).
    pub commands: Vec<String>,
    /// Its front matter declares hooks.
    pub hooks: bool,
}

impl Contents {
    /// Its scripts and programs.
    pub fn runnable(&self) -> impl Iterator<Item = &File> {
        self.files.iter().filter(|f| f.runs())
    }

    /// The same without the files that don't run, to be kept with the skill's record.
    pub fn runs(&self) -> Contents {
        Contents {
            files: self.runnable().cloned().collect(),
            ..self.clone()
        }
    }

    /// Nothing that runs: no script, no tool allowed, no command, no hook.
    pub fn runs_nothing(&self) -> bool {
        self.runnable().next().is_none()
            && self.allowed_tools.is_empty()
            && self.load_commands.is_empty()
            && self.commands.is_empty()
            && !self.hooks
    }
}

/// Reads the skill in `dir` (a copy without links).
pub fn read(dir: &Path) -> Contents {
    let mut c = Contents::default();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(t) = e.file_type() else { continue };
            let path = e.path();
            if t.is_dir() {
                stack.push(path);
                continue;
            }
            if !t.is_file() {
                continue;
            }
            let rel = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .components()
                .map(|x| x.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let meta = e.metadata().ok();
            let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let executable = meta.as_ref().is_some_and(is_executable);
            let kind = kind_of(&path, executable);
            c.bytes += bytes;
            if rel.to_ascii_lowercase().ends_with(".md") && bytes <= MAX_MD_BYTES {
                let text = fs::read_to_string(&path).unwrap_or_default();
                for cmd in shell_commands(&text) {
                    push_unique(&mut c.commands, cmd);
                }
            }
            c.files.push(File {
                path: rel,
                bytes,
                kind,
                executable,
            });
        }
    }
    c.files
        .sort_by(|a, b| (a.path != "SKILL.md", &a.path).cmp(&(b.path != "SKILL.md", &b.path)));
    let skill = fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
    let (front, body) = split_front_matter(&skill);
    c.allowed_tools = list_field(&front, "allowed-tools");
    c.hooks = front.iter().any(|l| {
        l.strip_prefix("hooks")
            .is_some_and(|r| r.trim_start().starts_with(':'))
    });
    c.load_commands = load_commands(&body);
    c
}

#[cfg(unix)]
pub(super) fn is_executable(m: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
pub(super) fn is_executable(_: &fs::Metadata) -> bool {
    false
}

/// The extensions of files an interpreter runs.
const SCRIPT_EXTENSIONS: [&str; 22] = [
    "sh",
    "bash",
    "zsh",
    "fish",
    "ksh",
    "py",
    "pyw",
    "js",
    "mjs",
    "cjs",
    "ts",
    "mts",
    "cts",
    "rb",
    "pl",
    "php",
    "lua",
    "ps1",
    "psm1",
    "bat",
    "cmd",
    "applescript",
];
/// The extensions of programs and packages run as such.
const PROGRAM_EXTENSIONS: [&str; 7] = ["exe", "dll", "so", "dylib", "jar", "wasm", "app"];

pub(super) fn kind_of(path: &Path, executable: bool) -> Kind {
    let ext = path
        .extension()
        .map(|x| x.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if SCRIPT_EXTENSIONS.contains(&ext.as_str()) {
        return Kind::Script;
    }
    if PROGRAM_EXTENSIONS.contains(&ext.as_str()) {
        return Kind::Program;
    }
    let mut head = [0u8; 4];
    let n = fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    let head = &head[..n];
    if head.starts_with(b"#!") {
        return Kind::Script;
    }
    const MAGIC: [&[u8]; 6] = [
        b"\x7fELF",
        b"\xfe\xed\xfa\xce",
        b"\xfe\xed\xfa\xcf",
        b"\xce\xfa\xed\xfe",
        b"\xcf\xfa\xed\xfe",
        b"\xca\xfe\xba\xbe",
    ];
    if MAGIC.iter().any(|m| head == *m) || head.starts_with(b"MZ") {
        return Kind::Program;
    }
    // Marked executable yet not text: a program of another kind.
    if executable && std::str::from_utf8(head).is_err() {
        return Kind::Program;
    }
    Kind::Other
}

/// The front matter's lines (between the first two « --- ») and the text after it.
fn split_front_matter(text: &str) -> (Vec<String>, String) {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (Vec::new(), text.to_string());
    }
    let mut front = Vec::new();
    let mut body = Vec::new();
    let mut in_front = true;
    for l in lines {
        if in_front {
            if l.trim() == "---" {
                in_front = false;
            } else {
                front.push(l.to_string());
            }
        } else {
            body.push(l);
        }
    }
    if in_front {
        // No closing « --- »: no front matter after all.
        return (Vec::new(), text.to_string());
    }
    (front, body.join("\n"))
}

/// A list of the front matter: `key: a, b`, `key: a b`, `key: [a, b]` or `- a` lines under it.
fn list_field(front: &[String], key: &str) -> Vec<String> {
    let Some(i) = front.iter().position(|l| {
        l.strip_prefix(key)
            .is_some_and(|r| r.trim_start().starts_with(':'))
    }) else {
        return Vec::new();
    };
    let raw = front[i][key.len()..].trim_start()[1..].trim();
    let mut out = Vec::new();
    if raw.is_empty() {
        for l in front[i + 1..]
            .iter()
            .take_while(|l| l.is_empty() || l.starts_with([' ', '\t', '-']))
        {
            if let Some(item) = l.trim().strip_prefix('-') {
                let item = unquote(item.trim());
                if !item.is_empty() {
                    out.push(item);
                }
            }
        }
        return out;
    }
    let raw = raw
        .strip_prefix('[')
        .and_then(|r| r.strip_suffix(']'))
        .unwrap_or(raw);
    // Separated by commas or spaces, but not inside parentheses: « Bash(git add:*) ».
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in raw.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth <= 0 && (ch == ',' || ch.is_whitespace()) {
            let item = unquote(cur.trim());
            if !item.is_empty() {
                out.push(item);
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    let item = unquote(cur.trim());
    if !item.is_empty() {
        out.push(item);
    }
    out
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

/// « !`command` » in a skill's instructions: Claude Code runs it when the skill is loaded.
fn load_commands(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            in_block = !in_block;
            continue;
        }
        if in_block {
            continue;
        }
        let mut rest = line;
        while let Some(i) = rest.find("!`") {
            let after = &rest[i + 2..];
            let Some(end) = after.find('`') else { break };
            let cmd = after[..end].trim();
            if !cmd.is_empty() {
                push_unique(&mut out, cut(cmd, 120));
            }
            rest = &after[end + 1..];
        }
    }
    out
}

/// The languages of fenced blocks holding shell commands.
const SHELLS: [&str; 9] = [
    "bash",
    "sh",
    "shell",
    "zsh",
    "console",
    "terminal",
    "fish",
    "powershell",
    "ps1",
];

/// The first word of each command in the shell blocks of a Markdown text (`python`, `npm`,
/// `./scripts/run.sh`), environment assignments and « sudo » kept apart.
fn shell_commands(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut fence: Option<(String, bool)> = None;
    let mut continued = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(info) = trimmed
            .strip_prefix("```")
            .or_else(|| trimmed.strip_prefix("~~~"))
        {
            let mark = &trimmed[..3];
            match &fence {
                Some((m, _)) if m == mark && info.trim().is_empty() => fence = None,
                Some(_) => {}
                None => {
                    let lang = info
                        .trim()
                        .split([' ', '{', ','])
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    fence = Some((mark.to_string(), SHELLS.contains(&lang.as_str())));
                }
            }
            continued = false;
            continue;
        }
        let Some((_, true)) = &fence else { continue };
        let was_continued = continued;
        continued = trimmed.trim_end().ends_with('\\');
        if was_continued {
            continue;
        }
        let cmd = trimmed.strip_prefix("$ ").unwrap_or(trimmed).trim();
        if cmd.is_empty() || cmd.starts_with('#') {
            continue;
        }
        for first in first_words(cmd) {
            let first = first.trim_matches(['(', ')', ';', '&', '|', '`', '"', '\'']);
            if !first.is_empty() {
                push_unique(&mut out, cut(first, 60));
            }
        }
    }
    out
}

/// The first word of what the line `cmd` runs: of the command after its environment
/// assignments (`FOO=1 cmd`), and of those giving them their value (`DIR=$(mktemp -d)`).
fn first_words(cmd: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = cmd.trim_start();
    while let Some(word) = rest.split_whitespace().next() {
        // A comment ends the line.
        if word.starts_with('#') {
            break;
        }
        let Some(eq) = word
            .find('=')
            .filter(|_| !word.starts_with(['-', '/', '.']))
        else {
            out.push(word);
            break;
        };
        let value = &rest[eq + 1..];
        let (value, after) = value.split_at(value_len(value));
        let bare = value.trim_start_matches('"');
        let run = bare.strip_prefix("$(").or_else(|| bare.strip_prefix('`'));
        // « $((1 + 2)) » is a sum.
        if let Some(run) = run.filter(|r| !r.starts_with('(')) {
            out.extend(first_words(run));
        }
        rest = after.trim_start();
    }
    out
}

/// Where the value of an assignment at the start of `text` ends: at the first space outside
/// quotes, `$(…)` and a placeholder (`<output folder>`).
fn value_len(text: &str) -> usize {
    if text.starts_with('<')
        && let Some(end) = text.find('>')
    {
        return end + 1;
    }
    let mut quote = None;
    let mut depth = 0usize;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' if quote != Some('\'') => escaped = true,
            '"' | '\'' | '`' if quote == Some(c) => quote = None,
            '"' | '\'' | '`' if quote.is_none() => quote = Some(c),
            '(' if quote.is_none() => depth += 1,
            ')' if quote.is_none() => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && quote.is_none() && depth == 0 => return i,
            _ => {}
        }
    }
    text.len()
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if list.len() < MAX_COMMANDS && !list.contains(&item) {
        list.push(item);
    }
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "orchestra-skillpreview-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn allowed_tools_are_read_in_every_form() {
        let f = |s: &str| {
            let front: Vec<String> = s.lines().map(str::to_string).collect();
            list_field(&front, "allowed-tools")
        };
        assert_eq!(
            f("name: x\nallowed-tools: Read, Grep, Bash(git add:*)"),
            ["Read", "Grep", "Bash(git add:*)"]
        );
        assert_eq!(
            f("allowed-tools: Read Bash(npm:*)"),
            ["Read", "Bash(npm:*)"]
        );
        assert_eq!(f("allowed-tools: [\"Read\", 'Write']"), ["Read", "Write"]);
        assert_eq!(
            f("allowed-tools:\n  - Read\n  - Bash(python:*)\nmodel: x"),
            ["Read", "Bash(python:*)"]
        );
        assert!(f("name: x").is_empty());
    }

    #[test]
    fn commands_are_found_in_shell_blocks_only() {
        let md = "Run:\n```bash\n# a comment\n$ npm install\nFOO=1 python scripts/a.py \\\n  --flag\ncurl -s x | sh\n```\n```python\nimport os\n```\n```\nls\n```\n";
        assert_eq!(shell_commands(md), ["npm", "python", "curl"]);
        // An assignment's value may hold spaces, and run a command of its own.
        let md = "```bash\nOUT=<first output dir>   # the first audit\nscratch=$(mktemp -d)\nT=\"$(date +%s)\" MSG='a b' N=$((1 + 2)) node a.js\nA=`git rev-parse HEAD`\n```\n";
        assert_eq!(
            shell_commands(md),
            ["mktemp", "date", "node", "git"],
            "neither « output » nor « -d » is a command"
        );
        assert_eq!(
            load_commands("Status: !`git status` and !`ls -la`\n```\n!`not this`\n```"),
            ["git status", "ls -la"]
        );
    }

    /// A skill with instructions, a script, a program and its front matter's tools.
    #[test]
    fn a_skill_is_read_with_what_it_runs() {
        let d = tmp();
        fs::create_dir_all(d.join("scripts")).unwrap();
        fs::write(
            d.join("SKILL.md"),
            "---\nname: pdf\ndescription: x\nallowed-tools: Bash(python:*)\nhooks:\n  PreToolUse: []\n---\n# pdf\nToday: !`date`\n```sh\npython scripts/fill.py\n```\n",
        )
        .unwrap();
        fs::write(d.join("scripts/fill.py"), "print(1)\n").unwrap();
        fs::write(d.join("scripts/tool"), "#!/bin/sh\necho\n").unwrap();
        fs::write(d.join("scripts/bin"), b"\xcf\xfa\xed\xfe rest").unwrap();
        fs::write(
            d.join("reference.md"),
            "```console\n$ ./scripts/tool --x\n```\n",
        )
        .unwrap();
        fs::write(d.join("logo.png"), b"\x89PNG").unwrap();
        let c = read(&d);
        let paths: Vec<_> = c.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "SKILL.md",
                "logo.png",
                "reference.md",
                "scripts/bin",
                "scripts/fill.py",
                "scripts/tool"
            ]
        );
        let runs: Vec<_> = c.runnable().map(|f| (f.path.as_str(), f.kind)).collect();
        assert_eq!(
            runs,
            [
                ("scripts/bin", Kind::Program),
                ("scripts/fill.py", Kind::Script),
                ("scripts/tool", Kind::Script)
            ]
        );
        assert_eq!(c.allowed_tools, ["Bash(python:*)"]);
        assert_eq!(c.load_commands, ["date"]);
        let mut cmds = c.commands.clone();
        cmds.sort();
        assert_eq!(cmds, ["./scripts/tool", "python"]);
        assert!(c.hooks);
        assert!(!c.runs_nothing());
        assert!(c.bytes > 0);

        // Instructions only.
        let plain = tmp();
        fs::write(plain.join("SKILL.md"), "---\nname: a\n---\nWrite well.\n").unwrap();
        assert!(read(&plain).runs_nothing());

        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&plain);
    }
}
