//! The AIs in a terminal that Orchestra doesn't know (`agents`), added by hand in Settings ›
//! AIs and accounts: a name, the command that opens it, the one that does a single task, its
//! MCP file. Neither its conversations nor its use are read, and no session of it starts alone.
//! Its commands are the person's own: each run is confirmed, with the whole command shown.

use serde::{Deserialize, Serialize};

/// Where the task goes in `OwnAi::one_run`.
pub const TASK: &str = "{consigne}";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnAi {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Opens it to talk with it (`monia`).
    #[serde(default)]
    pub command: String,
    /// Does one task and ends (`monia run {consigne}`); empty: it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub one_run: String,
    /// Its MCP servers' file, a JSON `mcpServers` object, where Orchestra is written; empty:
    /// it isn't plugged in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mcp_file: String,
}

/// A command as it is run, and the text typed into it once it has started.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub cmd: String,
    pub input: Option<String>,
}

/// Whether `text` ends inside a quoted part.
fn in_quotes(text: &str) -> bool {
    let mut open = None;
    for c in text.chars() {
        match open {
            Some(q) if q == c => open = None,
            None if c == '"' || c == '\'' => open = Some(c),
            _ => {}
        }
    }
    open.is_some()
}

/// `one_run` with its place for the task bare: the quotes around it go, since the task is
/// quoted when it is put there.
fn bare(one_run: &str) -> String {
    let one_run = one_run.replace(&format!("\"{TASK}\""), TASK);
    one_run.replace(&format!("'{TASK}'"), TASK)
}

impl OwnAi {
    /// The key a space's rules know it by (`space::Space::may_run`): in none of their lists.
    pub fn key(&self) -> String {
        format!("own:{}", self.id)
    }

    /// Its fields without the spaces around, or what is wrong with them.
    pub fn checked(&self) -> Result<OwnAi, String> {
        let ai = OwnAi {
            id: self.id.clone(),
            name: self.name.trim().to_string(),
            command: self.command.trim().to_string(),
            one_run: bare(self.one_run.trim()),
            mcp_file: self.mcp_file.trim().to_string(),
        };
        let all = [&ai.name, &ai.command, &ai.one_run, &ai.mcp_file];
        let file = crate::project::normalize_folder(&ai.mcp_file);
        let wrong = if ai.name.is_empty() || ai.command.is_empty() {
            crate::tr!("Écris au moins un nom et une commande.", "Write at least a name and a command.")
        } else if all.iter().any(|s| s.chars().any(char::is_control)) {
            crate::tr!("Chaque champ tient sur une ligne.", "Each field is a single line.")
        } else if !ai.one_run.is_empty() && ai.one_run.matches(TASK).count() != 1 {
            crate::tr!(
                "La commande pour une seule tâche doit contenir {consigne} une fois, là où va la tâche.",
                "The command for a single task must hold {consigne} once, where the task goes."
            )
        } else if ai.one_run.split(TASK).next().is_some_and(in_quotes) {
            crate::tr!(
                "{consigne} ne peut pas être au milieu d'un texte entre guillemets.",
                "{consigne} can't be in the middle of a quoted text."
            )
        } else if !ai.mcp_file.is_empty()
            && (!file.is_absolute() || file.extension().is_none_or(|e| e != "json"))
        {
            crate::tr!(
                "Le fichier MCP est un chemin complet vers un fichier .json (liste « mcpServers »).",
                "The MCP file is a full path to a .json file (an « mcpServers » list)."
            )
        } else {
            return Ok(ai);
        };
        Err(wrong.to_string())
    }

    /// What runs to open it, or for `task` when there is one: its command for a single task,
    /// else the task typed in once it has started.
    pub fn run(&self, task: Option<&str>) -> Run {
        let one_run = bare(&self.one_run);
        match (task, one_run.split_once(TASK)) {
            (Some(t), Some((before, after))) => Run {
                cmd: format!("{before}{}{after}", crate::sessions::launch_quote(t)),
                input: None,
            },
            _ => Run {
                cmd: self.command.clone(),
                input: task.map(str::to_string),
            },
        }
    }

    /// Asked before each run: the command, in full but for the task's text.
    pub fn question(&self, for_task: bool) -> String {
        let cmd = if for_task && !self.one_run.is_empty() { &self.one_run } else { &self.command };
        crate::trf!(
            "Lancer cette commande dans le dossier du projet ?\n{cmd}",
            "Run this command in the project's folder?\n{cmd}"
        )
    }

