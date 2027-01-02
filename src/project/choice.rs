//! The mockups of a step of the Design team, and what the person made of them. An AI proposes
//! them (`mockups.rs`): the step then waits for the choice (`Step::awaiting_choice`), which is
//! the person's alone; no AI takes the step nor finishes it meanwhile, and the sub-tasks after
//! it stay held back. The person chooses one, asks for others, or goes on without.

use super::{Project, Step, StepStatus};
use crate::mockups::Sheet;
use crate::model::now_ms;
use crate::richtext::one_line;
use serde::{Deserialize, Serialize};

/// Longest detail to change, or remark on the mockups, in characters.
pub const DETAIL_MAX: usize = 1000;
/// How many times others are asked for before the person is asked what to do.
pub const MAX_ROUNDS: usize = 3;
/// Most remarks taken from another copy, and longest name.
const ASKED_MAX: usize = 50;
const NAME_MAX: usize = 80;

/// The mockups of a step (`Step::mockups`). The pictures and the sheets stay on the computer
/// where the AI worked (`on`), but for the sheet of the one chosen (`Picked::sheet`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StepMockups {
    /// They wait for the person's choice.
    pub waiting: bool,
    /// When the last ones came: names their message in the inbox.
    pub at: u64,
    /// The computer that keeps them (`store::computer_id`).
    pub on: String,
    /// What the person said each time they asked for others (empty: nothing), oldest first.
    #[serde(deserialize_with = "crate::lenient::vec")]
    pub asked: Vec<String>,
    /// The one chosen (None: not yet, or the person went on without).
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub picked: Option<Picked>,
}

/// The mockup chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picked {
    /// The number of its proposal, and its place in it from 0 (`mockups::Track`).
    pub proposal: u32,
    pub place: usize,
    pub name: String,
    /// « Un détail à changer ? » (empty: nothing).
    pub detail: String,
    /// Who chose, by name.
    pub by: String,
    pub at: u64,
    /// Its values, for the teams that follow, on every computer of a shared project: the
    /// picture stays where it was drawn (None: chosen before they were kept here).
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub sheet: Option<Sheet>,
}

fn text(t: &str) -> String {
    let t: String = super::clean_description(t).chars().take(DETAIL_MAX).collect();
    t.trim_end().to_string()
}

impl StepMockups {
    /// As received from another copy: short texts, without control characters.
    pub(super) fn cleaned(&self) -> StepMockups {
        StepMockups {
            waiting: self.waiting,
            at: self.at,
            on: one_line(&self.on, NAME_MAX),
            asked: self.asked.iter().take(ASKED_MAX).map(|a| text(a)).collect(),
            picked: self.picked.as_ref().map(|p| Picked {
                name: one_line(&p.name, NAME_MAX),
                detail: text(&p.detail),
                by: one_line(&p.by, NAME_MAX),
                sheet: p.sheet.as_ref().map(Sheet::received),
                ..p.clone()
            }),
        }
    }
}

impl Step {
    /// Its mockups wait for the person's choice: no AI takes it nor finishes it.
    pub fn awaiting_choice(&self) -> bool {
        self.status != StepStatus::Done && self.mockups.as_ref().is_some_and(|m| m.waiting)
    }

    /// The person asked for other mockups, that no AI has brought yet.
    pub fn wants_others(&self) -> bool {
        let asked = |m: &StepMockups| !m.waiting && m.picked.is_none() && !m.asked.is_empty();
        self.status != StepStatus::Done && self.mockups.as_ref().is_some_and(asked)
    }

    /// The mockup chosen for it.
    pub fn picked(&self) -> Option<&Picked> {
        self.mockups.as_ref()?.picked.as_ref()
    }
}

impl Project {
    fn step_mut(&mut self, id: &str) -> Option<&mut Step> {
        self.steps.iter_mut().find(|s| s.id == id)
    }

    /// The Design sub-tasks of `s`'s group whose mockup is chosen, that `s` has to follow, in
    /// the order of the project. Empty for an ordinary step, and for one of the Design team.
    pub fn mockups_for(&self, s: &Step) -> Vec<&Step> {
        let designs = s.team_id.as_deref() == Some(crate::teams::DESIGN);
        let Some(group) = self.group_of(s).filter(|_| !designs) else {
            return Vec::new();
        };
        let chosen = |x: &&Step| {
            x.id != s.id
                && x.group_id.as_deref() == Some(group.id.as_str())
                && (x.status == StepStatus::Done || x.awaiting_merge())
                && x.picked().is_some()
        };
        self.steps.iter().filter(chosen).collect()
    }

