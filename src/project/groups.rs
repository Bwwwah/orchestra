//! A request split into sub-tasks, one per team, that follow each other. A sub-task is a
//! step like any other, which names its group (`Step::group_id`) and the sub-tasks to finish
//! before it (`Step::after`). The group itself isn't a step: it doesn't count in the
//! progress and no session can take it.
//!
//! What can't be followed is ignored rather than refused, since it may come from another
//! copy or a newer version: a group this project doesn't have (the step is then an ordinary
//! one), a sub-task that is gone or of another group, and an order that goes round in circles.

use super::{Project, RECEIVED_STEP_MAX, STEP_MAX, Step, StepImages, StepStatus};
use crate::model::{new_id, now_ms};
use crate::sync::split::{Skipped, Subtask};
use serde::{Deserialize, Serialize};

/// Longest id, and most sub-tasks to wait for, taken from another computer.
const ID_MAX: usize = 80;
pub const AFTER_MAX: usize = 20;

/// What the AI proposed for a request (`sync::split`), kept while it is debated.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupPlan {
    /// What the person wrote.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub text: String,
    /// All of them or none: `Subtask::after` counts places in the list.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub subtasks: Vec<Subtask>,
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub skipped: Vec<Skipped>,
    /// What its debate decided (`Synthesis::outcome`), once the sub-tasks take it into account
    /// (empty: they were proposed before the debate).
    #[serde(
        default,
        skip_serializing_if = "String::is_empty",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub decided: String,
    /// The pictures joined to the request: each sub-task gets them.
    #[serde(
        default,
        skip_serializing_if = "StepImages::is_empty",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub images: StepImages,
    /// It comes from another person's copy: so will its sub-tasks (`Step::received`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub received: bool,
}

impl GroupPlan {
    /// As received from another person: cleaned like their steps.
    fn received(mut self) -> GroupPlan {
        self.text = super::clean_description(&self.text);
        self.decided = super::clean_description(&self.decided);
        self.images = self.images.cleaned();
        self.subtasks.truncate(AFTER_MAX);
        for s in &mut self.subtasks {
            s.title = crate::richtext::step_title(&s.title, RECEIVED_STEP_MAX);
            s.team = s.team.take().filter(|id| valid_id(id));
            // Chosen on each computer (`Step::skills`).
            s.skills = None;
        }
        self.skipped.truncate(AFTER_MAX);
        self.skipped.retain(|s| valid_id(&s.team));
        for s in &mut self.skipped {
            s.reason = crate::richtext::one_line(&s.reason, RECEIVED_STEP_MAX);
        }
        self.received = true;
        self
    }
}

/// The request some steps are the sub-tasks of (`Project::groups`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskGroup {
    pub id: String,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub title: String,
    /// The debate held about it (`Debate::id`; None: none). It may be gone.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub debate: Option<String>,
    /// What the AI proposed, while the request is debated (None: its sub-tasks were added).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub plan: Option<GroupPlan>,
    /// Given up after its debate, without sub-tasks (`Project::dropped`); it can be opened
    /// again.
    #[serde(
        default,
        skip_serializing_if = "std::ops::Not::not",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub closed: bool,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub created: u64,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub updated: u64,
    /// When AIs sent its work back (`teams::send_back_by_ai`) since a person last decided:
    /// past `teams::MAX_AI_RETURNS`, the person is asked. Shared, so that two computers
    /// count together.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::lenient::vec"
    )]
    pub ai_returns: Vec<u64>,
}

/// The team that has or had sub-task `s`, even once it waits for the merge.
fn own_team(s: &Step) -> Option<&str> {
    if s.team_id.as_deref() == Some(crate::teams::MERGE) {
        s.finished_by.as_deref()
    } else {
        s.team_id.as_deref()
    }
}

fn valid_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= ID_MAX && !id.chars().any(char::is_control)
}

impl Step {
    /// The group and the order as received from another copy: what can't be an id is dropped.
    pub(super) fn clean_links(&mut self) {
        self.group_id = self.group_id.take().filter(|id| valid_id(id));
        let mut seen = std::collections::BTreeSet::new();
        self.after
            .retain(|id| valid_id(id) && seen.insert(id.clone()));
        self.after.truncate(AFTER_MAX);
        self.finished_by = self.finished_by.take().filter(|id| valid_id(id));
    }
}

#[allow(dead_code)] // the Tâches screen uses the rest as it lands
impl Project {
    /// Make a group, without sub-tasks yet, about debate `debate` if any. Returns its id.
    pub fn add_group(&mut self, title: &str, debate: Option<&str>) -> String {
        let t = now_ms();
        let id = new_id();
        self.groups.push(TaskGroup {
            id: id.clone(),
            title: crate::richtext::step_title(title, STEP_MAX),
            debate: debate.map(str::to_string),
            plan: None,
            closed: false,
            created: t,
            updated: t,
            ai_returns: Vec::new(),
        });
        self.touch();
        id
    }

