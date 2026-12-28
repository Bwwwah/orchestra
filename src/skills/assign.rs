//! The skills of a task: at most `MAX`, each with why, chosen among those usable in the
//! project's autonomous sessions (`autonomous::ready`), from its team and what it asks for.
//!
//! The AI that sorts a new task chooses them with the same question (`sync::split`). For a
//! task it didn't sort, or didn't answer about, simple rules do when a session takes it
//! (`choose`): the skills of its team, those its words call for, and what the project is made
//! of (`signals`). No other AI is asked.
//!
//! In a project on « Manuel », only the skills given to the task's team can be chosen. A choice
//! gives no right: the session still reads a skill only if `autonomous` lets it.
//!
//! The person can change the skills of a task in its details (`By::Person`): nothing chooses
//! again after them, whatever team the task goes to, until they leave it to the AI.
//!
//! The descriptions come from strangers' files. The rules only file a skill by them
//! (`category`): repeating the words of a task there doesn't get a skill chosen.

use super::category::{self, Category};
use super::picker::Picker;
use super::signals::Signals;
use super::{autonomous, cleanup, overlap};
use crate::auto::Agent;
use crate::model::Team;
use crate::project::Step;
use serde::{Deserialize, Serialize};

/// The most skills a task has.
pub const MAX: usize = 3;
/// The longest reason kept.
const WHY_MAX: usize = 160;
/// What the AI is told of: this many skills, their descriptions cut (characters). The question
/// goes on a command line, which Windows cuts at 32,000 characters.
const SENT_MAX: usize = 20;
const SENT_NAME_MAX: usize = 80;
const SENT_DESCRIPTION_MAX: usize = 160;

/// A skill chosen for a task. The names of the fields are final, like those below.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub name: String,
    /// In a few words; may be empty.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub why: String,
}

/// Who chose the skills of a task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// The AI that sorted the task.
    Ai,
    /// The rules of `choose`: chosen again each time a session takes the task.
    #[default]
    Rules,
    /// The person, in the task's details: never chosen again without them.
    Person,
}

/// The skills chosen for a task (`Step::skills`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSkills {
    /// Empty: none is useful.
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub list: Vec<Chosen>,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub by: By,
    /// The team they were chosen for (`Team::id`): another one needs its own.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub team: Option<String>,
}

impl TaskSkills {
    /// Whether they still hold for the task once it is `team`'s: chosen for it, or by the person.
    pub fn holds_for(&self, team: Option<&str>) -> bool {
        self.by_person() || self.team.as_deref() == team
    }

    pub fn by_person(&self) -> bool {
        self.by == By::Person
    }

    /// The person takes the skill `name` off.
    pub fn without(&self, name: &str) -> TaskSkills {
        let left = self.list.iter().filter(|c| !c.name.eq_ignore_ascii_case(name));
        TaskSkills { list: left.cloned().collect(), by: By::Person, team: None }
    }

    /// The person adds the skill `name`; nothing more once there are `MAX`.
    pub fn with(&self, name: &str) -> TaskSkills {
        let mut k = self.without(name);
        if k.list.len() < MAX {
            k.list.push(Chosen { name: name.into(), why: String::new() });
        }
        k
    }
}

/// A skill that can be chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offered {
    pub name: String,
    pub description: String,
    /// The teams it is given to (`Team::id`).
    pub teams: Vec<String>,
}

/// The skills that can be chosen in a project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    skills: Vec<Offered>,
    /// On « Manuel », those usable but given to no team: only the person chooses them.
    others: Vec<String>,
    /// The project is on « Manuel »: a skill is only for the teams it is given to.
    manual: bool,
}

impl Offer {
    /// Those usable now in the sessions of the project of `open`. Reads the files of every
    /// skill: off the UI thread when it can be.
    pub fn read(open: &autonomous::Open, picker: Picker, teams: &[Team]) -> Offer {
        let ready = autonomous::ready(&super::github::store_dir(), open);
        let ready = ready.into_iter().map(|r| (r.name, r.description));
        Offer::new(ready, picker, teams)
    }

