//! Calibration: what became of each step an AI worked on in an autonomous session, with the
//! AI, the model and how hard the step looked beforehand, whether its first tests passed, how
//! many times it was given back after failed ones, the review of the session, and the time,
//! tokens, subscription share and dollars it took. Kept on this computer only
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
    /// The session's time spent on the step (ms), pauses waiting for the person left out.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub ms: u64,
    /// The tokens the AI used on it.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub tokens: u64,
    /// What it took of the subscription's 5-hour window, in percentage points. None: the
    /// session was never measured (an AI whose use Orchestra can't read, or run on an API key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct: Option<f32>,
    /// What it cost in micro-dollars, for an AI run with an API key.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub cost_micro: u64,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_u64(n: &u64) -> bool {
    *n == 0
}

/// What a session had used at one moment, counted from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spent {
    /// Time at work (ms), pauses waiting for the person left out.
    pub ms: u64,
    pub tokens: u64,
    /// Its share of the 5-hour window (percentage points).
    pub pct: f32,
    pub cost_micro: u64,
}

impl Spent {
    fn since(self, before: Spent) -> Spent {
        Spent {
            ms: self.ms.saturating_sub(before.ms),
            tokens: self.tokens.saturating_sub(before.tokens),
            pct: (self.pct - before.pct).max(0.0),
            cost_micro: self.cost_micro.saturating_sub(before.cost_micro),
        }
    }

    fn add(&mut self, o: Spent) {
        self.ms += o.ms;
        self.tokens += o.tokens;
        self.pct += o.pct;
        self.cost_micro += o.cost_micro;
    }

    /// One `n`th of it.
    fn share(self, n: usize) -> Spent {
        let n = n.max(1) as u64;
        Spent {
            ms: self.ms / n,
            tokens: self.tokens / n,
            pct: self.pct / n as f32,
            cost_micro: self.cost_micro / n,
        }
    }
}

/// What each step took of its session, read at each turn's end: what was used since the last
/// reading goes to the steps worked on in between, shared evenly (the rule is one step per
/// turn). A turn on no step (the closing summary) goes to none.
#[derive(Clone, Debug, Default)]
pub struct UseLog {
    last: Spent,
    /// The steps done at the last reading.
    done: Vec<String>,
    per_step: HashMap<String, Spent>,
}

impl UseLog {
    /// A session starts, with these steps already done.
    pub fn new(done: Vec<String>) -> Self {
        UseLog {
            done,
            ..Default::default()
        }
    }

    /// The session's totals are now `now`; `held`, the steps it holds « doing »; `done`, the
    /// project's steps done. The steps worked on since the last reading: those held, and
    /// those done since.
    pub fn note(&mut self, now: Spent, held: &[String], done: &[String]) {
        let mut steps: Vec<&String> = held.iter().collect();
        for id in done {
            if !self.done.contains(id) && !steps.contains(&id) {
                steps.push(id);
            }
        }
        let part = now.since(self.last).share(steps.len());
        for id in steps {
            self.per_step.entry(id.clone()).or_default().add(part);
        }
        self.last = now;
        self.done = done.to_vec();
    }