    /// The choice of a mockup for `s` is the person `me`'s: responsible for it, or a manager.
    pub fn may_choose(&self, s: &Step, me: &str) -> bool {
        self.role_of(me).may_merge() || (!me.is_empty() && s.assignee == me)
    }

    /// An AI brought mockups for step `id`, kept on the computer `on`: the step waits for the
    /// person's choice, and its session no longer holds it. False: no such step, or finished.
    pub fn await_choice(&mut self, id: &str, on: &str) -> bool {
        let Some(s) = self.step_mut(id).filter(|s| s.status != StepStatus::Done) else {
            return false;
        };
        let t = now_ms();
        let m = s.mockups.get_or_insert_default();
        m.waiting = true;
        // Given again at once: still another message than the one before.
        m.at = t.max(m.at + 1);
        m.on = on.to_string();
        m.picked = None;
        s.status = StepStatus::Todo;
        s.done_by = s.finisher();
        s.held_by.clear();
        s.held_at = 0;
        s.blocked.clear();
        s.updated = t;
        self.last_activity = t;
        true
    }

    /// The person chose `picked` for step `id`, which is finished by its team. False: it
    /// doesn't wait for a choice.
    pub fn choose_mockup(&mut self, id: &str, picked: Picked) -> bool {
        let detail = text(&picked.detail);
        self.end_choice(id, Some(Picked { detail, ..picked }))
    }

    /// The person goes on without a mockup: step `id` is finished by its team. False: it
    /// doesn't wait for a choice.
    pub fn go_without_mockup(&mut self, id: &str) -> bool {
        self.end_choice(id, None)
    }

    fn end_choice(&mut self, id: &str, picked: Option<Picked>) -> bool {
        let Some(s) = self.step_mut(id).filter(|s| s.awaiting_choice()) else {
            return false;
        };
        let m = s.mockups.get_or_insert_default();
        m.waiting = false;
        m.picked = picked;
        s.updated = now_ms();
        self.finish_step(id);
        true
    }

    /// The choice made for step `id` can still be undone: none of the sub-tasks after it was
    /// started, and its group isn't merged.
    pub fn can_undo_choice(&self, id: &str) -> bool {
        let Some(s) = self.steps.iter().find(|s| s.id == id) else {
            return false;
        };
        let finished = s.status == StepStatus::Done || s.awaiting_merge();
        // Merged with its group: it keeps the team « Fusion ».
        let merged = s.status == StepStatus::Done
            && s.team_id.as_deref() == Some(crate::teams::MERGE);
        // Those just after it: the others only start once these have finished.
        let started = |x: &Step| {
            (x.status != StepStatus::Todo || x.awaiting_merge())
                && self.prerequisites(x).iter().any(|p| p.id == s.id)
        };
        finished && !merged && s.picked().is_some() && !self.steps.iter().any(started)
    }

    /// « Annuler » on that choice: step `id` waits for it again. False: too late.
    pub fn undo_choice(&mut self, id: &str) -> bool {
        if !self.can_undo_choice(id) {
            return false;
        }
        let Some(s) = self.step_mut(id) else {
            return false;
        };
        if s.awaiting_merge() {
            s.team_id = s.finished_by.take();
        }
        s.status = StepStatus::Todo;
        s.done_at = 0;
        if let Some(m) = &mut s.mockups {
            m.waiting = true;
            m.picked = None;
        }
        s.updated = now_ms();
        self.last_activity = s.updated;
        true
    }

