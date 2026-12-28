//! A new task sorted by the AI (`sync::split`): asked for through `AiReq::Sort`, waited for
//! here while the person goes on. A simple task joins its team; a feature, or the unrelated
//! requests of a note, is a proposal, for the person to accept.
//!
//! Nothing the person wrote is lost. Without an answer in time, or a readable one, the text
//! stays there with why, to be sent again or added as it is; without any AI to ask, it is
//! added at once, « Sans équipe ». What still waits when Orchestra quits is added the same way
//! (`keep_unsorted`).
//!
//! A new feature can be debated first (`debate_task`): it then waits in the project as a group
//! without sub-tasks, which keeps the proposal for when the debate is over (debate_tasks.rs).
//!
//! A task already there is split the same way when the person asks (« Découper avec l'IA »):
//! always proposed first, and left as it is unless they accept.

use super::ai_fill::{AiJobs, Slot, spawn};
use super::*;
use crate::model::Team;
use crate::project::{
    DESCRIPTION_MAX, GroupPlan, NewTasks, Project, STEP_MAX, Step, StepImages, StepStatus, TaskGroup,
};
use crate::sessions::Tool;
use crate::setup::Ai;
use crate::skills::assign::Offer;
use crate::sync::openai::OpenAi;
use crate::sync::split::{self, Skipped, Split, Subtask};

/// What a request sent to the AI is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A new task.
    New,
    /// This task, to split.
    Step(String),
    /// This debated group, whose sub-tasks are proposed again from what was decided.
    Group(String),
}

/// What the person asks for: a text, and the pictures joined to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    pub text: String,
    pub images: StepImages,
}

/// A text alone.
impl<T: Into<String>> From<T> for Wish {
    fn from(text: T) -> Wish {
        Wish { text: text.into(), images: StepImages::default() }
    }
}

impl Wish {
    /// How long the AI may take on it.
    fn limit(&self) -> std::time::Duration {
        split::limit(self.text.chars().count(), self.images.files.len())
    }
}

/// A request being sorted. Several can be at once, for the same project too.
pub struct Sorting {
    page_id: String,
    wish: Wish,
    of: Target,
    since: Instant,
    slot: Slot<Result<Split, String>>,
    /// Why the AI didn't sort it: the text waits for the person's choice. Only a new task.
    failed: Option<String>,
}

impl Sorting {
    /// The AI is still at it.
    pub(super) fn is_asked(&self) -> bool {
        self.failed.is_none()
    }
}

/// A request shown while it waits (`AiJobs::sorting_in`).
pub(super) struct Waiting {
    pub text: String,
    pub images: StepImages,
    pub of: Target,
    /// How long the AI has been at it.
    pub secs: u64,
    /// Why it isn't any more.
    pub failed: Option<String>,
}

/// What the AI split, waiting for the person's choice, who may change it first: a feature, or
/// the unrelated requests of a note (`parts`).
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// What the person wrote.
    pub text: String,
    /// The pictures they joined: each sub-task gets them.
    pub images: StepImages,
    /// The feature's short name.
    pub title: String,
    /// Each after those it waits for.
    pub subtasks: Vec<Subtask>,
    /// The teams the AI left out, with why; `left_out` says which still are.
    pub skipped: Vec<Skipped>,
    /// The task it splits (None: a new one).
    pub step: Option<String>,
    /// The debated group its sub-tasks go to (None: a new one).
    pub group: Option<String>,
    /// What the debate decided (`GroupPlan::decided`), told in each sub-task too.
    pub decided: String,
    /// The `subtasks` are separate tasks, without a group: what the person wrote about each,
    /// in the same order. Empty: the sub-tasks of a feature.
    pub parts: Vec<String>,
}

/// What a request became in the project's steps: a task, or a group and its sub-tasks.
#[derive(Clone, Debug)]
pub struct Added {
    pub steps: Vec<String>,
    pub group: Option<String>,
    /// The task they take the place of, and where it was.
    pub replaced: Option<Box<(usize, Step)>>,
    /// The debated group they joined, and the proposal it kept until then.
    pub planned: Option<(String, Box<GroupPlan>)>,
}

impl Added {
    pub fn one(step: String) -> Added {
        Added { steps: vec![step], group: None, replaced: None, planned: None }
    }

    /// Take them away again.
    pub fn undo(&self, pr: &mut Project) {
        for id in self.steps.iter().rev() {
            pr.remove_step(id);
        }
        if let Some(g) = &self.group {
            pr.remove_empty_group(g);
        }
        if let Some((at, step)) = self.replaced.as_deref() {
            pr.put_back_step(step.clone(), *at);
        }
        if let Some((g, plan)) = &self.planned {
            pr.set_group_plan(g, Some(plan.as_ref().clone()));
        }
    }
}

impl Proposal {
    /// What the person asked for.
    pub fn wish(&self) -> Wish {
        Wish { text: self.text.clone(), images: self.images.clone() }
    }

    /// All it says: what the person wrote, then what the debate decided.
    pub fn details(&self) -> String {
        if self.decided.is_empty() {
            return self.text.clone();
        }
        let head = crate::tr!("Décidé après débat :", "Decided after a debate:");
        format!("{}\n\n{head} {}", self.text.trim_end(), self.decided)
    }

    /// Its `subtasks` are separate tasks.
    pub fn separate(&self) -> bool {
        !self.parts.is_empty()
    }

    /// The `teams` without a sub-task, each with why the AI left it out (empty: it didn't say,
    /// or the person took it out). None for separate tasks, which call for no team.
    pub fn left_out(&self, teams: &[Team]) -> Vec<(Team, String)> {
        if self.separate() {
            return vec![];
        }
        teams
            .iter()
            .filter(|t| !self.subtasks.iter().any(|s| s.team.as_ref() == Some(&t.id)))
            .map(|t| {
                let why = self.skipped.iter().find(|s| s.team == t.id);
                (t.clone(), why.map(|s| s.reason.clone()).unwrap_or_default())
            })
            .collect()
    }

    /// Without sub-task `i`: those that waited for it wait for what it waited for.
    pub fn remove(&mut self, i: usize) {
        if i >= self.subtasks.len() {
            return;
        }
        if i < self.parts.len() {
            self.parts.remove(i);
        }
        let gone = self.subtasks.remove(i);
        for s in &mut self.subtasks {
            if s.after.contains(&i) {
                s.after.extend(&gone.after);
            }
            s.after.retain(|n| *n != i);
            for n in &mut s.after {
                *n -= usize::from(*n > i);
            }
            s.after.sort_unstable();
            s.after.dedup();
        }
    }

    /// A sub-task for `team`, that has none: at the team's place in the order of `teams`,
    /// between what comes before it and what waited for that. Returns its place in the list.
    pub fn put_back(&mut self, team: &Team, teams: &[Team]) -> usize {
        let rank = |id: Option<&str>| teams.iter().position(|t| Some(t.id.as_str()) == id);
        let mine = rank(Some(&team.id));
        let at = self
            .subtasks
            .iter()
            .position(|s| rank(s.team.as_deref()) > mine)
            .unwrap_or(self.subtasks.len());
        // The last ones before it: nothing before it waits for them.
        let before: Vec<usize> = (0..at)
            .filter(|i| !self.subtasks[..at].iter().any(|s| s.after.contains(i)))
            .collect();
        for s in &mut self.subtasks[at..] {
            if s.after == before {
                s.after = vec![at];
                continue;
            }
            for n in &mut s.after {
                *n += usize::from(*n >= at);
            }
        }
        let title = crate::trf!("{} : partie {}", "{}: {} part", self.title, team.name);
        let new = Subtask {
            title,
            team: Some(team.id.clone()),
            after: before,
            skills: None,
        };
        self.subtasks.insert(at, new);
        at
    }

