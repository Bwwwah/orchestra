//! « Tableau du matin », the home screen (`View::Home`): a
//! greeting with the day's date and the space it covers; the field to ask the AI
//! (`ask_ui::card`); the card « À traiter » (the questions waiting for the person, the mockups to choose, the plans to
//! validate, the failures, the work to merge, each with its button) beside « Hier en résumé »; the band « Flux des tâches » (the open steps
//! of every project, team after team, up to the merge); one column per team (who works in
//! it, its steps in progress, blocked and finished, its tasks, its skills); and the AIs'
//! use of their subscriptions. Chosen from the column's team, the dashboard keeps that
//! team's column alone.

use super::*;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::attention::Why;
use crate::project::{Project, Step, StepStatus};

/// Around the screen (less on a narrow window), and the screen's widest.
const PAD: f32 = 32.0;
const MAX_W: f32 = 1160.0;
/// Between two cards.
const GAP: f32 = 16.0;
/// Below this width, « À traiter » and « Hier en résumé » go one under the other.
const TWO_CARDS_W: f32 = 760.0;
/// The narrowest a team's column gets before there is one column less per row.
const COLUMN_MIN_W: f32 = 200.0;
/// The most rows « À traiter » shows, the rest counted under them.
const MAX_PENDING: usize = 5;
/// The most tasks a team's column shows, the rest counted under them.
const MAX_TASKS: usize = 4;
/// The most skills a team's column names, the rest counted.
const MAX_SKILLS: usize = 4;
/// The most steps finished yesterday named in « Hier en résumé ».
const MAX_DONE_NAMED: usize = 3;
/// The chips of the people and the AIs of a team.
const CHIP: f32 = 22.0;

/// « Bonjour », « Bon après-midi », « Bonsoir » at local hour `hour`.
fn greeting(hour: u8) -> &'static str {
    match hour {
        5..=11 => crate::tr!("Bonjour", "Good morning"),
        12..=17 => crate::tr!("Bon après-midi", "Good afternoon"),
        _ => crate::tr!("Bonsoir", "Good evening"),
    }
}

/// « Bonjour Camille », or the greeting alone without a name.
fn hello(hour: u8, name: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or("");
    if first.is_empty() {
        greeting(hour).to_string()
    } else {
        format!("{} {first}", greeting(hour))
    }
}

/// The day of the week of day `days` since 1970-01-01 (a Thursday).
fn weekday(days: i64) -> &'static str {
    const FR: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    const EN: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    // 1970-01-01 was a Thursday, the fourth day from Monday.
    let i = (days + 3).rem_euclid(7) as usize;
    if crate::i18n::en() { EN[i] } else { FR[i] }
}

/// « lundi 21 décembre 2026 », « Monday, December 21, 2026 », for local day `days`.
fn date_line(days: i64) -> String {
    let date = crate::app::ai_ui::date_label(days);
    crate::trf!("{} {date}", "{}, {date}", weekday(days))
}

/// The local day (days since 1970-01-01) of `ms`.
fn local_days(ms: u64) -> i64 {
    (ms as i64 + crate::dates::local_offset_ms()).div_euclid(86_400_000)
}

/// What a click on the screen asks, done once it is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    /// A message of the inbox (a question to answer, a failure).
    Message(String),
    /// « Tout voir »: the inbox.
    Inbox,
    /// A project's page (a plan to validate).
    Project(String),
    /// A task's card: (project, step), its details.
    Step(String, String),
    /// The mockups brought for a Design task, to choose from: (project, step).
    Mockups(String, String),
    /// A debate to decide.
    Debate(String),
    /// The teams' settings, when the space has none.
    Teams,
}

/// What waits for the person in « À traiter », in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PendingKind {
    /// An AI asked something and waits for the answer.
    Question,
    /// The Design team's mockups: the teams after it wait for the choice.
    Mockup,
    /// A debate whose synthesis is there.
    Debate,
    /// The maestro's plan, or steps proposed by an AI, to validate.
    Plan,
    /// Security points, or an approval a session waits for.
    Security,
    /// A session that failed, a step sent back.
    Failure,
    /// Work to read and merge.
    Merge,
    /// A skill to allow.
    Skill,
}

impl PendingKind {
    fn label(self) -> &'static str {
        match self {
            PendingKind::Question => crate::tr!("Question", "Question"),
            PendingKind::Mockup => crate::tr!("Maquette", "Mockup"),
            PendingKind::Debate => crate::tr!("Débat", "Debate"),
            PendingKind::Plan => crate::tr!("Plan à valider", "Plan to validate"),
            PendingKind::Security => crate::tr!("Sécurité", "Security"),
            PendingKind::Failure => crate::tr!("Échec", "Failure"),
            PendingKind::Merge => crate::tr!("À fusionner", "To merge"),
            PendingKind::Skill => "Skill",
        }
    }

    fn color(self) -> Color32 {
        match self {
            PendingKind::Question => palette::ACCENT_LIGHT,
            PendingKind::Mockup | PendingKind::Debate => palette::BLOCKED,
            PendingKind::Plan => palette::TEAM_DEV,
            PendingKind::Security | PendingKind::Skill => palette::BLOCKED,
            PendingKind::Failure => palette::SENT_BACK,
            PendingKind::Merge => palette::DONE,
        }
    }

    /// The row's button.
    fn button(self) -> &'static str {
        match self {
            PendingKind::Question => crate::tr!("Répondre", "Answer"),
            PendingKind::Mockup => crate::tr!("Choisir la maquette", "Choose the mockup"),
            PendingKind::Debate => crate::tr!("Trancher", "Decide"),
            PendingKind::Plan => crate::tr!("Voir le plan", "See the plan"),
            PendingKind::Security
            | PendingKind::Failure
            | PendingKind::Merge
            | PendingKind::Skill => crate::tr!("Voir", "See"),
        }
    }
}

/// One row of « À traiter ».
#[derive(Clone, Debug, PartialEq)]
struct Pending {
    kind: PendingKind,
    title: String,
    /// Its project's name, empty for none.
    project: String,
    at: u64,
    ask: Asked,
}

/// A project waiting for its plan to be validated: its page, its name, its steps proposed.
struct PlanWaiting {
    id: String,
    name: String,
    steps: usize,
    at: u64,
}

/// The mockups of `projects` that `me` may choose from.
fn mockups_waiting(projects: &[ProjectIn], me: &str) -> Vec<Pending> {
    let of = |p: &ProjectIn| -> Vec<Pending> {
        let mine = |s: &&Step| s.awaiting_choice() && p.pr.may_choose(s, me);
        let row = |s: &Step| Pending {
            kind: PendingKind::Mockup,
            title: s.title.clone(),
            project: p.name.clone(),
            at: s.mockups.as_ref().map_or(0, |m| m.at),
            ask: Asked::Mockups(p.id.to_string(), s.id.clone()),
        };
        p.pr.steps.iter().filter(mine).map(row).collect()
    };
    projects.iter().flat_map(of).collect()
}

/// What waits for the person: the messages `waiting` in the inbox (`attention`), the `mockups`
/// to choose, those without a message included, and the plans to validate; kind after kind,
/// each newest first.
fn pending(
    inbox: &[InboxMsg],
    waiting: &[(usize, Why)],
    mockups: Vec<Pending>,
    plans: Vec<PlanWaiting>,
    project_name: &dyn Fn(&str) -> String,
) -> Vec<Pending> {
    let mut out = mockups;
    for (i, why) in waiting {
        let m = &inbox[*i];
        let kind = match why {
            Why::Question => PendingKind::Question,
            Why::Mockup => PendingKind::Mockup,
            Why::Approval | Why::Security => PendingKind::Security,
            Why::Failure | Why::SentBack => PendingKind::Failure,
            Why::Merge => PendingKind::Merge,
            Why::Skill => PendingKind::Skill,
            Why::Debate => PendingKind::Debate,
        };
        // Its task is there already, with the way to the choice.
        if let Some(crate::start_asks::Ask::Mockups(k)) = &m.asks
            && out.iter().any(|p| p.ask == Asked::Mockups(m.project.clone(), k.step.clone()))
        {
            continue;
        }
        let (text, _) = crate::model::split_analysis(&m.text);
        let title = if kind == PendingKind::Question && !text.trim().is_empty() {
            crate::richtext::one_line(text, 200)
        } else {
            m.title.clone()
        };
        out.push(Pending {
            kind,
            title,
            project: project_name(&m.project),
            at: m.at,
            ask: match crate::debate::to_decide_told(m) {
                Some(debate) => Asked::Debate(debate.into()),
                None => Asked::Message(m.id.clone()),
            },
        });
    }
    for p in plans {
        let n = p.steps;
        out.push(Pending {
            kind: PendingKind::Plan,
            title: crate::trf!(
                "{n} étape{s} proposée{s} à valider",
                "{n} proposed step{s} to validate",
                s = crate::i18n::plural(n)
            ),
            project: p.name,
            at: p.at,
            ask: Asked::Project(p.id),
        });
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.at.cmp(&a.at)));
    out
}

