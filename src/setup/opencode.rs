//! OpenCode's MCP servers: `mcp.servers` of its global settings, a JSON file that may hold
//! comments (`opencode.jsonc`). Its own `mcp add` writes there and keeps them; it has no
//! `mcp remove`.

use super::{NAME, Outcome, cli, current_home, same_program};
use crate::agents::AgentSpec;
use crate::auto::Agent;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The file OpenCode reads and writes: `opencode.json` first, as its `mcp add` does.
fn file_in(home: &Path) -> PathBuf {
    let json = home.join("opencode.json");
    let jsonc = home.join("opencode.jsonc");
    if !json.exists() && jsonc.exists() {
        jsonc
    } else {
        json
    }
}

fn file() -> PathBuf {
    file_in(&current_home(Agent::OpenCode))
}

/// `text` without its comments and trailing commas, which JSON refuses.
fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|c| *c != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            ('}' | ']', _) => {
                let kept = out.trim_end();
                if let Some(before) = kept.strip_suffix(',') {
                    out.truncate(before.len());
                }
                out.push(c);
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    out
}

/// The program Orchestra's entry starts, in the text of the settings.
pub(super) fn entry_command(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(&plain_json(text)).ok()?;
    let command = v["mcp"]["servers"][NAME]["command"][0].as_str()?;
    (!command.is_empty()).then(|| command.to_string())
}

pub(super) fn registered() -> Option<String> {
    entry_command(&std::fs::read_to_string(file()).ok()?)
}

/// The major version in what `opencode --version` prints (« opencode v2.6.7 », « 1.19.6 »).
fn major(said: &str) -> Option<u32> {
    let number = said.split_whitespace().last()?.trim_start_matches('v');
    number.split('.').next()?.parse().ok()
}

pub(super) fn plug(bin: &Path, exe: &Path, path: &str) -> Outcome {
    let before = registered();
    if before.as_deref().is_some_and(|c| same_program(c, exe)) {
        return Outcome::AlreadyThere;
    }
    // Version 1 keeps its servers elsewhere in the same file, and refuses what version 2 writes.
    match cli(bin, &["--version"], path).map(|v| major(&v)) {
        Ok(Some(v)) if v >= 2 => {}
        Ok(_) => {
            return Outcome::Failed(
                crate::tr!(
                    "OpenCode 2 est nécessaire : mettez OpenCode à jour, puis réessayez",
                    "OpenCode 2 is needed: update OpenCode, then try again"
                )
                .into(),
            );
        }
        Err(e) => return Outcome::Failed(e),
    }
    let program = exe.display().to_string();
    let mut add = AgentSpec::of(Agent::OpenCode).mcp.add_args(NAME);
    add.extend([program.as_str(), "mcp"]);
    match cli(bin, &add, path) {
        Ok(_) if before.is_some() => Outcome::Updated,
        Ok(_) => Outcome::Added,
        Err(e) => Outcome::Failed(e),
    }
}

pub(super) fn unplug() -> Result<(), String> {
    unplug_in(&file())
}

fn unplug_in(file: &Path) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(());
    };
    let by_hand = || {
        crate::trf!(
            "{} contient des commentaires : retirez-y « {NAME} » à la main, sous mcp › servers",
            "{} holds comments: take « {NAME} » out of it by hand, under mcp › servers",
            file.display()
        )
    };
    let Ok(mut v) = serde_json::from_str::<Value>(&text) else {
        // Written again, it would lose the person's comments.
        return match serde_json::from_str::<Value>(&plain_json(&text)) {
            Ok(v) if v["mcp"]["servers"].get(NAME).is_none() => Ok(()),
            _ => Err(by_hand()),
        };
    };
    let gone = v
        .pointer_mut("/mcp/servers")
        .and_then(Value::as_object_mut)
        .and_then(|servers| servers.remove(NAME));
    if gone.is_none() {
        return Ok(());
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    std::fs::write(file, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As OpenCode 2.6.7 leaves it after `mcp add`, in a file with comments.
    const COMMENTED: &str = r#"{
  // mon choix, voir https://opencode.ai
  "model": "opencode/big-pickle", /* un "autre" */
  "mcp": {
    "servers": {
      "orchestra": { "type": "local", "command": ["/a/orchestra", "mcp",], },
    }
  },
}
"#;

    #[test]
    fn reads_its_settings_with_comments() {
        assert_eq!(entry_command(COMMENTED), Some("/a/orchestra".into()));
        assert_eq!(entry_command("{}"), None);
        assert_eq!(entry_command(""), None);
        // Signs of a comment inside a text are text.
        let v: Value =
            serde_json::from_str(&plain_json(r#"{"a": "x//y /* z */ \" ,}",}"#)).unwrap();
        assert_eq!(v["a"], "x//y /* z */ \" ,}");
    }

    #[test]
    fn tells_version_1_from_version_2() {
        assert_eq!(major("opencode v2.6.7\n"), Some(2));
        assert_eq!(major("1.19.6\n"), Some(1));
        assert_eq!(major(""), None);
    }

    #[test]
    fn takes_out_its_entry_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("orch-oc-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(file_in(&dir), dir.join("opencode.json"));
        let commented = dir.join("opencode.jsonc");
        std::fs::write(&commented, COMMENTED).unwrap();
        assert_eq!(file_in(&dir), commented);
        // Left as it is, and said.
        assert!(unplug_in(&commented).is_err());
        assert_eq!(std::fs::read_to_string(&commented).unwrap(), COMMENTED);
        let plain = dir.join("opencode.json");
        std::fs::write(
            &plain,
            r#"{"model":"a/b","mcp":{"servers":{"orchestra":{"command":["/a"]},"mien":{"command":["/b"]}}}}"#,
        )
        .unwrap();
        assert_eq!(file_in(&dir), plain);
        unplug_in(&plain).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&plain).unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"model":"a/b","mcp":{"servers":{"mien":{"command":["/b"]}}}})
        );
        unplug_in(&dir.join("absent.json")).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