    /// Add its sub-tasks to the project, in a group; a single one left, or separate ones, are
    /// ordinary tasks. What the person wrote is kept in the details of each, whose title may
    /// not say it all.
    pub fn add_to(&self, pr: &mut Project, teams: &[Team]) -> Added {
        let grouped = self.subtasks.len() > 1 && !self.separate();
        let group = grouped.then(|| pr.add_group(&self.title, None));
        let steps = self.add_steps(pr, teams, group.as_deref());
        Added { steps, group, replaced: None, planned: None }
    }

    /// Add its sub-tasks to `group`, or as ordinary tasks; their ids.
    fn add_steps(&self, pr: &mut Project, teams: &[Team], group: Option<&str>) -> Vec<String> {
        let mut steps: Vec<String> = Vec::with_capacity(self.subtasks.len());
        let whole = self.details();
        for (i, s) in self.subtasks.iter().enumerate() {
            let wish = Wish { text: s.title.clone(), images: self.images.clone() };
            let id = add_task(pr, &wish, s.team.as_deref(), teams);
            pr.set_step_description(&id, self.parts.get(i).unwrap_or(&whole));
            pr.set_step_skills(&id, s.skills.clone());
            if group.is_some() {
                let after: Vec<String> =
                    s.after.iter().filter_map(|i| steps.get(*i).cloned()).collect();
                pr.set_step_group(&id, group, &after);
            }
            steps.push(id);
        }
        steps
    }

    /// Add its sub-tasks to the debated group it is for: the teams can start. None, nothing
    /// changed: that group is no longer debated (another copy added its sub-tasks).
    pub fn add_to_group(&self, pr: &mut Project, teams: &[Team]) -> Option<Added> {
        let g = pr.debated().find(|g| Some(&g.id) == self.group.as_ref())?.id.clone();
        let plan = pr.set_group_plan(&g, None)?;
        let steps = self.add_steps(pr, teams, Some(&g));
        for s in pr.steps.iter_mut().filter(|s| steps.contains(&s.id)) {
            // Still someone else's words: the AIs are told so.
            s.received = plan.received;
        }
        Some(Added { steps, group: None, replaced: None, planned: Some((g, Box::new(plan))) })
    }

    /// The proposal a debated group kept. Without a sub-task that can be read, the request is
    /// one.
    pub fn of_group(g: &TaskGroup) -> Option<Proposal> {
        let plan = g.plan.clone()?;
        let mut subtasks = plan.subtasks;
        for (i, s) in subtasks.iter_mut().enumerate() {
            s.after.retain(|n| *n < i);
        }
        if subtasks.is_empty() {
            let title = g.title.clone();
            subtasks.push(Subtask { title, team: None, after: vec![], skills: None });
        }
        Some(Proposal {
            text: plan.text,
            images: plan.images,
            title: g.title.clone(),
            subtasks,
            skipped: plan.skipped,
            step: None,
            group: Some(g.id.clone()),
            decided: plan.decided,
            parts: vec![],
        })
    }

    /// The person may debate it first: a new feature, for several teams.
    pub fn debatable(&self) -> bool {
        let new = self.step.is_none() && self.group.is_none();
        new && self.subtasks.len() > 1 && !self.separate()
    }

    /// Put a group of its sub-tasks in the place of the task it splits, under the task's
    /// title. Each keeps what the person set on the task: its details, pictures, priority, day,
    /// branch and person in charge. None, nothing changed: that task can no longer be split.
    pub fn replace(&self, pr: &mut Project, teams: &[Team]) -> Option<Added> {
        let at = pr.steps.iter().position(|s| Some(&s.id) == self.step.as_ref())?;
        let task = pr.steps[at].clone();
        if !task.can_split() || self.subtasks.len() < 2 {
            return None;
        }
        let now = Proposal {
            title: task.title.clone(),
            text: request_text(&task),
            images: task.images.clone(),
            ..self.clone()
        };
        let mut added = now.add_to(pr, teams);
        for s in pr.steps.iter_mut().filter(|s| added.steps.contains(&s.id)) {
            s.priority = task.priority;
            s.due.clone_from(&task.due);
            s.branch.clone_from(&task.branch);
            s.assignee.clone_from(&task.assignee);
            // Its words are still those of whoever wrote it: the AIs are told so.
            s.source.clone_from(&task.source);
            s.received = task.received;
        }
        for id in &added.steps {
            pr.move_step(id, Some(&task.id));
        }
        pr.remove_step(&task.id);
        added.replaced = Some(Box::new((at, task)));
        Some(added)
    }
}

/// Start the debate on what `p` was asked for, in project `page_id`: the request becomes a group
/// without sub-tasks, so that no team starts, and keeps the proposal. One already debated goes
/// on in the new debate. Returns the debate's id. Err: why not, nothing changed.
pub(super) fn debate_task(ws: &mut Workspace, page_id: &str, p: &Proposal) -> Result<String, String> {
    let gone = || crate::tr!("Ce projet n'existe plus.", "This project no longer exists.").to_string();
    let pr = ws.page(page_id).and_then(|x| x.project.as_ref()).ok_or_else(gone)?;
    if pr.read_only {
        return Err(crate::tr!("Ce projet est en lecture seule.", "This project is read-only.").into());
    }
    if p.group.is_some() && !pr.debated().any(|g| Some(&g.id) == p.group.as_ref()) {
        return Err(crate::tr!(
            "Cette tâche n'est plus à débattre : ses sous-tâches sont déjà là.",
            "This task is no longer to be debated: its sub-tasks are already there."
        )
        .into());
    }
    let debate = crate::debate::start::from_text(ws, &p.text, page_id)?;
    let page = ws.page_mut(page_id).ok_or_else(gone)?;
    let pr = page.project.as_mut().ok_or_else(gone)?;
    match &p.group {
        Some(g) => {
            pr.set_group_debate(g, &debate);
        }
        None => {
            let g = pr.add_group(&p.title, Some(&debate));
            let plan = GroupPlan {
                text: p.text.clone(),
                subtasks: p.subtasks.clone(),
                skipped: p.skipped.clone(),
                decided: String::new(),
                images: p.images.clone(),
                received: false,
            };
            pr.set_group_plan(&g, Some(plan));
        }
    }
    page.touch();
    Ok(debate)
}

/// All that task `s` says: its title, then its details (alone when both don't fit in the
/// details of a sub-task).
fn request_text(s: &Step) -> String {
    if s.description.is_empty() {
        return s.title.clone();
    }
    let whole = format!("{}\n\n{}", s.title, s.description);
    if whole.chars().count() > DESCRIPTION_MAX {
        s.description.clone()
    } else {
        whole
    }
}

/// Why no AI can split a task here, for the person. `installed`: the AIs of this computer
/// (None: not known yet); `refusal`: why the space doesn't allow one of them.
fn no_split(installed: Option<&[Ai]>, refusal: impl Fn(Ai) -> Option<String>) -> Option<String> {
    // Those `sync::detect_headless` looks for.
    let able = [Ai::ClaudeCode, Ai::Codex, Ai::Vibe, Ai::Copilot];
    let mut refused = None;
    for ai in installed?.iter().filter(|a| able.contains(a)) {
        refused = Some(refusal(*ai)?);
    }
    Some(match refused {
        Some(why) => crate::trf!("Impossible ici : {why}.", "Not possible here: {why}."),
        None => crate::tr!(
            "Aucune IA disponible : installe-en une dans Réglages › IA et comptes.",
            "No AI available: install one in Settings › AI and accounts."
        )
        .into(),
    })
}