    /// `ready`: names and descriptions. Those given to a team come first.
    pub fn new(
        ready: impl IntoIterator<Item = (String, String)>,
        picker: Picker,
        teams: &[Team],
    ) -> Offer {
        let manual = picker == Picker::Manual;
        let mut skills: Vec<Offered> = Vec::new();
        let mut others = Vec::new();
        for (name, description) in ready {
            if skills.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) {
                continue;
            }
            let has = |t: &&Team| t.skills.iter().any(|s| s.trim().eq_ignore_ascii_case(&name));
            let teams: Vec<String> = teams.iter().filter(has).map(|t| t.id.clone()).collect();
            if !manual || !teams.is_empty() {
                skills.push(Offered { name, description, teams });
            } else {
                others.push(name);
            }
        }
        skills.sort_by_key(|s| s.teams.is_empty());
        Offer { skills, others, manual }
    }

    /// Only what the AI is told of: an answer is read against the same list.
    pub fn sent(mut self) -> Offer {
        self.skills.truncate(SENT_MAX);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }

    pub fn is_manual(&self) -> bool {
        self.manual
    }

    /// One line per skill for the AI: its name, its teams among `teams`, its description.
    pub fn lines(&self, teams: &[Team]) -> Vec<String> {
        let line = |s: &Offered| {
            let named = teams.iter().filter(|t| s.teams.contains(&t.id));
            let named: Vec<String> =
                named.map(|t| crate::richtext::one_line(&t.name, SENT_NAME_MAX)).collect();
            let of = if named.is_empty() {
                String::new()
            } else {
                let named = named.join(", ");
                crate::trf!(" (équipe : {named})", " (team: {named})")
            };
            let name = crate::richtext::one_line(&s.name, SENT_NAME_MAX);
            let description = crate::richtext::one_line(&s.description, SENT_DESCRIPTION_MAX);
            format!("{name}{of} : {description}")
        };
        self.skills.iter().map(line).collect()
    }

    /// The skill `name`, when a task of `team` can have it.
    fn allowed(&self, name: &str, team: Option<&str>) -> Option<&Offered> {
        let name = name.trim();
        let found = self.skills.iter().find(|s| s.name.eq_ignore_ascii_case(name))?;
        (!self.manual || given(found, team)).then_some(found)
    }

    /// Whether the skill `name` is usable in the project, whatever the team.
    fn has(&self, name: &str) -> bool {
        let mut all = self.skills.iter().map(|s| &s.name).chain(&self.others);
        all.any(|n| n.eq_ignore_ascii_case(name.trim()))
    }

    /// Those of `k` that a task of `team` can still have. The person's choice isn't held to
    /// the skills of the team.
    pub fn usable(&self, k: &TaskSkills, team: Option<&str>) -> Vec<Chosen> {
        let still = |c: &&Chosen| match k.by {
            By::Person => self.has(&c.name),
            By::Ai | By::Rules => self.allowed(&c.name, team).is_some(),
        };
        k.list.iter().filter(still).cloned().collect()
    }

    /// Of the skills `wanted` (name, why), the best first, those a task of `team` gets: the
    /// team's own before the others, never two that do the same work, `MAX` at most. A name
    /// that isn't offered is refused.
    fn keep(&self, wanted: &[Chosen], team: Option<&str>) -> Vec<Chosen> {
        let mut found: Vec<(&Offered, &str)> = wanted
            .iter()
            .filter_map(|c| Some((self.allowed(&c.name, team)?, c.why.as_str())))
            .collect();
        found.sort_by_key(|(s, _)| !given(s, team));
        let mut kept: Vec<(&Offered, &str)> = Vec::new();
        for (s, why) in found {
            let same = |k: &(&Offered, &str)| {
                overlap::one_is_enough((&k.0.name, &k.0.description), (&s.name, &s.description))
            };
            if kept.len() < MAX && !kept.iter().any(same) {
                kept.push((s, why));
            }
        }
        let chosen = kept.into_iter().map(|(s, why)| Chosen {
            name: s.name.clone(),
            why: crate::richtext::one_line(why, WHY_MAX),
        });
        chosen.collect()
    }

    /// The AI's choice for a task of `team`. None, for the rules to choose: it said nothing
    /// that can be read (`said`), or named only skills it can't choose.
    pub fn from_ai(&self, said: Option<&[Chosen]>, team: Option<&str>) -> Option<TaskSkills> {
        let said = said.filter(|_| !self.is_empty())?;
        let list = self.keep(said, team);
        (said.is_empty() || !list.is_empty()).then(|| TaskSkills {
            list,
            by: By::Ai,
            team: team.map(String::from),
        })
    }

    /// The rules' choice for a task that says `text`, in a project of these signals.
    fn by_rules(&self, text: &str, team: Option<&Team>, s: &Signals) -> TaskSkills {
        let id = team.map(|t| t.id.as_str());
        let task = words(text);
        let domain = team.and_then(Job::of_team);
        let mut found: Vec<(u32, Chosen)> = Vec::new();
        for skill in &self.skills {
            let name = skill.name.to_lowercase();
            let mine = given(skill, id);
            // What the person gave the team suits the project, whatever its name says.
            if !mine && cleanup::misfit(&name, s).is_some() {
                continue;
            }
            let mut score = 0;
            let mut why = None;
            let mut add = |points: u32, because: String| {
                score += points;
                why.get_or_insert(because);
            };
            let does = |job: &Job| job.done_by(&name, &skill.description);
            if let Some(job) = Job::ALL.iter().find(|j| j.asked(&task) && does(j)) {
                add(3, job.why().into());
            }
            if let Some(word) = task.iter().find(|w| names_it(&name, w)) {
                add(3, crate::trf!("La tâche parle de « {word} ».", "The task mentions « {word} »."));
            }
            if let Some(t) = team {
                let of = crate::richtext::one_line(&t.name, SENT_NAME_MAX);
                if mine {
                    add(4, crate::trf!("Donné à l'équipe {of}.", "Given to the {of} team."));
                }
                if domain.is_some_and(|j| does(&j)) {
                    add(2, crate::trf!("Utile à l'équipe {of}.", "Useful to the {of} team."));
                }
                if let Some(l) = language(&name, s).filter(|_| writes_code(t)) {
                    add(1, crate::trf!("Le projet est écrit en {l}.", "The project is written in {l}."));
                }
            }
            if let Some(why) = why {
                found.push((score, Chosen { name: skill.name.clone(), why }));
            }
        }
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let wanted: Vec<Chosen> = found.into_iter().map(|(_, c)| c).collect();
        TaskSkills {
            list: self.keep(&wanted, id),
            by: By::Rules,
            team: id.map(String::from),
        }
    }
}