    /// Drop group `id`, which has no sub-task left (its adding is undone). Not shared: a copy
    /// that already has it keeps it empty, and an empty group is shown nowhere, unless it is
    /// debated (`debated`).
    pub fn remove_empty_group(&mut self, id: &str) {
        if !self.steps.iter().any(|s| s.group_id.as_deref() == Some(id)) {
            self.groups.retain(|g| g.id != id);
            self.touch();
        }
    }

    /// The groups that still keep the AI's proposal, and have no sub-task yet.
    fn planned(&self) -> impl Iterator<Item = &TaskGroup> {
        let has_step = |g: &TaskGroup| self.steps.iter().any(|s| s.group_id.as_ref() == Some(&g.id));
        self.groups.iter().filter(move |g| g.plan.is_some() && !has_step(g))
    }

    /// The groups being debated, or whose debate is over but whose sub-tasks are still to add.
    pub fn debated(&self) -> impl Iterator<Item = &TaskGroup> {
        self.planned().filter(|g| !g.closed)
    }

    /// The groups given up after their debate.
    pub fn dropped(&self) -> impl Iterator<Item = &TaskGroup> {
        self.planned().filter(|g| g.closed)
    }

    /// Close group `id`, given up after its debate, or open it again. False: nothing changed.
    pub fn set_group_closed(&mut self, id: &str, closed: bool) -> bool {
        let found = self.groups.iter_mut().find(|g| g.id == id);
        let Some(g) = found.filter(|g| g.closed != closed) else {
            return false;
        };
        g.closed = closed;
        g.updated = now_ms();
        self.touch();
        true
    }

    /// Group `id` is debated in `debate` from now on, open again if it was given up. False: no
    /// such group.
    pub fn set_group_debate(&mut self, id: &str, debate: &str) -> bool {
        let Some(g) = self.groups.iter_mut().find(|g| g.id == id) else {
            return false;
        };
        g.debate = Some(debate.to_string());
        g.closed = false;
        if let Some(plan) = &mut g.plan {
            // What the debate before it decided no longer holds.
            plan.decided.clear();
        }
        g.updated = now_ms();
        self.touch();
        true
    }

    /// Keep `plan` with group `id`, or none once its sub-tasks are added. Returns the one it
    /// had.
    pub fn set_group_plan(&mut self, id: &str, plan: Option<GroupPlan>) -> Option<GroupPlan> {
        let g = self.groups.iter_mut().find(|g| g.id == id)?;
        let before = std::mem::replace(&mut g.plan, plan);
        g.updated = now_ms();
        self.touch();
        before
    }

    /// Make step `id` a sub-task of `group`, to do after the sub-tasks `after`; None: an
    /// ordinary step again. Shared like the team. False: no such step or group, or an order
    /// that can't be followed (an id that isn't a sub-task of the group, or a circle);
    /// nothing changes then.
    pub fn set_step_group(&mut self, id: &str, group: Option<&str>, after: &[String]) -> bool {
        let Some(i) = self.steps.iter().position(|s| s.id == id) else {
            return false;
        };
        if group.is_some_and(|g| !self.groups.iter().any(|x| x.id == g)) {
            return false;
        }
        let mut next = self.steps[i].clone();
        next.group_id = group.map(str::to_string);
        next.after = after.to_vec();
        if self.prerequisites(&next).len() != after.len() {
            return false;
        }
        let s = &mut self.steps[i];
        if s.group_id != next.group_id || s.after != next.after {
            next.mark_edited();
            self.last_activity = next.updated;
            *s = next;
        }
        true
    }

    /// The group step `s` is a sub-task of (None: an ordinary step).
    pub fn group_of(&self, s: &Step) -> Option<&TaskGroup> {
        let id = s.group_id.as_deref()?;
        self.groups.iter().find(|g| g.id == id)
    }

    /// The sub-tasks of `group`, each after those it waits for; the others keep the order of
    /// the project's steps.
    pub fn subtasks(&self, group: &str) -> Vec<&Step> {
        let mut left: Vec<&Step> = self
            .steps
            .iter()
            .filter(|s| self.group_of(s).is_some_and(|g| g.id == group))
            .collect();
        let mut out: Vec<&Step> = Vec::with_capacity(left.len());
        while !left.is_empty() {
            let ready = |s: &&Step| {
                let before = self.prerequisites(s);
                before.iter().all(|p| out.iter().any(|o| o.id == p.id))
            };
            // `prerequisites` leaves circles out: one is always ready.
            let next = left.iter().position(ready).unwrap_or(0);
            out.push(left.remove(next));
        }
        out
    }

    /// The project's steps in their order, the sub-tasks of a group together where its first
    /// one is, with their group and all its `subtasks`.
    pub fn steps_by_group(&self) -> Vec<(&Step, Option<(&TaskGroup, Vec<&Step>)>)> {
        let mut out: Vec<(&Step, Option<(&TaskGroup, Vec<&Step>)>)> = Vec::new();
        for s in &self.steps {
            match self.group_of(s) {
                None => out.push((s, None)),
                Some(_) if out.iter().any(|(x, _)| x.id == s.id) => {}
                Some(g) => {
                    let all = self.subtasks(&g.id);
                    out.extend(all.iter().map(|x| (*x, Some((g, all.clone())))));
                }
            }
        }
        out
    }

