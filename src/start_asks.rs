//! What the start of an autonomous session asks the person, in the inbox: to switch the module
//! « Apps Craft » on for a project whose tasks need it, and to allow the skills of a team that
//! its sessions work without. One message as long as nothing changed: a session's start only
//! writes another for a new task or a new skill, in the place of the unread one.
//!
//! The drawing apps of the Design team are proposed here too, once and for all on this
//! computer: at the first task given to that team, before any session (`design_ask`).
//!
//! What was told and what the person refused is kept in `<data>/start-asks.json`, on this
//! computer only: skills are allowed by computer, and the workspace's projects are shared.
//! Only the person's clicks change it (`app/orch_ui/inbox/asks.rs`), never a tool of the MCP
//! server.

use crate::model::{InboxMsg, Team, Workspace, new_id, now_ms};
use crate::project::{Project, Step, StepStatus};
use crate::skills::consent::Consent;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The titles of these messages, in both languages: those written before they had buttons are
/// known by them.
const CRAFT_TITLES: [&str; 2] = [
    "Apps Craft : activer le module ?",
    "Crafting Apps: switch the module on?",
];
const SKILLS_TITLES: [&str; 2] = ["Skills de l'équipe non utilisés", "Team skills not used"];

/// What a message asks, kept with it for its buttons.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    Craft(Craft),
    Skills(Skills),
    Design(Design),
    Mockups(Mockups),
    Picker(Picker),
    /// « Autoriser le skill … ? », for the message's project. What was asked and answered is
    /// kept apart (`skills::consent`).
    Consent(Consent),
}

/// « Skills : chaque projet a son réglage », told once (`skills::picker`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Picker {
    /// The projects « Passer en Manuel » changed, by page id, for « Annuler ».
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub changed: Vec<String>,
}

/// The kind of the messages about mockups to choose.
pub const MOCKUPS_KIND: &str = "maquettes";

/// « Une maquette à choisir », for a step of the message's project. Where the choice stands is
/// the step's (`Step::mockups`), read each time the message is shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mockups {
    #[serde(default)]
    pub step: String,
    #[serde(default)]
    pub title: String,
    /// The team was asked for a single one.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub single: bool,
}

/// « Équipe Design : installer ses apps de dessin ? ».
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Design {
    /// The first task given to the team.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub task: Option<Task>,
    /// « Sans ces apps ».
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub declined: bool,
}

/// « Apps Craft : activer le module ? », for the message's project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Craft {
    /// The tasks that ask for a file these apps make.
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub tasks: Vec<Task>,
    /// « Non merci ».
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub declined: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    #[serde(default)]
    pub title: String,
}

/// « Skills de l'équipe non utilisés ».
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skills {
    /// The team's id, and its name at the time.
    #[serde(default)]
    pub team: String,
    #[serde(default)]
    pub name: String,
    /// The names of the skills its sessions work without.
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub skills: Vec<String>,
}

/// What is known of the proposal of « Apps Craft » in a project: ids of its tasks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct KnownCraft {
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    told: Vec<String>,
    /// Those of the messages answered « Non merci ».
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    declined: Vec<String>,
}

impl KnownCraft {
    /// The tasks to tell, none when the last message said it all. `asking`: those that ask for
    /// a file now; `there`: whether the project still has a task.
    fn look(&mut self, asking: Vec<Task>, there: impl Fn(&str) -> bool) -> Vec<Task> {
        self.told.retain(|id| there(id));
        self.declined.retain(|id| there(id));
        let mut left = asking;
        left.retain(|t| !self.declined.contains(&t.id));
        if left.iter().all(|t| self.told.contains(&t.id)) {
            return Vec::new();
        }
        for t in &left {
            if !self.told.contains(&t.id) {
                self.told.push(t.id.clone());
            }
        }
        left
    }

    fn decline(&mut self, tasks: &[Task], no: bool) {
        self.declined.retain(|id| !tasks.iter().any(|t| t.id == *id));
        if no {
            self.declined.extend(tasks.iter().map(|t| t.id.clone()));
        }
    }
}

/// What is known of the skills a team's sessions work without, by name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct KnownSkills {
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    told: Vec<String>,
    /// « Garder ainsi ».
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    kept: Vec<String>,
}