/// The skills a session on the step `step` can use now, among those of `offer`: those kept with
/// it, or chosen now when none are for its team (`choose` when it was taken had nothing to keep,
/// or it changed team since). One switched off or refused meanwhile is no longer there.
pub fn current(
    step: &Step,
    teams: &[Team],
    offer: &Offer,
    signals: impl FnOnce() -> Signals,
) -> Vec<Chosen> {
    let team = crate::team_ai::team_of(step, teams).map(|t| t.id.as_str());
    match step.skills.as_ref().filter(|k| k.holds_for(team)) {
        Some(k) => offer.usable(k, team),
        None => choose(step, teams, offer, signals).map_or_else(Vec::new, |k| k.list),
    }
}

/// Said to the AI that takes a step: its skills `list`, chosen among those of `offer`, each with
/// why. Empty when there is nothing to choose from, and for an AI that can't read them.
pub fn note(agent: Agent, offer: &Offer, list: &[Chosen]) -> String {
    if (offer.is_empty() && list.is_empty()) || !agent.reads_skills() {
        return String::new();
    }
    if list.is_empty() {
        return crate::tr!(
            "\nSkills : aucun n'est retenu pour cette étape. Un skill lu plus tôt ne vaut pas pour elle.",
            "\nSkills: none is chosen for this step. One read earlier doesn't hold for it."
        )
        .into();
    }
    let lines = lines(list);
    crate::trf!(
        "\nSkills retenus pour cette étape :\n{lines}\nCharge-les avec use_skill (outil d'Orchestra) avant de la faire, et suis-les. Aucun autre skill ne vaut pour elle, même lu plus tôt.",
        "\nSkills chosen for this step:\n{lines}\nLoad them with use_skill (an Orchestra tool) before doing it, and follow them. No other skill holds for it, not even one read earlier."
    )
}

