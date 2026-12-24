//! A new task sorted by the AI (`sync::split`): asked for through `AiReq::Sort`, waited for
//! here while the person goes on. A simple task joins its team; a feature is a proposal, for
//! the person to accept. Without an answer in time, or a readable one, the task is added as it
//! was written, « Sans équipe »: nothing the person wrote is lost.

use super::ai_fill::{AiJobs, Slot, spawn};
use super::*;
use crate::model::Team;
use crate::project::{NewTasks, Project, STEP_MAX, StepStatus};
use crate::sessions::Tool;
use crate::sync::openai::OpenAi;
use crate::sync::split::{self, Skipped, Split, Subtask};

/// A request being sorted. Several can be at once, for the same project too.
pub struct Sorting {
    page_id: String,
    text: String,
    since: Instant,
    slot: Slot<Result<Split, String>>,
}

/// A feature the AI split, waiting for the person's choice, who may change it first.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// What the person wrote.
    pub text: String,
    /// The feature's short name.
    pub title: String,
    /// Each after those it waits for.
    pub subtasks: Vec<Subtask>,
    /// The teams the AI left out, with why; `left_out` says which still are.
    pub skipped: Vec<Skipped>,
}

/// What a request became in the project's steps: a task, or a group and its sub-tasks.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub steps: Vec<String>,
    pub group: Option<String>,
}

impl Added {
    pub fn one(step: String) -> Added {
        Added { steps: vec![step], group: None }
    }

    /// Take them away again.
    pub fn undo(&self, pr: &mut Project) {
        for id in self.steps.iter().rev() {
            pr.remove_step(id);
        }
        if let Some(g) = &self.group {
            pr.remove_empty_group(g);
        }
    }
}

impl Proposal {
    /// The `teams` without a sub-task, each with why the AI left it out (empty: it didn't say,
    /// or the person took it out).
    pub fn left_out(&self, teams: &[Team]) -> Vec<(Team, String)> {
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
        };
        self.subtasks.insert(at, new);
        at
    }

    /// Add its sub-tasks to the project, in a group; a single one left is an ordinary task.
    /// What the person wrote is kept in the details of each, whose title may not say it all.
    pub fn add_to(&self, pr: &mut Project, teams: &[Team]) -> Added {
        let group = (self.subtasks.len() > 1).then(|| pr.add_group(&self.title, None));
        let mut steps: Vec<String> = Vec::with_capacity(self.subtasks.len());
        for s in &self.subtasks {
            let id = add_task(pr, &s.title, s.team.as_deref(), teams);
            pr.set_step_description(&id, &self.text);
            if group.is_some() {
                let after: Vec<String> =
                    s.after.iter().filter_map(|i| steps.get(*i).cloned()).collect();
                pr.set_step_group(&id, group.as_deref(), &after);
            }
            steps.push(id);
        }
        Added { steps, group }
    }
}

/// A request that is done with: its project, its text, and what the AI made of it.
type Sorted = (String, String, Result<Split, String>);

impl AiJobs {
    /// The requests answered, and those that waited for `split::LIMIT`: a late answer is
    /// dropped.
    fn take_sorted(&mut self, now: Instant) -> Vec<Sorted> {
        let mut out = vec![];
        self.sorting.retain_mut(|job| {
            let late = now.saturating_duration_since(job.since) >= split::LIMIT;
            let answer = job.slot.lock_or_recover().take().or_else(|| {
                late.then(|| Err(crate::tr!("l'IA met trop de temps", "the AI takes too long").into()))
            });
            let Some(answer) = answer else {
                return true;
            };
            out.push((
                std::mem::take(&mut job.page_id),
                std::mem::take(&mut job.text),
                answer,
            ));
            false
        });
        out
    }

    /// What the person asked for in project `page_id` and the AI is sorting, oldest first.
    pub(super) fn sorting_in(&self, page_id: &str) -> Vec<String> {
        let mine = self.sorting.iter().filter(|j| j.page_id == page_id);
        mine.map(|j| j.text.clone()).collect()
    }

    /// Stop waiting for the `nth` of `sorting_in`: its text back. Its answer will be dropped.
    pub(super) fn cancel_sort(&mut self, page_id: &str, nth: usize) -> Option<String> {
        let i = (0..self.sorting.len())
            .filter(|i| self.sorting[*i].page_id == page_id)
            .nth(nth)?;
        Some(self.sorting.remove(i).text)
    }

    /// Wait for an answer that never comes.
    #[cfg(test)]
    pub(super) fn sort_forever(&mut self, page_id: &str, text: &str) {
        self.sorting.push(Sorting {
            page_id: page_id.into(),
            text: text.into(),
            since: Instant::now(),
            slot: Default::default(),
        });
    }
}