fn has(list: &[String], name: &str) -> bool {
    list.iter().any(|x| x.eq_ignore_ascii_case(name))
}

impl KnownSkills {
    /// The skills to tell, none when the last message said it all. `left`: those the team's
    /// sessions work without now.
    fn look(&mut self, left: Vec<String>) -> Vec<String> {
        // Allowed since, then no longer (a new version): told again, whatever was chosen.
        self.told.retain(|n| has(&left, n));
        self.kept.retain(|n| has(&left, n));
        let mut waiting: Vec<String> = Vec::new();
        for n in left {
            if !has(&self.kept, &n) && !has(&waiting, &n) {
                waiting.push(n);
            }
        }
        if waiting.iter().all(|n| has(&self.told, n)) {
            return Vec::new();
        }
        for n in &waiting {
            if !has(&self.told, n) {
                self.told.push(n.clone());
            }
        }
        waiting
    }

    fn keep(&mut self, name: &str, yes: bool) {
        self.kept.retain(|n| !n.eq_ignore_ascii_case(name));
        if yes {
            self.kept.push(name.to_string());
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Known {
    /// By the project's page id.
    #[serde(default, deserialize_with = "crate::lenient::map")]
    craft: BTreeMap<String, KnownCraft>,
    /// By space and team (`team_key`).
    #[serde(default, deserialize_with = "crate::lenient::map")]
    skills: BTreeMap<String, KnownSkills>,
    /// The apps of the Design team were proposed: never again, whatever the answer.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    design_told: bool,
}

/// The teams made with each space have the same ids everywhere.
fn team_key(team: &str) -> String {
    format!("{}/{team}", crate::store::space_id())
}

fn file() -> PathBuf {
    crate::store::data_dir().join("start-asks.json")
}

fn load(file: &Path) -> Known {
    let read = std::fs::read(file).ok();
    read.and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Changes what is known: what `change` gives, and whether it was saved.
fn change<R>(file: &Path, change: impl FnOnce(&mut Known) -> R) -> (R, Result<(), String>) {
    let _lock = crate::store::lock_file(file);
    let before = load(file);
    let mut known = before.clone();
    let out = change(&mut known);
    if known == before {
        return (out, Ok(()));
    }
    let saved = serde_json::to_string_pretty(&known)
        .map_err(|e| e.to_string())
        .and_then(|json| {
            crate::store::write_atomic(file, json.as_bytes()).map_err(|e| e.to_string())
        });
    (out, saved)
}

/// What the start of a session has to ask about the project `id` and the team of its step
/// (with the skills validated for the autonomous sessions, `ready`), if anything is new; and
/// whether that could be kept.
pub fn look(
    id: &str,
    pr: &Project,
    team: Option<&Team>,
    ready: &[String],
) -> (Vec<Ask>, Result<(), String>) {
    look_in(&file(), id, pr, team, ready)
}

fn look_in(
    file: &Path,
    id: &str,
    pr: &Project,
    team: Option<&Team>,
    ready: &[String],
) -> (Vec<Ask>, Result<(), String>) {
    let asking = crate::catalog::craft_asking(pr);
    let asking: Vec<Task> = asking
        .into_iter()
        .map(|s| Task {
            id: s.id.clone(),
            title: s.title.clone(),
        })
        .collect();
    let there = |task: &str| pr.steps.iter().any(|s| s.id == task);
    change(file, |known| {
        let mut asks = Vec::new();
        if !asking.is_empty() {
            let craft = known.craft.entry(id.to_string()).or_default();
            let tasks = craft.look(asking, there);
            if !tasks.is_empty() {
                asks.push(Ask::Craft(Craft {
                    tasks,
                    declined: false,
                }));
            }
        }
        if let Some(team) = team.filter(|t| !t.skills.is_empty()) {
            let (_, left) = crate::team_ai::skills(team, ready);
            let of_team = known.skills.entry(team_key(&team.id)).or_default();
            let skills = of_team.look(left);
            if !skills.is_empty() {
                asks.push(Ask::Skills(Skills {
                    team: team.id.clone(),
                    name: team.name.clone(),
                    skills,
                }));
            }
        }
        asks
    })
}

/// « Non merci » (`no`) on the tasks of a message about the project `id`, or « Annuler » after it.
pub fn decline(id: &str, tasks: &[Task], no: bool) -> Result<(), String> {
    change(&file(), |k| {
        k.craft.entry(id.to_string()).or_default().decline(tasks, no)
    })
    .1
}

/// « Garder ainsi » (`yes`) on the skill `name` of the team `team`, or « Annuler » after it.
pub fn keep(team: &str, name: &str, yes: bool) -> Result<(), String> {
    change(&file(), |k| {
        k.skills.entry(team_key(team)).or_default().keep(name, yes)
    })
    .1
}

/// Whether the apps of the Design team were already proposed on this computer.
pub fn design_told() -> bool {
    load(&file()).design_told
}

/// Keeps that they were, before the message is written: it is never written twice.
pub fn tell_design() -> Result<(), String> {
    change(&file(), |k| k.design_told = true).1
}

/// What to ask about the first open task given to the Design team that is `me`'s or
/// nobody's, with its project's id. None without such a task.
pub fn design_ask(ws: &Workspace, me: &str) -> Option<(String, Ask)> {
    if !ws.teams.iter().any(|t| t.id == crate::teams::DESIGN) {
        return None;
    }
    let mut tasks: Vec<(&str, &Step)> = Vec::new();
    for p in ws.projects() {
        let Some(pr) = p.project.as_ref().filter(|pr| !pr.read_only) else {
            continue;
        };
        let here = pr.steps.iter().filter(|s| {
            s.team_id.as_deref() == Some(crate::teams::DESIGN)
                && s.status != StepStatus::Done
                && (s.assignee.is_empty() || s.assignee == me)
        });
        tasks.extend(here.map(|s| (p.id.as_str(), s)));
    }
    let (project, s) = tasks.into_iter().min_by_key(|(_, s)| s.created)?;
    let task = Some(Task { id: s.id.clone(), title: s.title.clone() });
    Some((project.to_string(), Ask::Design(Design { task, declined: false })))
}

impl Workspace {
    /// An AI brought mockups for the step `step` of the project `id`: it waits for the person's
    /// choice, and the inbox says so. The ids of the messages this one takes the place of.
    pub fn mockups_brought(&mut self, id: &str, step: &str) -> Vec<String> {
        let single = self.teams.iter().any(|t| t.id == crate::teams::DESIGN && t.mockups() == 1);
        let Some(pr) = self.page_mut(id).and_then(|p| p.project.as_mut()) else {
            return Vec::new();
        };
        if !pr.await_choice(step, &crate::store::computer_id()) {
            return Vec::new();
        }
        let title = pr.steps.iter().find(|s| s.id == step).map(|s| s.title.clone());
        let ask = Mockups { step: step.into(), title: title.unwrap_or_default(), single };
        send(self, id, Ask::Mockups(ask))
    }

    /// An AI would have used skills that need a consent in the project `id`: the inbox asks the
    /// person, who alone answers.
    pub fn consent_wanted(&mut self, id: &str, consent: Consent) {
        send(self, id, Ask::Consent(consent));
    }
}

/// The skills of the team `team` the person chose to leave as they are.
pub fn kept(team: &str) -> Vec<String> {
    let known = load(&file()).skills.remove(&team_key(team));
    known.unwrap_or_default().kept
}

/// Whether `name` is among the skills `kept`.
pub fn is_kept(kept: &[String], name: &str) -> bool {
    has(kept, name)
}

/// The title and the text of « Autoriser le skill … ? ».
fn consent_words(c: &Consent) -> (Cow<'static, str>, String) {
    // Names come from the skills' files: on one line, without Markdown's marks.
    let plain = |t: &str| crate::richtext::one_line(&t.replace(['*', '`', '[', ']', '<', '>'], ""), 80);
    let title = match &c.skills[..] {
        [one] => {
            let name = plain(&one.name);
            crate::trf!("Autoriser le skill « {name} » ?", "Allow the skill « {name} »?")
        }
        all => {
            let n = all.len();
            crate::trf!("Autoriser {n} skills ?", "Allow {n} skills?")
        }
    };
    let task = crate::richtext::one_line(&c.task, 120);
    let who = match plain(&c.team) {
        team if team.is_empty() => crate::tr!("L'IA", "The AI").to_string(),
        team => crate::trf!("L'équipe {team}", "The team {team}"),
    };
    let text = if c.skills.len() == 1 {
        crate::trf!(
            "{who} voulait s'en servir pour la tâche « {task} ». Ce skill a besoin de ton accord. La tâche n'attend pas ta réponse : elle se fait sans lui.",
            "{who} wanted to use it for the task « {task} ». This skill needs your consent. The task doesn't wait for your answer: it is done without it."
        )
    } else {
        let names: Vec<String> = c.skills.iter().map(|k| plain(&k.name)).collect();
        let names = names.join(", ");
        crate::trf!(
            "{who} voulait s'en servir pour la tâche « {task} » : {names}. Ces skills ont besoin de ton accord. La tâche n'attend pas ta réponse : elle se fait sans eux.",
            "{who} wanted to use them for the task « {task} »: {names}. These skills need your consent. The task doesn't wait for your answer: it is done without them."
        )
    };
    (title.into(), text)
}

impl Ask {
    /// The message's title and its text (Markdown).
    fn words(&self) -> (Cow<'static, str>, String) {
        let (title, text) = match self {
            // The description of a skill is a stranger's: it is only on its card, as plain text.
            Ask::Consent(c) => return consent_words(c),
            Ask::Craft(c) => {
                let first = c.tasks.first().map_or("", |t| t.title.as_str());
                let first = crate::richtext::one_line(first, 120);
                let more = c.tasks.len().saturating_sub(1);
                let s = crate::i18n::plural(more);
                let more = match more {
                    0 => String::new(),
                    n => crate::trf!(" (et {n} autre{s})", " (and {n} other{s})"),
                };
                (
                    CRAFT_TITLES[usize::from(crate::i18n::en())],
                    crate::trf!(
                        "La tâche « {first} »{more} demande un fichier PowerPoint, Word, Excel ou PDF. Seules les apps Craft savent le faire, et leur module est désactivé pour ce projet. Sans lui, l'IA posera une question au lieu de faire le fichier.",
                        "The task « {first} »{more} asks for a PowerPoint, Word, Excel or PDF file. Only the Crafting Apps can make it, and their module is off for this project. Without it, the AI will ask a question instead of making the file."
                    ),
                )
            }
            Ask::Skills(k) => {
                let (name, skills) = (&k.name, k.skills.join(", "));
                (
                    SKILLS_TITLES[usize::from(crate::i18n::en())],
                    crate::trf!(
                        "L'équipe {name} utilise ces skills, mais ses sessions ne peuvent pas les lire dans ce projet : {skills}. Ils y sont éteints, attendent ton accord, ou le contrôle y a trouvé un danger. Les sessions de l'équipe travaillent sans eux.",
                        "The team {name} uses these skills, but its sessions can't read them in this project: {skills}. They are switched off there, wait for your consent, or the check found a danger in them. The team's sessions work without them."
                    ),
                )
            }
            Ask::Picker(_) => (
                crate::tr!(
                    "Skills : tes projets passent en Automatique",
                    "Skills: your projects are now on Automatic"
                ),
                crate::tr!(
                    "Un nouveau réglage, propre à chaque projet, remplace « Je choisis », « Me proposer » et « Activer seul ».\n\n- **Automatique**, là où sont tes projets : quand tu en ouvres un, Orchestra peut y ajouter lui-même jusqu'à trois skills, seulement d'auteurs connus et si le contrôle de sécurité n'a rien relevé. Un message te le dit, avec « Annuler ».\n- **Manuel** : rien n'est ajouté sans ton clic.\n\nLe réglage se change projet par projet, en haut de Réglages › Skills.",
                    "A new setting, for each project, takes the place of « I choose », « Suggest » and « Switch on by itself ».\n\n- **Automatic**, where your projects are: when you open one, Orchestra may add up to three skills to it by itself, only from known authors and if the security check found nothing. A message says so, with « Undo ».\n- **Manual**: nothing is added without your click.\n\nThe setting is changed project by project, at the top of Settings › Skills."
                )
                .to_string(),
            ),
            Ask::Mockups(k) => {
                let task = crate::richtext::one_line(&k.title, 120);
                let title = if k.single {
                    crate::tr!("Équipe Design : une maquette à valider", "Design team: a mockup to approve")
                } else {
                    crate::tr!("Équipe Design : une maquette à choisir", "Design team: a mockup to choose")
                };
                (
                    title,
                    crate::trf!(
                        "Tâche « {task} » : le dessin est prêt. La suite du travail attend ton choix.",
                        "Task « {task} »: the drawing is ready. The rest of the work waits for your choice."
                    ),
                )
            }
            Ask::Design(d) => {
                let task = d.task.as_ref().map_or("", |t| t.title.as_str());
                let task = crate::richtext::one_line(task, 120);
                (
                    crate::tr!(
                        "Équipe Design : installer ses apps de dessin ?",
                        "Design team: install its drawing apps?"
                    ),
                    crate::trf!(
                        "La tâche « {task} » est confiée à l'équipe Design. Deux apps gratuites, encore jeunes, l'aident à dessiner : FigCraft pour les maquettes d'écrans, VectorCraft pour les icônes et les logos. Rien ne s'installe sans ton clic, et la tâche n'attend pas ta réponse : sans ces apps, l'équipe travaille avec ses autres outils. Cette proposition n'est faite qu'une fois.",
                        "The task « {task} » is given to the Design team. Two free apps, still young, help it draw: FigCraft for screen mockups, VectorCraft for icons and logos. Nothing is installed without your click, and the task doesn't wait for your answer: without these apps, the team works with its other tools. This is only proposed once."
                    ),
                )
            }
        };
        (title.into(), text)
    }

    /// Whether the message `m` asks the same thing, about the same project (`id`) or team.
    fn same(&self, m: &InboxMsg, id: &str) -> bool {
        let former = |titles: &[&str]| {
            m.asks.is_none() && m.kind == "info" && m.project == id && titles.contains(&m.title.as_str())
        };
        match (self, &m.asks) {
            (Ask::Craft(_), Some(Ask::Craft(_))) => m.project == id,
            // A team's skills are the same in every project.
            (Ask::Skills(a), Some(Ask::Skills(b))) => a.team == b.team,
            (Ask::Design(_), other) => matches!(other, Some(Ask::Design(_))),
            (Ask::Picker(_), other) => matches!(other, Some(Ask::Picker(_))),
            (Ask::Mockups(a), other) => {
                m.project == id && matches!(other, Some(Ask::Mockups(b)) if a.step == b.step)
            }
            (Ask::Craft(_), _) => former(&CRAFT_TITLES),
            (Ask::Skills(_), _) => former(&SKILLS_TITLES),
            // Each is about other skills: none takes the place of another.
            (Ask::Consent(_), _) => false,
        }
    }
}

/// Writes the message of `ask` about the project `id`, in the place of the unread one that
/// asked the same. The ids of the messages removed.
pub fn send(ws: &mut Workspace, id: &str, ask: Ask) -> Vec<String> {
    // Skills read but neither allowed nor kept still wait: this message says them again.
    let waits = |m: &InboxMsg| m.settled_at == 0 && matches!(ask, Ask::Skills(_));
    let former = |m: &InboxMsg| (!m.read || waits(m)) && ask.same(m, id);
    let gone = ws.inbox.iter().filter(|m| former(m));
    let gone = gone.map(|m| m.id.clone()).collect();
    ws.inbox.retain(|m| !former(m));
    let (title, text) = ask.words();
    let kind = match ask {
        Ask::Craft(_) | Ask::Design(_) => "info",
        Ask::Skills(_) | Ask::Picker(_) | Ask::Consent(_) => crate::skills::monthly::KIND,
        Ask::Mockups(_) => MOCKUPS_KIND,
    };
    ws.push_inbox(InboxMsg {
        id: new_id(),
        at: now_ms(),
        kind: kind.into(),
        project: id.into(),
        title: title.into(),
        text,
        asks: Some(ask),
        ..Default::default()
    });
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Module, StepStatus};

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Tmp {
            let dir = std::env::temp_dir().join(format!("orchestra-asks-{}", new_id()));
            std::fs::create_dir_all(&dir).unwrap();
            Tmp(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("start-asks.json")
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn project(titles: &[&str]) -> Project {
        let mut pr = Project::default();
        pr.set_module(Module::Craft, Some(false));
        for t in titles {
            pr.add_step(t, "moi");
        }
        pr
    }

    fn team(id: &str, skills: &[&str]) -> Team {
        Team {
            id: id.into(),
            name: id.to_uppercase(),
            skills: skills.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    /// What a session's start on `pr`, for `team`, asks: the tasks' titles, or the skills.
    fn asked(tmp: &Tmp, pr: &Project, team: Option<&Team>, ready: &[&str]) -> Vec<Vec<String>> {
        let ready: Vec<String> = ready.iter().map(|s| s.to_string()).collect();
        let (asks, saved) = look_in(&tmp.file(), "p", pr, team, &ready);
        saved.unwrap();
        let words = |a: Ask| match a {
            Ask::Craft(c) => c.tasks.into_iter().map(|t| t.title).collect(),
            Ask::Skills(k) => k.skills,
            Ask::Design(_) | Ask::Mockups(_) | Ask::Picker(_) | Ask::Consent(_) => {
                panic!("never asked by a session's start")
            }
        };
        asks.into_iter().map(words).collect()
    }

    fn tasks(pr: &Project, k: usize) -> Vec<Task> {
        let s = &pr.steps[k];
        vec![Task { id: s.id.clone(), title: s.title.clone() }]
    }

    #[test]
    fn a_second_session_asks_nothing() {
        let tmp = Tmp::new();
        let pr = project(&["Livrable : faire un PDF", "Code : écrire le parseur"]);
        let dev = team("dev", &["tdd", "danger"]);
        let first = asked(&tmp, &pr, Some(&dev), &["tdd"]);
        assert_eq!(first, [["Livrable : faire un PDF"], ["danger"]]);
        assert!(asked(&tmp, &pr, Some(&dev), &["tdd"]).is_empty());
        // Nothing to ask: nothing is written either.
        let empty = Tmp::new();
        assert!(asked(&empty, &project(&["Code"]), None, &[]).is_empty());
        assert!(!empty.file().exists());
    }

    #[test]
    fn craft_is_proposed_again_only_for_a_new_task() {
        let tmp = Tmp::new();
        let mut pr = project(&["Faire un PDF"]);
        assert_eq!(asked(&tmp, &pr, None, &[]).len(), 1);
        pr.add_step("Écrire le parseur", "moi");
        assert!(asked(&tmp, &pr, None, &[]).is_empty());
        // Without an answer to the first one, both are told.
        let b = pr.add_step("Faire un tableur Excel", "moi");
        assert_eq!(asked(&tmp, &pr, None, &[]), [["Faire un PDF", "Faire un tableur Excel"]]);
        // « Non merci » on both, then a third: only this one.
        let both = [tasks(&pr, 0), tasks(&pr, 2)].concat();
        change(&tmp.file(), |k| k.craft.get_mut("p").unwrap().decline(&both, true)).1.unwrap();
        assert!(asked(&tmp, &pr, None, &[]).is_empty());
        pr.add_step("Faire une présentation", "moi");
        assert_eq!(asked(&tmp, &pr, None, &[]), [["Faire une présentation"]]);
        // Finished, then to do again: not a new task.
        pr.set_step_status(&b, StepStatus::Done);
        assert!(asked(&tmp, &pr, None, &[]).is_empty());
        pr.set_step_status(&b, StepStatus::Todo);
        assert!(asked(&tmp, &pr, None, &[]).is_empty());
        // « Annuler » after « Non merci »: still told once only.
        change(&tmp.file(), |k| k.craft.get_mut("p").unwrap().decline(&both, false)).1.unwrap();
        assert!(asked(&tmp, &pr, None, &[]).is_empty());
        // The module on: nothing to ask, even for a new task.
        pr.set_module(Module::Craft, Some(true));
        pr.add_step("Faire un document Word", "moi");
        assert!(asked(&tmp, &pr, None, &[]).is_empty());
    }

    #[test]
    fn a_skill_left_as_it_is_stays_silent_for_its_team_only() {
        let tmp = Tmp::new();
        let pr = project(&[]);
        let mut dev = team("dev", &["tdd", "pdf"]);
        assert_eq!(asked(&tmp, &pr, Some(&dev), &[]), [["tdd", "pdf"]]);
        let key = team_key("dev");
        change(&tmp.file(), |k| k.skills.get_mut(&key).unwrap().keep("TDD", true)).1.unwrap();
        dev.skills.push("lint".into());
        assert_eq!(asked(&tmp, &pr, Some(&dev), &[]), [["pdf", "lint"]]);
        assert_eq!(asked(&tmp, &pr, Some(&team("tests", &["tdd"])), &[]), [["tdd"]]);
        // One allowed: the others were told already.
        assert!(asked(&tmp, &pr, Some(&dev), &["pdf"]).is_empty());
        // No longer allowed (its new version): it waits again.
        assert_eq!(asked(&tmp, &pr, Some(&dev), &[]), [["pdf", "lint"]]);
        // Allowed after « Garder ainsi »: the choice changed.
        assert!(asked(&tmp, &pr, Some(&dev), &["tdd", "pdf", "lint"]).is_empty());
        assert_eq!(asked(&tmp, &pr, Some(&dev), &["pdf", "lint"]), [["tdd"]]);
    }

    #[test]
    fn the_design_apps_are_proposed_for_the_first_task_given_to_the_team() {
        let mut ws = Workspace { teams: crate::teams::defaults(), ..Default::default() };
        let mut pr = project(&["Accueil : dessiner", "Menu : dessiner", "Code : écrire"]);
        for (k, s) in pr.steps.iter_mut().enumerate() {
            s.created = 100 - k as u64;
        }
        let mut page = crate::model::Page::new("Site", None);
        page.id = "p".into();
        page.project = Some(pr);
        ws.pages.push(page);
        // No task of the team: nothing.
        assert_eq!(design_ask(&ws, "moi"), None);
        let asked = |ws: &Workspace| match design_ask(ws, "moi") {
            Some((id, Ask::Design(d))) => Some((id, d.task.unwrap().title)),
            _ => None,
        };
        let step = |ws: &mut Workspace, k: usize, change: fn(&mut Step)| {
            change(&mut ws.pages[0].project.as_mut().unwrap().steps[k]);
        };
        for k in [0, 1] {
            step(&mut ws, k, |s| s.team_id = Some(crate::teams::DESIGN.into()));
        }
        assert_eq!(asked(&ws), Some(("p".into(), "Menu : dessiner".into())));
        // Someone else's, or finished: not this one.
        step(&mut ws, 1, |s| s.assignee = "alice".into());
        assert_eq!(asked(&ws), Some(("p".into(), "Accueil : dessiner".into())));
        step(&mut ws, 0, |s| s.status = StepStatus::Done);
        assert_eq!(asked(&ws), None);
        step(&mut ws, 1, |s| s.assignee = "moi".into());
        ws.pages[0].project.as_mut().unwrap().read_only = true;
        assert_eq!(asked(&ws), None);
        ws.pages[0].project.as_mut().unwrap().read_only = false;
        let (id, ask) = design_ask(&ws, "moi").unwrap();
        assert!(send(&mut ws, &id, ask).is_empty());
        let m = ws.inbox.last().unwrap();
        // It asks nothing a task would wait for.
        assert!(m.text.contains("« Menu : dessiner »") && !m.waits_for_person());
    }

    #[test]
    fn the_design_apps_are_proposed_only_once() {
        let tmp = Tmp::new();
        let file = tmp.file();
        assert!(!load(&file).design_told);
        change(&file, |k| k.design_told = true).1.unwrap();
        // What a session's start keeps doesn't lose it.
        assert_eq!(asked(&tmp, &project(&["Faire un PDF"]), None, &[]).len(), 1);
        assert!(load(&file).design_told);
        let msg = r#"{"design": {"task": 3, "declined": true, "later": 1}}"#;
        let read: Ask = serde_json::from_str(msg).unwrap();
        assert_eq!(read, Ask::Design(Design { task: None, declined: true }));
    }

    #[test]
    fn a_message_takes_the_place_of_the_unread_one() {
        let craft = |title: &str| {
            Ask::Craft(Craft {
                tasks: vec![Task { id: "t".into(), title: title.into() }],
                declined: false,
            })
        };
        let skills = |team: &str| {
            Ask::Skills(Skills { team: team.into(), name: "Dev".into(), skills: vec!["tdd".into()] })
        };
        let mut ws = Workspace::default();
        ws.notify("info", "p", CRAFT_TITLES[0], "sans bouton", None);
        ws.notify("info", "p", SKILLS_TITLES[1], "sans bouton", None);
        ws.notify("info", "q", CRAFT_TITLES[0], "autre projet", None);
        let old: Vec<String> = ws.inbox.iter().map(|m| m.id.clone()).collect();
        assert_eq!(send(&mut ws, "p", craft("Un PDF")), old[..1]);
        assert_eq!(send(&mut ws, "p", skills("dev")), old[1..2]);
        assert_eq!(ws.inbox.len(), 3);
        // The same team from another project; another team has its own message.
        assert_eq!(send(&mut ws, "q", skills("dev")).len(), 1);
        assert!(send(&mut ws, "q", skills("tests")).is_empty());
        // Read: it stays.
        ws.inbox.iter_mut().for_each(|m| m.read = true);
        assert!(send(&mut ws, "p", craft("Un tableur")).is_empty());
        let last = ws.inbox.last().unwrap();
        assert!(last.text.contains("Un tableur") && !last.read, "{}", last.text);
    }

    #[test]
    fn the_message_says_which_tasks_or_skills() {
        let task = |t: &str| Task { id: t.into(), title: t.into() };
        let mut c = Craft { tasks: vec![task("Un PDF")], declined: false };
        assert!(Ask::Craft(c.clone()).words().1.contains("« Un PDF » demande"));
        c.tasks.extend([task("B"), task("C")]);
        assert!(Ask::Craft(c).words().1.contains("« Un PDF » (et 2 autres) demande"));
        let k = Skills { team: "dev".into(), name: "Dev".into(), skills: vec!["a".into(), "b".into()] };
        assert!(Ask::Skills(k).words().1.contains("dans ce projet : a, b."));
    }

    #[test]
    fn a_consent_is_asked_for_without_making_the_task_wait() {
        use crate::skills::consent::Key;
        let key = |name: &str| Key { name: name.into(), ..Default::default() };
        let ask = |names: &[&str]| {
            let skills = names.iter().map(|n| key(n)).collect();
            Ask::Consent(Consent { task: "Écrire les tests".into(), team: "Tests".into(), skills })
        };
        let mut ws = Workspace::default();
        send(&mut ws, "p", ask(&["vitest"]));
        assert!(send(&mut ws, "p", ask(&["pdf", "[tdd](x)"])).is_empty());
        let (one, two) = (&ws.inbox[0], &ws.inbox[1]);
        assert_eq!(one.title, "Autoriser le skill « vitest » ?");
        assert!(one.text.starts_with("L'équipe Tests voulait"), "{}", one.text);
        assert_eq!(two.title, "Autoriser 2 skills ?");
        assert!(two.text.contains(": pdf, tdd(x)."), "{}", two.text);
        // Neither the responder nor a messaging app answers it.
        assert!(!one.waits_for_person() && !one.being_sorted());
        let read = serde_json::from_str::<InboxMsg>(&serde_json::to_string(one).unwrap());
        assert_eq!(read.unwrap().asks, one.asks);
    }

    /// The file and the messages are read whatever a newer or older version wrote.
    #[test]
    fn what_is_kept_is_read_leniently() {
        let tmp = Tmp::new();
        let file = tmp.file();
        std::fs::write(&file, r#"{"craft": {"p": {"told": ["a", 3], "later": 1}, "q": 4}, "new": 1}"#).unwrap();
        let known = load(&file);
        assert_eq!(known.craft.len(), 1);
        assert_eq!(known.craft["p"].told, ["a"]);
        assert!(known.skills.is_empty());
        for broken in ["", "{}", "[1]", r#"{"craft": null}"#] {
            std::fs::write(&file, broken).unwrap();
            assert_eq!(load(&file), Known::default(), "{broken}");
        }
        let msg = |asks: &str| {
            let json = format!(r#"{{"id": "m", "at": 1, "kind": "info", "title": "t"{asks}}}"#);
            serde_json::from_str::<InboxMsg>(&json).unwrap().asks
        };
        assert_eq!(msg(""), None);
        assert_eq!(msg(r#", "asks": {"from_the_future": {}}"#), None);
        assert_eq!(msg(r#", "asks": {"craft": {}}"#), Some(Ask::Craft(Craft::default())));
    }
}
