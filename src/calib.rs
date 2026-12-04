//! Calibration: what became of each step an AI worked on in an autonomous session, with the
//! AI, the model and how hard the step looked beforehand. Kept on this computer only
//! (`Workspace::step_results`), like the sessions: the AIs and models plugged in differ per
//! computer. These records are what the success rates per AI, model and difficulty are
//! computed from.

use serde::{Deserialize, Serialize};

use crate::auto::Agent;
use crate::catalog::Tier;
use crate::project::{Step, StepIssue, StepStatus};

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
/// session started again), and only the `KEPT` latest stay.
pub fn record(log: &mut Vec<StepResult>, new: Vec<StepResult>) {
    for r in new {
        log.retain(|x| !(x.run == r.run && x.step == r.step));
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
}
