//! The skills installed on this computer, read from the AIs' own skill folders — no network.
//!
//! A skill is a folder holding a `SKILL.md` file (a YAML front matter with its `name` and
//! `description`, then instructions), sometimes with scripts and references next to it. Each
//! AI reads its own folders:
//!
//! | AI          | all projects                                   | one project       |
//! |-------------|------------------------------------------------|-------------------|
//! | Claude Code | `~/.claude/skills` (or `$CLAUDE_CONFIG_DIR`)   | `.claude/skills`  |
//! | Codex       | `~/.codex/skills` (or `$CODEX_HOME`), `~/.agents/skills` | `.agents/skills` |
//! | Copilot CLI | `~/.copilot/skills`                            | `.github/skills`  |
//! | Gemini CLI  | `~/.gemini/skills`, `~/.agents/skills`         | `.gemini/skills`, `.agents/skills` |
//!
//! A folder read by several AIs is listed once with all of them; the same skill name copied
//! into several AIs' folders at the same scope, from the same origin, is one skill too, with
//! each of its copies.
//! Nothing here writes. Adding a skill into Orchestra's own folder is in `github.rs` (from
//! GitHub) and `local.rs` (from a folder of this computer); switching one on, for all projects
//! or one project, in `link.rs`; deleting any of them, through the trash, in `bin.rs`.

pub mod assign;
pub mod auto;
pub mod autonomous;
pub mod bin;
pub mod catalog;
pub mod category;
pub mod cleanup;
pub mod consent;
pub mod github;
pub mod lesson;
pub mod link;
pub mod loads;
pub mod local;
pub mod monthly;
pub mod overlap;
pub mod packs;
pub mod picker;
pub mod preview;
pub mod recommend;
pub mod scan;
pub mod shelf;
pub mod signals;
pub mod suggest;
pub mod trust;
pub mod update;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The AIs whose skill folders are read (Mistral Vibe has none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Agent {
    ClaudeCode,
    Codex,
    Copilot,
    Gemini,
}

impl Agent {
    pub const ALL: [Agent; 4] = [
        Agent::ClaudeCode,
        Agent::Codex,
        Agent::Copilot,
        Agent::Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Agent::ClaudeCode => "Claude Code",
            Agent::Codex => "Codex",
            Agent::Copilot => "Copilot",
            Agent::Gemini => "Gemini",
        }
    }

    fn spec(self) -> &'static crate::agents::AgentSpec {
        use crate::auto::Agent as Cli;
        match self {
            Agent::ClaudeCode => Cli::ClaudeCode,
            Agent::Codex => Cli::Codex,
            Agent::Copilot => Cli::Copilot,
            Agent::Gemini => Cli::Antigravity,
        }
        .spec()
    }

    /// The folders this AI reads the skills of all projects from, `home` being the person's.
    fn user_roots(self, home: &Path, env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
        let spec = self.spec();
        let moved = spec
            .home_var
            .and_then(env)
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from);
        spec.user_skills
            .iter()
            .map(|folder| match (&moved, Path::new(folder).strip_prefix(spec.home)) {
                // Inside its configuration folder, which its variable moves.
                (Some(dir), Ok(inside)) => dir.join(inside),
                _ => home.join(folder),
            })
            .collect()
    }

    /// The folders, inside a project's folder, this AI reads that project's skills from.
    fn project_roots(self) -> &'static [&'static str] {
        self.spec().project_skills
    }
}

/// Where a skill applies.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    /// In the person's own folders: every project.
    Global,
    /// In a project's folder: that project only (its page id and title).
    Project { id: String, title: String },
}

/// Who put the skill there, when it's not the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    Installed,
    /// Shipped with the AI itself (Codex's `.system` folder).
    BuiltIn,
    /// Brought by the person's Claude account (Claude Code's `synced` folder).
    Synced,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub name: String,
    /// One paragraph; empty when the `SKILL.md` gives none.
    pub description: String,
    pub scope: Scope,
    /// The AIs that read it, in `Agent::ALL` order.
    pub agents: Vec<Agent>,
    /// Its folder(s): one per copy.
    pub paths: Vec<PathBuf>,
    pub origin: Origin,
}

/// A project whose folder may hold skills: its page id, title and folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectFolder {
    pub id: String,
    pub title: String,
    pub folder: PathBuf,
}

/// The skills of this computer: those of all projects first, then each project's, by name.
/// The skills of Orchestra switched on (`link.rs`) are left out: they are listed with
/// Orchestra's own.
pub fn installed(projects: &[ProjectFolder]) -> Vec<Skill> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let store = github::store_dir();
    scan(&home, &|v| std::env::var(v).ok(), projects, Some(&store))
}

/// How many folders deep under a skills folder a `SKILL.md` is looked for: the usual
/// `<root>/<skill>`, Codex's `<root>/.system/<skill>` and Claude's `<root>/synced/<id>/<skill>`.
const DEPTH: usize = 3;
/// At most this many skills per folder, so a mistaken folder can't freeze the window.
const MAX_PER_ROOT: usize = 300;

