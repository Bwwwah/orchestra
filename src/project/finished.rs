//! The finished steps: when each was, who did it, and which ones the lists of tasks leave to
//! « Terminées ». Nothing is moved nor deleted: they stay in `Project::steps`.

use super::*;
use std::collections::{HashMap, HashSet};

/// A finished task as « Terminées » shows it: a step, or a request all of whose sub-tasks are
/// done, its merge included.
#[derive(Debug)]
pub struct FinishedTask<'a> {
    /// The request; None: an ordinary step.
    pub group: Option<&'a TaskGroup>,
    /// The step, or the sub-tasks in the project's order.
    pub steps: Vec<&'a Step>,
    /// When the last of them was finished (ms).
    pub at: u64,
}

impl Step {
    /// When it was finished (None: it is open). One finished before the date was kept, or in an
    /// older version, goes by its last change.
    pub fn finished_at(&self) -> Option<u64> {
        let at = if self.done_at > 0 { self.done_at } else { self.updated };
        (self.status == StepStatus::Done).then_some(at)
    }

    /// Finished on the day it is here (or later, by another computer's clock).
    pub fn finished_today(&self) -> bool {
        let day = |ms| crate::dates::day_of(ms, crate::dates::local_offset_ms());
        self.finished_at().is_some_and(|at| day(at) >= day(now_ms()))
    }

    /// « — terminée le 2026-06-15 par codex », for the AIs. A person is not named.
    pub(super) fn end_said(&self) -> String {
        let Some(at) = self.finished_at().filter(|at| *at > 0) else {
            return String::new();
        };
        let day = crate::dates::local_day(at);
        let ai = crate::auto::Agent::ALL.into_iter().find(|a| a.holder() == self.done_by);
        match ai.filter(|_| !self.done_by.is_empty()) {
            Some(a) => crate::trf!(" — terminée le {day} par {}", " — finished on {day} by {}", a.label()),
            None => crate::trf!(" — terminée le {day}", " — finished on {day}"),
        }
    }

    /// An edit made now. A finished step without its date first keeps the one it goes by, which
    /// the edit would move.
    pub fn mark_edited(&mut self) {
        self.done_at = self.finished_at().unwrap_or(0);
        self.updated = now_ms();
    }

    /// Its teams are done with it: finished, or waiting for the merge.
    fn worked(&self) -> bool {
        self.status == StepStatus::Done || self.awaiting_merge()
    }

    /// Who is finishing it: the AI that holds it, else who already did their part.
    pub(super) fn finisher(&self) -> String {
        match self.held_by.split_once('#') {
            Some((_, ai)) if !ai.is_empty() => ai.to_string(),
            _ => self.done_by.clone(),
        }
    }

    /// The end of step `theirs`, received from another copy: when, and who did it. An older
    /// version gives neither: what `ours` knew is kept, else the step goes by its last change,
    /// the same one in every copy.
    pub(super) fn received_end(theirs: &Step, ours: Option<&Step>) -> (u64, String) {
        let done = theirs.status == StepStatus::Done;
        let ours = ours.filter(|o| theirs.done_at == 0 && o.worked() && theirs.worked());
        let known = ours.map_or(0, |o| o.done_at);
        let at = match (done, theirs.done_at) {
            (false, _) => 0,
            (true, 0) if known > 0 => known,
            (true, 0) => theirs.updated,
            (true, at) => at.min(theirs.updated),
        };
        // « moi » is someone else on their computer.
        let by = received_person(&theirs.done_by);
        let by = if by == SOURCE_PERSON { String::new() } else { by };
        let by = match ours {
            Some(o) if by.is_empty() => o.done_by.clone(),
            _ => by,
        };
        (at, by)
    }
}

impl Project {
    /// `who` (an AI's `Agent::holder`, a person's id or `SOURCE_PERSON`) finished step `id`,
    /// unless it is open or known to be someone else's work.
    pub fn note_done_by(&mut self, id: &str, who: &str) {
        let found = self.steps.iter_mut().find(|s| s.id == id);
        if let Some(s) = found.filter(|s| s.worked() && s.done_by.is_empty()) {
            s.done_by = who.to_string();
        }
    }

    /// Finished step `id` is to do again, by its team when it was merged. Returns it as it was,
    /// for `undo_reopen`; None: no such step, or it is open.
    pub fn reopen_step(&mut self, id: &str) -> Option<Step> {
        let s = self.steps.iter_mut().find(|s| s.id == id)?;
        let was = s.clone();
        was.finished_at()?;
        if s.team_id.as_deref() == Some(crate::teams::MERGE) {
            s.team_id = s.finished_by.take();
        }
        self.set_step_status(id, StepStatus::Todo);
        Some(was)
    }