/// Add the task the person wrote, for `team` when the space (`teams`) still has it. A text too
/// long for a title is kept whole in the task's details.
pub(super) fn add_task(
    pr: &mut Project,
    text: &str,
    team: Option<&str>,
    teams: &[Team],
) -> String {
    let id = pr.add_step(text, crate::project::SOURCE_PERSON);
    if text.trim().chars().count() > STEP_MAX {
        pr.set_step_description(&id, text);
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

/// What becomes of a request once sorted.
enum Settled {
    /// In the project, and how it is said.
    Added(Added, String),
    /// Waits for the person's choice.
    Proposed(Proposal),
}

/// Add the request `text` to the project as the AI sorted it. A feature is only proposed,
/// unless the project lets the AI split by itself (`NewTasks::Auto`).
fn settle(
    pr: &mut Project,
    teams: &[Team],
    text: String,
    answer: Result<Split, String>,
) -> Settled {
    match answer {
        Ok(Split::Feature {
            title,
            subtasks,
            skipped,
        }) => {
            let n = subtasks.len();
            let proposal = Proposal {
                text,
                title,
                subtasks,
                skipped,
            };
            if pr.new_tasks != NewTasks::Auto {
                return Settled::Proposed(proposal);
            }
            let said = crate::trf!(
                "L'IA l'a découpée en {n} sous-tâches",
                "The AI split it into {n} sub-tasks"
            );
            Settled::Added(proposal.add_to(pr, teams), said)
        }
        Ok(Split::Simple { team }) => {
            let id = add_task(pr, &text, team.as_deref(), teams);
            let said = match teams.iter().find(|t| Some(&t.id) == team.as_ref()) {
                Some(t) => crate::trf!("L'IA l'a rangée dans {}", "The AI put it in {}", t.name),
                None => added_said(None),
            };
            Settled::Added(Added::one(id), said)
        }
        Err(e) => {
            let id = add_task(pr, &text, None, teams);
            let said = crate::trf!(
                "Tâche ajoutée sans équipe : {e}",
                "Task added without a team: {e}"
            );
            Settled::Added(Added::one(id), said)
        }
    }
}

impl NotesApp {
    /// Ask the AI for small tasks who should do `text`. With « Je fais tout moi-même », no AI
    /// is called: the task is added right away.
    pub(super) fn start_sort(
        &mut self,
        ctx: &egui::Context,
        page_id: String,
        text: String,
        prefer: Option<Tool>,
    ) {
        if text.trim().is_empty() {
            return;
        }
        let Some(pr) = self.ws.page(&page_id).and_then(|p| p.project.as_ref()) else {
            return self.sorted(ctx, page_id, text, Ok(Split::Simple { team: None }));
        };
        if pr.new_tasks == NewTasks::Manual {
            return self.sorted(ctx, page_id, text, Ok(Split::Simple { team: None }));
        }
        let about = split::About {
            folder: pr.folder.clone(),
            code: pr.code,
            teams: self.ws.teams.clone(),
            open: pr
                .steps
                .iter()
                .filter(|s| s.status != StepStatus::Done)
                .map(|s| s.title.clone())
                .collect(),
        };
        let (prefer, use_model) = self.ws.settings.split_route(prefer);
        let choice = self.ws.settings.text_model.clone();
        let asked = text.clone();
        let slot = spawn(ctx, move || {
            // Made here: reading its key may take a moment.
            let model = if use_model { OpenAi::chosen(&choice) } else { None };
            split::ask(&asked, &about, prefer, model.as_ref())
        });
        self.ai.sorting.push(Sorting {
            page_id,
            text,
            since: Instant::now(),
            slot,
        });
    }

    /// Take in the requests that are done with.
    pub(super) fn sort_tick(&mut self, ctx: &egui::Context) {
        for (page_id, text, answer) in self.ai.take_sorted(Instant::now()) {
            self.sorted(ctx, page_id, text, answer);
        }
    }

    /// The request `text` is sorted: added, or proposed to the person when it is a feature
    /// (with « L'IA range et découpe », that is added too). Said on the project's « Tâches »
    /// tab, with « Annuler », and in a popup while another screen is shown.
    fn sorted(
        &mut self,
        ctx: &egui::Context,
        page_id: String,
        text: String,
        answer: Result<Split, String>,
    ) {
        let shown = super::projects::tasks_shown(ctx, &page_id);
        let teams = self.ws.teams.clone();
        let Some(pr) = self.ws.page_mut(&page_id).and_then(|p| p.project.as_mut()) else {
            return self.fail(crate::trf!(
                "Tâche non ajoutée, le projet n'existe plus : « {text} »",
                "Task not added, the project is gone: « {text} »"
            ));
        };
        let failed = answer.is_err();
        let (added, said) = match settle(pr, &teams, text, answer) {
            Settled::Added(added, said) => (added, said),
            Settled::Proposed(p) => {
                let (title, n) = (p.title.clone(), p.subtasks.len());
                self.ai.splits.entry(page_id).or_default().push(p);
                if !shown {
                    self.ack(crate::trf!(
                        "« {title} » : l'IA propose {n} sous-tâches, à valider dans les tâches du projet",
                        "« {title} »: the AI proposes {n} sub-tasks, to accept in the project's tasks"
                    ));
                }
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
            text: text.into(),
            since,
            slot: slot.clone(),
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
        let simple = Split::Simple { team: Some("tests".into()) };
        *b.lock_or_recover() = Some(Ok(simple.clone()));
        let done = jobs.take_sorted(start + Duration::from_secs(19));
        assert_eq!(done, [("p".to_string(), "B".to_string(), Ok(simple.clone()))]);

        // 20 seconds: given back with its text, without an answer, once.
        let done = jobs.take_sorted(start + split::LIMIT);
        assert_eq!((done.len(), done[0].1.as_str()), (1, "A"));
        assert!(done[0].2.is_err());
        *a.lock_or_recover() = Some(Ok(simple));
        assert!(jobs.take_sorted(start + split::LIMIT * 2).is_empty());
        assert!(!jobs.any());
    }

    #[test]
    fn the_task_is_added_as_written_and_only_to_a_team_that_exists() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        let add = |pr: &mut Project, text: &str, team: Option<&str>| {
            let id = add_task(pr, text, team, &teams);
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
    }

    #[test]
    fn waiting_is_cancelled_one_request_at_a_time() {
        let mut jobs = AiJobs::default();
        for (page, text) in [("p", "A"), ("q", "C"), ("p", "B")] {
            jobs.sort_forever(page, text);
        }
        assert_eq!(jobs.sorting_in("p"), ["A", "B"]);
        assert_eq!(jobs.cancel_sort("p", 2), None);
        assert_eq!(jobs.cancel_sort("p", 1).as_deref(), Some("B"));
        assert_eq!(jobs.sorting_in("p"), ["A"]);
        assert_eq!(jobs.sorting_in("q"), ["C"]);
    }

    /// A proposal whose sub-tasks are (team, after), Design left out by the AI.
    fn proposal(tasks: &[(&str, &[usize])]) -> Proposal {
        let subtask = |(team, after): &(&str, &[usize])| Subtask {
            title: format!("Export : {team}"),
            team: Some(team.to_string()),
            after: after.to_vec(),
        };
        Proposal {
            text: "Un export PDF, avec les images".into(),
            title: "Export".into(),
            subtasks: tasks.iter().map(subtask).collect(),
            skipped: vec![Skipped {
                team: "design".into(),
                reason: "rien à l'écran".into(),
            }],
        }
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
    fn a_feature_is_proposed_unless_the_ai_may_split_by_itself() {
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
        let text = || "Un export PDF, avec les images".to_string();
        let Settled::Proposed(p) = settle(&mut pr, &teams, text(), feature()) else {
            panic!("added without asking");
        };
        assert_eq!(p, proposal(&[("dev", &[]), ("tests", &[0])]));
        assert!(pr.steps.is_empty());
        pr.new_tasks = NewTasks::Auto;
        let Settled::Added(added, said) = settle(&mut pr, &teams, text(), feature()) else {
            panic!("only proposed");
        };
        assert_eq!((added.steps.len(), added.group.is_some()), (2, true));
        assert_eq!(said, "L'IA l'a découpée en 2 sous-tâches");
        // A simple task joins its team; no answer: without one, and why.
        let mut one = |answer| match settle(&mut pr, &teams, "Relire".into(), answer) {
            Settled::Added(a, said) => {
                let s = pr.steps.iter().find(|s| s.id == a.steps[0]).unwrap();
                (s.team_id.clone(), said)
            }
            Settled::Proposed(_) => panic!("a single task is proposed"),
        };
        let team = Some("tests".to_string());
        let simple = one(Ok(Split::Simple { team: team.clone() }));
        assert_eq!(simple, (team, "L'IA l'a rangée dans Tests".to_string()));
        let failed = one(Err("aucune IA".into()));
        assert_eq!(failed, (None, "Tâche ajoutée sans équipe : aucune IA".to_string()));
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
