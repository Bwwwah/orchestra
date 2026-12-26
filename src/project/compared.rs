//! What the Tests team found when it compared the screen made with the mockup chosen in its
//! group (`compare.rs`): kept with its sub-task (`Step::compared`), and shown before the merge.
//! A work sent back is compared again from nothing (`Project::return_subtask`).

use super::{Picked, Project, Step};
use crate::richtext::one_line;
use serde::{Deserialize, Serialize};

/// The most differences kept, and the longest one, in characters.
pub const GAPS_MAX: usize = 30;
pub const GAP_MAX: usize = 300;
/// The most mockups compared at one sub-task, taken from another copy.
const COMPARED_MAX: usize = 20;

/// The screen made, compared with one mockup. Its pictures stay on the computer where they were
/// taken (`on`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Comparison {
    /// The Design step whose chosen mockup it is.
    pub design: String,
    /// When: names the folder of its pictures.
    pub at: u64,
    pub on: String,
    /// The widths a picture was taken at: on a computer, and narrow.
    pub wide: bool,
    pub narrow: bool,
    /// Why one of them has no picture (empty: both do).
    pub missing: String,
    #[serde(deserialize_with = "crate::lenient::vec")]
    pub gaps: Vec<Gap>,
}

/// A difference between the screen and the mockup.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gap {
    pub what: String,
    /// To fix: the work goes back. Else accepted as it is.
    pub fix: bool,
}

/// What a comparison comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nobody compared, or no picture of the screen could be taken.
    Unseen,
    /// This many differences to fix.
    ToFix(usize),
    /// One of the two widths wasn't seen; this many differences accepted on the other.
    Partly(usize),
    /// Both seen, with this many differences accepted.
    Seen(usize),
}

impl Comparison {
    pub fn verdict(&self) -> Verdict {
        let fix = self.gaps.iter().filter(|g| g.fix).count();
        let accepted = self.gaps.len() - fix;
        match (self.wide, self.narrow) {
            _ if fix > 0 => Verdict::ToFix(fix),
            (false, false) => Verdict::Unseen,
            (true, true) => Verdict::Seen(accepted),
            _ => Verdict::Partly(accepted),
        }
    }

    /// As received from another copy: short texts, on one line.
    fn cleaned(&self) -> Comparison {
        let gap = |g: &Gap| Gap { what: one_line(&g.what, GAP_MAX), fix: g.fix };
        Comparison {
            design: one_line(&self.design, 80),
            on: one_line(&self.on, 80),
            missing: one_line(&self.missing, GAP_MAX),
            gaps: self.gaps.iter().take(GAPS_MAX).map(gap).collect(),
            ..*self
        }
    }
}

pub(super) fn cleaned(list: &[Comparison]) -> Vec<Comparison> {
    list.iter().take(COMPARED_MAX).map(Comparison::cleaned).collect()
}

/// A mockup chosen in a group, and the last comparison of the screen with it.
#[derive(Clone, Copy, Debug)]
pub struct Checked<'a> {
    pub design: &'a Step,
    pub picked: &'a Picked,
    /// The sub-task that compared, and what it found. None: nobody did.
    pub found: Option<(&'a Step, &'a Comparison)>,
}

impl Checked<'_> {
    pub fn verdict(&self) -> Verdict {
        self.found.map_or(Verdict::Unseen, |(_, c)| c.verdict())
    }
}