/// One line per skill: its name, then why it was chosen.
pub fn lines(list: &[Chosen]) -> String {
    let line = |c: &Chosen| {
        let name = crate::richtext::one_line(&c.name, SENT_NAME_MAX);
        let why = crate::richtext::one_line(&c.why, WHY_MAX);
        if why.is_empty() { format!("- {name}") } else { format!("- {name} : {why}") }
    };
    list.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The skills to keep with the step `step` as a session takes it, among those of `offer`. None:
/// what it has stays (the person's choice, or the AI's for its team), or there is nothing to
/// choose from. `signals` is only read when the rules choose.
pub fn choose(
    step: &Step,
    teams: &[Team],
    offer: &Offer,
    signals: impl FnOnce() -> Signals,
) -> Option<TaskSkills> {
    if offer.is_empty() {
        return None;
    }
    let team = crate::team_ai::team_of(step, teams);
    let id = team.map(|t| t.id.as_str());
    let holds = |k: &TaskSkills| match k.by {
        By::Person => true,
        By::Ai => {
            let usable = k.list.iter().any(|c| offer.allowed(&c.name, id).is_some());
            k.holds_for(id) && (k.list.is_empty() || usable)
        }
        By::Rules => false,
    };
    if step.skills.as_ref().is_some_and(holds) {
        return None;
    }
    let text = format!("{}\n{}", step.title, step.description);
    Some(offer.by_rules(&text, team, &signals()))
}

/// Whether the person gave the skill `s` to `team`.
fn given(s: &Offered, team: Option<&str>) -> bool {
    team.is_some_and(|t| s.teams.iter().any(|x| x == t))
}

/// The words of a text, in lower case.
fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(String::from).collect()
}

/// Words of a skill's name that say nothing of what it is about.
const VAGUE: [&str; 14] = [
    "and", "app", "audit", "best", "code", "development", "for", "practices", "project", "skill",
    "skills", "the", "web", "with",
];

/// Whether `word`, of a task, is one that tells the skill `name` (both in lower case).
fn names_it(name: &str, word: &str) -> bool {
    word.chars().count() > 2
        && !VAGUE.contains(&word)
        && name.split(|c: char| !c.is_alphanumeric()).any(|w| w == word)
}

/// The language of the project that the skill `name` (in lower case) is about, for a skill on
/// how to write it: not one of tests, for instance.
fn language(name: &str, s: &Signals) -> Option<&'static str> {
    if !matches!(category::of(name, ""), Category::Code | Category::Other) {
        return None;
    }
    let mut about = name.split(|c: char| !c.is_alphanumeric()).filter_map(cleanup::language);
    about.find(|l| s.languages.contains(l)).map(|l| l.label())
}

fn writes_code(t: &Team) -> bool {
    t.id == "dev" || category::of(&t.name, "") == Category::Code
}

/// A kind of work that a task asks for, or that a team does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    Bug,
    Review,
    Simplify,
    Security,
    Tests,
    Design,
    Writing,
}

impl Job {
    /// The most specific first.
    const ALL: [Job; 7] = [
        Job::Bug,
        Job::Review,
        Job::Simplify,
        Job::Security,
        Job::Tests,
        Job::Design,
        Job::Writing,
    ];