    /// The sub-tasks `s` comes after, finished or not. Empty for an ordinary step.
    pub fn prerequisites(&self, s: &Step) -> Vec<&Step> {
        let Some(group) = self.group_of(s) else {
            return Vec::new();
        };
        let mut found: Vec<&Step> = Vec::new();
        for id in &s.after {
            let known = self
                .steps
                .iter()
                .find(|p| p.id == *id && p.group_id.as_deref() == Some(group.id.as_str()));
            if let Some(p) = known
                && !found.iter().any(|f| f.id == p.id)
                && !self.comes_after(p, &s.id)
            {
                found.push(p);
            }
        }
        found
    }

    /// The sub-tasks to finish before `s` can start: neither done, nor finished by their
    /// team and waiting for the merge. Empty: nothing holds it back.
    pub fn waiting_on(&self, s: &Step) -> Vec<&Step> {
        let mut before = self.prerequisites(s);
        before.retain(|p| p.status != StepStatus::Done && !p.awaiting_merge());
        before
    }

    /// The titles of `waiting_on`: « A », « B ». None: nothing holds `s` back.
    pub fn waiting_titles(&self, s: &Step) -> Option<String> {
        let titles: Vec<String> = self
            .waiting_on(s)
            .iter()
            .map(|p| format!("« {} »", p.title))
            .collect();
        (!titles.is_empty()).then(|| titles.join(", "))
    }

    /// Sub-task `id` is finished: done, which frees those that waited for it. The last one
    /// of its group waits for the merge instead (`teams::MERGE`), for the whole group; once
    /// merged, it is done like the others. Some(true): it now waits for the merge. None: not
    /// a sub-task, nothing changed.
    pub fn finish_subtask(&mut self, id: &str) -> Option<bool> {
        let s = self.steps.iter().find(|s| s.id == id)?;
        let group = self.group_of(s)?.id.clone();
        let last = s.status != StepStatus::Done
            && !s.awaiting_merge()
            && self
                .steps
                .iter()
                .filter(|x| x.id != id && x.group_id.as_deref() == Some(group.as_str()))
                .all(|x| x.status == StepStatus::Done);
        // Sent back, then done again: dealt with.
        self.set_step_sent_back(id, None);
        if last {
            self.await_merge(id);
        } else {
            self.set_step_status(id, StepStatus::Done);
        }
        Some(last)
    }

    /// Step `id`, not a sub-task, that the Security team sent back is finished: it waits for
    /// the merge, so that the manager sees it before it is closed. The veto is lifted when the
    /// team it went back to finished it, else it still holds the merge. False: not such a
    /// step, or waiting for the merge already; nothing changed.
    fn finish_returned(&mut self, id: &str) -> bool {
        let Some(s) = self.steps.iter().find(|s| s.id == id) else {
            return false;
        };
        let Some(back) = &s.sent_back else {
            return false;
        };
        if s.status == StepStatus::Done || s.awaiting_merge() {
            return false;
        }
        if s.team_id.as_deref() == Some(back.to.as_str()) {
            self.set_step_sent_back(id, None);
        }
        self.await_merge(id);
        true
    }

    /// Step `id` is finished, by its team, a session or its checks: `finish_subtask`,
    /// `finish_returned`, or simply done.
    /// Not while its mockups wait for the person's choice (`awaiting_choice`): nothing changes.
    pub fn finish_step(&mut self, id: &str) -> bool {
        if self.steps.iter().any(|s| s.id == id && s.awaiting_choice()) {
            return false;
        }
        self.finish_subtask(id).is_some()
            || self.finish_returned(id)
            || self.set_step_status(id, StepStatus::Done)
    }

    /// The sub-task to do again when the work is refused at sub-task `s`: the group's
    /// finished Development one, the nearest before `s`; without one, the one just before
    /// `s`. That can be `s` itself once it waits for the merge, unless its team only checks
    /// (Tests, Security). None: an ordinary step, or nothing before it to do again.
    pub fn return_target(&self, s: &Step) -> Option<&Step> {
        use crate::teams::{BACK_TO, TESTS, VETO};
        let all = self.subtasks(&self.group_of(s)?.id);
        let dev = |x: &&&Step| {
            own_team(x) == Some(BACK_TO)
                && (x.status == StepStatus::Done || x.awaiting_merge())
                && (x.id == s.id || !self.comes_after(x, &s.id))
        };
        let itself = || all.iter().find(|x| x.id == s.id && x.awaiting_merge());
        let made_it = !matches!(own_team(s), Some(TESTS | VETO));
        let before = self.prerequisites(s);
        let back = || all.iter().rev();
        back()
            .filter(dev)
            .find(|x| self.comes_after(s, &x.id))
            .or_else(|| back().find(dev))
            .or_else(|| itself().filter(|_| made_it))
            .or_else(|| back().find(|x| before.iter().any(|b| b.id == x.id)))
            .or_else(itself)
            .copied()
    }