    /// What step `id` took. Its share of the window follows its share of the session's
    /// tokens when they are known: the window's readings come late, and would otherwise
    /// count part of a step to the next.
    pub fn of(&self, id: &str) -> Spent {
        let mut s = self.per_step.get(id).copied().unwrap_or_default();
        if self.last.tokens > 0 && self.last.pct > 0.0 {
            s.pct = self.last.pct * s.tokens as f32 / self.last.tokens as f32;
        }
        s
    }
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
/// session started again), keeping how its first checks went and adding up the reprises,
/// time, tokens, window share and cost of both; only the `KEPT` latest stay.
pub fn record(log: &mut Vec<StepResult>, new: Vec<StepResult>) {
    for mut r in new {
        if let Some(old) = log.iter().position(|x| x.run == r.run && x.step == r.step) {
            let old = log.remove(old);
            r.tests_first = old.tests_first.or(r.tests_first);
            r.retries += old.retries;
            r.review = r.review.or(old.review);
            r.ms += old.ms;
            r.tokens += old.tokens;
            r.pct = match (old.pct, r.pct) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
            r.cost_micro += old.cost_micro;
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
            ms: 0,
            tokens: 0,
            pct: None,
            cost_micro: 0,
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
            ms: 0,
            tokens: 0,
            pct: None,
            cost_micro: 0,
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

    fn spent(ms: u64, tokens: u64, pct: f32, cost_micro: u64) -> Spent {
        Spent {
            ms,
            tokens,
            pct,
            cost_micro,
        }
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn each_turn_s_use_goes_to_the_steps_worked_on_during_it() {
        // « old » was done before the session.
        let mut u = UseLog::new(ids(&["old"]));
        // Turn 1: a is done.
        u.note(spent(60_000, 1000, 0.0, 100), &[], &ids(&["old", "a"]));
        // Turn 2: b and c held together.
        u.note(
            spent(100_000, 3000, 0.0, 300),
            &ids(&["b", "c"]),
            &ids(&["old", "a"]),
        );
        // Turn 3: b done during it, c still held: they share it too.
        u.note(
            spent(130_000, 4000, 0.0, 400),
            &ids(&["c"]),
            &ids(&["old", "a", "b"]),
        );
        // Turn 4: c alone.
        u.note(
            spent(140_000, 4400, 0.0, 440),
            &ids(&["c"]),
            &ids(&["old", "a", "b"]),
        );
        // The summary: on no step.
        u.note(
            spent(150_000, 5000, 0.0, 500),
            &[],
            &ids(&["old", "a", "b"]),
        );
        assert_eq!(u.of("a"), spent(60_000, 1000, 0.0, 100));
        assert_eq!(u.of("b"), spent(35_000, 1500, 0.0, 150));
        assert_eq!(u.of("c"), spent(45_000, 1900, 0.0, 190));
        assert_eq!(u.of("old"), Spent::default());
        assert_eq!(u.of("never"), Spent::default());
    }

    #[test]
    fn the_window_share_follows_the_tokens() {
        let mut u = UseLog::new(vec![]);
        // The window's reading came late: none of a's share was known at its end.
        u.note(spent(10_000, 1000, 0.0, 0), &[], &ids(&["a"]));
        u.note(spent(20_000, 4000, 8.0, 0), &[], &ids(&["a", "b"]));
        assert_eq!(u.of("a").pct, 2.0);
        assert_eq!(u.of("b").pct, 6.0);
        // No token known: the readings' own rise.
        let mut u = UseLog::new(vec![]);
        u.note(spent(10_000, 0, 3.0, 0), &[], &ids(&["a"]));
        assert_eq!(u.of("a").pct, 3.0);
    }

    #[test]
    fn a_session_started_again_adds_up_its_use() {
        let mut log = vec![];
        let first = StepResult {
            outcome: Outcome::Interrupted,
            ms: 60_000,
            tokens: 1000,
            pct: Some(2.0),
            cost_micro: 0,
            ..result("s1", "a")
        };
        record(&mut log, vec![first]);
        let again = StepResult {
            ms: 30_000,
            tokens: 500,
            pct: Some(1.5),
            ..result("s1", "a")
        };
        record(&mut log, vec![again]);
        let r = &log[0];
        assert_eq!((r.ms, r.tokens, r.pct), (90_000, 1500, Some(3.5)));
        let json = serde_json::to_string(r).unwrap();
        assert!(json.contains("\"ms\":90000") && json.contains("\"pct\":3.5"));
        assert!(!json.contains("cost_micro"));
        assert_eq!(serde_json::from_str::<StepResult>(&json).unwrap(), *r);
    }
}
