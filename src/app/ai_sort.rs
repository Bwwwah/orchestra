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
use crate::sync::split::{self, Split};

/// A request being sorted. Several can be at once, for the same project too.
pub struct Sorting {
    page_id: String,
    text: String,
    since: Instant,
    slot: Slot<Result<Split, String>>,
}

/// A feature the AI split, waiting for the person's choice.
#[allow(dead_code)] // the Tâches screen shows it as it lands
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// What the person wrote.
    pub text: String,
    pub split: Split,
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
}

/// Add the task the person wrote, for `team` when the space (`teams`) still has it. A text too
/// long for a title is kept whole in the task's details.
fn add_task(pr: &mut Project, text: &str, team: Option<&str>, teams: &[Team]) -> String {
    let id = pr.add_step(text, "moi");
    if text.trim().chars().count() > STEP_MAX {
        pr.set_step_description(&id, text);
    }
    let team = team.filter(|t| teams.iter().any(|x| x.id == *t));
    pr.set_step_team(&id, team);
    id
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
            return self.sorted(page_id, text, Ok(Split::Simple { team: None }));
        };
        if pr.new_tasks == NewTasks::Manual {
            return self.sorted(page_id, text, Ok(Split::Simple { team: None }));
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
    pub(super) fn sort_tick(&mut self) {
        for (page_id, text, answer) in self.ai.take_sorted(Instant::now()) {
            self.sorted(page_id, text, answer);
        }
    }

    fn sorted(&mut self, page_id: String, text: String, answer: Result<Split, String>) {
        let (team, why) = match answer {
            Ok(Split::Simple { team }) => (team, None),
            Ok(split) => {
                let waiting = self.ai.splits.entry(page_id).or_default();
                waiting.push(Proposal { text, split });
                return;
            }
            Err(e) => (None, Some(e)),
        };
        let teams = self.ws.teams.clone();
        let Some(pr) = self.ws.page_mut(&page_id).and_then(|p| p.project.as_mut()) else {
            return self.fail(crate::trf!(
                "Tâche non ajoutée, le projet n'existe plus : « {text} »",
                "Task not added, the project is gone: « {text} »"
            ));
        };
        add_task(pr, &text, team.as_deref(), &teams);
        self.dirty_since.get_or_insert_with(Instant::now);
        let name = team.and_then(|id| teams.into_iter().find(|t| t.id == id)).map(|t| t.name);
        match (why, name) {
            (Some(e), _) => self.info(crate::trf!(
                "Tâche ajoutée sans équipe : {e}",
                "Task added without a team: {e}"
            )),
            (None, Some(name)) => self.ack(crate::trf!(
                "L'IA l'a rangée dans {name}",
                "The AI put it in {name}"
            )),
            (None, None) => self.ack(crate::tr!("Tâche ajoutée sans équipe", "Task added without a team")),
        }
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
}