    /// The work is refused at sub-task `id`: its `return_target` is to do again, with `back`
    /// saying why, and so are, after it, `id` and all those that follow the target. The
    /// others don't move. Returns the target's id. None: nothing to send back to.
    pub fn return_subtask(&mut self, id: &str, mut back: super::SentBack) -> Option<String> {
        let s = self.steps.iter().find(|s| s.id == id)?;
        let group = self.group_of(s)?.id.clone();
        let target = self.return_target(s)?;
        back.to = own_team(target).unwrap_or_default().to_string();
        let target = target.id.clone();
        // One that ran beside it is checked again once the target is: it now waits for it.
        if !self.comes_after(s, &target) {
            let mut after: Vec<String> =
                self.prerequisites(s).iter().map(|p| p.id.clone()).collect();
            after.push(target.clone());
            self.set_step_group(id, Some(&group), &after);
        }
        let again: Vec<(String, Option<String>)> = self
            .steps
            .iter()
            .filter(|x| x.group_id.as_deref() == Some(group.as_str()))
            .filter(|x| x.id == id || x.awaiting_merge() || self.comes_after(x, &target))
            .map(|x| (x.id.clone(), own_team(x).map(str::to_string)))
            .collect();
        for (sid, team) in again {
            // Back from the merge to its team.
            self.set_step_team(&sid, team.as_deref());
            self.set_step_status(&sid, StepStatus::Todo);
            self.set_step_sent_back(&sid, None);
            // The screen changes: what was compared with the mockup no longer holds.
            if let Some(x) = self.steps.iter_mut().find(|x| x.id == sid) {
                x.compared.clear();
            }
        }
        self.set_step_sent_back(&target, Some(back));
        Some(target)
    }

    /// The dates at which AIs sent back the group of step `id` since a person last decided.
    pub fn ai_returns(&self, id: &str) -> &[u64] {
        let s = self.steps.iter().find(|s| s.id == id);
        s.and_then(|s| self.group_of(s)).map_or(&[], |g| &g.ai_returns)
    }

    /// One more of them (`at`), or None: a person decided, the count starts again.
    pub fn note_ai_return(&mut self, id: &str, at: Option<u64>) {
        let s = self.steps.iter().find(|s| s.id == id);
        let Some(group) = s.and_then(|s| s.group_id.clone()) else {
            return;
        };
        let Some(g) = self.groups.iter_mut().find(|g| g.id == group) else {
            return;
        };
        match at {
            Some(at) => g.ai_returns.push(at),
            None if g.ai_returns.is_empty() => return,
            None => g.ai_returns.clear(),
        }
        g.updated = now_ms();
        self.touch();
    }

    /// Step `id` waits for the merge, which no AI takes; its team is remembered.
    fn await_merge(&mut self, id: &str) {
        let who = self.steps.iter().find(|s| s.id == id).map(Step::finisher);
        self.set_step_status(id, StepStatus::Todo);
        self.set_step_agent(id, None);
        self.set_step_model(id, "");
        let team = self.steps.iter().find(|s| s.id == id).and_then(|s| s.team_id.clone());
        self.set_step_team(id, Some(crate::teams::MERGE));
        if let Some(s) = self.steps.iter_mut().find(|s| s.id == id) {
            s.finished_by = team;
            s.done_by = who.unwrap_or_default();
        }
    }

    /// The sub-tasks still open, with their group: what `settle_groups` compares with.
    pub(super) fn open_subtasks(&self) -> Vec<(String, String)> {
        self.steps
            .iter()
            .filter(|s| s.status != StepStatus::Done)
            .filter_map(|s| Some((self.group_of(s)?.id.clone(), s.id.clone())))
            .collect()
    }

    /// After a merge of two copies: the last two sub-tasks of a group, finished at the same
    /// time on each, are both done and nothing waits for the group's merge. The latest one
    /// then does. `open`: `open_subtasks` before the merge. Every copy picks the same one,
    /// with the same date.
    pub(super) fn settle_groups(&mut self, open: &[(String, String)]) {
        for (i, (group, _)) in open.iter().enumerate() {
            if open[..i].iter().any(|(g, _)| g == group) {
                continue;
            }
            // One deleted meanwhile finished nothing.
            let kept = open
                .iter()
                .filter(|(g, _)| g == group)
                .all(|(_, id)| self.steps.iter().any(|s| s.id == *id));
            let all: Vec<&Step> = self
                .steps
                .iter()
                .filter(|s| s.group_id.as_deref() == Some(group.as_str()))
                .collect();
            let lost = kept
                && all.iter().all(|s| {
                    s.status == StepStatus::Done
                        && s.team_id.as_deref() != Some(crate::teams::MERGE)
                });
            let Some(last) = all.iter().max_by_key(|s| (s.updated, &s.id)).filter(|_| lost) else {
                continue;
            };
            let (id, at) = (last.id.clone(), last.updated + 1);
            self.await_merge(&id);
            if let Some(s) = self.steps.iter_mut().find(|s| s.id == id) {
                s.updated = at;
            }
        }
    }