    /// Step `was` is still as `reopen_step` left it: nobody took nor finished it since.
    pub fn can_undo_reopen(&self, was: &Step) -> bool {
        let s = self.steps.iter().find(|s| s.id == was.id);
        s.is_some_and(|s| s.status == StepStatus::Todo && !s.awaiting_merge())
    }

    /// « Annuler » on `reopen_step`: finished again, at the date it was. False: too late.
    pub fn undo_reopen(&mut self, was: &Step) -> bool {
        if !self.can_undo_reopen(was) {
            return false;
        }
        let Some(s) = self.steps.iter_mut().find(|s| s.id == was.id) else {
            return false;
        };
        s.status = StepStatus::Done;
        s.done_at = was.finished_at().unwrap_or(0);
        s.done_by = was.done_by.clone();
        s.team_id = was.team_id.clone();
        s.finished_by = was.finished_by.clone();
        s.blocked.clear();
        s.updated = now_ms();
        self.touch();
        true
    }

    /// The finished tasks, the latest first.
    pub fn finished_tasks(&self) -> Vec<FinishedTask<'_>> {
        let groups: HashMap<&str, &TaskGroup> =
            self.groups.iter().map(|g| (g.id.as_str(), g)).collect();
        let mut at: HashMap<&str, usize> = HashMap::new();
        let mut all: Vec<FinishedTask<'_>> = Vec::new();
        let mut open: HashSet<usize> = HashSet::new();
        for s in &self.steps {
            let group = s.group_id.as_deref().and_then(|id| groups.get(id).copied());
            let next = all.len();
            let i = group.map_or(next, |g| *at.entry(&g.id).or_insert(next));
            if i == next {
                all.push(FinishedTask { group, steps: vec![], at: 0 });
            }
            all[i].steps.push(s);
            match s.finished_at() {
                Some(end) => all[i].at = all[i].at.max(end),
                None => {
                    open.insert(i);
                }
            }
        }
        let mut i = 0;
        all.retain(|_| {
            i += 1;
            !open.contains(&(i - 1))
        });
        all.sort_by_key(|t| std::cmp::Reverse(t.at));
        all
    }

    /// `put_away` now, on this computer.
    pub fn put_away_now(&self) -> HashSet<String> {
        self.put_away(now_ms(), crate::dates::local_offset_ms())
    }

    /// The steps that only « Terminées » shows: those of the tasks finished before the day of
    /// `now`, in the time zone `offset` ms ahead of UTC. Until then they stay ticked in the
    /// lists.
    pub fn put_away(&self, now: u64, offset: i64) -> HashSet<String> {
        let today = crate::dates::day_of(now, offset);
        self.finished_tasks()
            .into_iter()
            .filter(|t| crate::dates::day_of(t.at, offset) < today)
            .flat_map(|t| t.steps)
            .map(|s| s.id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teams::{MERGE, finish};

    const HOUR: u64 = 3_600_000;
    /// 2026-06-15 at 22:30 UTC, a Monday.
    const LATE: u64 = 1_781_562_600_000;

    fn step<'a>(pr: &'a Project, id: &str) -> &'a Step {
        pr.steps.iter().find(|s| s.id == id).unwrap()
    }

    fn edit<'a>(pr: &'a mut Project, id: &str) -> &'a mut Step {
        pr.steps.iter_mut().find(|s| s.id == id).unwrap()
    }

    /// A step finished at `at`.
    fn done(pr: &mut Project, title: &str, at: u64) -> String {
        let id = pr.add_step(title, "moi");
        pr.set_step_status(&id, StepStatus::Done);
        (edit(pr, &id).done_at, edit(pr, &id).updated) = (at, at);
        id
    }

    /// « Export »: « Coder » (Development) then « Essayer » (Tests).
    fn group(pr: &mut Project) -> [String; 2] {
        let g = pr.add_group("Export", None);
        let code = pr.add_step("Coder", "moi");
        let tests = pr.add_step("Essayer", "moi");
        pr.set_step_team(&code, Some("dev"));
        pr.set_step_team(&tests, Some("tests"));
        assert!(pr.set_step_group(&code, Some(&g), &[]));
        assert!(pr.set_step_group(&tests, Some(&g), std::slice::from_ref(&code)));
        [code, tests]
    }

    #[test]
    fn a_step_keeps_the_date_it_was_finished_until_it_is_open_again() {
        let mut pr = Project::default();
        let id = done(&mut pr, "A", LATE);
        pr.set_step_title(&id, "A, relue");
        pr.set_step_priority(&id, StepPriority::High);
        assert!(step(&pr, &id).updated > LATE);
        assert_eq!(step(&pr, &id).finished_at(), Some(LATE));
        pr.set_step_status(&id, StepStatus::Todo);
        assert_eq!((step(&pr, &id).finished_at(), step(&pr, &id).done_at), (None, 0));
    }

    #[test]
    fn a_step_finished_before_dates_were_kept_goes_by_its_last_change() {
        let old = format!(
            r#"{{"folder":"","status":"active","steps":[{{"id":"a","title":"A","status":"done","updated":{LATE}}}]}}"#
        );
        let mut pr: Project = serde_json::from_str(&old).unwrap();
        assert_eq!(pr.steps[0].finished_at(), Some(LATE));
        // An edit doesn't move it to today.
        pr.set_step_title("a", "A, relue");
        assert_eq!(pr.steps[0].finished_at(), Some(LATE));
    }

    #[test]
    fn the_lists_keep_a_finished_step_until_the_next_local_day() {
        let mut pr = Project::default();
        let id = done(&mut pr, "A", LATE);
        pr.add_step("B", "moi");
        let away = |now, offset: i64| pr.put_away(now, offset).contains(&id);
        // In UTC, the day ends an hour and a half later.
        assert!(!away(LATE, 0) && !away(LATE + HOUR, 0));
        assert!(away(LATE + 2 * HOUR, 0));
        // In Paris it is already the 16th, 00:30: the step stays all that day.
        let paris = 2 * HOUR as i64;
        assert!(!away(LATE + 23 * HOUR, paris));
        assert!(away(LATE + 24 * HOUR, paris));
        // In New York it is the 15th, 18:30.
        let new_york = -4 * HOUR as i64;
        assert!(!away(LATE + 5 * HOUR, new_york));
        assert!(away(LATE + 6 * HOUR, new_york));
        // A computer whose clock is ahead finished it « tomorrow ».
        assert!(!away(LATE - 30 * HOUR, 0));
        assert_eq!(pr.put_away(LATE + 48 * HOUR, 0).len(), 1, "never an open step");
    }

    #[test]
    fn a_request_is_finished_once_merged() {
        let mut pr = Project::default();
        let [code, tests] = group(&mut pr);
        finish(&mut pr, &code);
        assert!(pr.finished_tasks().is_empty());
        finish(&mut pr, &tests);
        assert!(step(&pr, &tests).awaiting_merge());
        assert!(pr.finished_tasks().is_empty(), "the merge is left");
        edit(&mut pr, &code).done_at = LATE;
        assert!(!pr.put_away(now_ms() + 48 * HOUR, 0).contains(&code));
        finish(&mut pr, &tests);
        let end = step(&pr, &tests).finished_at().unwrap();
        let old = done(&mut pr, "Ancienne", LATE);
        let all = pr.finished_tasks();
        let names: Vec<(Option<&str>, usize, u64)> = all
            .iter()
            .map(|t| (t.group.map(|g| g.title.as_str()), t.steps.len(), t.at))
            .collect();
        assert_eq!(names, [(Some("Export"), 2, end), (None, 1, LATE)]);
        assert_eq!(all[1].steps[0].id, old);
        // They still count.
        assert_eq!(pr.progress(), (3, 3));
    }

    #[test]
    fn a_step_says_who_did_it() {
        let mut pr = Project::default();
        let [code, tests] = group(&mut pr);
        for (id, ai) in [(&code, "pc#codex"), (&tests, "pc#claude-code")] {
            pr.claim_step(id, ai).unwrap();
            finish(&mut pr, id);
        }
        // The merge, the manager's, doesn't take the work from the AI that did it.
        finish(&mut pr, &tests);
        pr.note_done_by(&tests, "moi");
        assert_eq!(step(&pr, &code).done_by, "codex");
        assert_eq!(step(&pr, &tests).done_by, "claude-code");
        // An open step is nobody's work yet.
        pr.set_step_status(&code, StepStatus::Doing);
        pr.note_done_by(&code, "moi");
        assert_eq!(step(&pr, &code).done_by, "");
    }

    #[test]
    fn reopening_is_undone_as_it_was() {
        let mut pr = Project::default();
        let [code, tests] = group(&mut pr);
        for id in [&code, &tests, &tests] {
            finish(&mut pr, id);
        }
        edit(&mut pr, &tests).done_at = LATE;
        pr.note_done_by(&tests, "codex");
        let before = step(&pr, &tests).clone();
        assert_eq!(before.team_id.as_deref(), Some(MERGE));
        let was = pr.reopen_step(&tests).unwrap();
        let s = step(&pr, &tests);
        // To do again by its team, rather than waiting for the merge.
        assert_eq!((s.team_id.as_deref(), s.finished_at()), (Some("tests"), None));
        assert!(!s.awaiting_merge() && s.done_by.is_empty());
        assert!(pr.reopen_step(&tests).is_none(), "already open");
        assert!(pr.undo_reopen(&was));
        let after = Step { updated: before.updated, ..step(&pr, &tests).clone() };
        let whole = |s: &Step| serde_json::to_value(s).unwrap();
        assert_eq!(whole(&after), whole(&before));
        // Too late once an AI is on it.
        let was = pr.reopen_step(&tests).unwrap();
        pr.claim_step(&tests, "pc#codex").unwrap();
        assert!(!pr.undo_reopen(&was));
        assert_eq!(step(&pr, &tests).status, StepStatus::Doing);
    }

    #[test]
    fn the_end_is_shared_like_the_status() {
        let mut ours = Project::default();
        let id = ours.add_step("A", "moi");
        edit(&mut ours, &id).updated = 1;
        let mut theirs = ours.clone();
        theirs.set_step_status(&id, StepStatus::Done);
        theirs.note_done_by(&id, "codex");
        let end = step(&theirs, &id).done_at;
        assert!(ours.merge_steps(&theirs.steps, &Default::default()));
        assert_eq!((step(&ours, &id).done_at, step(&ours, &id).done_by.as_str()), (end, "codex"));
        // Open again there: open here, without its date.
        theirs.reopen_step(&id);
        edit(&mut theirs, &id).updated = end + 10;
        ours.merge_steps(&theirs.steps, &Default::default());
        assert_eq!((step(&ours, &id).done_at, step(&ours, &id).done_by.as_str()), (0, ""));
        // What can't be true is cleaned, in a project new here too.
        theirs.set_step_status(&id, StepStatus::Done);
        let s = edit(&mut theirs, &id);
        (s.done_at, s.updated, s.done_by) = (u64::MAX, end + 20, "moi".into());
        let mut new = Project::default();
        for pr in [&mut ours, &mut new] {
            pr.merge_steps(&theirs.steps, &Default::default());
            assert_eq!((pr.steps[0].done_at, pr.steps[0].done_by.as_str()), (end + 20, ""));
        }
    }

    #[test]
    fn the_ais_read_when_a_step_was_finished() {
        let mut page = Page::new("Site", None);
        let mut pr = Project::default();
        let id = done(&mut pr, "A", LATE);
        pr.note_done_by(&id, "codex");
        done(&mut pr, "B", LATE);
        page.project = Some(pr);
        let md = project_to_markdown(&page);
        let day = crate::dates::local_day(LATE);
        assert!(md.contains(&format!("— terminée le {day} par Codex\n")), "{md}");
        assert!(md.contains(&format!("— terminée le {day}\n")), "{md}");
    }

    /// An older version reads the project without these fields, and sends it back so.
    #[test]
    fn an_older_version_loses_neither_the_date_nor_who() {
        let forget = |pr: &Project| {
            let mut v = serde_json::to_value(pr).unwrap();
            for s in v["steps"].as_array_mut().unwrap() {
                s.as_object_mut().unwrap().retain(|k, _| k != "done_at" && k != "done_by");
            }
            serde_json::from_value::<Project>(v).unwrap()
        };
        let mut ours = Project::default();
        let id = done(&mut ours, "A", LATE);
        ours.note_done_by(&id, "codex");
        // Renamed there.
        let mut old = forget(&ours);
        (edit(&mut old, &id).title, edit(&mut old, &id).updated) = ("B".into(), LATE + 50 * HOUR);
        assert!(ours.merge_steps(&old.steps, &Default::default()));
        let s = step(&ours, &id);
        assert_eq!((s.title.as_str(), s.done_at, s.done_by.as_str()), ("B", LATE, "codex"));
        // Opened there, then finished there: it goes by that change, here and elsewhere.
        for (status, at) in [(StepStatus::Todo, 60), (StepStatus::Done, 70)] {
            let s = edit(&mut old, &id);
            (s.status, s.updated) = (status, LATE + at * HOUR);
            ours.merge_steps(&old.steps, &Default::default());
        }
        let s = step(&ours, &id);
        assert_eq!((s.done_at, s.done_by.as_str()), (LATE + 70 * HOUR, ""));
    }
}