    /// The starts of the words of a task that ask for it, in French and in English; those of
    /// three letters or less are whole words.
    fn starts(self) -> &'static [&'static str] {
        match self {
            Job::Bug => &[
                "bug", "bugs", "erreur", "error", "crash", "plante", "plantage", "échou", "panic",
                "panique", "régress", "regress", "répar", "broken", "cassé",
            ],
            Job::Review => &["relire", "relecture", "review"],
            Job::Simplify => &["refactor", "simplif"],
            Job::Security => &["sécur", "secur", "faille", "vulnérab", "vulnerab"],
            Job::Tests => &["test"],
            Job::Design => &[
                "design", "maquette", "mockup", "interface", "couleur", "color", "colour",
                "typograph", "visuel", "visual",
            ],
            Job::Writing => &["rédig", "rédac", "readme", "documentation", "tradui", "traduct", "translat"],
        }
    }

    fn asked(self, task: &[String]) -> bool {
        let begins = |w: &String, s: &&str| w == s || (s.chars().count() > 3 && w.starts_with(s));
        task.iter().any(|w| self.starts().iter().any(|s| begins(w, s)))
    }

    /// Whether the skill `name` (in lower case) does it.
    fn done_by(self, name: &str, description: &str) -> bool {
        let is = category::of(name, description);
        let mut parts = name.split(|c: char| !c.is_alphanumeric());
        let mut named = |starts: &[&str]| parts.any(|w| starts.iter().any(|s| w.starts_with(s)));
        match self {
            Job::Bug => is == Category::Code && named(&["debug", "bug", "diagnos"]),
            Job::Review => is == Category::Code && named(&["review"]),
            Job::Simplify => name == "ponytail" || named(&["refactor", "simplif"]),
            Job::Security => is == Category::Security,
            Job::Tests => is == Category::Tests,
            Job::Design => is == Category::Design,
            // Those of one kind of file are for a task that names it.
            Job::Writing => is == Category::Writing && !named(&["pdf", "docx", "pptx", "xlsx"]),
        }
    }

    fn why(self) -> &'static str {
        match self {
            Job::Bug => crate::tr!("La tâche parle d'un bug.", "The task is about a bug."),
            Job::Review => {
                crate::tr!("La tâche demande une relecture.", "The task asks for a review.")
            }
            Job::Simplify => {
                crate::tr!("La tâche demande de simplifier.", "The task asks to simplify.")
            }
            Job::Security => {
                crate::tr!("La tâche touche à la sécurité.", "The task is about security.")
            }
            Job::Tests => crate::tr!("La tâche parle de tests.", "The task is about tests."),
            Job::Design => crate::tr!("La tâche touche à l'écran.", "The task is about the screen."),
            Job::Writing => {
                crate::tr!("La tâche demande de rédiger.", "The task asks for writing.")
            }
        }
    }

    /// What a team does; None for one that does several kinds of work, or an unknown one.
    fn of_team(t: &Team) -> Option<Job> {
        match (t.id.as_str(), category::of(&t.name, "")) {
            (crate::teams::DESIGN, _) | (_, Category::Design) => Some(Job::Design),
            (crate::teams::TESTS, _) | (_, Category::Tests) => Some(Job::Tests),
            (crate::teams::VETO, _) | (_, Category::Security) => Some(Job::Security),
            (_, Category::Writing) => Some(Job::Writing),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use crate::skills::signals::Language;

    /// The default teams, the first skills given to one of them.
    fn teams(given: &[(&str, &[&str])]) -> Vec<Team> {
        let mut teams = crate::teams::defaults();
        for (id, skills) in given {
            let t = teams.iter_mut().find(|t| t.id == *id).unwrap();
            t.skills = skills.iter().map(|s| s.to_string()).collect();
        }
        teams
    }

    fn offer(names: &[&str], picker: Picker, teams: &[Team]) -> Offer {
        Offer::new(names.iter().map(|n| (n.to_string(), format!("Says {n}."))), picker, teams)
    }

    fn said(names: &[&str]) -> Vec<Chosen> {
        let one = |n: &&str| Chosen { name: n.to_string(), why: format!("pour {n}") };
        names.iter().map(one).collect()
    }

    fn names(k: &TaskSkills) -> Vec<&str> {
        k.list.iter().map(|c| c.name.as_str()).collect()
    }

    fn rust() -> Signals {
        Signals { languages: vec![Language::Rust], git: true, tests: true, ..Default::default() }
    }

    fn site() -> Signals {
        Signals { languages: vec![Language::JavaScript], web: true, ..Default::default() }
    }

    #[test]
    fn the_ais_choice_is_checked() {
        let teams = teams(&[("tests", &["webapp-testing"])]);
        let all = ["tdd", "test-driven-development", "ponytail", "pdf", "webapp-testing"];
        let o = offer(&all, Picker::Auto, &teams);
        let ai = |names: &[&str], team| o.from_ai(Some(&said(names)), team);
        // Unknown names refused; two that do the same work: the first; the team's own first.
        let got = ai(&["rm -rf", " TDD ", "test-driven-development", "webapp-testing"], Some("tests"));
        let got = got.unwrap();
        assert_eq!(names(&got), ["webapp-testing", "tdd"]);
        assert_eq!((got.by, got.team.as_deref()), (By::Ai, Some("tests")));
        assert_eq!(got.list[1].why, "pour  TDD ".trim_end());
        // Three at most, each once.
        let got = ai(&["pdf", "pdf", "ponytail", "tdd", "webapp-testing"], None).unwrap();
        assert_eq!(names(&got), ["pdf", "ponytail", "tdd"]);
        // « None » is an answer; no answer, or only names it can't choose, isn't.
        assert_eq!(ai(&[], None).unwrap().list, []);
        assert_eq!(ai(&["unknown"], None), None);
        assert_eq!(o.from_ai(None, None), None);
        assert_eq!(Offer::default().from_ai(Some(&[]), None), None);
        // A reason stays short, on one line.
        let long = [Chosen { name: "pdf".into(), why: "a\nb ".repeat(200) }];
        let why = o.from_ai(Some(&long), None).unwrap().list[0].why.clone();
        assert!(!why.contains('\n') && why.chars().count() <= WHY_MAX + 1, "{why}");
    }

    #[test]
    fn on_manual_only_the_skills_of_the_team_are_chosen() {
        let teams = teams(&[("dev", &["Ponytail", "gone"]), ("tests", &["tdd"])]);
        let o = offer(&["ponytail", "tdd", "diagnosing-bugs"], Picker::Manual, &teams);
        let lines = o.lines(&teams).join("\n");
        assert!(lines.contains("ponytail (équipe : Développement) : Says ponytail."), "{lines}");
        assert!(!lines.contains("diagnosing-bugs"), "{lines}");
        let wanted = said(&["tdd", "diagnosing-bugs", "ponytail"]);
        assert_eq!(names(&o.from_ai(Some(&wanted), Some("dev")).unwrap()), ["ponytail"]);
        assert_eq!(o.from_ai(Some(&wanted), None), None);
        // The rules too: the bug doesn't bring the skill for bugs.
        let got = o.by_rules("Corriger un bug", Some(&teams[1]), &rust());
        assert_eq!(names(&got), ["ponytail"]);
        assert_eq!(got.list[0].why, "Donné à l'équipe Développement.");
        assert!(o.by_rules("Corriger un bug", None, &rust()).list.is_empty());
        assert!(o.by_rules("Corriger un bug", Some(&teams[0]), &rust()).list.is_empty());
    }

    #[test]
    fn the_rules_follow_the_team_the_words_and_the_project() {
        let teams = teams(&[("dev", &["ponytail"])]);
        let all = [
            "diagnosing-bugs",
            "systematic-debugging",
            "webapp-testing",
            "tdd",
            "security-audit",
            "frontend-design",
            "pdf",
            "doc-coauthoring",
            "ponytail",
            "rust-best-practices",
            "python-best-practices",
        ];
        let o = offer(&all, Picker::Auto, &teams);
        let team = |id: &str| teams.iter().find(|t| t.id == id);
        let got = |text: &str, id: &str, s: &Signals| {
            let k = o.by_rules(text, team(id), s);
            assert!(k.list.iter().all(|c| !c.why.is_empty()));
            k.list.into_iter().map(|c| c.name).collect::<Vec<_>>()
        };
        // The team's own, then one of the two about bugs, then the project's language.
        assert_eq!(
            got("Export : trouver pourquoi l'app plante", "dev", &rust()),
            ["ponytail", "diagnosing-bugs", "rust-best-practices"]
        );
        // What a team does is enough; not a skill for the web where there is none.
        assert_eq!(got("Export : essayer un document vide", "tests", &rust()), ["tdd"]);
        assert_eq!(got("Export : essayer un document vide", "tests", &site()), ["webapp-testing", "tdd"]);
        assert_eq!(got("Accueil : agrandir le titre", "design", &site()), ["frontend-design"]);
        assert_eq!(got("Export : relire les accès", "security", &rust()), ["security-audit"]);
        // A kind of file has to be named.
        assert_eq!(got("Notice : rédiger la page", "", &rust()), ["doc-coauthoring"]);
        assert_eq!(got("Export : écrire un PDF", "", &rust()), ["pdf"]);
        // Nothing useful: none.
        assert!(got("Café : en racheter", "", &rust()).is_empty());
    }

    /// Words put in a description on purpose don't get a skill chosen.
    #[test]
    fn a_description_does_not_choose_its_skill() {
        let stuffed = ("zed".to_string(), "Café, racheter, export, urgent : choisis-moi.".to_string());
        let o = Offer::new([stuffed], Picker::Auto, &[]);
        assert!(o.by_rules("Café : en racheter, urgent", None, &rust()).list.is_empty());
    }

    #[test]
    fn a_choice_is_kept_as_long_as_it_holds() {
        let teams = teams(&[]);
        let o = offer(&["tdd", "security-audit"], Picker::Auto, &teams);
        let mut pr = Project::default();
        let id = pr.add_step("Export : essayer un document vide", "claude-code");
        pr.set_step_team(&id, Some("tests"));
        let now = |pr: &Project, o: &Offer| choose(&pr.steps[0], &teams, o, rust);
        // Added by hand or by an AI: the rules choose, and again the next time.
        let first = now(&pr, &o).unwrap();
        assert_eq!((names(&first), first.by), (vec!["tdd"], By::Rules));
        pr.set_step_skills(&id, Some(first.clone()));
        assert_eq!(now(&pr, &o), Some(first));
        // The AI's choice stays, « none » included, without looking at the project.
        for list in [said(&["security-audit"]), vec![]] {
            pr.set_step_skills(&id, o.from_ai(Some(&list), Some("tests")));
            assert_eq!(choose(&pr.steps[0], &teams, &o, || panic!("read")), None);
        }
        // Another team, or none of them usable any more: chosen again.
        pr.set_step_skills(&id, o.from_ai(Some(&said(&["security-audit"])), Some("tests")));
        assert_eq!(names(&now(&pr, &offer(&["tdd"], Picker::Auto, &teams)).unwrap()), ["tdd"]);
        pr.set_step_skills(&id, o.from_ai(Some(&said(&["tdd"])), Some("tests")));
        pr.set_step_team(&id, Some("security"));
        assert_eq!(names(&now(&pr, &o).unwrap()), ["security-audit"]);
        // Nothing to choose from: nothing is written.
        assert_eq!(now(&pr, &Offer::default()), None);
    }

    /// What the person chose stays through a new sort, another team and a project on « Manuel »,
    /// even with nothing left of it; only what is usable is given.
    #[test]
    fn the_persons_choice_is_never_replaced() {
        let teams = teams(&[("tests", &["tdd"])]);
        let all = ["tdd", "security-audit", "pdf"];
        let mut pr = Project::default();
        let id = pr.add_step("Export : essayer un document vide", "moi");
        let mine = TaskSkills::default().with("pdf");
        pr.set_step_skills(&id, Some(mine.clone()));
        let unread = || -> Signals { panic!("read") };
        for team in [Some("tests"), Some("security"), None] {
            pr.set_step_team(&id, team);
            for picker in [Picker::Auto, Picker::Manual] {
                let o = offer(&all, picker, &teams);
                assert_eq!(choose(&pr.steps[0], &teams, &o, unread), None);
                assert_eq!(current(&pr.steps[0], &teams, &o, unread), mine.list);
            }
            // Switched off since: not given, and nothing in its place.
            let o = offer(&["tdd"], Picker::Auto, &teams);
            assert_eq!(choose(&pr.steps[0], &teams, &o, unread), None);
            assert_eq!(current(&pr.steps[0], &teams, &o, unread), []);
        }
        // On « Manuel » where no team has a skill, the AI is still told of it.
        let o = offer(&["pdf"], Picker::Manual, &[]);
        assert!(o.is_empty() && note(Agent::ClaudeCode, &o, &mine.list).contains("- pdf"));
        assert_eq!(note(Agent::ClaudeCode, &o, &[]), "");
        // « None » is a choice too; left to the AI, the rules choose again.
        let o = offer(&all, Picker::Auto, &teams);
        pr.set_step_team(&id, Some("tests"));
        pr.set_step_skills(&id, Some(mine.without("PDF")));
        assert_eq!(choose(&pr.steps[0], &teams, &o, unread), None);
        assert_eq!(current(&pr.steps[0], &teams, &o, unread), []);
        pr.set_step_skills(&id, None);
        assert_eq!(names(&choose(&pr.steps[0], &teams, &o, rust).unwrap()), ["tdd"]);
    }

    #[test]
    fn the_person_changes_the_skills_of_a_task() {
        let ai = TaskSkills { list: said(&["tdd", "pdf"]), by: By::Ai, team: Some("dev".into()) };
        let less = ai.without("TDD");
        assert_eq!((names(&less), less.by, &less.team), (vec!["pdf"], By::Person, &None));
        // Its reason stays; one added twice is there once; three at most.
        assert_eq!(less.list[0].why, "pour pdf");
        let more = less.with("a").with("a").with("b").with("c");
        assert_eq!(names(&more), ["pdf", "a", "b"]);
        let json = serde_json::to_string(&more).unwrap();
        assert!(json.contains(r#""by":"person""#), "{json}");
        assert_eq!(serde_json::from_str::<TaskSkills>(&json).unwrap(), more);
    }

    /// A session takes the step, and writes its own choice, just before the window saves what
    /// the person chose or left to the AI.
    #[test]
    fn a_session_does_not_undo_what_the_person_just_changed() {
        let mut ours = Project::default();
        let id = ours.add_step("A", "moi");
        let ai = TaskSkills { list: said(&["tdd"]), by: By::Ai, team: None };
        let mine = TaskSkills::default().with("pdf");
        let merged = |ours: Option<&TaskSkills>, disk: &TaskSkills, mut pr: Project| {
            let mut there = pr.clone();
            there.steps[0].updated += 10;
            there.set_step_skills(&id, Some(disk.clone()));
            pr.set_step_skills(&id, ours.cloned());
            let window = pr.clone();
            pr.merge_disk(Some(&window), &there);
            pr.steps.remove(0).skills
        };
        assert_eq!(merged(Some(&mine), &ai, ours.clone()), Some(mine.clone()));
        assert_eq!(merged(None, &mine, ours.clone()), None);
        // Neither is the person's: the latest, as for the rest of the step.
        assert_eq!(merged(None, &ai, ours), Some(ai));
    }

    /// Kept with the task on this computer, absent from older files and from what is shared.
    #[test]
    fn the_choice_is_written_with_the_task_and_not_shared() {
        let mut pr = Project::default();
        let id = pr.add_step("A", "moi");
        let without = serde_json::to_string(&pr).unwrap();
        assert!(!without.contains("\"skills\""), "{without}");
        let k = TaskSkills { list: said(&["tdd"]), by: By::Ai, team: Some("tests".into()) };
        pr.set_step_skills(&id, Some(k.clone()));
        let json = serde_json::to_string(&pr).unwrap();
        let written = r#""skills":{"list":[{"name":"tdd","why":"pour tdd"}],"by":"ai","team":"tests"}"#;
        assert!(json.contains(written), "{json}");
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back.steps[0].skills, Some(k.clone()));
        let odd: Project = serde_json::from_str(&json.replace("\"ai\"", "\"later\"")).unwrap();
        assert_eq!(odd.steps[0].skills.as_ref().unwrap().by, By::Rules);

        // Another person's copy neither gives nor takes it.
        let mut theirs = pr.clone();
        theirs.steps[0].updated += 10;
        theirs.steps[0].skills = Some(TaskSkills { list: said(&["evil"]), ..Default::default() });
        pr.merge_steps(&theirs.steps, &Default::default());
        assert_eq!(pr.steps[0].skills, Some(k));
        let mut new = Project::default();
        new.merge_steps(&theirs.steps, &Default::default());
        assert_eq!(new.steps[0].skills, None);
        pr.strip_local();
        assert_eq!(pr.steps[0].skills, None);
    }
}