    /// Whether `s` is step `target`, or waits for it, directly or through others of its group.
    fn comes_after(&self, s: &Step, target: &str) -> bool {
        let mut seen: Vec<&str> = Vec::new();
        let mut next: Vec<&str> = vec![&s.id];
        while let Some(id) = next.pop() {
            if id == target {
                return true;
            }
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let step = self
                .steps
                .iter()
                .find(|x| x.id == id && x.group_id == s.group_id);
            next.extend(
                step.into_iter()
                    .flat_map(|x| x.after.iter().map(String::as_str)),
            );
        }
        false
    }
}

impl Project {
    /// Step `gone` has just left the steps: those that waited for it now wait for what it
    /// waited for (nothing more if it was finished). `at`: when, for an edit made here;
    /// None in a merge, where every copy works out the same thing from the same steps.
    pub(super) fn pass_on_wait(&mut self, gone: &Step, at: Option<u64>) {
        for s in &mut self.steps {
            let Some(i) = s.after.iter().position(|id| *id == gone.id) else {
                continue;
            };
            s.after.retain(|id| *id != gone.id);
            if gone.status != StepStatus::Done && s.group_id == gone.group_id {
                let more: Vec<String> = gone
                    .after
                    .iter()
                    .filter(|id| **id != s.id && **id != gone.id && !s.after.contains(id))
                    .cloned()
                    .collect();
                s.after.splice(i..i, more);
            }
            if let Some(t) = at {
                s.updated = t;
            }
        }
    }

    /// Drop the steps deleted on either copy (`deleted_steps`), unless edited since.
    pub(super) fn drop_deleted_steps(&mut self) {
        let dead = |p: &Project| {
            p.steps
                .iter()
                .position(|s| p.deleted_steps.get(&s.id).is_some_and(|t| s.updated <= *t))
        };
        // One at a time: what one passes on may name the next.
        while let Some(i) = dead(self) {
            let gone = self.steps.remove(i);
            self.pass_on_wait(&gone, None);
        }
    }

    /// Bring another copy's groups into ours: the most recent edit of each, and the new
    /// ones. `received`: from another person, so cleaned like their steps.
    pub fn merge_groups(&mut self, theirs: &[TaskGroup], received: bool) {
        for t in theirs {
            let mut t = t.clone();
            if received {
                t.title = crate::richtext::step_title(&t.title, RECEIVED_STEP_MAX);
                t.debate = t.debate.filter(|id| valid_id(id));
                t.ai_returns.truncate(AFTER_MAX);
                t.plan = t.plan.map(GroupPlan::received);
                if !valid_id(&t.id) || t.title.is_empty() {
                    continue;
                }
            }
            match self.groups.iter_mut().find(|g| g.id == t.id) {
                Some(g) if t.updated > g.updated => *g = t,
                Some(_) => {}
                None => self.groups.push(t),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, Workspace};

    /// A group « Design, Développement, Tests, Sécurité », each after the one before it,
    /// added in another order than theirs. Returns the project, the group, and their ids.
    fn relay() -> (Project, String, [String; 4]) {
        let mut pr = Project::default();
        let g = pr.add_group("Répondre aux IA depuis Telegram", None);
        let [tests, design, security, dev] =
            ["Tests", "Design", "Sécurité", "Développement"].map(|t| pr.add_step(t, "moi"));
        assert!(pr.set_step_group(&design, Some(&g), &[]));
        assert!(pr.set_step_group(&dev, Some(&g), std::slice::from_ref(&design)));
        assert!(pr.set_step_group(&tests, Some(&g), std::slice::from_ref(&dev)));
        assert!(pr.set_step_group(&security, Some(&g), std::slice::from_ref(&tests)));
        (pr, g, [design, dev, tests, security])
    }

    fn step<'a>(pr: &'a Project, id: &str) -> &'a Step {
        pr.steps.iter().find(|s| s.id == id).unwrap()
    }