/// « Hier en résumé »: what moved on the local day before `now`'s.
#[derive(Debug, Default, PartialEq)]
struct Yesterday {
    /// Steps finished yesterday.
    done: usize,
    /// Autonomous sessions that ended yesterday.
    sessions: usize,
    /// Steps the Security team sent back yesterday.
    sent_back: usize,
    /// The first steps finished yesterday: (project, step).
    named: Vec<(String, String)>,
}

/// What moved yesterday in `projects` (name, project) and the sessions `runs`.
fn yesterday<'a>(
    projects: impl IntoIterator<Item = (&'a str, &'a Project)>,
    runs: &[RunRecord],
    now: u64,
) -> Yesterday {
    let day = local_days(now) - 1;
    let on_day = |ms: u64| ms > 0 && local_days(ms) == day;
    let mut y = Yesterday::default();
    let mut done: Vec<(u64, String, String)> = Vec::new();
    for (name, pr) in projects {
        for s in &pr.steps {
            if let Some(at) = s.finished_at().filter(|at| on_day(*at)) {
                y.done += 1;
                done.push((at, name.to_string(), s.title.clone()));
            }
            if s.sent_back.as_ref().is_some_and(|b| on_day(b.at)) {
                y.sent_back += 1;
            }
        }
    }
    y.sessions = runs.iter().filter(|r| on_day(r.ended)).count();
    done.sort_by_key(|d| std::cmp::Reverse(d.0));
    y.named = done
        .into_iter()
        .take(MAX_DONE_NAMED)
        .map(|(_, p, s)| (p, s))
        .collect();
    y
}

/// The most teams the summary of the day before speaks of, one sentence each.
const DIGEST_TEAMS: usize = 3;
/// The longest sentence kept from the AI's summary (characters).
const DIGEST_LINE_MAX: usize = 280;
/// The most steps, sent back steps and checks of one team given to the AI.
const DIGEST_FACTS: usize = 8;

/// « 2026-12-20 » for local day `days`, as `dates::local_day` writes it.
fn day_string(days: i64) -> String {
    let (y, m, d) = crate::dates::civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// What one team did on a day, given to the AI that sums the day up.
#[derive(Clone, Debug, Default, PartialEq)]
struct TeamDay {
    id: String,
    name: String,
    /// Steps it finished: « title · project ».
    finished: Vec<String>,
    /// Steps it sent back: « title · project — reason ».
    sent_back: Vec<String>,
    /// The checks (build, tests) of the sessions that finished its steps, first line each.
    checks: Vec<String>,
}

impl TeamDay {
    fn moved(&self) -> usize {
        self.finished.len() + self.sent_back.len()
    }
}

/// The team whose work moved step `s` last: the one that finished it. None once it is merged,
/// which is the manager's.
fn mover(s: &Step) -> Option<&str> {
    let merged = s.status == StepStatus::Done && s.finished_by.is_some();
    finished_team(s).filter(|_| !merged)
}

/// The team that finished step `s` (None: still open, or finished by no team).
fn finished_team(s: &Step) -> Option<&str> {
    if s.awaiting_merge() || s.finished_by.is_some() {
        s.finished_by.as_deref()
    } else {
        s.team_id.as_deref().filter(|_| s.status == StepStatus::Done)
    }
}

/// What each of `teams` did on local day `day` in `projects`, with the sessions `runs` that
/// ended that day: the teams that moved, at most `DIGEST_TEAMS` (the busiest), in the
/// space's order. A step sent back counts for the team that did it.
fn team_days(
    teams: &[crate::model::Team],
    projects: &[ProjectIn],
    runs: &[RunRecord],
    day: i64,
) -> Vec<TeamDay> {
    let on_day = |ms: u64| ms > 0 && local_days(ms) == day;
    let mut out: Vec<TeamDay> = teams
        .iter()
        .map(|t| TeamDay {
            id: t.id.clone(),
            name: t.name.clone(),
            ..Default::default()
        })
        .collect();
    let push = |out: &mut Vec<TeamDay>, id: &str, f: &dyn Fn(&mut TeamDay)| {
        if let Some(t) = out.iter_mut().find(|t| t.id == id) {
            f(t);
        }
    };
    for p in projects {
        for s in &p.pr.steps {
            if on_day(s.finished_at().unwrap_or(s.updated))
                && let Some(id) = mover(s)
            {
                let line = format!("{} · {}", s.title, p.name);
                push(&mut out, id, &|t| t.finished.push(line.clone()));
            }
            if let Some(b) = s.sent_back.as_ref().filter(|b| on_day(b.at)) {
                let line = format!("{} · {} — {}", s.title, p.name, b.reason.trim());
                push(&mut out, b.sender(), &|t| {
                    t.sent_back.push(line.clone())
                });
            }
        }
    }
    for r in runs
        .iter()
        .filter(|r| on_day(r.ended) && !r.checks.is_empty())
    {
        let Some(p) = projects.iter().find(|p| p.id == r.project) else {
            continue;
        };
        let mut ids: Vec<&str> = r
            .steps_done
            .iter()
            .filter_map(|title| p.pr.steps.iter().find(|s| s.title == *title))
            .filter_map(mover)
            .collect();
        ids.dedup();
        for id in ids {
            for c in &r.checks {
                let first = c.lines().next().unwrap_or("").trim().to_string();
                push(&mut out, id, &|t| {
                    if !first.is_empty() && !t.checks.contains(&first) {
                        t.checks.push(first.clone());
                    }
                });
            }
        }
    }
    let mut moved: Vec<(usize, TeamDay)> = out
        .into_iter()
        .enumerate()
        .filter(|(_, t)| t.moved() > 0)
        .collect();
    moved.sort_by_key(|(_, t)| std::cmp::Reverse(t.moved()));
    moved.truncate(DIGEST_TEAMS);
    moved.sort_by_key(|(i, _)| *i);
    moved.into_iter().map(|(_, t)| t).collect()
}

/// What the AI is asked: one sentence per team of `teams` on day `day`, from what each did
/// and the day's overall report (`auto::daily_report`), when sessions ended that day.
fn digest_prompt(day: &str, teams: &[TeamDay], report: &str) -> String {
    let mut s = crate::trf!(
        "Résume la journée du {day} d'un espace de travail, pour le tableau du matin.\n\
         Écris une seule phrase par équipe ci-dessous ({} au plus), chacune sur sa ligne, sous \
         la forme « Nom de l'équipe : phrase ». Une phrase courte et concrète (25 mots au plus) \
         sur ce que l'équipe a fini, renvoyé ou vérifié. N'invente rien, ne parle d'aucune \
         autre équipe. Pas de titre, pas de liste, pas de Markdown, rien d'autre.\n\n## Par équipe\n",
        "Sum up the day of {day} in a workspace, for the morning dashboard.\n\
         Write one sentence per team below ({} at most), each on its own line, as « Team \
         name: sentence ». A short, concrete sentence (25 words at most) on what the team \
         finished, sent back or checked. Make nothing up, speak of no other team. No title, \
         no list, no Markdown, nothing else.\n\n## By team\n",
        teams.len()
    );
    let facts = |s: &mut String, label: &str, items: &[String]| {
        if items.is_empty() {
            return;
        }
        s.push_str(&format!("- {label}\n"));
        for i in items.iter().take(DIGEST_FACTS) {
            s.push_str(&format!("  - {}\n", crate::richtext::one_line(i, 200)));
        }
        if items.len() > DIGEST_FACTS {
            s.push_str(&crate::trf!(
                "  - et {} de plus\n",
                "  - and {} more\n",
                items.len() - DIGEST_FACTS
            ));
        }
    };
    for t in teams {
        s.push_str(&format!("\n### {}\n", t.name));
        facts(
            &mut s,
            crate::tr!(
                "Finies :",
                "Finished:"
            ),
            &t.finished,
        );
        facts(
            &mut s,
            crate::tr!("Renvoyées (et pourquoi) :", "Sent back (and why):"),
            &t.sent_back,
        );
        facts(&mut s, crate::tr!("Vérifications :", "Checks:"), &t.checks);
    }
    if !report.trim().is_empty() {
        s.push_str(crate::tr!(
            "\n## Bilan de la journée\n\n",
            "\n## Daily summary\n\n"
        ));
        s.push_str(report.trim());
        s.push('\n');
    }
    s
}

/// The sentences of the AI's `answer`, one per team of `teams` named at the start of its
/// line (« Design : … »), in the AI's order, at most `DIGEST_TEAMS`; a line naming no team
/// of the day, or one already said, is dropped.
fn parse_digest(answer: &str, teams: &[TeamDay]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in answer.lines() {
        let line = crate::richtext::one_line(line, 10_000);
        let Some((name, text)) = line.split_once([':', '：']) else {
            continue;
        };
        let name = name.trim().trim_matches(['«', '»', '"', '*']).trim();
        let Some(t) = teams
            .iter()
            .find(|t| t.name.trim().eq_ignore_ascii_case(name))
        else {
            continue;
        };
        let text = crate::richtext::one_line(text, DIGEST_LINE_MAX);
        if text.is_empty() || out.iter().any(|(id, _)| *id == t.id) {
            continue;
        }
        out.push((t.id.clone(), text));
        if out.len() == DIGEST_TEAMS {
            break;
        }
    }
    out
}

/// The AI's answer and the AI, or why it failed: filled by the background thread.
type DigestSlot =
    std::sync::Arc<std::sync::Mutex<Option<Result<(String, crate::sessions::Tool), String>>>>;

/// The summary of the day before being written, kept on the app.
#[derive(Default)]
pub(super) struct DigestJob {
    /// The day being summed up, its teams and the AI's answer once it comes.
    running: Option<(String, Vec<TeamDay>, DigestSlot)>,
    /// The day last asked for while Orchestra runs: not asked again after a failure.
    tried: String,
    /// Why the last summary couldn't be written.
    failed: Option<String>,
}

/// What « Hier en résumé » says in words.
#[derive(Clone, Debug, Default, PartialEq)]
enum Digest {
    /// Nothing to say: no summary, or no team moved.
    #[default]
    None,
    /// An AI is writing it.
    Writing,
    /// Why it couldn't be written.
    Failed(String),
    /// (team name, its colour, its sentence), and the AI that wrote them.
    Lines(Vec<(String, Color32, String)>, String),
}

/// Where a task stands on its card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TaskState {
    Blocked,
    SentBack,
    /// Its mockups are there: the person chooses.
    Choice,
    Doing,
    /// A sub-task whose turn has come: the teams before have finished.
    Relay,
    Todo,
    /// A sub-task whose turn hasn't come (`TaskCard::waits`).
    Waiting,
}

