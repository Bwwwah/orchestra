//! Calibration: what became of each step an AI worked on in an autonomous session, with the
//! AI, the model and how hard the step looked beforehand, whether its first tests passed, how
//! many times it was given back after failed ones, and the review of the session. Kept on this computer only
//! (`Workspace::step_results`), like the sessions: the AIs and models plugged in differ per
//! computer. These records are what the success rates per AI, model and difficulty are
//! computed from.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::auto::Agent;
use crate::catalog::Tier;
use crate::project::{Step, StepIssue, StepStatus};
use crate::review::Verdict;

/// The most results kept: the oldest go first.
pub const KEPT: usize = 2000;

/// How a step ended for the session that worked on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Marked done during the session.
    Done,
    /// The AI said it can't go on, or the checks after it failed for good.
    Blocked,
    /// The session stopped while the step was under way, with no restart planned.
    Interrupted,
}

/// One step worked on by one session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepResult {
    /// When the session ended (ms since 1970).
    pub at: u64,
    /// The session (`RunRecord::id`), the project's page and the step.
    pub run: String,
    pub project: String,
    pub step: String,
    pub title: String,
    pub agent: Agent,
    /// The model it ran with (`--model`); empty: the AI's own default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// How hard the step looked before the work (`step_tier`).
    pub tier: Tier,
    pub outcome: Outcome,
    /// Whether the first build and tests Orchestra ran after the step passed. None: none ran
    /// (not a code project, nothing to run, an AI in a sandbox, or the session ended first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests_first: Option<bool>,
    /// The reprises: how many times those checks failed, each giving the step back to the AI
    /// with the error (but the last one, when it had had its tries).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub retries: u32,
    /// What another AI said of the session's work before merging it into main. None: no
    /// review (no merge into main yet, no reviewer, or only the author could review it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Verdict>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// How the checks Orchestra ran after each step went during one session, by step id: whether
/// the first passed, and how many failed.
#[derive(Clone, Debug, Default)]
pub struct CheckLog(HashMap<String, (bool, u32)>);

impl CheckLog {
    /// The checks of `steps` ended with `o`. One where nothing ran tells nothing.
    pub fn note<'a>(
        &mut self,
        steps: impl IntoIterator<Item = &'a str>,
        o: &crate::verify::Outcome,
    ) {
        let failed = o.failed.is_some();
        if !failed && o.passed.is_empty() {
            return;
        }
        for id in steps {
            let e = self.0.entry(id.to_string()).or_insert((!failed, 0));
            if failed {
                e.1 += 1;
            }
        }
    }

    /// For step `id`: `StepResult::tests_first` and `StepResult::retries`.
    pub fn of(&self, id: &str) -> (Option<bool>, u32) {
        self.0
            .get(id)
            .map_or((None, 0), |&(first, failed)| (Some(first), failed))
    }
}

/// The work of session `run` was reviewed before its merge into main: its steps' results
/// keep the verdict. A review by the author itself (`own_work`) says nothing of another's
/// eye and is left out. True: a result changed.
pub fn note_review(log: &mut [StepResult], run: &str, verdict: Verdict, own_work: bool) -> bool {
    if own_work {
        return false;
    }
    let mut changed = false;
    for r in log.iter_mut().filter(|r| r.run == run) {
        changed |= r.review != Some(verdict);
        r.review = Some(verdict);
    }
    changed
}

/// How hard a step looks: the maestro's judgement when the step comes from its plan, else
/// Orchestra's own estimate from its words (`catalog::estimate`).
pub fn step_tier(s: &Step) -> Tier {
    s.tier.unwrap_or_else(|| {
        crate::catalog::estimate(&format!("{}\n{}", s.title, s.description)).tier
    })
}

/// What became of the steps of a session that is ending: `before`, (step id, done) at its
/// start; `attempted`, the steps it held « doing » when it ended (before Orchestra released
/// or blocked them); `own`, the step it was sent on alone and how that ended; `resumes`, it
/// starts again by itself later (an unfinished step is then not counted yet). In the
/// project's order.
pub fn session_outcomes(
    steps: &[Step],
    before: &[(String, bool)],
    attempted: &[String],
    own: Option<(&str, &StepIssue)>,
    resumes: bool,
) -> Vec<(String, Outcome)> {
    let mut out = vec![];
    for s in steps {
        let done_before = before.iter().any(|(id, d)| *id == s.id && *d);
        if s.status == StepStatus::Done {
            if !done_before {
                out.push((s.id.clone(), Outcome::Done));
            }
            continue;
        }
        let issue = own.filter(|(id, _)| *id == s.id).map(|(_, i)| i);
        let outcome = match issue {
            Some(StepIssue::Blocked(_)) => Some(Outcome::Blocked),
            Some(StepIssue::Interrupted) => Some(Outcome::Interrupted),
            _ if !attempted.contains(&s.id) => None,
            _ if !s.blocked.is_empty() => Some(Outcome::Blocked),
            _ if resumes => None,
            _ => Some(Outcome::Interrupted),
        };
        if let Some(o) = outcome {
            out.push((s.id.clone(), o));
        }
    }
    out
}