/// A request that is done with: its project, what was asked, what it is about, and what the AI
/// made of it.
type Sorted = (String, Wish, Target, Result<Split, String>);

impl AiJobs {
    /// The requests answered, and those that waited for `split::limit`: a late answer is
    /// dropped.
    fn take_sorted(&mut self, now: Instant) -> Vec<Sorted> {
        let mut out = vec![];
        self.sorting.retain_mut(|job| {
            if !job.is_asked() {
                return true;
            }
            let late = now.saturating_duration_since(job.since) >= job.wish.limit();
            let answer = job.slot.lock_or_recover().take().or_else(|| {
                late.then(|| Err(crate::tr!("l'IA met trop de temps", "the AI takes too long").into()))
            });
            let Some(answer) = answer else {
                return true;
            };
            out.push((
                std::mem::take(&mut job.page_id),
                std::mem::take(&mut job.wish),
                std::mem::replace(&mut job.of, Target::New),
                answer,
            ));
            false
        });
        out
    }

    /// What the person asked for in project `page_id` and the AI is sorting, or couldn't sort,
    /// oldest first.
    pub(super) fn sorting_in(&self, page_id: &str) -> Vec<Waiting> {
        let mine = self.sorting.iter().filter(|j| j.page_id == page_id);
        mine.map(|j| Waiting {
            text: j.wish.text.clone(),
            images: j.wish.images.clone(),
            of: j.of.clone(),
            secs: j.since.elapsed().as_secs(),
            failed: j.failed.clone(),
        })
        .collect()
    }

    /// The AI didn't sort the new task `wish`: it waits for the person's choice, with `why`.
    pub(super) fn sort_failed(&mut self, page_id: &str, wish: Wish, why: String) {
        self.sorting.push(Sorting {
            page_id: page_id.into(),
            wish,
            of: Target::New,
            since: Instant::now(),
            slot: Default::default(),
            failed: Some(why),
        });
    }

    /// Take out all that isn't in a project yet, sorted or not: each project, and what the
    /// person asked for. A task to split, or debated, is already there.
    fn take_unsorted(&mut self) -> Vec<(String, Wish)> {
        let asked = self.sorting.extract_if(.., |j| j.of == Target::New);
        let mut out: Vec<(String, Wish)> = asked.map(|j| (j.page_id, j.wish)).collect();
        for (page_id, list) in self.splits.drain() {
            let new = list.into_iter().filter(|p| p.step.is_none() && p.group.is_none());
            out.extend(new.map(|p| (page_id.clone(), p.wish())));
        }
        out
    }

    /// The AI is working out the sub-tasks of the debated `group`.
    pub(super) fn sorting_group(&self, page_id: &str, group: &str) -> bool {
        let about = |j: &Sorting| matches!(&j.of, Target::Group(g) if g == group);
        self.sorting.iter().any(|j| j.page_id == page_id && about(j))
    }

    /// The debated groups of project `page_id` whose sub-tasks the AI is working out, or has
    /// proposed.
    pub(super) fn preparing(&self, page_id: &str) -> Vec<String> {
        let asked = self.sorting.iter().filter(|j| j.page_id == page_id);
        let proposed = self.splits.get(page_id).into_iter().flatten();
        asked
            .filter_map(|j| match &j.of {
                Target::Group(g) => Some(g.clone()),
                _ => None,
            })
            .chain(proposed.filter_map(|p| p.group.clone()))
            .collect()
    }

    /// The tasks of project `page_id` the AI is splitting, or has proposed to.
    pub(super) fn splitting(&self, page_id: &str) -> Vec<String> {
        let asked = self.sorting.iter().filter(|j| j.page_id == page_id);
        let proposed = self.splits.get(page_id).into_iter().flatten();
        asked
            .filter_map(|j| match &j.of {
                Target::Step(s) => Some(s.clone()),
                _ => None,
            })
            .chain(proposed.filter_map(|p| p.step.clone()))
            .collect()
    }

    /// Stop waiting for the `nth` of `sorting_in`: what was asked. Its answer will be dropped.
    pub(super) fn cancel_sort(&mut self, page_id: &str, nth: usize) -> Option<Wish> {
        let i = (0..self.sorting.len())
            .filter(|i| self.sorting[*i].page_id == page_id)
            .nth(nth)?;
        Some(self.sorting.remove(i).wish)
    }

    /// Wait for an answer that never comes.
    #[cfg(test)]
    pub(super) fn sort_forever(&mut self, page_id: &str, text: &str, of: Target) {
        self.sorting.push(Sorting {
            page_id: page_id.into(),
            wish: text.into(),
            of,
            since: Instant::now(),
            slot: Default::default(),
            failed: None,
        });
    }
}

/// Add the task the person wrote, for `team` when the space (`teams`) still has it. A text too
/// long for a title, or on several lines, is kept whole in the task's details.
pub(super) fn add_task(
    pr: &mut Project,
    wish: &Wish,
    team: Option<&str>,
    teams: &[Team],
) -> String {
    let id = pr.add_step(&wish.text, crate::project::SOURCE_PERSON);
    if let Some(s) = pr.steps.iter_mut().find(|s| s.id == id) {
        s.images = wish.images.clone();
    }
    let whole = wish.text.trim();
    if whole.contains('\n') || whole.chars().count() > STEP_MAX {
        pr.set_step_description(&id, whole);
    }
    let team = team.filter(|t| teams.iter().any(|x| x.id == *t));
    pr.set_step_team(&id, team);
    id
}

/// A task is added as it was written, in this team or none.
pub(super) fn added_said(team: Option<&Team>) -> String {
    match team {
        Some(t) => crate::trf!("Tâche ajoutée dans {}", "Task added in {}", t.name),
        None => crate::tr!("Tâche ajoutée sans équipe", "Task added without a team").into(),
    }
}

/// A proposal waits on a screen that isn't shown.
fn proposed_said(p: &Proposal) -> String {
    let (title, n) = (&p.title, p.subtasks.len());
    if p.separate() {
        return crate::trf!(
            "« {title} » : l'IA propose {n} tâches séparées, à valider dans les tâches du projet",
            "« {title} »: the AI proposes {n} separate tasks, to accept in the project's tasks"
        );
    }
    crate::trf!(
        "« {title} » : l'IA propose {n} sous-tâches, à valider dans les tâches du projet",
        "« {title} »: the AI proposes {n} sub-tasks, to accept in the project's tasks"
    )
}

/// What becomes of a request once sorted.
enum Settled {
    /// In the project, and how it is said.
    Added(Added, String),
    /// Waits for the person's choice.
    Proposed(Proposal),
}

/// Longest name of a note that asks for several things, made of its start.
const NOTE_NAME_MAX: usize = 80;

/// The unrelated requests of the note `wish`, each a task to read over. The AI doesn't say
/// which one a picture is about: each has them all.
fn separate_tasks(Wish { text, images }: Wish, parts: Vec<split::Part>) -> Proposal {
    let task = |p: &split::Part| Subtask {
        title: p.title.clone(),
        team: p.team.clone(),
        after: vec![],
        skills: p.skills.clone(),
    };
    Proposal {
        title: crate::richtext::step_title(&text, NOTE_NAME_MAX),
        subtasks: parts.iter().map(task).collect(),
        text,
        images,
        skipped: vec![],
        step: None,
        group: None,
        decided: String::new(),
        parts: parts.into_iter().map(|p| p.text).collect(),
    }
}