impl TaskState {
    fn of(pr: &Project, s: &Step) -> TaskState {
        if !s.blocked.trim().is_empty() {
            TaskState::Blocked
        } else if s.sent_back.is_some() {
            TaskState::SentBack
        } else if s.awaiting_choice() {
            TaskState::Choice
        } else if s.status == StepStatus::Doing {
            TaskState::Doing
        } else if !pr.waiting_on(s).is_empty() {
            TaskState::Waiting
        } else if !pr.prerequisites(s).is_empty() {
            TaskState::Relay
        } else {
            TaskState::Todo
        }
    }

    fn label(self) -> &'static str {
        match self {
            TaskState::Blocked => crate::tr!("Bloquée", "Blocked"),
            TaskState::SentBack => crate::tr!("Renvoyée", "Sent back"),
            TaskState::Choice => crate::tr!("Maquette à choisir", "Mockup to choose"),
            TaskState::Doing => crate::tr!("En cours", "In progress"),
            TaskState::Relay => crate::tr!("Prend le relais", "Takes over"),
            TaskState::Todo => crate::tr!("À faire", "To do"),
            TaskState::Waiting => crate::tr!("En attente", "Waiting"),
        }
    }

    fn color(self) -> Color32 {
        match self {
            TaskState::Blocked | TaskState::Choice => palette::BLOCKED,
            TaskState::SentBack => palette::SENT_BACK,
            TaskState::Doing => palette::ACCENT,
            TaskState::Relay => palette::ACCENT_LIGHT,
            TaskState::Todo | TaskState::Waiting => palette::TEXT_FAINT,
        }
    }
}

/// A task's card in a team's column.
#[derive(Clone, Debug, PartialEq)]
struct TaskCard {
    project_id: String,
    step_id: String,
    title: String,
    project: String,
    state: TaskState,
    /// The teams it waits for, « Design » (`teams::waits_for`).
    waits: Option<String>,
    /// The AI chosen for it, if one is.
    ai: Option<crate::auto::Agent>,
}

impl TaskCard {
    /// Its state in words: « Attend Design » for a sub-task whose turn hasn't come.
    fn says(&self) -> String {
        match &self.waits {
            Some(teams) if self.state == TaskState::Waiting => {
                crate::trf!("Attend {teams}", "Waits for {teams}")
            }
            _ => self.state.label().to_string(),
        }
    }
}

/// A team's column.
#[derive(Clone, Debug, PartialEq)]
struct Column {
    team: NavTeam,
    /// Who works in it: people round, AIs in their colour.
    members: Vec<(String, Option<Color32>)>,
    doing: usize,
    blocked: usize,
    /// Steps it finished, merged or not.
    finished: usize,
    /// Its open steps, blocked first, then sent back, in progress, taking over, to do and
    /// waiting for another team.
    tasks: Vec<TaskCard>,
    skills: Vec<String>,
}

/// One project as the columns read it: its page, its name and its steps.
struct ProjectIn<'a> {
    id: &'a str,
    name: String,
    pr: &'a Project,
}

/// The projects among `pages`, as the screen reads them.
fn projects_in<'a>(pages: &[&'a Page]) -> Vec<ProjectIn<'a>> {
    pages
        .iter()
        .filter_map(|p| {
            Some(ProjectIn {
                id: &p.id,
                name: p.display_title(),
                pr: p.project.as_ref()?,
            })
        })
        .collect()
}

/// The team `team`'s figures and open tasks over `projects`, with the space's `teams`.
fn column_figures(
    team: &crate::model::Team,
    projects: &[ProjectIn],
    teams: &[crate::model::Team],
) -> (usize, usize, usize, Vec<TaskCard>) {
    let (mut doing, mut blocked, mut finished) = (0, 0, 0);
    let mut tasks = Vec::new();
    for p in projects {
        for s in &p.pr.steps {
            if s.status != StepStatus::Done && s.team_id.as_deref() == Some(team.id.as_str()) {
                let state = TaskState::of(p.pr, s);
                match state {
                    TaskState::Blocked => blocked += 1,
                    TaskState::Doing => doing += 1,
                    _ => {}
                }
                tasks.push(TaskCard {
                    project_id: p.id.to_string(),
                    step_id: s.id.clone(),
                    title: s.title.clone(),
                    project: p.name.clone(),
                    state,
                    waits: crate::teams::waits_for(p.pr, s, teams),
                    ai: s.agent,
                });
            }
            if finished_team(s) == Some(team.id.as_str())
                || crate::teams::went_through(p.pr, s, teams, &team.id)
            {
                finished += 1;
            }
        }
    }
    tasks.sort_by_key(|t| t.state);
    (doing, blocked, finished, tasks)
}

/// The columns of the space's `teams` (only `only`'s when the dashboard is filtered on it),
/// with the names of the people of the space by key.
fn columns(
    teams: &[crate::model::Team],
    projects: &[ProjectIn],
    people: &[(String, String)],
    only: Option<&str>,
) -> Vec<Column> {
    teams
        .iter()
        .filter(|t| only.is_none_or(|id| t.id == id))
        .map(|t| {
            let members = t
                .members
                .iter()
                .filter_map(|m| {
                    if !m.ai.is_empty() {
                        let ai = crate::setup::Ai::ALL
                            .into_iter()
                            .find(|a| a.key() == m.ai)?;
                        Some((ai.label().to_string(), Some(palette::ai(ai))))
                    } else {
                        let name = people
                            .iter()
                            .find(|(k, _)| *k == m.person)
                            .map_or_else(|| m.person.chars().take(8).collect(), |(_, n)| n.clone());
                        Some((name, None))
                    }
                })
                .collect();
            let (doing, blocked, finished, tasks) = column_figures(t, projects, teams);
            Column {
                team: NavTeam::of(t),
                members,
                doing,
                blocked,
                finished,
                tasks,
                skills: t.skills.clone(),
            }
        })
        .collect()
}

/// « Flux des tâches »: one stage per team of the space with who works in it and the open
/// steps it holds in every project, then « Fusion » with those waiting for the merge.
fn flow(columns: &[Column], projects: &[ProjectIn]) -> Vec<(String, Color32, String, usize)> {
    let mut out: Vec<(String, Color32, String, usize)> = columns
        .iter()
        .map(|c| {
            let who: Vec<String> = c.members.iter().map(|(n, _)| n.clone()).collect();
            (
                c.team.name.clone(),
                c.team.color,
                crate::app::nav_column::who_line(&who),
                c.tasks.len(),
            )
        })
        .collect();
    let merge = projects
        .iter()
        .flat_map(|p| &p.pr.steps)
        .filter(|s| s.awaiting_merge())
        .count();
    out.push((
        crate::tr!("Fusion", "Merge").into(),
        palette::ACCENT,
        String::new(),
        merge,
    ));
    out
}