/// Add `new` to `log`: a result of the same session and step replaces the earlier one (a
/// session started again), keeping how its first checks went and adding up the reprises of
/// both; only the `KEPT` latest stay.
pub fn record(log: &mut Vec<StepResult>, new: Vec<StepResult>) {
    for mut r in new {
        if let Some(old) = log.iter().position(|x| x.run == r.run && x.step == r.step) {
            let old = log.remove(old);
            r.tests_first = old.tests_first.or(r.tests_first);
            r.retries += old.retries;
            r.review = r.review.or(old.review);
        }
        log.push(r);
    }
    if log.len() > KEPT {
        let extra = log.len() - KEPT;
        log.drain(..extra);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    fn snapshot(p: &Project) -> Vec<(String, bool)> {
        p.steps
            .iter()
            .map(|s| (s.id.clone(), s.status == StepStatus::Done))
            .collect()
    }

    #[test]
    fn done_blocked_and_interrupted_steps_are_told_apart() {
        let mut p = Project::default();
        let old = p.add_step("Ancienne : déjà faite", "moi");
        p.set_step_status(&old, StepStatus::Done);
        let a = p.add_step("Export : ajouter l'export CSV", "moi");
        let b = p.add_step("Données : migrer le fichier", "moi");
        let c = p.add_step("Interface : afficher la liste", "moi");
        let untouched = p.add_step("Doc : relire le README", "moi");
        let before = snapshot(&p);
        p.set_step_status(&a, StepStatus::Done);
        // b failed its checks: Orchestra put it back to « to do » with why.
        p.steps.iter_mut().find(|s| s.id == b).unwrap().blocked = "tests en échec".into();
        let attempted = vec![b.clone(), c.clone()];
        let got = session_outcomes(&p.steps, &before, &attempted, None, false);
        assert_eq!(
            got,
            [
                (a.clone(), Outcome::Done),
                (b.clone(), Outcome::Blocked),
                (c.clone(), Outcome::Interrupted),
            ]
        );
        assert!(!got.iter().any(|(id, _)| *id == untouched || *id == old));
        // Starting again later: the step under way isn't counted yet.
        let got = session_outcomes(&p.steps, &before, &attempted, None, true);
        assert_eq!(got, [(a, Outcome::Done), (b, Outcome::Blocked)]);
    }

    #[test]
    fn the_step_a_session_was_sent_on_follows_how_it_ended() {
        let mut p = Project::default();
        let a = p.add_step("Export : ajouter l'export CSV", "moi");
        let before = snapshot(&p);
        let blocked = StepIssue::Blocked("il manque la clé".into());
        let got = session_outcomes(&p.steps, &before, &[], Some((&a, &blocked)), false);
        assert_eq!(got, [(a.clone(), Outcome::Blocked)]);
        let got = session_outcomes(
            &p.steps,
            &before,
            &[],
            Some((&a, &StepIssue::Interrupted)),
            false,
        );
        assert_eq!(got, [(a.clone(), Outcome::Interrupted)]);
        // « Finished » but not done (its check is still to pass): nothing yet.
        let got = session_outcomes(
            &p.steps,
            &before,
            &[],
            Some((&a, &StepIssue::Finished)),
            false,
        );
        assert!(got.is_empty());
    }

    #[test]
    fn the_maestro_s_difficulty_wins_over_the_estimate() {
        let mut p = Project::default();
        let a = p.add_step("Doc : corriger une faute dans le README", "moi");
        let s = p.steps.iter_mut().find(|s| s.id == a).unwrap();
        let guess = crate::catalog::estimate(&s.title).tier;
        assert_eq!(step_tier(s), guess);
        let other = if guess == Tier::High {
            Tier::Light
        } else {
            Tier::High
        };
        s.tier = Some(other);
        assert_eq!(step_tier(s), other);
    }

    #[test]
    fn a_session_started_again_replaces_its_result_and_the_log_is_capped() {
        let r = |run: &str, step: &str, outcome| StepResult {
            at: 1,
            run: run.into(),
            project: "p".into(),
            step: step.into(),
            title: "T : t".into(),
            agent: Agent::ClaudeCode,
            model: "claude-sonnet-5-5".into(),
            tier: Tier::Mid,
            outcome,
            tests_first: None,
            retries: 0,
            review: None,
        };
        let mut log = vec![];
        record(&mut log, vec![r("s1", "a", Outcome::Interrupted)]);
        record(
            &mut log,
            vec![r("s1", "a", Outcome::Done), r("s2", "a", Outcome::Done)],
        );
        assert_eq!(
            log,
            [r("s1", "a", Outcome::Done), r("s2", "a", Outcome::Done)]
        );
        let many: Vec<StepResult> = (0..KEPT + 5)
            .map(|i| r(&format!("x{i}"), "a", Outcome::Done))
            .collect();
        record(&mut log, many);
        assert_eq!(log.len(), KEPT);
        assert_eq!(log.last().unwrap().run, format!("x{}", KEPT + 4));
        // It reads back as written.
        let json = serde_json::to_string(&log[0]).unwrap();
        assert_eq!(serde_json::from_str::<StepResult>(&json).unwrap(), log[0]);
    }

    fn outcome(passed: &[&str], failed: Option<&str>) -> crate::verify::Outcome {
        crate::verify::Outcome {
            passed: passed.iter().map(|s| s.to_string()).collect(),
            failed: failed.map(|c| crate::verify::Failure {
                command: c.into(),
                timed_out: false,
                output: String::new(),
            }),
            skipped: vec![],
        }
    }

    #[test]
    fn the_first_check_and_the_reprises_are_counted_per_step() {
        let mut log = CheckLog::default();
        // Nothing ran: nothing known.
        log.note(["a"], &outcome(&[], None));
        assert_eq!(log.of("a"), (None, 0));
        // a and b fail together; b fails again, then passes with c (first try); a fails again.
        log.note(["a", "b"], &outcome(&["cargo build"], Some("cargo test")));
        log.note(["b"], &outcome(&["cargo build"], Some("cargo test")));
        log.note(["b", "c"], &outcome(&["cargo build", "cargo test"], None));
        log.note(["a"], &outcome(&[], Some("cargo build")));
        assert_eq!(log.of("a"), (Some(false), 2));
        assert_eq!(log.of("b"), (Some(false), 2));
        assert_eq!(log.of("c"), (Some(true), 0));
        assert_eq!(log.of("d"), (None, 0));
    }

    fn result(run: &str, step: &str) -> StepResult {
        StepResult {
            at: 1,
            run: run.into(),
            project: "p".into(),
            step: step.into(),
            title: "T : t".into(),
            agent: Agent::ClaudeCode,
            model: String::new(),
            tier: Tier::Mid,
            outcome: Outcome::Done,
            tests_first: None,
            retries: 0,
            review: None,
        }
    }

    #[test]
    fn a_session_started_again_keeps_its_first_check_and_adds_its_reprises() {
        let mut log = vec![];
        let first = StepResult {
            outcome: Outcome::Interrupted,
            tests_first: Some(false),
            retries: 2,
            ..result("s1", "a")
        };
        record(&mut log, vec![first]);
        let again = StepResult {
            tests_first: Some(true),
            retries: 1,
            ..result("s1", "a")
        };
        record(&mut log, vec![again]);
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].outcome, Outcome::Done);
        assert_eq!((log[0].tests_first, log[0].retries), (Some(false), 3));
    }

    #[test]
    fn the_review_goes_to_every_step_of_its_session_but_not_the_author_s_own() {
        let mut log = vec![result("s1", "a"), result("s1", "b"), result("s2", "a")];
        assert!(!note_review(&mut log, "s1", Verdict::Remarks, true));
        assert!(log.iter().all(|r| r.review.is_none()));
        assert!(note_review(&mut log, "s1", Verdict::Blocking, false));
        let got: Vec<Option<Verdict>> = log.iter().map(|r| r.review).collect();
        assert_eq!(
            got,
            [Some(Verdict::Blocking), Some(Verdict::Blocking), None]
        );
        assert!(!note_review(&mut log, "s1", Verdict::Blocking, false));
        // It reads back as written, and older records without these fields still read.
        let json = serde_json::to_string(&log[0]).unwrap();
        assert!(json.contains("\"review\":\"blocking\""));
        assert_eq!(serde_json::from_str::<StepResult>(&json).unwrap(), log[0]);
        let old = serde_json::to_string(&log[2]).unwrap();
        assert!(
            !old.contains("tests_first") && !old.contains("retries") && !old.contains("review")
        );
        assert_eq!(serde_json::from_str::<StepResult>(&old).unwrap(), log[2]);
    }
}