/// Add the request `wish` to the project as the AI sorted it. A feature is only proposed, even
/// when the project lets the AI split by itself (`NewTasks::Auto`): the person may want to
/// debate it first. So are several requests found in a note: the AI may have cut it wrong.
fn settle(
    pr: &mut Project,
    teams: &[Team],
    wish: Wish,
    answer: Result<Split, String>,
) -> Settled {
    match answer {
        Ok(Split::Feature {
            title,
            subtasks,
            skipped,
        }) => Settled::Proposed(Proposal {
            text: wish.text,
            images: wish.images,
            title,
            subtasks,
            skipped,
            step: None,
            group: None,
            decided: String::new(),
            parts: vec![],
        }),
        Ok(Split::Several(parts)) => Settled::Proposed(separate_tasks(wish, parts)),
        Ok(Split::Simple { team, skills }) => {
            let id = add_task(pr, &wish, team.as_deref(), teams);
            pr.set_step_skills(&id, skills);
            let said = match teams.iter().find(|t| Some(&t.id) == team.as_ref()) {
                Some(t) => crate::trf!("L'IA l'a rangée dans {}", "The AI put it in {}", t.name),
                None => added_said(None),
            };
            Settled::Added(Added::one(id), said)
        }
        Err(e) => {
            let id = add_task(pr, &wish, None, teams);
            let said = crate::trf!(
                "Tâche ajoutée sans équipe : {e}",
                "Task added without a team: {e}"
            );
            Settled::Added(Added::one(id), said)
        }
    }
}

/// What becomes of task `step` once sorted: always a proposal. Err: why there is none, for
/// the person; the task is left as it is.
fn settle_split(
    pr: &Project,
    step: String,
    wish: Wish,
    answer: Result<Split, String>,
) -> Result<Proposal, String> {
    let Some(task) = pr.steps.iter().find(|s| s.id == step) else {
        return Err(crate::tr!(
            "La tâche à découper n'existe plus.",
            "The task to split is gone."
        )
        .into());
    };
    let name = &task.title;
    if !task.can_split() {
        return Err(crate::trf!(
            "« {name} » a avancé entre-temps : elle n'est plus à découper.",
            "« {name} » has moved on meanwhile: it is no longer to be split."
        ));
    }
    match answer {
        Ok(Split::Feature {
            title,
            subtasks,
            skipped,
        }) => Ok(Proposal {
            text: wish.text,
            images: wish.images,
            title,
            subtasks,
            skipped,
            step: Some(step),
            group: None,
            decided: String::new(),
            parts: vec![],
        }),
        // Several requests aren't asked for here (`About::several`).
        Ok(Split::Simple { .. } | Split::Several(_)) => Err(crate::trf!(
            "L'IA ne découpe pas « {name} » : une seule équipe suffit.",
            "The AI doesn't split « {name} »: a single team is enough."
        )),
        Err(e) => Err(crate::trf!(
            "« {name} » n'est pas découpée : {e}",
            "« {name} » isn't split: {e}"
        )),
    }
}

impl NotesApp {
    /// Why « Découper avec l'IA » can't be used in this space, if so.
    pub(super) fn no_split(&self) -> Option<String> {
        let s = &self.ws.settings;
        let model = crate::sync::openai::Service::from_id(&s.text_model.service);
        if model.is_some() && s.split_route(None).1 {
            return None;
        }
        let installed: Option<Vec<Ai>> = self
            .ais
            .states
            .lock_or_recover()
            .as_ref()
            .map(|all| all.iter().filter(|x| x.installed).map(|x| x.ai).collect());
        no_split(installed.as_deref(), |ai| crate::space::refusal(ai.key(), ai.label()))
    }

    /// « Découper avec l'IA » on task `step`: sorted like a new one, even with « Je fais tout
    /// moi-même », since the person has just asked for it.
    pub(super) fn start_split(&mut self, ctx: &egui::Context, page_id: &str, step: &str) {
        let Some(pr) = self.ws.page(page_id).and_then(|p| p.project.as_ref()) else {
            return;
        };
        let Some(task) = pr.steps.iter().find(|s| s.id == step && s.can_split()) else {
            return;
        };
        let wish = Wish { text: request_text(task), images: task.images.clone() };
        if pr.read_only || self.ai.splitting(page_id).iter().any(|id| id == step) {
            return;
        }
        let of = Target::Step(step.to_string());
        let prefer = self.working_on(page_id);
        self.ask_split(ctx, page_id.to_string(), wish, of, String::new(), prefer);
        super::projects::show_new_task(ctx, page_id);
    }

    /// The AI at work on project `page_id`, asked first.
    pub(super) fn working_on(&self, page_id: &str) -> Option<Tool> {
        let live = self.agents.by_project.get(page_id);
        live.and_then(|l| l.first()).map(|s| s.tool)
    }

    /// Ask the AI for small tasks who should do `wish`. With « Je fais tout moi-même », no AI
    /// is called: the task is added right away.
    pub(super) fn start_sort(
        &mut self,
        ctx: &egui::Context,
        page_id: String,
        wish: Wish,
        prefer: Option<Tool>,
    ) {
        if wish.text.trim().is_empty() {
            return;
        }
        let Some(pr) = self.ws.page(&page_id).and_then(|p| p.project.as_ref()) else {
            return self.sorted(ctx, page_id, wish, Ok(Split::Simple { team: None, skills: None }));
        };
        if pr.new_tasks == NewTasks::Manual {
            return self.sorted(ctx, page_id, wish, Ok(Split::Simple { team: None, skills: None }));
        }
        self.ask_split(ctx, page_id, wish, Target::New, String::new(), prefer);
    }

    /// Send `wish` to the AI, about `of`. `debate`: what the debate on it concluded, if any.
    pub(super) fn ask_split(
        &mut self,
        ctx: &egui::Context,
        page_id: String,
        wish: Wish,
        of: Target,
        debate: String,
        prefer: Option<Tool>,
    ) {
        let Some(pr) = self.ws.page(&page_id).and_then(|p| p.project.as_ref()) else {
            return;
        };
        let mut about = split::About {
            folder: pr.folder.clone(),
            code: pr.code,
            teams: self.ws.teams.clone(),
            open: pr
                .steps
                .iter()
                // The task to split would read as work not to repeat.
                .filter(|s| s.status != StepStatus::Done)
                .filter(|s| !matches!(&of, Target::Step(id) if *id == s.id))
                .map(|s| s.title.clone())
                .collect(),
            debate,
            several: of == Target::New,
            images: crate::task_images::paths(&crate::task_images::dir(), &wish.images)
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            skills: Default::default(),
        };
        let open = crate::skills::autonomous::Open::of(&page_id, pr);
        let picker = pr.skills_picked_by();
        let (prefer, use_model) = self.ws.settings.split_route(prefer);
        let choice = self.ws.settings.text_model.clone();
        let asked = wish.text.clone();
        let slot = spawn(ctx, move || {
            // Made here: reading its key may take a moment.
            let model = if use_model { OpenAi::chosen(&choice) } else { None };
            about.skills = Offer::read(&open, picker, &about.teams).sent();
            split::ask(&asked, &about, prefer, model.as_ref())
        });
        self.ai.sorting.push(Sorting {
            page_id,
            wish,
            of,
            since: Instant::now(),
            slot,
            failed: None,
        });
    }