/// Everything the screen shows but the AIs' use, drawn by the Sessions screen's rows.
struct Morning {
    hello: String,
    date: String,
    /// « Atelier · Privé · 1 membre · 4 projets ».
    scope: String,
    pending: Vec<Pending>,
    yesterday: Yesterday,
    /// The day before in words, one sentence per team, written by an AI.
    digest: Digest,
    flow: Vec<(String, Color32, String, usize)>,
    columns: Vec<Column>,
    /// The space has no team at all.
    no_teams: bool,
    /// The team the dashboard is filtered on.
    team_only: Option<String>,
}

/// A short pill: `text` in `color` on a faint fill of it.
fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(text.into(), typo::semibold(11.0), color);
    let size = egui::vec2(g.size().x + 14.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, color.gamma_multiply(0.16));
    p.galley(rect.center() - g.size() / 2.0, g, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    resp
}

/// A card's title, with `extra` faint on the right.
fn card_head(ui: &mut egui::Ui, title: &str, extra: &str) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !extra.is_empty() {
                ui.label(
                    RichText::new(extra)
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                );
                ui.add_space(8.0);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .font(typo::semibold(typo::CARD_TITLE))
                            .color(palette::TEXT),
                    )
                    .truncate(),
                );
            });
        });
    });
}

/// Faint words, wrapped.
fn faint(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(typo::text(13.0))
                .color(palette::TEXT_FAINT),
        )
        .wrap(),
    );
}

/// Words on `lines` lines at most, cut with « … », the whole on hover.
fn cut(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, lines: usize) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping {
        max_width: ui.available_width(),
        max_rows: lines,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let elided = g.elided;
    let r = ui.add(egui::Label::new(g).selectable(false));
    if elided {
        r.on_hover_text(text);
    }
}

/// The head: the greeting, the date and the space.
fn head(ui: &mut egui::Ui, m: &Morning) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add(
            egui::Label::new(
                RichText::new(&m.hello)
                    .font(typo::title(typo::SCREEN_TITLE))
                    .color(palette::TEXT),
            )
            .wrap(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(format!("{} · {}", m.date, m.scope))
                    .font(typo::text(typo::TEXT))
                    .color(palette::TEXT_SECOND),
            )
            .wrap(),
        );
    });
}

/// One row of « À traiter »; true: its button clicked.
fn pending_row(ui: &mut egui::Ui, p: &Pending) -> bool {
    let mut go = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = kit::button(ui, p.kind.button(), false).clicked();
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                pill(ui, p.kind.label(), p.kind.color());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(&p.title)
                                .font(typo::medium(13.5))
                                .color(palette::TEXT),
                        )
                        .truncate(),
                    );
                    let mut under = super::chrome::relative_time(p.at);
                    if !p.project.is_empty() {
                        under = format!("{} · {under}", p.project);
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(under)
                                .font(typo::text(typo::CAPTION))
                                .color(palette::TEXT_FAINT),
                        )
                        .truncate(),
                    );
                });
            });
        });
    });
    go
}

/// The card « À traiter ».
fn pending_card(ui: &mut egui::Ui, list: &[Pending], asked: &mut Option<Asked>) {
    let r = kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let extra = match list.len() {
            0 => String::new(),
            n => crate::trf!("{n} en attente", "{n} waiting"),
        };
        card_head(ui, crate::tr!("À traiter", "To deal with"), &extra);
        if list.is_empty() {
            faint(
                ui,
                crate::tr!(
                    "Rien n'attend ta réponse.",
                    "Nothing waits for your answer."
                ),
            );
            return;
        }
        for p in list.iter().take(MAX_PENDING) {
            if pending_row(ui, p) {
                *asked = Some(p.ask.clone());
            }
        }
        if list.len() > MAX_PENDING {
            let more = list.len() - MAX_PENDING;
            let text = crate::trf!(
                "Tout voir dans la boîte de réception ({more} de plus)",
                "See all in the inbox ({more} more)"
            );
            if ui
                .add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(typo::medium(typo::CAPTION))
                            .color(palette::ACCENT_LIGHT),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *asked = Some(Asked::Inbox);
            }
        }
    });
    crate::app::tutorial::mark(ui, "morning:todo", r.response.rect);
}

/// One figure of « Hier en résumé »: the number big, what it counts under it.
fn figure(ui: &mut egui::Ui, n: usize, label: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, color);
            ui.label(
                RichText::new(n.to_string())
                    .font(typo::title(24.0))
                    .color(palette::TEXT),
            );
        });
        ui.label(
            RichText::new(label)
                .font(typo::text(typo::CAPTION))
                .color(palette::TEXT_SECOND),
        );
    });
}

/// One team's sentence of the day before: its colour, its name, what it did.
fn digest_line(ui: &mut egui::Ui, team: &str, color: Color32, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 18.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(egui::pos2(dot.center().x, dot.top() + 9.0), 4.0, color);
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &format!("{team} · "),
            0.0,
            egui::TextFormat::simple(typo::semibold(13.0), palette::TEXT),
        );
        job.append(
            text,
            0.0,
            egui::TextFormat::simple(typo::text(13.0), palette::TEXT_SECOND),
        );
        job.wrap.max_width = ui.available_width();
        ui.add(egui::Label::new(job).wrap());
    });
}

/// The card « Hier en résumé ».
fn yesterday_card(ui: &mut egui::Ui, y: &Yesterday, digest: &Digest) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        card_head(ui, crate::tr!("Hier en résumé", "Yesterday in short"), "");
        if *y == Yesterday::default() {
            faint(
                ui,
                crate::tr!(
                    "Rien n'a avancé hier dans cet espace.",
                    "Nothing moved yesterday in this space."
                ),
            );
            return;
        }
        ui.columns(3, |cols| {
            figure(
                &mut cols[0],
                y.done,
                crate::tr!("Tâches finies", "Tasks finished"),
                palette::DONE,
            );
            figure(
                &mut cols[1],
                y.sessions,
                crate::tr!("Sessions d'IA", "AI sessions"),
                palette::ACCENT,
            );
            figure(
                &mut cols[2],
                y.sent_back,
                crate::tr!("Renvois", "Sent back"),
                palette::SENT_BACK,
            );
        });
        match digest {
            Digest::Lines(lines, by) if !lines.is_empty() => {
                for (team, color, text) in lines {
                    digest_line(ui, team, *color, text);
                }
                ui.label(
                    RichText::new(crate::trf!(
                        "Résumé écrit par {by}",
                        "Summary written by {by}"
                    ))
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
                );
                return;
            }
            Digest::Writing => faint(
                ui,
                crate::tr!(
                    "Une IA écrit le résumé d'hier, équipe par équipe…",
                    "An AI is writing yesterday's summary, team by team…"
                ),
            ),
            Digest::Failed(e) => faint(
                ui,
                &crate::trf!(
                    "Le résumé d'hier n'a pas pu être écrit : {e}",
                    "Yesterday's summary couldn't be written: {e}"
                ),
            ),
            _ => {}
        }
        for (project, step) in &y.named {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("✓")
                        .font(typo::semibold(12.0))
                        .color(palette::DONE),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{step} · {project}"))
                            .font(typo::text(13.0))
                            .color(palette::TEXT_SECOND),
                    )
                    .truncate(),
                );
            });
        }
    });
}

/// The band « Flux des tâches ».
fn flow_card(ui: &mut egui::Ui, flow: &[(String, Color32, String, usize)]) {
    let r = kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let open: usize = flow.iter().map(|f| f.3).sum();
        let extra = match open {
            0 => crate::tr!("aucune tâche ouverte", "no open task").to_string(),
            1 => crate::tr!("1 tâche ouverte", "1 open task").to_string(),
            n => crate::trf!("{n} tâches ouvertes", "{n} open tasks"),
        };
        card_head(ui, crate::tr!("Flux des tâches", "Task flow"), &extra);
        let stages: Vec<kit::Stage> = flow
            .iter()
            .map(|(name, color, who, tasks)| kit::Stage {
                name,
                color: *color,
                who,
                tasks: *tasks,
            })
            .collect();
        kit::team_flow(ui, &stages, false);
    });
    crate::app::tutorial::mark(ui, "morning:flow", r.response.rect);
}

/// One counter of a team's column: the number, what it counts.
fn counter(ui: &mut egui::Ui, n: usize, label: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            RichText::new(n.to_string())
                .font(typo::semibold(18.0))
                .color(if n > 0 { color } else { palette::TEXT_FAINT }),
        );
        ui.label(
            RichText::new(label)
                .font(typo::text(11.5))
                .color(palette::TEXT_FAINT),
        );
    });
}