/// The folders the AIs read skills from, as they really are (links followed), each once per
/// scope with the AIs that read it, whether it exists or not.
fn roots(
    home: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    projects: &[ProjectFolder],
) -> Vec<(PathBuf, Scope, Vec<Agent>)> {
    let mut roots: Vec<(PathBuf, Scope, Vec<Agent>)> = Vec::new();
    let mut add = |root: PathBuf, scope: Scope, agent: Agent| {
        let key = fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        if let Some(r) = roots.iter_mut().find(|(p, s, _)| *p == key && *s == scope) {
            if !r.2.contains(&agent) {
                r.2.push(agent);
            }
        } else {
            roots.push((key, scope, vec![agent]));
        }
    };
    for agent in Agent::ALL {
        for root in agent.user_roots(home, env) {
            add(root, Scope::Global, agent);
        }
    }
    for p in projects {
        if p.folder.as_os_str().is_empty() || p.folder == home {
            continue;
        }
        let scope = Scope::Project {
            id: p.id.clone(),
            title: p.title.clone(),
        };
        for agent in Agent::ALL {
            for rel in agent.project_roots() {
                add(p.folder.join(rel), scope.clone(), agent);
            }
        }
    }
    roots
}

/// `store`: Orchestra's own skills folder, whose links (its skills switched on) are skipped,
/// so that a skill of the person's of the same name isn't merged with them.
pub fn scan(
    home: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    projects: &[ProjectFolder],
    store: Option<&Path>,
) -> Vec<Skill> {
    // Copies of one name from different origins (Codex's own and the account's) stay apart:
    // they may differ, and only one of them is the person's to manage.
    let mut by_name: BTreeMap<(Scope, String, Origin), Skill> = BTreeMap::new();
    for (root, scope, agents) in roots(home, env, projects) {
        if !root.is_dir() {
            continue;
        }
        let mut found = Vec::new();
        skill_dirs(&root, DEPTH, &mut found);
        for dir in found.into_iter().take(MAX_PER_ROOT) {
            if store.is_some_and(|s| link::points_into(&dir, s)) {
                continue;
            }
            let text = fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
            let (name, description) = front_matter(&text);
            let name = name.unwrap_or_else(|| {
                dir.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            let origin = origin(&root, &dir);
            let skill = by_name
                .entry((scope.clone(), name.to_lowercase(), origin))
                .or_insert_with(|| Skill {
                    name: name.clone(),
                    description: description.clone().unwrap_or_default(),
                    scope: scope.clone(),
                    agents: Vec::new(),
                    paths: Vec::new(),
                    origin,
                });
            for a in &agents {
                if !skill.agents.contains(a) {
                    skill.agents.push(*a);
                }
            }
            skill.agents.sort();
            if !skill.paths.contains(&dir) {
                skill.paths.push(dir);
            }
            if skill.description.is_empty()
                && let Some(d) = description
            {
                skill.description = d;
            }
        }
    }
    by_name.into_values().collect()
}

/// The folders holding a `SKILL.md` under `dir`, `depth` levels down at most. A skill's own
/// sub-folders aren't searched; hidden folders are skipped (a trash, a sync's working copy),
/// except Codex's `.system`. Links are followed, the depth keeps loops short.
fn skill_dirs(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth == 0 || found.len() >= MAX_PER_ROOT {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut subs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            (!name.starts_with('.') || name == ".system") && name != "node_modules" && p.is_dir()
        })
        .collect();
    subs.sort();
    for sub in subs {
        if sub.join("SKILL.md").is_file() {
            found.push(sub);
        } else {
            skill_dirs(&sub, depth - 1, found);
        }
    }
}

fn origin(root: &Path, dir: &Path) -> Origin {
    let first = dir
        .strip_prefix(root)
        .ok()
        .and_then(|rel| rel.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    match first.as_str() {
        ".system" => Origin::BuiltIn,
        "synced" => Origin::Synced,
        _ => Origin::Installed,
    }
}

/// The `name` and `description` of a `SKILL.md`'s front matter (between its first two `---`
/// lines), quotes removed; a folded (`>`) or literal (`|`) value is joined on one line.
pub fn front_matter(text: &str) -> (Option<String>, Option<String>) {
    (front_value(text, "name"), front_value(text, "description"))
}

/// Whether a `SKILL.md` asks Claude Code never to start the skill by itself: only the person
/// does, by typing its name.
pub fn only_on_request(text: &str) -> bool {
    front_value(text, "disable-model-invocation").as_deref() == Some("true")
}

/// The value of `key` in a `SKILL.md`'s front matter, read as `front_matter` does.
fn front_value(text: &str, key: &str) -> Option<String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim) != Some("---") {
        return None;
    }
    let body: Vec<&str> = lines.take_while(|l| l.trim() != "---").collect();
    let i = body.iter().position(|l| {
        l.strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with(':'))
    })?;
    let raw = body[i][key.len()..].trim_start()[1..].trim();
    let v = if raw.is_empty() || raw.starts_with('>') || raw.starts_with('|') {
        body[i + 1..]
            .iter()
            .take_while(|l| l.is_empty() || l.starts_with(' ') || l.starts_with('\t'))
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        unquote(raw)
    };
    (!v.is_empty()).then_some(v)
}