    /// Orchestra quits, or shows another space: what the person asked for and isn't in its
    /// project yet is added as it was written, « Sans équipe ».
    pub(super) fn keep_unsorted(&mut self) {
        for (page_id, wish) in self.ai.take_unsorted() {
            let page = self.ws.page_mut(&page_id);
            let Some(pr) = page.and_then(|p| p.project.as_mut()).filter(|pr| !pr.read_only) else {
                continue;
            };
            add_task(pr, &wish, None, &[]);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// Take in the requests that are done with.
    pub(super) fn sort_tick(&mut self, ctx: &egui::Context) {
        for (page_id, wish, of, answer) in self.ai.take_sorted(Instant::now()) {
            match of {
                Target::New => self.sorted(ctx, page_id, wish, answer),
                Target::Step(step) => self.split_sorted(ctx, page_id, wish, step, answer),
                Target::Group(group) => self.debated_sorted(ctx, &page_id, &group, Some(answer)),
            }
        }
    }

    /// Task `step` is sorted: its split is proposed, or why there is none is said.
    fn split_sorted(
        &mut self,
        ctx: &egui::Context,
        page_id: String,
        wish: Wish,
        step: String,
        answer: Result<Split, String>,
    ) {
        let Some(pr) = self.ws.page(&page_id).and_then(|p| p.project.as_ref()) else {
            return;
        };
        let failed = answer.is_err();
        match settle_split(pr, step, wish, answer) {
            Ok(p) => {
                if !super::projects::tasks_shown(ctx, &page_id) {
                    self.ack(proposed_said(&p));
                }
                self.ai.splits.entry(page_id).or_default().push(p);
            }
            Err(why) if failed => self.fail(why),
            Err(why) => self.ack(why),
        }
    }

    /// The request `wish` is sorted: added, or proposed to the person when it is a feature or
    /// several requests. Said on the project's « Tâches » tab, with « Annuler », and in a popup
    /// while another screen is shown. An AI that didn't sort it can be asked again.
    fn sorted(
        &mut self,
        ctx: &egui::Context,
        page_id: String,
        wish: Wish,
        answer: Result<Split, String>,
    ) {
        let shown = super::projects::tasks_shown(ctx, &page_id);
        let teams = self.ws.teams.clone();
        let answer = match answer {
            Err(why) if self.no_split().is_none() && self.ws.page(&page_id).is_some() => {
                if !shown {
                    let name = crate::richtext::step_title(&wish.text, NOTE_NAME_MAX);
                    let said = crate::trf!(
                        "« {name} » attend dans les tâches du projet, l'IA ne l'a pas rangée : {why}",
                        "« {name} » waits in the project's tasks, the AI didn't sort it: {why}"
                    );
                    self.info(said.clone());
                    self.ack(said);
                }
                return self.ai.sort_failed(&page_id, wish, why);
            }
            answer => answer,
        };
        let Some(pr) = self.ws.page_mut(&page_id).and_then(|p| p.project.as_mut()) else {
            return self.fail(crate::trf!(
                "Tâche non ajoutée, le projet n'existe plus : « {} »",
                "Task not added, the project is gone: « {} »",
                wish.text
            ));
        };
        let failed = answer.is_err();
        let (added, said) = match settle(pr, &teams, wish, answer) {
            Settled::Added(added, said) => (added, said),
            Settled::Proposed(p) => {
                if !shown {
                    self.ack(proposed_said(&p));
                }
                self.ai.splits.entry(page_id).or_default().push(p);
                return;
            }
        };
        self.dirty_since.get_or_insert_with(Instant::now);
        if failed {
            // Why there was no answer is kept in the inbox.
            self.info(said.clone());
        }
        if !shown {
            self.ack(said.clone());
        }
        super::projects::note_added(ctx, &page_id, added, said);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn job(jobs: &mut AiJobs, text: &str, since: Instant) -> Slot<Result<Split, String>> {
        let slot: Slot<Result<Split, String>> = Default::default();
        jobs.sorting.push(Sorting {
            page_id: "p".into(),
            wish: text.into(),
            of: Target::New,
            since,
            slot: slot.clone(),
            failed: None,
        });
        slot
    }

    #[test]
    fn answers_are_taken_as_they_come_and_a_late_one_is_dropped() {
        let mut jobs = AiJobs::default();
        let start = Instant::now();
        let a = job(&mut jobs, "A", start);
        let b = job(&mut jobs, "B", start + Duration::from_secs(5));
        assert!(jobs.any());
        assert!(jobs.take_sorted(start + Duration::from_secs(19)).is_empty());

        // The second one asked can be answered first.
        let simple = Split::Simple { team: Some("tests".into()), skills: None };
        *b.lock_or_recover() = Some(Ok(simple.clone()));
        let done = jobs.take_sorted(start + Duration::from_secs(19));
        assert_eq!(done, [("p".to_string(), "B".into(), Target::New, Ok(simple.clone()))]);

        // Too long: given back with its text, without an answer, once. A long note has more
        // time.
        let limit = split::limit(1, 0);
        let note = "Corriger le bouton.\n".repeat(400);
        let c = job(&mut jobs, &note, start);
        let done = jobs.take_sorted(start + limit);
        assert_eq!((done.len(), done[0].1.text.as_str()), (1, "A"));
        assert!(done[0].3.is_err());
        *a.lock_or_recover() = Some(Ok(simple.clone()));
        assert!(jobs.take_sorted(start + limit).is_empty());
        *c.lock_or_recover() = Some(Ok(simple));
        assert_eq!(jobs.take_sorted(start + limit).len(), 1);
        assert!(!jobs.any());
    }

    #[test]
    fn a_request_not_sorted_keeps_its_text_until_the_person_chooses() {
        let mut jobs = AiJobs::default();
        jobs.sort_failed("p", "Une note".into(), "l'IA met trop de temps".into());
        // Nothing is being done: a space can be changed, and time takes nothing away.
        assert!(!jobs.any());
        let later = Instant::now() + Duration::from_secs(3600);
        assert!(jobs.take_sorted(later).is_empty());
        let waiting = jobs.sorting_in("p");
        assert_eq!(waiting[0].failed.as_deref(), Some("l'IA met trop de temps"));
        assert_eq!(jobs.cancel_sort("p", 0), Some("Une note".into()));
        assert!(jobs.sorting_in("p").is_empty());
    }

    /// What is kept when Orchestra quits: all that is in no project yet, and only that.
    #[test]
    fn what_still_waits_is_not_lost_when_orchestra_quits() {
        let mut jobs = AiJobs::default();
        jobs.sort_failed("p", "Pas rangée".into(), "trop long".into());
        jobs.sort_forever("q", "En cours", Target::New);
        jobs.sort_forever("p", "Déjà là", Target::Step("s".into()));
        let new = Proposal { images: pictures(), ..proposal(&[("dev", &[]), ("tests", &[0])]) };
        let split = Proposal { step: Some("s".into()), ..new.clone() };
        let debated = Proposal { group: Some("g".into()), ..new.clone() };
        jobs.splits.insert("p".into(), vec![split, new.clone(), debated]);
        let kept = jobs.take_unsorted();
        let of = |page: &str, wish: Wish| (page.to_string(), wish);
        let all = [
            of("p", "Pas rangée".into()),
            of("q", "En cours".into()),
            of("p", Wish { text: new.text, images: pictures() }),
        ];
        assert_eq!(kept, all);
        assert!(jobs.take_unsorted().is_empty());
    }

    /// Each has its own part of the note, no group and no order; always proposed first.
    #[test]
    fn the_requests_of_a_note_become_separate_tasks() {
        let teams = crate::teams::defaults();
        let mut pr = Project { new_tasks: NewTasks::Auto, ..Default::default() };
        let part = |title: &str, team: &str, text: &str| split::Part {
            title: title.into(),
            team: Some(team.into()),
            text: text.into(),
            skills: None,
        };
        let parts = vec![
            part("Export : réparer le bouton", "dev", "- le bouton Exporter ne fait rien"),
            part("Réglages : agrandir la liste", "design", "- la liste est coupée, en bas"),
            part("Aide : corriger la page", "dev", "- l'aide parle de la version 2"),
        ];
        let note = "- le bouton…\n- la liste…\n- l'aide…".to_string();
        let answer = Ok(Split::Several(parts));
        let wish = Wish { text: note.clone(), images: pictures() };
        let Settled::Proposed(mut p) = settle(&mut pr, &teams, wish, answer) else {
            panic!("added without asking");
        };
        assert!(pr.steps.is_empty() && p.separate() && !p.debatable());
        assert_eq!(p.text, note);
        assert!(p.left_out(&teams).is_empty());
        p.remove(0);
        let added = p.add_to(&mut pr, &teams);
        assert!(pr.groups.is_empty() && added.group.is_none());
        let got: Vec<_> = pr
            .steps
            .iter()
            .map(|s| (s.title.as_str(), s.team_id.as_deref(), s.description.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("Réglages : agrandir la liste", Some("design"), "- la liste est coupée, en bas"),
                ("Aide : corriger la page", Some("dev"), "- l'aide parle de la version 2"),
            ]
        );
        // Which one a picture is about isn't known.
        assert!(pr.steps.iter().all(|s| s.after.is_empty() && s.images == pictures()));
        added.undo(&mut pr);
        assert!(pr.steps.is_empty());
    }

    #[test]
    fn the_task_is_added_as_written_and_only_to_a_team_that_exists() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        let add = |pr: &mut Project, text: &str, team: Option<&str>| {
            let id = add_task(pr, &text.into(), team, &teams);
            pr.steps.iter().find(|s| s.id == id).cloned().unwrap()
        };
        let s = add(&mut pr, "Agrandir le bouton", Some("design"));
        assert_eq!((s.title.as_str(), s.team_id.as_deref()), ("Agrandir le bouton", Some("design")));
        assert_eq!((s.status, s.description.as_str()), (StepStatus::Todo, ""));
        assert_eq!(add(&mut pr, "B", None).team_id, None);
        // Removed while the AI was answering.
        assert_eq!(add(&mut pr, "C", Some("partie")).team_id, None);
        // Too long for a title: whole in the details.
        let long = "mot ".repeat(STEP_MAX / 4 + 50);
        let s = add(&mut pr, &long, None);
        assert_eq!(s.description.trim(), long.trim());
        // A title is one line: the lines are kept in the details.
        let s = add(&mut pr, "Export :\n- le PDF\n- les images\n", None);
        assert_eq!(s.title, "Export : - le PDF - les images");
        assert_eq!(s.description, "Export :\n- le PDF\n- les images");
    }

    #[test]
    fn waiting_is_cancelled_one_request_at_a_time() {
        let mut jobs = AiJobs::default();
        for (page, text) in [("p", "A"), ("q", "C"), ("p", "B")] {
            jobs.sort_forever(page, text, Target::New);
        }
        let texts = |jobs: &AiJobs, page: &str| -> Vec<String> {
            jobs.sorting_in(page).into_iter().map(|w| w.text).collect()
        };
        assert_eq!(texts(&jobs, "p"), ["A", "B"]);
        assert_eq!(jobs.cancel_sort("p", 2), None);
        assert_eq!(jobs.cancel_sort("p", 1), Some("B".into()));
        assert_eq!(texts(&jobs, "p"), ["A"]);
        assert_eq!(texts(&jobs, "q"), ["C"]);
    }

    /// Two pictures joined to a request.
    fn pictures() -> StepImages {
        StepImages::of([1, 2].map(|n| format!("{n:032x}.png")).to_vec())
    }

    /// The skills the AI chose go with the task, or with each sub-task, a debate included.
    #[test]
    fn the_skills_chosen_follow_each_task() {
        use crate::skills::assign::{By, Chosen, TaskSkills};
        let teams = crate::teams::defaults();
        let skills = |name: &str, team: &str| {
            let list = vec![Chosen { name: name.into(), why: "utile".into() }];
            Some(TaskSkills { list, by: By::Ai, team: Some(team.into()) })
        };
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let simple = Split::Simple { team: Some("dev".into()), skills: skills("pdf", "dev") };
        settle(pr, &teams, "Un export PDF".into(), Ok(simple));
        assert_eq!(pr.steps[0].skills, skills("pdf", "dev"));
        let mut p = proposal(&[("dev", &[]), ("tests", &[0])]);
        p.subtasks[1].skills = skills("tdd", "tests");
        p.add_to(pr, &teams);
        assert_eq!((&pr.steps[1].skills, &pr.steps[2].skills), (&None, &skills("tdd", "tests")));

        debate_task(&mut ws, &site, &p).unwrap();
        // Read again from the file.
        let json = serde_json::to_string(&ws).unwrap();
        let mut ws: Workspace = serde_json::from_str(&json).unwrap();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let kept = Proposal::of_group(pr.debated().next().unwrap()).unwrap();
        kept.add_to_group(pr, &teams).unwrap();
        assert_eq!(pr.steps.last().unwrap().skills, skills("tdd", "tests"));
    }

    /// A simple task, a feature, one that is debated then goes to its teams, one that is split:
    /// the pictures are never left behind.
    #[test]
    fn the_pictures_follow_the_request_to_each_task() {
        let teams = crate::teams::defaults();
        let wish = || Wish { text: "Un export PDF".into(), images: pictures() };
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        for answer in [Ok(Split::Simple { team: None, skills: None }), Err("aucune IA".into())] {
            assert!(matches!(settle(pr, &teams, wish(), answer), Settled::Added(..)));
        }
        let parts = proposal(&[("dev", &[]), ("tests", &[0])]);
        let feature = || Split::Feature {
            title: "Export".into(),
            subtasks: parts.subtasks.clone(),
            skipped: vec![],
        };
        let Settled::Proposed(p) = settle(pr, &teams, wish(), Ok(feature())) else {
            panic!("added without asking");
        };
        p.add_to(pr, &teams);
        assert_eq!(pr.steps.len(), 4);
        assert!(pr.steps.iter().all(|s| s.images == pictures()));

        debate_task(&mut ws, &site, &p).unwrap();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let kept = Proposal::of_group(pr.debated().next().unwrap()).unwrap();
        assert_eq!(kept.wish(), Wish { text: "Un export PDF".into(), images: pictures() });
        let added = kept.add_to_group(pr, &teams).unwrap();
        assert!(pr.steps.iter().filter(|s| added.steps.contains(&s.id)).all(|s| s.images == pictures()));

        // Split later: the sub-tasks have the task's, whatever the proposal says.
        let id = pr.steps[0].id.clone();
        let split = settle_split(pr, id, "x".into(), Ok(feature())).unwrap();
        let added = split.replace(pr, &teams).unwrap();
        let mine = |pr: &Project| pr.steps.iter().filter(|s| added.steps.contains(&s.id)).count();
        assert_eq!(mine(pr), 2);
        assert!(pr.steps.iter().all(|s| s.images == pictures()));
        added.undo(pr);
        assert!(mine(pr) == 0 && pr.steps[0].images == pictures());
    }

    /// A proposal whose sub-tasks are (team, after), Design left out by the AI.
    fn proposal(tasks: &[(&str, &[usize])]) -> Proposal {
        let subtask = |(team, after): &(&str, &[usize])| Subtask {
            title: format!("Export : {team}"),
            team: Some(team.to_string()),
            after: after.to_vec(),
            skills: None,
        };
        Proposal {
            text: "Un export PDF, avec les images".into(),
            images: StepImages::default(),
            title: "Export".into(),
            subtasks: tasks.iter().map(subtask).collect(),
            skipped: vec![Skipped {
                team: "design".into(),
                reason: "rien à l'écran".into(),
            }],
            step: None,
            group: None,
            decided: String::new(),
            parts: vec![],
        }
    }

    /// « Avant », « Export : écrire le PDF » with all a person can set, « Après ».
    fn with_task() -> (Project, String) {
        let mut pr = Project::default();
        pr.add_step("Avant", "moi");
        let id = pr.add_step("Export : écrire le PDF", "ia");
        pr.add_step("Après", "moi");
        let s = &mut pr.steps[1];
        s.description = "Avec les images".into();
        s.priority = crate::project::StepPriority::High;
        s.due = "2027-01-15".into();
        s.branch = "export".into();
        s.assignee = "ana".into();
        s.team_id = Some("dev".into());
        s.received = true;
        (pr, id)
    }

    #[test]
    fn a_task_gives_its_place_to_its_sub_tasks_and_comes_back_as_it_was() {
        let teams = crate::teams::defaults();
        for shared in [false, true] {
            let (mut pr, id) = with_task();
            pr.shared = shared;
            let before = serde_json::to_value(&pr.steps).unwrap();
            let mut p = proposal(&[("dev", &[]), ("tests", &[0])]);
            p.step = Some(id.clone());
            let added = p.replace(&mut pr, &teams).unwrap();
            let titles: Vec<&str> = pr.steps.iter().map(|s| s.title.as_str()).collect();
            assert_eq!(titles, ["Avant", "Export : dev", "Export : tests", "Après"]);
            assert_eq!(pr.groups[0].title, "Export : écrire le PDF");
            assert_eq!(pr.steps[2].after, [pr.steps[1].id.clone()]);
            for s in &pr.steps[1..3] {
                assert_eq!(s.description, "Export : écrire le PDF\n\nAvec les images");
                assert_eq!(s.priority, crate::project::StepPriority::High);
                assert_eq!(
                    (s.due.as_str(), s.branch.as_str(), s.assignee.as_str()),
                    ("2027-01-15", "export", "ana")
                );
                // Still weighed as someone else's words.
                assert!(s.received && s.source == "ia");
            }
            added.undo(&mut pr);
            assert!(pr.groups.is_empty());
            // Its date is new, so that no copy takes it for the one removed; its id too in a
            // shared project.
            assert_eq!(pr.steps[1].id == id, !shared);
            assert_eq!(pr.deleted_steps.contains_key(&id), shared);
            let mut after = serde_json::to_value(&pr.steps).unwrap();
            for key in ["updated", "id"] {
                after[1][key] = before[1][key].clone();
            }
            assert_eq!(after, before);
        }
    }

    #[test]
    fn a_task_that_moved_on_is_not_replaced() {
        let teams = crate::teams::defaults();
        let mut p = proposal(&[("dev", &[]), ("tests", &[0])]);
        let changes: [fn(&mut Project, &str); 5] = [
            |pr, id| assert!(pr.set_step_status(id, StepStatus::Doing)),
            |pr, id| assert!(pr.set_step_status(id, StepStatus::Done)),
            |pr, id| assert!(pr.set_step_team(id, Some(crate::teams::MERGE))),
            |pr, id| {
                let g = pr.add_group("Autre", None);
                assert!(pr.set_step_group(id, Some(&g), &[]));
            },
            |pr, id| assert!(pr.remove_step(id)),
        ];
        for change in changes {
            let (mut pr, id) = with_task();
            change(&mut pr, &id);
            p.step = Some(id.clone());
            let n = pr.steps.len();
            assert!(p.replace(&mut pr, &teams).is_none());
            assert_eq!(pr.steps.len(), n);
            // Nor proposed, when the answer comes after that.
            let answer = Ok(Split::Feature {
                title: "Export".into(),
                subtasks: p.subtasks.clone(),
                skipped: vec![],
            });
            assert!(settle_split(&pr, id, "x".into(), answer).is_err());
        }
    }

    /// Only proposed, even when the AI may split new tasks by itself; else why not is said.
    #[test]
    fn splitting_a_task_never_changes_it_without_the_person() {
        let (mut pr, id) = with_task();
        pr.new_tasks = NewTasks::Auto;
        let p = proposal(&[("dev", &[]), ("tests", &[0])]);
        let feature = Split::Feature {
            title: p.title,
            subtasks: p.subtasks,
            skipped: p.skipped,
        };
        let settle = |answer| settle_split(&pr, id.clone(), "x".into(), answer);
        assert_eq!(settle(Ok(feature)).unwrap().step, Some(id.clone()));
        let simple = settle(Ok(Split::Simple { team: None, skills: None })).unwrap_err();
        assert_eq!(
            simple,
            "L'IA ne découpe pas « Export : écrire le PDF » : une seule équipe suffit."
        );
        let failed = settle(Err("aucune réponse".into())).unwrap_err();
        assert!(failed.ends_with("aucune réponse"), "{failed}");
    }

    #[test]
    fn details_too_long_to_follow_the_title_are_kept_whole() {
        let (mut pr, _) = with_task();
        assert_eq!(request_text(&pr.steps[0]), "Avant");
        pr.steps[1].description = "a".repeat(DESCRIPTION_MAX);
        assert_eq!(request_text(&pr.steps[1]), pr.steps[1].description);
    }

    #[test]
    fn why_no_ai_can_split() {
        let free = |_: Ai| None;
        assert_eq!(no_split(None, free), None, "not known yet");
        assert_eq!(no_split(Some(&[Ai::Cursor, Ai::Codex]), free), None);
        // Cursor answers no question.
        let none = no_split(Some(&[Ai::Cursor]), free).unwrap();
        assert!(none.starts_with("Aucune IA disponible"), "{none}");
        let only = |ok: Ai| move |a: Ai| (a != ok).then(|| "l'espace refuse".to_string());
        assert_eq!(no_split(Some(&[Ai::ClaudeCode, Ai::Codex]), only(Ai::Codex)), None);
        let refused = no_split(Some(&[Ai::ClaudeCode]), only(Ai::Codex)).unwrap();
        assert_eq!(refused, "Impossible ici : l'espace refuse.");
    }

    fn order(p: &Proposal) -> Vec<(&str, &[usize])> {
        p.subtasks
            .iter()
            .map(|s| (s.team.as_deref().unwrap(), s.after.as_slice()))
            .collect()
    }

    #[test]
    fn a_team_put_back_takes_its_place_in_the_order() {
        let teams = crate::teams::defaults();
        let mut p = proposal(&[("dev", &[]), ("tests", &[0]), ("security", &[1])]);
        let left = p.left_out(&teams);
        assert_eq!(left.len(), 1);
        assert_eq!((left[0].0.id.as_str(), left[0].1.as_str()), ("design", "rien à l'écran"));
        assert_eq!(p.put_back(&teams[0], &teams), 0);
        assert!(p.left_out(&teams).is_empty());
        let all: [(&str, &[usize]); 4] =
            [("design", &[]), ("dev", &[0]), ("tests", &[1]), ("security", &[2])];
        assert_eq!(order(&p), all);
        // Taken out of the middle, then back.
        p.remove(2);
        let three: [(&str, &[usize]); 3] = [("design", &[]), ("dev", &[0]), ("security", &[1])];
        assert_eq!(order(&p), three);
        assert_eq!(p.left_out(&teams)[0].1, "");
        assert_eq!(p.put_back(&teams[2], &teams), 2);
        assert_eq!(order(&p), all);
        // Two side by side: what comes last waits for both.
        let mut p = proposal(&[("dev", &[]), ("tests", &[0]), ("design", &[0])]);
        assert_eq!(p.put_back(&teams[3], &teams), 3);
        assert_eq!(p.subtasks[3].after, [1, 2]);
        p.remove(9);
        assert_eq!(p.subtasks.len(), 4);
    }

    #[test]
    fn a_feature_is_always_proposed_and_a_simple_task_never() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        let feature = || {
            let p = proposal(&[("dev", &[]), ("tests", &[0])]);
            Ok(Split::Feature {
                title: p.title,
                subtasks: p.subtasks,
                skipped: p.skipped,
            })
        };
        let text = || Wish::from("Un export PDF, avec les images");
        // Even when the AI may split by itself: it can be debated first.
        for choice in [NewTasks::Ask, NewTasks::Auto] {
            pr.new_tasks = choice;
            let Settled::Proposed(p) = settle(&mut pr, &teams, text(), feature()) else {
                panic!("added without asking");
            };
            assert_eq!(p, proposal(&[("dev", &[]), ("tests", &[0])]));
            assert!(p.debatable() && pr.steps.is_empty());
        }
        // A simple task joins its team; no answer: without one, and why.
        let mut one = |answer| match settle(&mut pr, &teams, "Relire".into(), answer) {
            Settled::Added(a, said) => {
                let s = pr.steps.iter().find(|s| s.id == a.steps[0]).unwrap();
                (s.team_id.clone(), said)
            }
            Settled::Proposed(_) => panic!("a single task is proposed"),
        };
        let team = Some("tests".to_string());
        let simple = one(Ok(Split::Simple { team: team.clone(), skills: None }));
        assert_eq!(simple, (team, "L'IA l'a rangée dans Tests".to_string()));
        let failed = one(Err("aucune IA".into()));
        assert_eq!(failed, (None, "Tâche ajoutée sans équipe : aucune IA".to_string()));
    }

    #[test]
    fn only_a_new_feature_of_several_teams_is_debated() {
        let feature = proposal(&[("dev", &[]), ("tests", &[0])]);
        assert!(feature.debatable());
        assert!(!proposal(&[("dev", &[])]).debatable());
        assert!(!Proposal { step: Some("s".into()), ..feature.clone() }.debatable());
        assert!(!Proposal { group: Some("g".into()), ..feature }.debatable());
    }

    #[test]
    fn a_feature_debated_first_waits_without_sub_tasks_then_goes_to_its_teams() {
        let teams = crate::teams::defaults();
        let mut ws = Workspace::default();
        let site = ws.create_project("Site", "");
        let p = proposal(&[("dev", &[]), ("tests", &[0])]);
        let debate = debate_task(&mut ws, &site, &p).unwrap();
        let d = &ws.debates[0];
        assert_eq!((&d.id, &d.project), (&debate, &site));
        assert_eq!(d.subject, "Un export PDF, avec les images");
        fn project<'a>(ws: &'a mut Workspace, id: &str) -> &'a mut Project {
            ws.page_mut(id).unwrap().project.as_mut().unwrap()
        }
        let pr = project(&mut ws, &site);
        assert!(pr.steps.is_empty(), "no team starts");
        let g = pr.debated().next().unwrap().clone();
        assert_eq!((g.title.as_str(), g.debate.as_ref()), ("Export", Some(&debate)));