/// A task's card in a column; clicked: its details.
fn task_card(ui: &mut egui::Ui, t: &TaskCard) -> egui::Response {
    let name = format!("{} · {}", t.title, t.project);
    let state = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let says = t.says();
        kit::status_dot(ui, t.state.color(), &says);
        let words = RichText::new(says)
            .font(typo::medium(11.5))
            .color(t.state.color());
        ui.add(egui::Label::new(words).truncate());
    };
    kit::card_button(ui, &name, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        cut(ui, &t.title, typo::medium(13.0), palette::TEXT, 2);
        // The teams waited for can be long: on a line of their own, cut at the card's edge.
        let alone = t.state == TaskState::Waiting;
        if alone {
            ui.horizontal(state);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if !alone {
                state(ui);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(a) = t.ai {
                    kit::member_chip(
                        ui,
                        &kit::Member {
                            name: a.label(),
                            ai: Some(palette::ai(a.ai())),
                        },
                        18.0,
                    );
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(&t.project)
                            .font(typo::text(11.5))
                            .color(palette::TEXT_FAINT),
                    )
                    .truncate(),
                );
            });
        });
    })
    .response
}

/// A team's column.
fn column_ui(ui: &mut egui::Ui, c: &Column, asked: &mut Option<Asked>) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        // Its colour, its name, who works in it.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, c.team.color);
            ui.add(
                egui::Label::new(
                    RichText::new(&c.team.name)
                        .font(typo::semibold(typo::CARD_TITLE))
                        .color(palette::TEXT),
                )
                .truncate(),
            );
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if c.members.is_empty() {
                ui.label(
                    RichText::new(crate::tr!("Personne pour l'instant", "Nobody yet"))
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_FAINT),
                );
            }
            for (name, ai) in &c.members {
                kit::member_chip(ui, &kit::Member { name, ai: *ai }, CHIP);
            }
        });
        ui.columns(3, |cols| {
            counter(
                &mut cols[0],
                c.doing,
                crate::tr!("en cours", "in progress"),
                palette::ACCENT_LIGHT,
            );
            counter(
                &mut cols[1],
                c.blocked,
                crate::tr!("bloquées", "blocked"),
                palette::BLOCKED,
            );
            counter(
                &mut cols[2],
                c.finished,
                crate::tr!("finies", "finished"),
                palette::DONE,
            )
        });
        if c.tasks.is_empty() {
            faint(ui, crate::tr!("Aucune tâche ouverte.", "No open task."));
        }
        for t in c.tasks.iter().take(MAX_TASKS) {
            if task_card(ui, t).clicked() {
                *asked = Some(Asked::Step(t.project_id.clone(), t.step_id.clone()));
            }
        }
        if c.tasks.len() > MAX_TASKS {
            let more = c.tasks.len() - MAX_TASKS;
            ui.label(
                RichText::new(crate::trf!("+{more} autres", "+{more} more"))
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
            );
        }
        if !c.skills.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for s in c.skills.iter().take(MAX_SKILLS) {
                    pill(ui, s, palette::TEXT_SECOND);
                }
                if c.skills.len() > MAX_SKILLS {
                    let rest = &c.skills[MAX_SKILLS..];
                    pill(ui, &format!("+{}", rest.len()), palette::TEXT_FAINT)
                        .on_hover_text(rest.join("\n"));
                }
            });
        }
    });
}

/// How many columns side by side in `width`, and how wide each is.
fn grid(width: f32, n: usize) -> (usize, f32) {
    let fit = ((width + GAP) / (COLUMN_MIN_W + GAP)).floor().max(1.0) as usize;
    let cols = fit.min(n.max(1));
    (cols, (width - GAP * (cols as f32 - 1.0)) / cols as f32)
}

/// The whole screen, centred; `ask` draws the card to ask the AI, `usage` the AIs' use of
/// their subscriptions in its card.
fn screen(
    ui: &mut egui::Ui,
    m: &Morning,
    ask: impl FnOnce(&mut egui::Ui),
    usage: impl FnOnce(&mut egui::Ui),
) -> Option<Asked> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let mut asked = None;
    ui.add_space(28.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = GAP;
            head(ui, m);
            let card = ui.scope(ask).response.rect;
            crate::app::tutorial::mark(ui, "morning:ask", card);
            if width >= TWO_CARDS_W {
                let left = ((width - GAP) * 0.58).floor();
                let right = width - GAP - left;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    ui.vertical(|ui| {
                        ui.set_width(left);
                        pending_card(ui, &m.pending, &mut asked);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(right);
                        yesterday_card(ui, &m.yesterday, &m.digest);
                    });
                });
            } else {
                pending_card(ui, &m.pending, &mut asked);
                yesterday_card(ui, &m.yesterday, &m.digest);
            }
            if m.team_only.is_none() {
                flow_card(ui, &m.flow);
            }
            if m.no_teams {
                kit::card(ui, |ui| {
                    card_head(ui, crate::tr!("Équipes", "Teams"), "");
                    faint(
                        ui,
                        crate::tr!(
                            "Cet espace n'a pas d'équipe. Compose-les dans Réglages › Espace et membres.",
                            "This space has no team. Make them up in Settings › Space and members."
                        ),
                    );
                    if kit::button(ui, crate::tr!("Composer les équipes", "Make up the teams"), false)
                        .clicked()
                    {
                        asked = Some(Asked::Teams);
                    }
                });
            } else {
                let (cols, col_w) = grid(width, m.columns.len());
                let top = ui.cursor().top();
                for row in m.columns.chunks(cols) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        for c in row {
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                column_ui(ui, c, &mut asked);
                            });
                        }
                    });
                }
                let teams = egui::Rect::from_min_max(
                    egui::pos2(ui.min_rect().left(), top),
                    egui::pos2(ui.min_rect().left() + width, ui.cursor().top()),
                );
                crate::app::tutorial::mark(ui, "morning:teams", teams);
            }
            let r = kit::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                card_head(
                    ui,
                    crate::tr!("Consommation des IA", "The AIs' use"),
                    crate::tr!("cette semaine", "this week"),
                );
                usage(ui);
            });
            crate::app::tutorial::mark(ui, "morning:usage", r.response.rect);
        });
    });
    ui.add_space(40.0);
    asked
}

impl NotesApp {
    /// What the screen shows, at `now`.
    fn morning(&self, ctx: &egui::Context, now: u64) -> Morning {
        let me = crate::app::members_ui::my_id(ctx);
        let my_name = self.my_name();
        let people = crate::app::settings::teams::space_people(&self.ws, &me, &my_name);
        let space = crate::space::current();
        let shared = space.server().is_some();
        let pages = self.ws.projects();
        let projects = projects_in(&pages);
        let n = projects.len();
        let count = match n {
            0 => crate::tr!("aucun projet", "no project").to_string(),
            1 => crate::tr!("1 projet", "1 project").to_string(),
            n => crate::trf!("{n} projets", "{n} projects"),
        };
        let scope = format!(
            "{} · {} · {count}",
            self.listed_name(&space),
            crate::app::nav_column::space_line(shared, people.len())
        );
        let name_of = |id: &str| {
            projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_default()
        };
        let plans: Vec<PlanWaiting> = projects
            .iter()
            .filter_map(|p| {
                let plan = self.ai.plans.get(p.id).map_or(0, Vec::len);
                let proposed = self.ai.proposals.get(p.id).map_or(0, Vec::len);
                let steps = plan.max(proposed);
                (steps > 0).then(|| PlanWaiting {
                    id: p.id.to_string(),
                    name: p.name.clone(),
                    steps,
                    at: p.pr.last_activity,
                })
            })
            .collect();
        let only = self
            .dashboard_team
            .as_deref()
            .filter(|id| self.ws.teams.iter().any(|t| t.id == *id));
        let columns = columns(&self.ws.teams, &projects, &people, only);
        let flow = flow(&columns, &projects);
        Morning {
            hello: hello(crate::dates::local_hour(now), &my_name),
            date: date_line(local_days(now)),
            scope,
            pending: pending(&self.ws.inbox, &self.inbox_waiting(), mockups_waiting(&projects, &me), plans, &name_of),
            yesterday: yesterday(
                projects.iter().map(|p| (p.name.as_str(), p.pr)),
                &self.ws.runs,
                now,
            ),
            digest: self.digest(now, only),
            flow,
            columns,
            no_teams: self.ws.teams.is_empty(),
            team_only: only.map(str::to_string),
        }
    }

    /// What « Hier en résumé » says in words at `now` (only `only`'s sentence when the
    /// dashboard is filtered on that team).
    fn digest(&self, now: u64, only: Option<&str>) -> Digest {
        let day = day_string(local_days(now) - 1);
        if self.morning_digest.running.is_some() {
            return Digest::Writing;
        }
        if let Some(d) = self
            .ws
            .settings
            .orch
            .morning_digest
            .as_ref()
            .filter(|d| d.day == day)
        {
            let lines = d
                .lines
                .iter()
                .filter(|(id, _)| only.is_none_or(|o| o == id))
                .filter_map(|(id, text)| {
                    let t = NavTeam::of(self.ws.teams.iter().find(|t| t.id == *id)?);
                    Some((t.name, t.color, text.clone()))
                })
                .collect();
            return Digest::Lines(lines, d.by.clone());
        }
        match &self.morning_digest.failed {
            Some(e) => Digest::Failed(e.clone()),
            None => Digest::None,
        }
    }