    /// Orchestra's MCP server written in its file. None: it has no such file.
    pub fn plug(&self) -> Option<Result<(), String>> {
        let file = (!self.mcp_file.is_empty())
            .then(|| crate::project::normalize_folder(&self.mcp_file))?;
        let exe = std::env::current_exe().unwrap_or_default();
        Some(match crate::setup::plug_json(&file, &exe) {
            crate::setup::Outcome::Failed(why) => Err(why),
            _ => Ok(()),
        })
    }

    /// Orchestra's server taken out of its file.
    pub fn unplug(&self) -> Result<(), String> {
        if self.mcp_file.is_empty() {
            return Ok(());
        }
        crate::setup::unplug_json(&crate::project::normalize_folder(&self.mcp_file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ai(command: &str, one_run: &str, mcp_file: &str) -> OwnAi {
        OwnAi {
            id: "x".into(),
            name: " Mon IA ".into(),
            command: command.into(),
            one_run: one_run.into(),
            mcp_file: mcp_file.into(),
        }
    }

    #[test]
    fn the_task_takes_its_place_as_one_argument() {
        for one_run in ["monia run {consigne} --fin", "monia run \"{consigne}\" --fin"] {
            let a = ai("monia", one_run, "").checked().unwrap();
            assert_eq!(a.name, "Mon IA");
            let quoted = crate::sessions::launch_quote("l'état; rm -rf \"$HOME\"");
            let run = a.run(Some("l'état; rm -rf \"$HOME\""));
            assert_eq!(run.cmd, format!("monia run {quoted} --fin"));
            assert_eq!(run.input, None);
            assert_eq!(a.run(None).cmd, "monia");
            assert!(a.question(true).ends_with("monia run {consigne} --fin"));
        }
        // Without such a command, the task is typed in.
        let run = ai("monia", "", "").run(Some("Fais x"));
        assert_eq!((run.cmd.as_str(), run.input.as_deref()), ("monia", Some("Fais x")));
    }

    #[test]
    fn what_cant_run_is_refused() {
        for (command, one_run, file) in [
            ("", "", ""),
            ("monia\nrm x", "", ""),
            ("monia", "monia run", ""),
            ("monia", "monia {consigne} {consigne}", ""),
            ("monia", "sh -c \"monia {consigne}\"", ""),
            ("monia", "", "mcp.json"),
            ("monia", "", "~/.monia/config.toml"),
        ] {
            assert!(ai(command, one_run, file).checked().is_err(), "{command:?} {one_run} {file}");
        }
        assert!(ai("monia", "", "~/.monia/mcp.json").checked().is_ok());
    }

    #[test]
    fn it_is_plugged_in_its_file_and_taken_out_of_it() {
        let dir = std::env::temp_dir().join(format!("orch-own-{}", uuid::Uuid::new_v4().simple()));
        let file = dir.join("mcp.json");
        let a = ai("monia", "", &file.display().to_string());
        assert_eq!(ai("monia", "", "").plug(), None);
        assert_eq!(a.unplug(), Ok(()), "no file yet");
        assert_eq!(a.plug(), Some(Ok(())));
        let read = || std::fs::read_to_string(&file).unwrap();
        assert!(read().contains("orchestra"));
        assert_eq!(a.unplug(), Ok(()));
        assert!(!read().contains("orchestra"));
        // Not JSON: left as it is.
        std::fs::write(&file, "// à moi").unwrap();
        assert!(matches!(a.plug(), Some(Err(_))) && a.unplug().is_err());
        assert_eq!(read(), "// à moi");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Kept in the settings under these names, for good.
    #[test]
    fn it_is_kept_in_the_settings() {
        let kept = r#"{"own_ais":[{"id":"x","name":"Mon IA","command":"monia","one_run":"monia run {consigne}","mcp_file":"~/m.json"}]}"#;
        let s: crate::model::Settings = serde_json::from_str(kept).unwrap();
        assert_eq!(s.own_ais, [ai("monia", "monia run {consigne}", "~/m.json").checked().unwrap()]);
        let again = serde_json::to_value(&s).unwrap();
        assert_eq!(again["own_ais"], serde_json::from_str::<serde_json::Value>(kept).unwrap()["own_ais"]);
        assert!(serde_json::to_value(crate::model::Settings::default()).unwrap().get("own_ais").is_none());
    }
}