fn unquote(s: &str) -> String {
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            let inner = &s[1..s.len() - 1];
            return if q == '\'' {
                inner.replace("''", "'")
            } else {
                inner.replace("\\\"", "\"")
            };
        }
    }
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(dir: &Path, name: &str, desc: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {desc}\n---\n\n# {name}\n"),
        )
        .unwrap();
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "orchestra-skills-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_skill_can_wait_to_be_asked_for() {
        assert!(only_on_request(
            "---\nname: teach\ndisable-model-invocation: true\n---\n"
        ));
        assert!(!only_on_request("---\nname: teach\n---\ndisable-model-invocation: true"));
    }

    #[test]
    fn the_front_matter_gives_the_name_and_description() {
        assert_eq!(
            front_matter("---\nname: pdf\ndescription: \"Lit et écrit des PDF\"\n---\n# x"),
            (Some("pdf".into()), Some("Lit et écrit des PDF".into()))
        );
        assert_eq!(
            front_matter("---\nname: 'it''s'\ndescription: >\n  Deux\n  lignes\nlicense: MIT\n---"),
            (Some("it's".into()), Some("Deux lignes".into()))
        );
        assert_eq!(front_matter("# Sans en-tête"), (None, None));
        // A key that merely starts like another one isn't taken for it.
        assert_eq!(
            front_matter("---\nnamespace: a\nname: b\n---").0,
            Some("b".into())
        );
    }

    #[test]
    fn skills_are_listed_with_their_scope_and_ais() {
        let home = tmp("home");
        skill(&home.join(".claude/skills/pdf"), "pdf", "PDF");
        // The same skill copied for Codex: one skill, two AIs, two copies.
        skill(&home.join(".codex/skills/pdf"), "pdf", "PDF");
        skill(
            &home.join(".codex/skills/.system/imagegen"),
            "imagegen",
            "Images",
        );
        // One name shipped with Codex and brought by the account: two skills.
        skill(
            &home.join(".codex/skills/.system/creator"),
            "creator",
            "Codex",
        );
        skill(
            &home.join(".claude/skills/synced/abc/creator"),
            "creator",
            "Claude",
        );
        skill(&home.join(".claude/skills/synced/abc/docx"), "docx", "Word");
        // In the trash: not installed.
        skill(&home.join(".claude/skills/.trash/1/old"), "old", "Old");
        // Read by both Codex and Gemini.
        skill(&home.join(".agents/skills/shared"), "shared", "Both");
        let proj = tmp("proj");
        skill(&proj.join(".claude/skills/release"), "release", "Publier");
        skill(&proj.join(".github/skills/release"), "release", "Publier");
        let projects = [ProjectFolder {
            id: "p1".into(),
            title: "Orchestra".into(),
            folder: proj.clone(),
        }];
        let got = scan(&home, &|_| None, &projects, None);
        let find = |n: &str| got.iter().find(|s| s.name == n).cloned();

        let pdf = find("pdf").unwrap();
        assert_eq!(pdf.scope, Scope::Global);
        assert_eq!(pdf.agents, vec![Agent::ClaudeCode, Agent::Codex]);
        assert_eq!(pdf.paths.len(), 2);
        assert_eq!(find("imagegen").unwrap().origin, Origin::BuiltIn);
        assert_eq!(find("docx").unwrap().origin, Origin::Synced);
        assert!(find("old").is_none());
        let creators: Vec<_> = got.iter().filter(|s| s.name == "creator").collect();
        assert_eq!(creators.len(), 2);
        assert!(
            creators
                .iter()
                .any(|s| s.agents == [Agent::Codex] && s.origin == Origin::BuiltIn)
        );
        assert!(
            creators
                .iter()
                .any(|s| s.agents == [Agent::ClaudeCode] && s.origin == Origin::Synced)
        );
        assert_eq!(
            find("shared").unwrap().agents,
            vec![Agent::Codex, Agent::Gemini]
        );
        let release = find("release").unwrap();
        assert_eq!(
            release.scope,
            Scope::Project {
                id: "p1".into(),
                title: "Orchestra".into()
            }
        );
        assert_eq!(release.agents, vec![Agent::ClaudeCode, Agent::Copilot]);
        // All projects' skills come before a project's.
        assert_eq!(got.last().unwrap().name, "release");

        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&proj);
    }

    #[test]
    fn the_config_folders_follow_their_variables() {
        let home = tmp("home2");
        let claude = tmp("claude");
        skill(&claude.join("skills/notes"), "notes", "");
        let env = |v: &str| (v == "CLAUDE_CONFIG_DIR").then(|| claude.display().to_string());
        let got = scan(&home, &env, &[], None);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "notes");
        assert_eq!(got[0].description, "");
        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&claude);
    }
}