    /// At the first opening of the day, have an AI write the summary of the day before (one
    /// sentence per team that moved), kept with its day so as not to write it again; collect
    /// its answer once it comes. A day where no team moved is kept without asking any AI. A
    /// failure is said on the card and asked again at the next launch.
    fn digest_tick(&mut self, ctx: &egui::Context, now: u64) {
        if let Some((day, teams, slot)) = self.morning_digest.running.take() {
            let res = slot.lock_or_recover().take();
            match res {
                None => {
                    self.morning_digest.running = Some((day, teams, slot));
                    ctx.request_repaint_after(std::time::Duration::from_secs(1));
                }
                Some(Ok((text, tool))) => {
                    let lines = parse_digest(&text, &teams);
                    if lines.is_empty() {
                        self.morning_digest.failed = Some(
                            crate::tr!(
                                "la réponse de l'IA n'a pas pu être lue",
                                "the AI's answer couldn't be read"
                            )
                            .into(),
                        );
                    } else {
                        self.ws.settings.orch.morning_digest = Some(crate::model::MorningDigest {
                            day,
                            lines,
                            by: tool.label().to_string(),
                        });
                        self.detect_changes();
                    }
                }
                Some(Err(e)) => self.morning_digest.failed = Some(e),
            }
            return;
        }
        let yesterday = local_days(now) - 1;
        let day = day_string(yesterday);
        let kept = self
            .ws
            .settings
            .orch
            .morning_digest
            .as_ref()
            .is_some_and(|d| d.day == day);
        if kept || self.morning_digest.tried == day {
            return;
        }
        self.morning_digest.tried = day.clone();
        self.morning_digest.failed = None;
        let (teams, prompt) = {
            let pages = self.ws.projects();
            let projects = projects_in(&pages);
            let teams = team_days(&self.ws.teams, &projects, &self.ws.runs, yesterday);
            let runs: Vec<&RunRecord> = self
                .ws
                .runs
                .iter()
                .filter(|r| r.ended > 0 && local_days(r.ended) == yesterday)
                .collect();
            let report = if runs.is_empty() {
                String::new()
            } else {
                crate::auto::daily_report(&day, &runs)
            };
            let prompt = digest_prompt(&day, &teams, &report);
            (teams, prompt)
        };
        if teams.is_empty() {
            self.ws.settings.orch.morning_digest = Some(crate::model::MorningDigest {
                day,
                ..Default::default()
            });
            self.detect_changes();
            return;
        }
        // Never a real AI from the tests.
        if cfg!(test) {
            return;
        }
        let slot: DigestSlot = std::sync::Arc::default();
        let (s2, c2) = (slot.clone(), ctx.clone());
        let folder = dirs::home_dir()
            .map(|h| h.display().to_string())
            .unwrap_or_default();
        std::thread::spawn(move || {
            // Putting given facts into words: a lighter model is enough, and no tool.
            let res = crate::sync::ask_light(&folder, prompt, "", 3, None);
            *s2.lock_or_recover() = Some(res);
            c2.request_repaint();
        });
        self.morning_digest.running = Some((day, teams, slot));
    }