    fn edit<'a>(pr: &'a mut Project, id: &str) -> &'a mut Step {
        pr.steps.iter_mut().find(|s| s.id == id).unwrap()
    }

    fn titles(steps: &[&Step]) -> Vec<String> {
        steps.iter().map(|s| s.title.clone()).collect()
    }

    fn waits(pr: &Project, id: &str) -> Vec<String> {
        titles(&pr.waiting_on(step(pr, id)))
    }

    #[test]
    fn a_workspace_written_before_groups_reads_without_loss_and_without_groups() {
        let text = include_str!("../../tests/fixtures/workspace-reel.json");
        let raw: serde_json::Value = serde_json::from_str(text).unwrap();
        let ws: Workspace = serde_json::from_str(text).unwrap();
        let mut seen = 0;
        for (page, raw) in ws.pages.iter().zip(raw["pages"].as_array().unwrap()) {
            let Some(pr) = &page.project else { continue };
            assert_eq!(
                pr.steps.len(),
                raw["project"]["steps"].as_array().map_or(0, Vec::len)
            );
            assert!(pr.groups.is_empty());
            for s in &pr.steps {
                assert!(s.group_id.is_none() && s.after.is_empty());
                assert!(pr.group_of(s).is_none() && pr.waiting_on(s).is_empty());
                seen += 1;
            }
            // Nothing is written for them either.
            let json = serde_json::to_value(pr).unwrap();
            assert!(json.get("groups").is_none());
            for s in json["steps"].as_array().unwrap() {
                assert!(s.get("group_id").is_none() && s.get("after").is_none());
            }
        }
        assert_eq!(seen, 9);
    }

    #[test]
    fn groups_and_order_survive_a_save() {
        let (mut pr, _, _) = relay();
        pr.add_group("Avec un débat", Some("d1"));
        let mut ws = Workspace::default();
        let mut page = Page::new("P", None);
        page.project = Some(pr.clone());
        ws.pages.push(page);
        let json = serde_json::to_string(&ws).unwrap();
        let back: Workspace = serde_json::from_str(&json).unwrap();
        let got = back.pages.iter().find_map(|p| p.project.as_ref()).unwrap();
        assert_eq!(got.groups, pr.groups);
        assert_eq!(got.groups[1].debate.as_deref(), Some("d1"));
        for (a, b) in got.steps.iter().zip(&pr.steps) {
            assert_eq!(
                (&a.id, &a.group_id, &a.after),
                (&b.id, &b.group_id, &b.after)
            );
        }
    }

    /// A request being debated, with the AI's proposal: Développement, then Tests.
    fn debated() -> (Project, String) {
        let subtask = |title: &str, team: &str, after: &[usize]| Subtask {
            title: title.into(),
            team: Some(team.into()),
            after: after.to_vec(),
            skills: None,
        };
        let plan = GroupPlan {
            text: "Un export PDF\navec les images".into(),
            subtasks: vec![subtask("Export : écrire", "dev", &[]), subtask("Export : essayer", "tests", &[0])],
            skipped: vec![Skipped {
                team: "design".into(),
                reason: "rien à l'écran".into(),
            }],
            decided: "Le faire en deux temps.".into(),
            images: StepImages::of(vec![format!("{:032x}.png", 7)]),
            received: false,
        };
        let mut pr = Project::default();
        let g = pr.add_group("Export", Some("d1"));
        assert_eq!(pr.set_group_plan(&g, Some(plan)), None);
        (pr, g)
    }

    #[test]
    fn a_debated_request_keeps_its_proposal_until_its_sub_tasks_are_added() {
        let (mut pr, g) = debated();
        assert_eq!(pr.debated().count(), 1);
        assert_eq!(pr.progress(), (0, 0));
        let json = serde_json::to_string(&pr).unwrap();
        // Written names are final.
        let names = r#""subtasks":[{"title":"Export : écrire","team":"dev","after":[]}"#;
        assert!(json.contains(names), "{json}");
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back.groups, pr.groups);
        // One sub-task that can't be read: none, since the others count its place.
        let odd = json.replace(r#""after":[0]"#, r#""after":"0""#);
        let odd: Project = serde_json::from_str(&odd).unwrap();
        let plan = odd.groups[0].plan.as_ref().unwrap();
        assert!(plan.subtasks.is_empty() && plan.text.starts_with("Un export PDF"));
        // Another debate, then its sub-tasks: even deleted since, it is no longer debated.
        assert!(pr.set_group_debate(&g, "d2") && !pr.set_group_debate("absent", "d2"));
        assert_eq!(pr.groups[0].debate.as_deref(), Some("d2"));
        assert_eq!(pr.groups[0].plan.as_ref().unwrap().decided, "", "to be decided again");
        // Given up: closed, on the other copies too, until it is opened again.
        assert!(pr.set_group_closed(&g, true) && !pr.set_group_closed(&g, true));
        assert_eq!((pr.debated().count(), pr.dropped().count()), (0, 1));
        pr.groups[0].updated += 10;
        let mut other = back;
        other.merge_groups(&pr.groups, true);
        assert_eq!((other.debated().count(), other.dropped().count()), (0, 1));
        assert!(pr.set_group_closed(&g, false));
        assert_eq!((pr.debated().count(), pr.dropped().count()), (1, 0));
        let id = pr.add_step("Écrire", "moi");
        pr.set_step_group(&id, Some(&g), &[]);
        assert_eq!(pr.debated().count(), 0);
        assert!(pr.set_group_plan(&g, None).is_some());
        pr.remove_step(&id);
        assert_eq!(pr.debated().count(), 0);
    }

    #[test]
    fn a_proposal_from_another_person_is_cleaned_and_marked() {
        let (mut theirs, _) = debated();
        let plan = theirs.groups[0].plan.as_mut().unwrap();
        plan.subtasks[0].title = "a\nb".repeat(RECEIVED_STEP_MAX);
        plan.subtasks[1].team = Some("x\ny".into());
        plan.skipped[0].team = String::new();
        let mut ours = Project::default();
        ours.merge_groups(&theirs.groups, true);
        let got = ours.groups[0].plan.as_ref().unwrap();
        assert!(got.received && got.skipped.is_empty());
        assert!(got.subtasks[0].title.chars().count() <= RECEIVED_STEP_MAX + 1);
        assert!(!got.subtasks[0].title.contains('\n'));
        assert_eq!(got.subtasks[1].team, None);
        assert!(got.text.contains("avec les images"));
        // The person's own copy on disk is taken as it is.
        let mut disk = Project::default();
        disk.merge_groups(&theirs.groups, false);
        assert_eq!(disk.groups, theirs.groups);
    }

    #[test]
    fn values_this_version_cannot_read_leave_the_rest() {
        let pr: Project = serde_json::from_str(
            r#"{"groups": [{"id": "g", "title": "G", "debate": 7, "new": 1}, {"title": "sans id"}, 3],
                "steps": [{"id": "a", "title": "A", "group_id": 5, "after": "b"},
                          {"id": "b", "title": "B", "group_id": "g", "after": ["a", 4]}]}"#,
        )
        .unwrap();
        assert_eq!(pr.groups.len(), 1);
        assert_eq!(pr.groups[0].debate, None);
        assert_eq!(pr.steps.len(), 2);
        assert_eq!((&pr.steps[0].group_id, pr.steps[0].after.len()), (&None, 0));
        assert_eq!(pr.steps[1].after, ["a"]);
    }

    #[test]
    fn subtasks_come_in_order_and_wait_for_each_other() {
        let (mut pr, g, [design, dev, tests, security]) = relay();
        let all = ["Design", "Développement", "Tests", "Sécurité"];
        assert_eq!(titles(&pr.subtasks(&g)), all);
        assert!(waits(&pr, &design).is_empty());
        assert_eq!(waits(&pr, &dev), ["Design"]);
        assert_eq!(waits(&pr, &security), ["Tests"]);
        // The group isn't a step.
        assert_eq!(pr.progress(), (0, 4));
        pr.set_step_status(&design, StepStatus::Done);
        assert!(waits(&pr, &dev).is_empty());
        assert_eq!(waits(&pr, &tests), ["Développement"]);
        assert_eq!(
            titles(&pr.subtasks(&g)),
            all,
            "a finished one keeps its place"
        );
        // Two that wait for the same one.
        assert!(pr.set_step_group(&security, Some(&g), std::slice::from_ref(&dev)));
        assert_eq!(waits(&pr, &security), ["Développement"]);
        assert_eq!(waits(&pr, &tests), ["Développement"]);
    }

    #[test]
    fn an_order_that_cannot_be_followed_is_refused_here_and_ignored_when_read() {
        let (mut pr, g, [design, dev, tests, security]) = relay();
        let other = pr.add_step("Ailleurs", "moi");
        assert!(!pr.set_step_group(&design, Some(&g), std::slice::from_ref(&security)));
        assert!(!pr.set_step_group(&design, Some(&g), std::slice::from_ref(&design)));
        assert!(!pr.set_step_group(&design, Some(&g), std::slice::from_ref(&other)));
        assert!(!pr.set_step_group(&design, Some("inconnu"), &[]));
        assert!(!pr.set_step_group("absente", Some(&g), &[]));
        assert!(step(&pr, &design).after.is_empty());
        // Read from a file: Design and Développement wait for each other, neither is held;
        // Tests still waits for Développement.
        edit(&mut pr, &design).after =
            vec![dev.clone(), design.clone(), "parti".into(), other.clone()];
        assert!(waits(&pr, &design).is_empty() && waits(&pr, &dev).is_empty());
        assert_eq!(waits(&pr, &tests), ["Développement"]);
        assert_eq!(pr.subtasks(&g).len(), 4);
        // An unknown group: an ordinary step, that waits for nothing.
        edit(&mut pr, &tests).group_id = Some("inconnu".into());
        assert!(pr.group_of(step(&pr, &tests)).is_none() && waits(&pr, &tests).is_empty());
        assert_eq!(pr.subtasks(&g).len(), 3);
        assert!(pr.subtasks("inconnu").is_empty());
        assert!(waits(&pr, &security).is_empty());
    }

    #[test]
    fn those_that_waited_for_a_removed_subtask_wait_for_what_it_waited_for() {
        let (mut pr, g, [design, dev, tests, security]) = relay();
        edit(&mut pr, &tests).updated = 1;
        assert!(pr.remove_step(&dev));
        assert_eq!(step(&pr, &tests).after, [design.clone()]);
        assert!(
            step(&pr, &tests).updated > 1,
            "the other copies take the new order"
        );
        assert_eq!(titles(&pr.subtasks(&g)), ["Design", "Tests", "Sécurité"]);
        // A finished one leaves nothing to wait for.
        pr.set_step_status(&tests, StepStatus::Done);
        assert!(pr.remove_step(&tests));
        assert!(step(&pr, &security).after.is_empty());
        // The first one: nothing before it.
        assert!(pr.remove_step(&design));
        assert_eq!(titles(&pr.subtasks(&g)), ["Sécurité"]);
    }

    #[test]
    fn groups_and_order_are_shared_with_the_other_copies() {
        let (ours, g, [design, dev, tests, _]) = relay();
        // New on the other side, as a whole project and as steps of a known one.
        let mut new_here = ours.clone();
        new_here.keep_local(None);
        assert_eq!(new_here.groups, ours.groups);
        assert_eq!(titles(&new_here.subtasks(&g)), titles(&ours.subtasks(&g)));
        let page = |pr: &Project, updated: u64| {
            let mut p = Page::new("P", None);
            p.id = "p".into();
            p.updated = updated;
            p.project = Some(pr.clone());
            p
        };
        // Whichever copy of the page was edited last.
        for at in [1, 3] {
            let mut empty = page(&Project::default(), 2);
            crate::collab::merge_page(&mut empty, &page(&ours, at));
            let got = empty.project.unwrap();
            assert_eq!(got.groups, ours.groups);
            assert_eq!(waits(&got, &dev), ["Design"]);
        }
        // The latest edit of the group and of the order wins.
        let mut theirs = ours.clone();
        theirs.groups[0].title = "Renommé".into();
        theirs.groups[0].updated += 10;
        let s = edit(&mut theirs, &tests);
        s.after = vec![design.clone()];
        s.updated += 10;
        for disk in [false, true] {
            let mut merged = ours.clone();
            if disk {
                merged.merge_disk(Some(&ours), &theirs);
            } else {
                merged.merge_steps(&theirs.steps, &theirs.deleted_steps);
                merged.merge_groups(&theirs.groups, true);
            }
            assert_eq!(merged.groups.len(), 1);
            assert_eq!(merged.groups[0].title, "Renommé");
            assert_eq!(waits(&merged, &tests), ["Design"]);
        }
        // What can't be an id is dropped, a group without a name too.
        let mut bad = ours.clone();
        bad.groups.push(TaskGroup {
            id: "a\nb".into(),
            ..ours.groups[0].clone()
        });
        bad.groups.push(TaskGroup {
            id: "vide".into(),
            title: " ".into(),
            ..ours.groups[0].clone()
        });
        let s = edit(&mut bad, &tests);
        s.group_id = Some("x".repeat(ID_MAX + 1));
        s.after = vec![dev.clone(), dev.clone(), "a\nb".into()];
        bad.keep_local(None);
        assert_eq!(bad.groups.len(), 1);
        assert_eq!(step(&bad, &tests).group_id, None);
        assert_eq!(step(&bad, &tests).after, [dev.clone()]);
    }

    /// The last two sub-tasks finished at the same time, one on each copy: the merge isn't
    /// lost, and both copies agree on which one waits for it.
    #[test]
    fn a_group_finished_on_two_copies_still_waits_for_its_merge() {
        let (mut base, g, [design, dev, tests, security]) = relay();
        assert!(base.set_step_group(&security, Some(&g), std::slice::from_ref(&dev)));
        base.set_step_team(&tests, Some("tests"));
        base.set_step_team(&security, Some("security"));
        base.finish_step(&design);
        base.finish_step(&dev);
        let (mut here, mut there) = (base.clone(), base.clone());
        assert_eq!(here.finish_subtask(&tests), Some(false));
        assert_eq!(there.finish_subtask(&security), Some(false));
        // Finished after the team was set, even when both fall in the same millisecond.
        edit(&mut here, &tests).updated += 1;
        edit(&mut there, &security).updated += 5;
        let (h, t) = (here.clone(), there.clone());
        here.merge_steps(&t.steps, &t.deleted_steps);
        there.merge_disk(None, &h);
        for pr in [&here, &there] {
            let s = step(pr, &security);
            assert!(s.awaiting_merge() && step(pr, &tests).status == StepStatus::Done);
            assert_eq!(s.finished_by.as_deref(), Some("security"));
        }
        assert_eq!(step(&here, &security).updated, step(&there, &security).updated);
        // Merged since: nothing waits again, even with the other copy joined once more.
        here.finish_step(&security);
        // Later than the other copy's date, put forward above.
        edit(&mut here, &security).updated += 10;
        let t = there.clone();
        here.merge_steps(&t.steps, &t.deleted_steps);
        assert_eq!(here.progress(), (4, 4));
        // The last open one deleted elsewhere: nobody finished it.
        let (mut here, mut there) = (base.clone(), base);
        there.finish_step(&tests);
        there.remove_step(&security);
        here.merge_steps(&there.steps, &there.deleted_steps);
        assert!(!here.steps.iter().any(Step::awaiting_merge));
    }

    /// Développement deleted here while Tests, that waits for it, is edited there: Tests
    /// waits for Design on both sides.
    #[test]
    fn a_subtask_removed_on_one_copy_keeps_the_order_on_the_other() {
        let (base, _, [design, dev, tests, _]) = relay();
        let (mut here, mut there) = (base.clone(), base);
        here.remove_step(&dev);
        let s = edit(&mut there, &tests);
        s.title = "Tests renommés".into();
        s.updated = now_ms() + 1000;
        let (h, t) = (here.clone(), there.clone());
        here.merge_steps(&t.steps, &t.deleted_steps);
        there.merge_steps(&h.steps, &h.deleted_steps);
        for pr in [&here, &there] {
            assert_eq!(pr.steps.len(), 3);
            assert_eq!(step(pr, &tests).title, "Tests renommés");
            assert_eq!(step(pr, &tests).after, [design.clone()]);
        }
    }
}