        // Its debate gone, another one takes its place on the same task.
        let kept = Proposal::of_group(&g).unwrap();
        assert_eq!(kept, Proposal { group: Some(g.id.clone()), ..p.clone() });
        ws.debates.clear();
        let second = debate_task(&mut ws, &site, &kept).unwrap();
        let pr = project(&mut ws, &site);
        assert_eq!((pr.groups.len(), pr.groups[0].debate.as_ref()), (1, Some(&second)));

        // To the teams, undone, then again: the group is the same one.
        pr.groups[0].plan.as_mut().unwrap().received = true;
        let added = kept.add_to_group(pr, &teams).unwrap();
        assert_eq!((pr.subtasks(&g.id).len(), pr.debated().count()), (2, 0));
        assert_eq!(pr.steps[1].after, [pr.steps[0].id.clone()]);
        assert!(pr.steps.iter().all(|s| s.received), "still someone else's words");
        assert!(kept.add_to_group(pr, &teams).is_none(), "once");
        added.undo(pr);
        assert_eq!((pr.steps.len(), pr.debated().count()), (0, 1));
        assert!(kept.add_to_group(pr, &teams).is_some());
        assert!(debate_task(&mut ws, &site, &kept).is_err());
        assert_eq!(ws.debates.len(), 1);