    /// « Tableau du matin », the home screen.
    pub(super) fn morning_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let now = crate::model::wall_ms();
        self.digest_tick(&ctx, now);
        let m = self.morning(&ctx, now);
        // The conversations, read from their file the first time.
        self.chats();
        let (mut ask, mut act) = (std::mem::take(&mut self.ask), None);
        let mut measure = None;
        let asked = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("morning")
            .show(ui, |ui| {
                let field = |ui: &mut egui::Ui| act = self.ask_card(ui, &mut ask);
                screen(ui, &m, field, |ui| {
                    measure = self.measure_cards(ui);
                    if self.subscription_rows(ui, now) == 0 {
                        faint(
                            ui,
                            crate::tr!(
                                "Aucune IA branchée : branche-en une dans Réglages › IA et comptes.",
                                "No AI plugged in: plug one in Settings › AI and accounts."
                            ),
                        );
                    }
                })
            })
            .inner;
        self.ask = ask;
        if let Some(act) = act {
            self.ask_act(&ctx, act, None, actions);
        }
        if let Some(act) = measure {
            self.measure_act(act);
        }
        match asked {
            Some(Asked::Message(id)) => {
                crate::app::orch_ui::show_message(&ctx, &id);
                actions.push(Action::ShowInbox);
            }
            Some(Asked::Inbox) => actions.push(Action::ShowInbox),
            Some(Asked::Project(id)) => {
                crate::app::projects::show_plan(&ctx, &id, self.ai.plans.contains_key(&id));
                actions.push(Action::Open(id));
            }
            Some(Asked::Step(project, step)) => {
                crate::app::projects::show_step_details(&ctx, &project, &step);
                actions.push(Action::Open(project));
            }
            Some(Asked::Mockups(project, step)) => actions.push(Action::ShowMockups(project, step)),
            Some(Asked::Debate(id)) => actions.push(Action::OpenDebate(id)),
            Some(Asked::Teams) => self.open_settings(SettingsTab::General),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn step(id: &str, status: StepStatus, team: Option<&str>) -> Step {
        let mut s: Step =
            serde_json::from_value(serde_json::json!({ "id": id, "title": id })).unwrap();
        s.status = status;
        s.team_id = team.map(str::to_string);
        s
    }

    fn msg(id: &str, kind: &str, at: u64) -> InboxMsg {
        InboxMsg {
            id: id.into(),
            kind: kind.into(),
            at,
            title: format!("Titre {id}"),
            project: "p1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_greeting_follows_the_hour_and_takes_the_first_name() {
        assert_eq!(hello(8, "Camille Martin"), "Bonjour Camille");
        assert_eq!(hello(14, "Camille"), "Bon après-midi Camille");
        assert_eq!(hello(21, ""), "Bonsoir");
        assert_eq!(hello(2, "  "), "Bonsoir");
    }

    #[test]
    fn the_date_says_the_day_of_the_week() {
        // 2026-12-21 is a Monday.
        let days = crate::dates::days_from_civil(2026, 12, 21);
        assert_eq!(date_line(days), "lundi 21 décembre 2026");
        assert_eq!(weekday(0), "jeudi");
        assert_eq!(weekday(days + 6), "dimanche");
    }

    #[test]
    fn what_waits_in_the_inbox_comes_kind_after_kind_with_the_plans() {
        let mut asked = msg("q1", "question", 5);
        asked.text = format!(
            "Garder l'API ?\n{} recommandation",
            crate::model::ANALYSIS_MARK
        );
        let mut inbox = vec![
            msg("e1", "erreur", 8),
            asked,
            // Activity: not among those waiting.
            msg("i1", "info", 9),
            msg("r1", crate::teams::SENT_BACK_KIND, 7),
            msg("f1", "fin", 9),
            msg("s1", crate::preflight::known::KIND, 3),
            msg("k1", crate::skills::monthly::KIND, 4),
            msg("m1", crate::start_asks::MOCKUPS_KIND, 2),
            msg("debat-a-trancher-d1", crate::debate::DECIDE_KIND, 1),
        ];
        let plans = vec![PlanWaiting {
            id: "p2".into(),
            name: "Atelier".into(),
            steps: 3,
            at: 1,
        }];
        let mut pr = Project::default();
        let drawn = pr.add_step("Dessiner", "moi");
        pr.add_step("Coder", "moi");
        assert!(pr.await_choice(&drawn, "ici"));
        let projects = [ProjectIn { id: "p3", name: "Site".into(), pr: &pr }];
        assert_eq!(TaskState::of(&pr, &pr.steps[0]).label(), "Maquette à choisir");
        let mockups = mockups_waiting(&projects, "");
        // The message of these mockups: one row, not two.
        let brought = crate::start_asks::Mockups { step: drawn.clone(), ..Default::default() };
        inbox[7].asks = Some(crate::start_asks::Ask::Mockups(brought));
        inbox[7].project = "p3".into();
        let waiting = [
            (0, Why::Failure),
            (1, Why::Question),
            (3, Why::SentBack),
            (4, Why::Merge),
            (5, Why::Security),
            (6, Why::Skill),
            (7, Why::Mockup),
            (8, Why::Debate),
        ];
        let list = pending(&inbox, &waiting, mockups, plans, &|id| format!("Projet {id}"));
        let kinds: Vec<(PendingKind, &Asked)> = list.iter().map(|p| (p.kind, &p.ask)).collect();
        assert_eq!(
            kinds,
            vec![
                (PendingKind::Question, &Asked::Message("q1".into())),
                (PendingKind::Mockup, &Asked::Mockups("p3".into(), drawn.clone())),
                (PendingKind::Debate, &Asked::Debate("d1".into())),
                (PendingKind::Plan, &Asked::Project("p2".into())),
                (PendingKind::Security, &Asked::Message("s1".into())),
                (PendingKind::Failure, &Asked::Message("e1".into())),
                (PendingKind::Failure, &Asked::Message("r1".into())),
                (PendingKind::Merge, &Asked::Message("f1".into())),
                (PendingKind::Skill, &Asked::Message("k1".into())),
            ]
        );
        // A question shows what the AI asked, without the responder's analysis.
        assert_eq!(list[0].title, "Garder l'API ?");
        assert_eq!(list[0].project, "Projet p1");
        assert_eq!((list[1].title.as_str(), list[1].project.as_str()), ("Dessiner", "Site"));
        assert_eq!(list[3].title, "3 étapes proposées à valider");
    }

    #[test]
    fn yesterday_counts_the_steps_finished_the_sessions_and_the_sent_back() {
        let now = crate::model::now_ms();
        let day = 86_400_000;
        let mut pr = Project::default();
        let mut done = step("Écrire la doc", StepStatus::Done, None);
        done.updated = now - day;
        let mut today = step("Aujourd'hui", StepStatus::Done, None);
        today.updated = now;
        let mut back = step("Renvoyée", StepStatus::Todo, Some("dev"));
        back.sent_back = Some(crate::project::SentBack {
            reason: "faille".into(),
            by: "Claude".into(),
            at: now - day,
            to: "dev".into(),
            ..Default::default()
        });
        pr.steps = vec![done, today, back];
        let runs = vec![
            RunRecord {
                ended: now - day,
                ..Default::default()
            },
            RunRecord {
                ended: now,
                ..Default::default()
            },
        ];
        let y = yesterday([("Atelier", &pr)], &runs, now);
        assert_eq!(
            y,
            Yesterday {
                done: 1,
                sessions: 1,
                sent_back: 1,
                named: vec![("Atelier".into(), "Écrire la doc".into())],
            }
        );
        assert_eq!(
            yesterday([("Atelier", &pr)], &[], now + 3 * day),
            Yesterday::default()
        );
    }

    #[test]
    fn a_column_counts_its_steps_and_what_it_finished() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        let mut blocked = step("b", StepStatus::Doing, Some("dev"));
        blocked.blocked = "attend une clé".into();
        pr.steps = vec![
            step("d1", StepStatus::Doing, Some("dev")),
            blocked,
            step("t1", StepStatus::Todo, Some("dev")),
            // Another team's: Développement has nothing to do with it.
            step("t2", StepStatus::Todo, Some("tests")),
            // Through every team, when steps still went from one to the next.
            step("m", StepStatus::Todo, Some(crate::teams::MERGE)),
            step("x", StepStatus::Done, Some(crate::teams::MERGE)),
            // Finished at Développement.
            step("f", StepStatus::Done, Some("dev")),
            step("none", StepStatus::Doing, None),
        ];
        let projects = vec![ProjectIn {
            id: "p1",
            name: "Atelier".into(),
            pr: &pr,
        }];
        let mut teams = teams;
        let dev = teams.iter_mut().find(|t| t.id == "dev").unwrap();
        dev.members = vec![
            crate::model::TeamMember {
                person: "k1".into(),
                ..Default::default()
            },
            crate::model::TeamMember {
                ai: crate::setup::Ai::ClaudeCode.key().into(),
                ..Default::default()
            },
        ];
        let people = vec![("k1".to_string(), "Camille".to_string())];
        let cols = columns(&teams, &projects, &people, None);
        assert_eq!(cols.len(), 4);
        let dev = cols.iter().find(|c| c.team.id == "dev").unwrap();
        assert_eq!((dev.doing, dev.blocked, dev.finished), (1, 1, 3));
        let order: Vec<&str> = dev.tasks.iter().map(|t| t.step_id.as_str()).collect();
        assert_eq!(order, ["b", "d1", "t1"]);
        assert_eq!(dev.members[0], ("Camille".to_string(), None));
        assert_eq!(dev.members[1].0, crate::setup::Ai::ClaudeCode.label());
        assert!(dev.members[1].1.is_some());
        let security = cols.iter().find(|c| c.team.id == "security").unwrap();
        assert_eq!((security.tasks.len(), security.finished), (0, 2));
        // The flow: each team's open steps, then the merge.
        let f = flow(&cols, &projects);
        let counts: Vec<usize> = f.iter().map(|s| s.3).collect();
        assert_eq!(counts, [0, 3, 1, 0, 1]);
        assert_eq!(f[1].2, "Camille +1");
        // Filtered on a team: its column alone.
        let only = columns(&teams, &projects, &people, Some("tests"));
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].team.id, "tests");
    }

    /// Sub-tasks: each team's card says whether its turn has come, and only the team that
    /// finished one counts it.
    #[test]
    fn a_column_says_when_a_team_takes_over() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        let g = pr.add_group("Demande", None);
        let ids: Vec<String> = ["design", "dev", "tests"]
            .iter()
            .map(|t| {
                let id = pr.add_step(t, "moi");
                pr.set_step_team(&id, Some(t));
                id
            })
            .collect();
        for i in 0..3 {
            assert!(pr.set_step_group(&ids[i], Some(&g), &ids[i.saturating_sub(1)..i]));
        }
        let seen = |pr: &Project| -> Vec<(usize, Vec<String>)> {
            let projects = vec![ProjectIn { id: "p1", name: "Atelier".into(), pr }];
            columns(&teams, &projects, &[], None)
                .iter()
                .map(|c| (c.finished, c.tasks.iter().map(TaskCard::says).collect()))
                .collect()
        };
        let says = |t: &str| vec![t.to_string()];
        assert_eq!(
            seen(&pr),
            [
                (0, says("À faire")),
                (0, says("Attend Design")),
                (0, says("Attend Développement")),
                (0, vec![]),
            ]
        );
        crate::teams::finish(&mut pr, &ids[0]);
        let now = seen(&pr);
        assert_eq!(now[0], (1, vec![]));
        assert_eq!(now[1], (0, says("Prend le relais")));
        assert_eq!(now[2], (0, says("Attend Développement")));
        // The last one waits for the merge, and stays its team's work.
        crate::teams::finish(&mut pr, &ids[1]);
        crate::teams::finish(&mut pr, &ids[2]);
        assert!(pr.steps[2].awaiting_merge());
        assert_eq!(mover(&pr.steps[2]), Some("tests"));
        let counts: Vec<usize> = seen(&pr).iter().map(|c| c.0).collect();
        assert_eq!(counts, [1, 1, 1, 0]);
    }

    #[test]
    fn the_columns_wrap_on_a_narrow_screen() {
        assert_eq!(grid(1160.0, 4).0, 4);
        // The page beside the 300 px left side of a 1320 px window.
        assert_eq!(grid(956.0, 4).0, 4);
        assert_eq!(grid(600.0, 4).0, 2);
        assert_eq!(grid(240.0, 4).0, 1);
        assert_eq!(grid(1160.0, 1), (1, 1160.0));
    }

    fn morning() -> Morning {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        pr.steps = vec![step("Brancher l'export", StepStatus::Doing, Some("dev"))];
        let projects = vec![ProjectIn {
            id: "p1",
            name: "Atelier".into(),
            pr: &pr,
        }];
        let columns = columns(&teams, &projects, &[], None);
        let flow = flow(&columns, &projects);
        let mut q = msg("q1", "question", crate::model::now_ms());
        q.text = "Garder l'API ?".into();
        Morning {
            hello: "Bonjour Camille".into(),
            date: "lundi 21 décembre 2026".into(),
            scope: "Atelier · Privé · 1 membre · 1 projet".into(),
            pending: pending(&[q], &[(0, Why::Question)], Vec::new(), Vec::new(), &|_| "Atelier".into()),
            yesterday: Yesterday::default(),
            digest: Digest::None,
            flow,
            columns,
            no_teams: false,
            team_only: None,
        }
    }

    fn harness(m: Morning, w: f32) -> Harness<'static, (bool, Morning, Option<Asked>)> {
        let mut h = Harness::builder().with_size([w, 1200.0]).build_ui_state(
            |ui, (ready, m, asked): &mut (bool, Morning, Option<Asked>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let ask = |ui: &mut egui::Ui| {
                        ui.label("Champ de l'IA");
                    };
                    if let Some(a) = screen(ui, m, ask, |ui| {
                        ui.label("Claude Code 42 %");
                    }) {
                        *asked = Some(a);
                    }
                });
            },
            (false, m, None),
        );
        h.run();
        h
    }

    #[test]
    fn the_screen_shows_every_part_and_its_buttons_answer() {
        let mut h = harness(morning(), 1280.0);
        h.get_by_label("Bonjour Camille");
        h.get_by_label("lundi 21 décembre 2026 · Atelier · Privé · 1 membre · 1 projet");
        h.get_by_label("À traiter");
        h.get_by_label("Hier en résumé");
        h.get_by_label("Rien n'a avancé hier dans cet espace.");
        h.get_by_label("Flux des tâches");
        h.get_by_label("Développement");
        h.get_by_label("Sécurité");
        h.get_by_label("Consommation des IA");
        h.get_by_label("Claude Code 42 %");
        h.get_by_label("Garder l'API ?");
        h.get_by_label("Répondre").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Message("q1".into())));
        for _ in 0..24 {
            h.step();
        }
        h.get_by_label("Brancher l'export · Atelier").click();
        h.run();
        assert_eq!(
            h.state().2,
            Some(Asked::Step("p1".into(), "Brancher l'export".into()))
        );
        // The field to ask the AI comes first, right under the greeting.
        let top = |label: &str| h.get_by_label(label).rect().top();
        assert!(top("Bonjour Camille") < top("Champ de l'IA"));
        assert!(top("Champ de l'IA") < top("À traiter"));
        assert!(h.query_by_label("+ Nouvel objectif").is_none());
    }

    /// Waiting for several teams, a card stays as wide as the others of its column.
    #[test]
    fn a_card_that_waits_for_many_teams_keeps_its_columns_width() {
        let mut m = morning();
        let dev = m.columns.iter_mut().find(|c| c.team.id == "dev").unwrap();
        let mut waits = dev.tasks[0].clone();
        waits.title = "Vérifier".into();
        waits.state = TaskState::Waiting;
        waits.waits = Some("Design, Développement, Tests, Sécurité, Marketing".into());
        dev.tasks.push(waits);
        let h = harness(m, 956.0);
        let width = |label: &str| h.get_by_label(label).rect().width();
        assert_eq!(width("Vérifier · Atelier"), width("Brancher l'export · Atelier"));
    }

    #[test]
    fn a_narrow_screen_and_a_space_without_teams_still_read() {
        let mut m = morning();
        m.columns.clear();
        m.no_teams = true;
        m.pending.clear();
        let mut h = harness(m, 420.0);
        h.get_by_label("Bonjour Camille");
        h.get_by_label("Rien n'attend ta réponse.");
        h.get_by_label("Composer les équipes").click();
        h.run();
        assert_eq!(h.state().2, Some(Asked::Teams));
    }

    #[test]
    fn the_day_before_is_told_by_the_teams_that_moved() {
        let now = crate::model::now_ms();
        let day = 86_400_000;
        let teams = crate::teams::defaults();
        let at = |mut s: Step, when: u64| {
            s.updated = when;
            s
        };
        let mut back = step("e", StepStatus::Todo, Some("dev"));
        back.sent_back = Some(crate::project::SentBack {
            reason: "faille XSS".into(),
            by: "Claude".into(),
            at: now - day,
            to: "dev".into(),
            ..Default::default()
        });
        let mut waits = step("d", StepStatus::Todo, Some(crate::teams::MERGE));
        waits.finished_by = Some("dev".into());
        let mut merged = waits.clone();
        merged.status = StepStatus::Done;
        let mut pr = Project::default();
        pr.steps = vec![
            // Finished by Développement.
            at(step("a", StepStatus::Done, Some("dev")), now - day),
            // To do: finished by nobody.
            at(step("b", StepStatus::Todo, Some("tests")), now - day),
            // Finished by Design.
            at(step("c", StepStatus::Done, Some("design")), now - day),
            // Finished by Développement again, it waits for the merge; then one merged.
            at(waits, now - day),
            at(merged, now - day),
            // Sent back by Sécurité: finished by nobody.
            at(back, now - day),
            // Not yesterday, or not moved.
            at(step("old", StepStatus::Done, Some("dev")), now - 3 * day),
            at(step("first", StepStatus::Todo, Some("design")), now - day),
            at(step("free", StepStatus::Done, None), now - day),
        ];
        let projects = vec![ProjectIn {
            id: "p1",
            name: "Atelier".into(),
            pr: &pr,
        }];
        let runs = vec![RunRecord {
            project: "p1".into(),
            ended: now - day,
            steps_done: vec!["a".into()],
            checks: vec!["✓ cargo test".into(), "✗ cargo build\nerror[E0425]".into()],
            ..Default::default()
        }];
        let yesterday = local_days(now) - 1;
        let days = team_days(&teams, &projects, &runs, yesterday);
        let ids: Vec<&str> = days.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["design", "dev", "security"]);
        assert_eq!(days[0].finished, ["c · Atelier"]);
        assert_eq!(days[1].finished, ["a · Atelier", "d · Atelier"]);
        assert_eq!(days[1].checks, ["✓ cargo test", "✗ cargo build"]);
        assert!(days[2].finished.is_empty());
        assert_eq!(days[2].sent_back, ["e · Atelier — faille XSS"]);
        // Nothing the day after.
        assert!(team_days(&teams, &projects, &runs, yesterday + 2).is_empty());
        // A fourth team moving: the three busiest are kept, in the space's order.
        for team in ["tests", "security"] {
            pr.steps
                .push(at(step("g", StepStatus::Done, Some(team)), now - day));
        }
        let projects = vec![ProjectIn {
            id: "p1",
            name: "Atelier".into(),
            pr: &pr,
        }];
        let days = team_days(&teams, &projects, &runs, yesterday);
        let ids: Vec<&str> = days.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["design", "dev", "security"]);

        // The prompt gives each team's facts and the day's overall report.
        let p = digest_prompt("2026-12-20", &days, "# Bilan de la journée · 2026-12-20");
        assert!(p.contains("une seule phrase par équipe ci-dessous (3 au plus)"));
        assert!(p.contains(
            "### Développement\n- Finies :\n  - a · Atelier\n"
        ));
        assert!(p.contains("  - e · Atelier — faille XSS\n"));
        assert!(p.contains("- Vérifications :\n  - ✓ cargo test\n"));
        assert!(p.contains("## Bilan de la journée\n\n# Bilan de la journée · 2026-12-20\n"));
        assert!(!p.contains("### Tests"));
    }

    #[test]
    fn the_ai_answer_gives_one_sentence_per_team_of_the_day() {
        let days: Vec<TeamDay> = [
            ("design", "Design"),
            ("dev", "Développement"),
            ("security", "Sécurité"),
        ]
        .into_iter()
        .map(|(id, name)| TeamDay {
            id: id.into(),
            name: name.into(),
            ..Default::default()
        })
        .collect();
        let answer = "Voici le résumé :\n\
                      - **Design** : a fini la maquette de l'accueil.\n\
                      Développement : deux étapes passées aux tests.\n\
                      Inconnue : rien\n\
                      Design : une deuxième phrase\n\
                      sécurité: un renvoi pour une faille.\n";
        assert_eq!(
            parse_digest(answer, &days),
            vec![
                (
                    "design".to_string(),
                    "a fini la maquette de l'accueil.".to_string()
                ),
                (
                    "dev".to_string(),
                    "deux étapes passées aux tests.".to_string()
                ),
                (
                    "security".to_string(),
                    "un renvoi pour une faille.".to_string()
                ),
            ]
        );
        assert!(parse_digest("Rien à dire.", &days).is_empty());
        // A long sentence is cut.
        let long = format!("Design : {}", "mot ".repeat(200));
        assert!(parse_digest(&long, &days)[0].1.chars().count() <= DIGEST_LINE_MAX + 1);
    }

    #[test]
    fn the_card_says_the_day_before_in_words() {
        let mut m = morning();
        m.yesterday = Yesterday {
            done: 2,
            named: vec![("Atelier".into(), "Écrire la doc".into())],
            ..Default::default()
        };
        m.digest = Digest::Lines(
            vec![(
                "Développement".into(),
                palette::TEAM_DEV,
                "deux étapes passées aux tests.".into(),
            )],
            "Claude Code".into(),
        );
        let h = harness(m, 1280.0);
        h.get_by_label("Développement · deux étapes passées aux tests.");
        h.get_by_label("Résumé écrit par Claude Code");
        // The sentences take the place of the steps' titles.
        assert!(h.query_by_label("Écrire la doc · Atelier").is_none());

        let mut m = morning();
        m.yesterday.done = 1;
        m.yesterday.named = vec![("Atelier".into(), "Écrire la doc".into())];
        m.digest = Digest::Writing;
        let h = harness(m, 1280.0);
        h.get_by_label("Une IA écrit le résumé d'hier, équipe par équipe…");
        h.get_by_label("Écrire la doc · Atelier");
    }
}