    /// The person wants other mockups for step `id`, with `why`: it is to do again. False: it
    /// doesn't wait for a choice.
    pub fn ask_other_mockups(&mut self, id: &str, why: &str) -> bool {
        let Some(s) = self.step_mut(id).filter(|s| s.awaiting_choice()) else {
            return false;
        };
        let m = s.mockups.get_or_insert_default();
        m.waiting = false;
        m.asked.push(text(why));
        s.updated = now_ms();
        self.last_activity = s.updated;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::StepIssue;

    /// A group « Export »: « Dessiner » (Design), then « Coder » (Development).
    fn project() -> (Project, String, String) {
        let mut pr = Project::default();
        let group = pr.add_group("Export", None);
        let design = pr.add_step("Dessiner", "moi");
        let dev = pr.add_step("Coder", "moi");
        pr.set_step_team(&design, Some(crate::teams::DESIGN));
        pr.set_step_team(&dev, Some("dev"));
        assert!(pr.set_step_group(&design, Some(&group), &[]));
        assert!(pr.set_step_group(&dev, Some(&group), std::slice::from_ref(&design)));
        (pr, design, dev)
    }

    fn step<'a>(pr: &'a Project, id: &str) -> &'a Step {
        pr.steps.iter().find(|s| s.id == id).unwrap()
    }

    fn picked() -> Picked {
        Picked { proposal: 1, place: 2, name: "Dense".into(), detail: " Bouton plus grand ".into(), ..Default::default() }
    }

    #[test]
    fn the_next_sub_task_waits_for_the_choice() {
        let (mut pr, design, dev) = project();
        let me = "ici#claude-code";
        pr.claim_step(&design, me).unwrap();
        assert!(pr.await_choice(&design, "ici"));
        let s = step(&pr, &design);
        assert!(s.awaiting_choice() && s.status == StepStatus::Todo && s.held_by.is_empty());
        assert_eq!(pr.waiting_on(step(&pr, &dev)).len(), 1);
        // No AI takes it, finishes it nor blocks it.
        assert!(pr.claim_step(&design, me).is_err() && !pr.start_step(&design, me));
        assert!(pr.next_step_for(me, now_ms()).is_none() && pr.next_step().is_none());
        assert!(pr.launch_plan("ici", "", now_ms()).is_empty());
        assert_eq!(crate::teams::finish(&mut pr, &design), Some(crate::teams::Handoff::Choice));
        assert!(!pr.end_step(&design, me, &StepIssue::Finished));
        assert!(!pr.end_step(&design, me, &StepIssue::Blocked("x".into())));
        assert!(step(&pr, &design).awaiting_choice() && step(&pr, &design).blocked.is_empty());

        assert!(pr.choose_mockup(&design, picked()));
        let s = step(&pr, &design);
        assert_eq!(s.status, StepStatus::Done);
        assert_eq!(s.picked().unwrap().detail, "Bouton plus grand");
        assert!(pr.waiting_on(step(&pr, &dev)).is_empty());
        assert!(!pr.choose_mockup(&design, picked()), "chosen once");
    }

    #[test]
    fn the_choice_is_undone_until_the_next_team_starts() {
        let (mut pr, design, dev) = project();
        assert!(!pr.can_undo_choice(&design));
        pr.await_choice(&design, "ici");
        pr.choose_mockup(&design, picked());
        assert!(pr.undo_choice(&design));
        assert!(step(&pr, &design).awaiting_choice() && step(&pr, &design).picked().is_none());
        assert_eq!(pr.waiting_on(step(&pr, &dev)).len(), 1);
        pr.choose_mockup(&design, picked());
        pr.claim_step(&dev, "ici#codex").unwrap();
        assert!(!pr.can_undo_choice(&design) && !pr.undo_choice(&design));
        pr.finish_step(&dev);
        assert!(!pr.undo_choice(&design), "nor once it has finished");
    }

    #[test]
    fn the_teams_of_the_group_follow_the_mockup_once_it_is_chosen() {
        let (mut pr, design, dev) = project();
        let alone = pr.add_step("Autre chose", "moi");
        let follows = |pr: &Project, id: &str| pr.mockups_for(step(pr, id)).len();
        pr.await_choice(&design, "ici");
        assert_eq!(follows(&pr, &dev), 0, "not chosen yet");
        pr.choose_mockup(&design, picked());
        assert_eq!((follows(&pr, &dev), follows(&pr, &alone), follows(&pr, &design)), (1, 0, 0));
        pr.undo_choice(&design);
        assert_eq!(follows(&pr, &dev), 0);
        pr.go_without_mockup(&design);
        assert_eq!(follows(&pr, &dev), 0, "gone on without");
    }

    #[test]
    fn a_design_alone_in_its_group_waits_for_the_merge_and_can_be_undone() {
        let (mut pr, design, dev) = project();
        pr.remove_step(&dev);
        pr.await_choice(&design, "ici");
        pr.choose_mockup(&design, picked());
        assert!(step(&pr, &design).awaiting_merge());
        assert!(pr.undo_choice(&design));
        let s = step(&pr, &design);
        assert!(s.awaiting_choice() && !s.awaiting_merge());
        assert_eq!(s.team_id.as_deref(), Some(crate::teams::DESIGN));
        pr.choose_mockup(&design, picked());
        pr.finish_step(&design);
        assert_eq!(step(&pr, &design).status, StepStatus::Done);
        assert!(!pr.can_undo_choice(&design), "merged");
    }

    #[test]
    fn others_are_asked_for_with_why_and_the_step_is_to_do_again() {
        let (mut pr, design, dev) = project();
        assert!(!pr.ask_other_mockups(&design, "x"), "nothing proposed yet");
        pr.await_choice(&design, "ici");
        let first = step(&pr, &design).mockups.clone().unwrap().at;
        assert!(pr.ask_other_mockups(&design, "Moins de couleurs"));
        let s = step(&pr, &design);
        assert!(!s.awaiting_choice() && s.wants_others());
        assert_eq!(pr.next_step().unwrap().id, design);
        assert_eq!(pr.waiting_on(step(&pr, &dev)).len(), 1);
        pr.await_choice(&design, "ici");
        let s = step(&pr, &design);
        assert!(s.awaiting_choice() && !s.wants_others());
        let m = s.mockups.as_ref().unwrap();
        assert_eq!(m.asked, ["Moins de couleurs"]);
        assert!(m.at > first);
        assert!(pr.go_without_mockup(&design));
        let s = step(&pr, &design);
        assert!(s.status == StepStatus::Done && s.picked().is_none());
        assert!(!pr.can_undo_choice(&design), "nothing was chosen");
    }

    #[test]
    fn the_choice_is_the_responsible_person_s_or_a_manager_s() {
        use crate::project::ProjectMember;
        use crate::team::Role;
        let (mut pr, design, _) = project();
        assert!(pr.may_choose(step(&pr, &design), ""), "alone");
        let member = |id: &str, role| ProjectMember { id: id.into(), name: id.into(), role, ai: String::new() };
        pr.members = vec![member("ana", Role::Admin), member("bo", Role::Member), member("cy", Role::Member)];
        pr.set_step_assignee(&design, "bo");
        let may = |who: &str| pr.may_choose(step(&pr, &design), who);
        assert!(may("ana") && may("bo") && !may("cy") && !may(""));
    }

    #[test]
    fn another_copy_learns_the_choice_with_short_texts() {
        let (mut pr, design, _) = project();
        let mut theirs = pr.clone();
        theirs.await_choice(&design, "là-bas");
        let long = "x".repeat(DETAIL_MAX + 9);
        theirs.choose_mockup(&design, Picked { name: "A\nB".into(), ..picked() });
        let s = theirs.steps.iter_mut().find(|s| s.id == design).unwrap();
        s.updated += 10;
        let mut sheet = crate::mockups::tests::mockup("", true).sheet;
        sheet.colors = vec!["#0F1115\nfond".into(), "\n".into()];
        sheet.texts = vec!["x".repeat(5000); 500];
        let p = s.mockups.as_mut().unwrap().picked.as_mut().unwrap();
        (p.detail, p.sheet) = (long, Some(sheet));
        assert!(pr.merge_steps(&theirs.steps, &Default::default()));
        let p = step(&pr, &design).picked().unwrap();
        assert!(!p.name.contains('\n'));
        assert_eq!(p.detail.chars().count(), DETAIL_MAX);
        let sheet = p.sheet.as_ref().unwrap();
        assert_eq!(sheet.colors, ["#0F1115 fond"]);
        assert!(sheet.texts.len() < 100 && sheet.texts[0].len() < 500);
        // A file without the field, or with another shape, reads as none.
        let mut v = serde_json::to_value(step(&pr, &design)).unwrap();
        v["mockups"] = serde_json::json!(3);
        assert!(serde_json::from_value::<Step>(v.clone()).unwrap().mockups.is_none());
        v.as_object_mut().unwrap().remove("mockups");
        assert!(serde_json::from_value::<Step>(v).unwrap().mockups.is_none());
    }
}