impl Project {
    /// The mockups that `s` follows, each with the last comparison made in its group.
    pub fn checked_for<'a>(&'a self, s: &Step) -> Vec<Checked<'a>> {
        let mine = |x: &&Step| x.group_id.is_some() && x.group_id == s.group_id;
        let last = |design: &str| {
            let all = self.steps.iter().filter(mine);
            all.flat_map(|x| x.compared.iter().map(move |c| (x, c)))
                .filter(|(_, c)| c.design == design)
                .max_by_key(|(_, c)| c.at)
        };
        let followed = self.mockups_for(s).into_iter();
        followed
            .filter_map(|design| {
                let picked = design.picked()?;
                Some(Checked { design, picked, found: last(&design.id) })
            })
            .collect()
    }

    /// The mockups that sub-task `s` of the Tests team compares the screen with. Empty for
    /// another team.
    pub fn to_compare(&self, s: &Step) -> Vec<&Step> {
        if s.team_id.as_deref() != Some(crate::teams::TESTS) {
            return Vec::new();
        }
        self.mockups_for(s)
    }

    /// Keeps `c` for sub-task `id`, in place of what it had found for the same mockup.
    pub fn keep_comparison(&mut self, id: &str, c: Comparison) {
        let Some(s) = self.steps.iter_mut().find(|s| s.id == id) else {
            return;
        };
        s.compared.retain(|old| old.design != c.design);
        s.compared.push(c);
        s.updated = crate::model::now_ms().max(s.updated + 1);
        self.touch();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::project::StepStatus;

    /// A group « Export »: its mockup chosen, its Development done, its Tests to do. The ids of
    /// the three.
    pub fn project() -> (Project, [String; 3]) {
        let mut pr = Project::default();
        let group = pr.add_group("Export", None);
        let ids = [("Dessiner", "design"), ("Coder", "dev"), ("Tester", "tests")].map(|(t, team)| {
            let id = pr.add_step(t, "moi");
            pr.set_step_team(&id, Some(team));
            id
        });
        assert!(pr.set_step_group(&ids[0], Some(&group), &[]));
        for i in [1, 2] {
            assert!(pr.set_step_group(&ids[i], Some(&group), &ids[i - 1..i]));
        }
        pr.await_choice(&ids[0], "ici");
        let picked = Picked { proposal: 1, name: "Dense".into(), ..Default::default() };
        assert!(pr.choose_mockup(&ids[0], picked));
        pr.finish_step(&ids[1]);
        (pr, ids)
    }

    pub fn found(design: &str, gaps: &[(&str, bool)]) -> Comparison {
        let gap = |(what, fix): &(&str, bool)| Gap { what: what.to_string(), fix: *fix };
        Comparison {
            design: design.into(),
            at: 5,
            on: "ici".into(),
            wide: true,
            narrow: true,
            missing: String::new(),
            gaps: gaps.iter().map(gap).collect(),
        }
    }

    fn step<'a>(pr: &'a Project, id: &str) -> &'a Step {
        pr.steps.iter().find(|s| s.id == id).unwrap()
    }

    #[test]
    fn a_screen_nobody_saw_is_never_said_to_match() {
        let c = found("d", &[]);
        assert_eq!(c.verdict(), Verdict::Seen(0));
        assert_eq!(Comparison { narrow: false, ..c.clone() }.verdict(), Verdict::Partly(0));
        let unseen = Comparison { wide: false, narrow: false, ..c };
        assert_eq!(unseen.verdict(), Verdict::Unseen);
        assert_eq!(found("d", &[("a", false), ("b", true)]).verdict(), Verdict::ToFix(1));
        assert_eq!(found("d", &[("a", false)]).verdict(), Verdict::Seen(1));
    }

    #[test]
    fn only_the_tests_of_the_group_compare_and_the_last_comparison_counts() {
        let (mut pr, [design, dev, tests]) = project();
        assert_eq!(pr.to_compare(step(&pr, &tests)).len(), 1);
        assert!(pr.to_compare(step(&pr, &dev)).is_empty());
        assert_eq!(pr.checked_for(step(&pr, &tests))[0].verdict(), Verdict::Unseen);
        pr.keep_comparison(&tests, found(&design, &[("Bouton gris", true)]));
        pr.keep_comparison(&tests, found(&design, &[("Bouton gris", false)]));
        assert_eq!(step(&pr, &tests).compared.len(), 1);
        // Seen from any sub-task that follows the mockup, the merge's among them.
        for id in [&dev, &tests] {
            assert_eq!(pr.checked_for(step(&pr, id))[0].verdict(), Verdict::Seen(1));
        }
        assert!(pr.checked_for(step(&pr, &design)).is_empty());
    }

    #[test]
    fn a_work_sent_back_is_compared_again() {
        let (mut pr, [design, dev, tests]) = project();
        pr.keep_comparison(&tests, found(&design, &[("Bouton gris", true)]));
        let teams = crate::teams::defaults();
        crate::teams::send_back(&mut pr, &tests, &teams, "Bouton gris", "Ana").unwrap();
        assert_eq!(step(&pr, &dev).status, StepStatus::Todo);
        assert!(step(&pr, &tests).compared.is_empty());
        assert!(step(&pr, &design).picked().is_some(), "the mockup stays chosen");
    }

    #[test]
    fn another_copy_learns_the_comparison_with_short_texts() {
        let (mut pr, [design, _, tests]) = project();
        let mut theirs = pr.clone();
        let long = "x".repeat(GAP_MAX + 9);
        theirs.keep_comparison(&tests, found(&design, &[("a\nb", false), (&long, false)]));
        assert!(pr.merge_steps(&theirs.steps, &Default::default()));
        let gaps = &step(&pr, &tests).compared[0].gaps;
        assert!(!gaps[0].what.contains('\n') && gaps[1].what.chars().count() <= GAP_MAX);
        // New here: cleaned too.
        let mut empty = Project { groups: pr.groups.clone(), ..Default::default() };
        assert!(empty.merge_steps(&theirs.steps, &Default::default()));
        assert!(!step(&empty, &tests).compared[0].gaps[0].what.contains('\n'));
        // A file without the field, or with another shape, reads as none.
        let mut v = serde_json::to_value(step(&pr, &tests)).unwrap();
        v["compared"] = serde_json::json!(3);
        assert!(serde_json::from_value::<Step>(v.clone()).unwrap().compared.is_empty());
        v.as_object_mut().unwrap().remove("compared");
        assert!(serde_json::from_value::<Step>(v).unwrap().compared.is_empty());
    }
}