        // Nothing starts in a project that is only read, or gone.
        project(&mut ws, &site).read_only = true;
        assert!(debate_task(&mut ws, &site, &p).is_err());
        assert!(debate_task(&mut ws, "absent", &p).is_err());
        assert_eq!(ws.debates.len(), 1);
    }

    #[test]
    fn a_proposal_whose_sub_tasks_were_lost_is_the_request_itself() {
        let mut pr = Project::default();
        let id = pr.add_group("Export", None);
        assert_eq!(Proposal::of_group(&pr.groups[0]), None);
        pr.set_group_plan(&id, Some(GroupPlan::default()));
        let p = Proposal::of_group(&pr.groups[0]).unwrap();
        assert_eq!((p.subtasks.len(), p.subtasks[0].title.as_str()), (1, "Export"));
        // An order that names what comes later is not followed.
        let mut plan = GroupPlan::default();
        plan.subtasks = proposal(&[("dev", &[1, 7]), ("tests", &[0])]).subtasks;
        pr.set_group_plan(&id, Some(plan));
        let p = Proposal::of_group(&pr.groups[0]).unwrap();
        assert_eq!(order(&p), [("dev", &[][..]), ("tests", &[0][..])]);
    }

    #[test]
    fn a_proposal_becomes_a_group_and_is_undone_whole() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        pr.add_step("Avant", "moi");
        let mut p = proposal(&[("dev", &[]), ("tests", &[0])]);
        let added = p.add_to(&mut pr, &teams);
        let g = added.group.clone().unwrap();
        assert_eq!(pr.groups[0].title, "Export");
        let subs = pr.subtasks(&g);
        let got: Vec<_> = subs.iter().map(|s| s.team_id.as_deref()).collect();
        assert_eq!(got, [Some("dev"), Some("tests")]);
        assert_eq!(subs[1].after, [subs[0].id.clone()]);
        assert_eq!(subs[1].description, "Un export PDF, avec les images");
        added.undo(&mut pr);
        assert_eq!((pr.steps.len(), pr.groups.len()), (1, 0));
        // One left: no group.
        p.remove(0);
        let added = p.add_to(&mut pr, &teams);
        assert_eq!((added.steps.len(), added.group), (1, None));
        assert_eq!(pr.steps[1].group_id, None);
    }
}
