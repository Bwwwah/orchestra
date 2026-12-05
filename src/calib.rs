//! Calibration: what became of each step an AI worked on in an autonomous session, with the
//! AI, the model and how hard the step looked beforehand, whether its first tests passed, how
//! many times it was given back after failed ones, the review of the session, and the time,
//! tokens, subscription share and dollars it took. Kept on this computer only
//! (`Workspace::step_results`), like the sessions: the AIs and models plugged in differ per
//! computer. These records are what the success rates per AI, model and difficulty are
//! computed from.

pub mod exercises;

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
    /// The model that actually answered, as the AI's session file names it
    /// (`claude-sonnet-5-5`…): its version, which an alias (`sonnet`) or the default model
    /// follows from one release to the next. Empty: unknown (an AI whose files don't say it,
    /// or a result recorded before it was kept).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub served: String,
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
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
/// time, tokens, window share and cost of both (and the model that answered, when only the
/// first knew it); only the `KEPT` latest stay.
pub fn record(log: &mut Vec<StepResult>, new: Vec<StepResult>) {
    for mut r in new {
        if let Some(old) = log.iter().position(|x| x.run == r.run && x.step == r.step) {
            let old = log.remove(old);
            if r.served.is_empty() {
                r.served = old.served;
            }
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

/// How much a result counts in the rates for each version of its model released since:
/// half, then a quarter… A new version may do better or worse; what the old one did still
/// says something, but less than what the new one does.
pub const OLDER_VERSION_WEIGHT: f32 = 0.5;

/// How one AI with one model did on the steps of one difficulty, over the sessions recorded.
#[derive(Clone, Debug, PartialEq)]
pub struct Rate {
    pub agent: Agent,
    /// Empty: the AI's own default model.
    pub model: String,
    pub tier: Tier,
    /// The latest version that answered under this name (`StepResult::served`); empty:
    /// unknown.
    pub version: String,
    /// The results of earlier versions, counted less (`OLDER_VERSION_WEIGHT`).
    pub older: u32,
    /// The steps that came to an end, done or blocked: what the success rate is computed from.
    pub tried: u32,
    /// Among them, the steps done that the review didn't find blocking.
    pub succeeded: u32,
    /// The steps cut off by the end of their session, left out of the rate: the person
    /// stopping it or a spent subscription says nothing of what the AI can do.
    pub interrupted: u32,
    /// The steps whose checks ran, and those whose first checks passed.
    pub checked: u32,
    pub passed_first: u32,
    /// The reprises after failed checks, over all its steps.
    pub retries: u32,
    /// The steps another AI reviewed, and those it found blocking.
    pub reviewed: u32,
    pub rejected: u32,
    /// When the latest of its results was recorded (ms since 1970).
    pub last: u64,
    /// `tried`, `succeeded`, `checked` and `passed_first` with each result weighed by how
    /// recent its version is: what `success` and `first_try` are computed from.
    weighed: [f32; 4],
}

impl Rate {
    fn new(agent: Agent, model: &str, tier: Tier, version: &str) -> Self {
        Rate {
            agent,
            model: model.to_string(),
            tier,
            version: version.to_string(),
            older: 0,
            weighed: [0.0; 4],
            tried: 0,
            succeeded: 0,
            interrupted: 0,
            checked: 0,
            passed_first: 0,
            retries: 0,
            reviewed: 0,
            rejected: 0,
            last: 0,
        }
    }

    /// Its share of steps done and kept (0 to 1), the results of earlier versions of the
    /// model counting less. None: no step came to an end yet.
    #[allow(dead_code)] // read by the calibration table and the maestro's choice, to come
    pub fn success(&self) -> Option<f32> {
        (self.tried > 0).then(|| self.weighed[1] / self.weighed[0])
    }

    /// Its share of steps whose first checks passed (0 to 1), weighed the same way. None:
    /// no check ran.
    #[allow(dead_code)] // read by the calibration table and the maestro's choice, to come
    pub fn first_try(&self) -> Option<f32> {
        (self.checked > 0).then(|| self.weighed[3] / self.weighed[2])
    }

    /// Count `r`, weighing `w` in the rates.
    fn add(&mut self, r: &StepResult, w: f32) {
        if w < 1.0 {
            self.older += 1;
        }
        match r.outcome {
            Outcome::Interrupted => self.interrupted += 1,
            Outcome::Blocked => {
                self.tried += 1;
                self.weighed[0] += w;
            }
            Outcome::Done => {
                self.tried += 1;
                self.weighed[0] += w;
                if r.review != Some(Verdict::Blocking) {
                    self.succeeded += 1;
                    self.weighed[1] += w;
                }
            }
        }
        if let Some(first) = r.tests_first {
            self.checked += 1;
            self.passed_first += first as u32;
            self.weighed[2] += w;
            if first {
                self.weighed[3] += w;
            }
        }
        self.retries += r.retries;
        if let Some(v) = r.review {
            self.reviewed += 1;
            self.rejected += (v == Verdict::Blocking) as u32;
        }
        self.last = self.last.max(r.at);
    }
}

/// The versions that answered for `agent` under `model` in `log` (`StepResult::served`),
/// oldest first, each with when it was first recorded.
fn versions<'a>(log: &'a [StepResult], agent: Agent, model: &str) -> Vec<(&'a str, u64)> {
    let mut out: Vec<(&str, u64)> = vec![];
    for r in log
        .iter()
        .filter(|r| r.agent == agent && r.model == model && !r.served.is_empty())
    {
        match out.iter_mut().find(|(v, _)| *v == r.served) {
            Some(e) => e.1 = e.1.min(r.at),
            None => out.push((&r.served, r.at)),
        }
    }
    out.sort_by_key(|&(_, at)| at);
    out
}

/// How much `r` counts in the rates, given the `versions` of its model: fully for the latest,
/// `OLDER_VERSION_WEIGHT` less for each version that came after its own. A result whose
/// version is unknown is taken for the version that was current when it was recorded (the
/// first one known, when it came before them all).
fn weight(r: &StepResult, versions: &[(&str, u64)]) -> f32 {
    let Some(last) = versions.len().checked_sub(1) else {
        return 1.0;
    };
    let own = if r.served.is_empty() {
        versions
            .iter()
            .rposition(|&(_, at)| at <= r.at)
            .unwrap_or(0)
    } else {
        versions
            .iter()
            .position(|&(v, _)| v == r.served)
            .unwrap_or(last)
    };
    OLDER_VERSION_WEIGHT.powi((last - own) as i32)
}

/// The success rates per AI, model and difficulty, from the steps of the real sessions in
/// `log`, the results of a model's earlier versions counting less (`weight`): in the order of
/// `Agent::ALL`, then by model, then from light to high.
pub fn rates(log: &[StepResult]) -> Vec<Rate> {
    let mut known: Vec<(Agent, &str, Vec<(&str, u64)>)> = vec![];
    let mut out: Vec<Rate> = vec![];
    for r in log {
        let v = match known
            .iter()
            .position(|(a, m, _)| *a == r.agent && *m == r.model)
        {
            Some(v) => v,
            None => {
                known.push((r.agent, &r.model, versions(log, r.agent, &r.model)));
                known.len() - 1
            }
        };
        let versions = &known[v].2;
        let i = match out
            .iter()
            .position(|x| x.agent == r.agent && x.model == r.model && x.tier == r.tier)
        {
            Some(i) => i,
            None => {
                let latest = versions.last().map_or("", |&(v, _)| v);
                out.push(Rate::new(r.agent, &r.model, r.tier, latest));
                out.len() - 1
            }
        };
        out[i].add(r, weight(r, versions));
    }
    let rank = |a: Agent| Agent::ALL.iter().position(|x| *x == a);
    out.sort_by(|a, b| (rank(a.agent), &a.model, a.tier).cmp(&(rank(b.agent), &b.model, b.tier)));
    out
}

/// What is known of how one AI with one model does work of one difficulty: the exercises of
/// its latest calibration and the steps of the real sessions, together (`Track::record`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Record {
    /// Exercises of that difficulty in its latest calibration (current set), and those passed.
    pub exercises: u32,
    pub passed: u32,
    /// Steps of that difficulty in the real sessions that came to an end, and those that
    /// succeeded (`Rate::tried`, `Rate::succeeded`).
    pub steps: u32,
    pub succeeded: u32,
    /// The same, each step weighed by how recent its model's version is: (tried, succeeded).
    weighed: (f32, f32),
}

impl Record {
    /// How many results it rests on.
    pub fn seen(&self) -> u32 {
        self.exercises + self.steps
    }

    /// Its share of exercises passed and steps succeeded together (0 to 1), the steps of
    /// earlier versions counting less. None: nothing measured.
    pub fn success(&self) -> Option<f32> {
        let total = self.exercises as f32 + self.weighed.0;
        (total > 0.0).then(|| (self.passed as f32 + self.weighed.1) / total)
    }
}

/// The measures the maestro chooses from: the latest calibration of each AI and model, and
/// the success rates of the real sessions.
#[derive(Clone, Debug, Default)]
pub struct Track {
    /// The exercises of each AI and model's latest calibration, current set only.
    exercises: Vec<Measure>,
    rates: Vec<Rate>,
}

impl Track {
    pub fn new(calibration: &[Measure], results: &[StepResult]) -> Self {
        let mut latest: Vec<(Agent, &str, &str)> = vec![];
        for m in calibration.iter().rev() {
            if !latest.iter().any(|(a, model, _)| *a == m.agent && *model == m.model) {
                latest.push((m.agent, &m.model, &m.run));
            }
        }
        let exercises = calibration
            .iter()
            .filter(|m| {
                m.version == exercises::VERSION
                    // Cut off by the person or a spent subscription: says nothing.
                    && (m.passed || m.outcome != Outcome::Interrupted)
                    && latest
                        .iter()
                        .any(|(a, model, run)| *a == m.agent && *model == m.model && *run == m.run)
            })
            .cloned()
            .collect();
        Track {
            exercises,
            rates: rates(results),
        }
    }

    /// What is known of `agent` with `model` (empty: its default) on work of `tier`.
    pub fn record(&self, agent: Agent, model: &str, tier: Tier) -> Record {
        let mut r = Record::default();
        for m in self
            .exercises
            .iter()
            .filter(|m| m.agent == agent && m.model == model && m.tier == tier)
        {
            r.exercises += 1;
            r.passed += m.passed as u32;
        }
        if let Some(rate) = self
            .rates
            .iter()
            .find(|x| x.agent == agent && x.model == model && x.tier == tier)
        {
            r.steps = rate.tried;
            r.succeeded = rate.succeeded;
            r.weighed = (rate.weighed[0], rate.weighed[1]);
        }
        r
    }
}

/// One AI with one model to give the exercises to (« Calibrer mes IA »).
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub agent: Agent,
    /// Empty: the AI's own default model (an AI with no list of models here).
    pub model: String,
    /// The model's name as shown (`ModelInfo::label`).
    pub label: String,
}

impl Target {
    /// « Claude Code · Claude Sonnet ».
    pub fn name(&self) -> String {
        let model = if self.label.is_empty() {
            crate::tr!("modèle par défaut", "default model").to_string()
        } else {
            self.label.clone()
        };
        format!("{} · {model}", self.agent.label())
    }
}

/// What to calibrate: each of `agents` (those that can work alone and are plugged in) with
/// each of its `models` that the account's plan includes; an AI with none listed, with its
/// own default model.
pub fn targets(
    agents: &[Agent],
    models: impl Fn(Agent) -> Vec<crate::catalog::ModelInfo>,
) -> Vec<Target> {
    let mut out = vec![];
    for &agent in agents {
        let listed: Vec<Target> = models(agent)
            .into_iter()
            .filter(|m| !m.needs_higher_plan)
            .map(|m| Target {
                agent,
                model: m.id,
                label: m.label,
            })
            .collect();
        if listed.is_empty() {
            out.push(Target {
                agent,
                model: String::new(),
                label: String::new(),
            });
        } else {
            out.extend(listed);
        }
    }
    out
}

/// Where the calibration repositories go: in Orchestra's data folder, away from the projects.
pub fn root() -> std::path::PathBuf {
    crate::store::data_dir().join("calibration")
}

/// The project of folder `folder` is one of the calibration's.
pub fn is_calibration(folder: &str) -> bool {
    let folder = folder.trim();
    !folder.is_empty() && std::path::Path::new(folder).starts_with(root())
}

/// A folder name made of `text`: letters, digits and dashes.
pub fn slug(text: &str) -> String {
    let s: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s
        .split('-')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() { "default".into() } else { s }
}

/// One calibration exercise done by one AI with one model: what Orchestra's own tests said
/// of it, and what it took (`Workspace::calibration`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// When it was checked (ms since 1970).
    pub at: u64,
    /// The session (`RunRecord::id`).
    pub run: String,
    pub agent: Agent,
    /// Empty: the AI's own default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// The model that actually answered (`StepResult::served`); empty: unknown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub served: String,
    /// The exercise (`exercises::Exercise::id`) and the version of the set.
    pub exercise: String,
    pub version: u32,
    pub tier: Tier,
    /// How its step ended for the session: done, blocked or interrupted.
    pub outcome: Outcome,
    /// Orchestra's copy of its tests passed on what the AI left.
    pub passed: bool,
    /// They didn't end in time (`exercises::LIMIT`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub late: bool,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub ms: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct: Option<f32>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub cost_micro: u64,
}

/// What calibrating one AI and model would take, before it starts (`estimate`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estimate {
    /// At API prices, in micro-dollars. 0: unknown (an AI's default model, never measured).
    pub cost_micro: u64,
    /// Its share of the subscription's 5-hour window, in percentage points, as an earlier
    /// calibration measured it. None: never measured.
    pub pct: Option<f32>,
    /// How many exercises' figures come from an earlier calibration of this AI and model; the
    /// others are those of a typical session of their difficulty (`maestro::typical`).
    pub measured: usize,
}

/// What giving all the exercises to `target` would take: for each exercise, what it took
/// this AI and model the last time it did it (same version of the set), else a typical
/// session of its difficulty at the model's API price. The window share, only measured: the
/// average of the exercises measured, for all of them.
pub fn estimate(target: &Target, log: &[Measure]) -> Estimate {
    let mut out = Estimate::default();
    let mut pcts = vec![];
    let mut unknown = false;
    for ex in &exercises::EXERCISES {
        let last = log.iter().rev().find(|m| {
            m.agent == target.agent
                && m.model == target.model
                && m.exercise == ex.id
                && m.version == exercises::VERSION
        });
        if let Some(p) = last.and_then(|m| m.pct) {
            pcts.push(p);
        }
        match last.filter(|m| m.cost_micro > 0) {
            Some(m) => {
                out.cost_micro += m.cost_micro;
                out.measured += 1;
            }
            // The default model's price isn't known here.
            None if target.model.is_empty() => unknown = true,
            None => {
                out.cost_micro +=
                    crate::pricing::cost_micro(&target.model, crate::maestro::typical(ex.tier))
            }
        }
    }
    if unknown {
        out.cost_micro = 0;
    }
    if !pcts.is_empty() {
        let mean = pcts.iter().sum::<f32>() / pcts.len() as f32;
        out.pct = Some(mean * exercises::EXERCISES.len() as f32);
    }
    out
}

/// Add `new` to `log`, keeping only the `KEPT` latest.
pub fn keep(log: &mut Vec<Measure>, new: Vec<Measure>) {
    log.extend(new);
    if log.len() > KEPT {
        let extra = log.len() - KEPT;
        log.drain(..extra);
    }
}

/// What the latest calibration of one AI and model gave: a row of the table in Settings › AI
/// (`table`).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub agent: Agent,
    /// Empty: the AI's own default model.
    pub model: String,
    /// The model that answered (`Measure::served`), when one of its exercises knew it.
    pub served: String,
    /// When its latest exercise was checked (ms since 1970).
    pub at: u64,
    /// The exercises checked, and those whose tests passed.
    pub done: usize,
    pub passed: usize,
    /// What they took together: time at work (ms), tokens, micro-dollars (with an API key).
    pub ms: u64,
    pub tokens: u64,
    pub cost_micro: u64,
    /// Their share of the 5-hour window (percentage points), None when it was never measured.
    pub pct: Option<f32>,
}

impl Row {
    /// Its share of exercises passed (0 to 1).
    pub fn success(&self) -> f32 {
        if self.done == 0 {
            0.0
        } else {
            self.passed as f32 / self.done as f32
        }
    }

    /// The time at work per exercise (ms); 0: not measured.
    pub fn mean_ms(&self) -> u64 {
        self.ms / self.done.max(1) as u64
    }
}

/// One row per AI and model calibrated, from the measures of its latest calibration (the
/// session of its latest measure): in the order of `Agent::ALL`, then by model.
pub fn table(log: &[Measure]) -> Vec<Row> {
    let mut latest: Vec<(Agent, &str, &str)> = vec![];
    for m in log.iter().rev() {
        if !latest
            .iter()
            .any(|(a, model, _)| *a == m.agent && *model == m.model)
        {
            latest.push((m.agent, &m.model, &m.run));
        }
    }
    let mut out: Vec<Row> = latest
        .into_iter()
        .map(|(agent, model, run)| {
            let mut row = Row {
                agent,
                model: model.to_string(),
                served: String::new(),
                at: 0,
                done: 0,
                passed: 0,
                ms: 0,
                tokens: 0,
                cost_micro: 0,
                pct: None,
            };
            for m in log
                .iter()
                .filter(|m| m.run == run && m.agent == agent && m.model == model)
            {
                if !m.served.is_empty() {
                    row.served = m.served.clone();
                }
                row.at = row.at.max(m.at);
                row.done += 1;
                row.passed += m.passed as usize;
                row.ms += m.ms;
                row.tokens += m.tokens;
                row.cost_micro += m.cost_micro;
                if let Some(p) = m.pct {
                    row.pct = Some(row.pct.unwrap_or(0.0) + p);
                }
            }
            row
        })
        .collect();
    let rank = |a: Agent| Agent::ALL.iter().position(|x| *x == a);
    out.sort_by(|a, b| (rank(a.agent), &a.model).cmp(&(rank(b.agent), &b.model)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    #[test]
    fn the_table_sums_up_the_latest_calibration_of_each_ai_and_model() {
        let m = |run: &str, agent, model: &str, at, passed, ms, cost, pct| Measure {
            at,
            run: run.into(),
            agent,
            model: String::from(model),
            served: String::new(),
            exercise: "1-word-count".into(),
            version: exercises::VERSION,
            tier: Tier::Light,
            outcome: Outcome::Done,
            passed,
            late: false,
            ms,
            tokens: 100,
            pct,
            cost_micro: cost,
        };
        let log = vec![
            // An earlier calibration of Claude Code with Sonnet: left out.
            m("old", Agent::ClaudeCode, "sonnet", 1, false, 9, 9, None),
            m("c", Agent::Codex, "", 5, true, 60_000, 0, Some(2.0)),
            m("c", Agent::Codex, "", 6, false, 120_000, 0, Some(1.5)),
            Measure {
                served: "claude-sonnet-5-5".into(),
                ..m(
                    "new",
                    Agent::ClaudeCode,
                    "sonnet",
                    8,
                    true,
                    30_000,
                    200_000,
                    None,
                )
            },
            m(
                "new",
                Agent::ClaudeCode,
                "sonnet",
                7,
                true,
                90_000,
                100_000,
                None,
            ),
        ];
        let got = table(&log);
        let keys: Vec<(Agent, &str)> = got.iter().map(|r| (r.agent, r.model.as_str())).collect();
        assert_eq!(keys, [(Agent::ClaudeCode, "sonnet"), (Agent::Codex, "")]);
        let sonnet = &got[0];
        assert_eq!((sonnet.done, sonnet.passed, sonnet.at), (2, 2, 8));
        assert_eq!(
            (sonnet.ms, sonnet.tokens, sonnet.cost_micro),
            (120_000, 200, 300_000)
        );
        assert_eq!(
            (sonnet.pct, sonnet.served.as_str()),
            (None, "claude-sonnet-5-5")
        );
        assert_eq!((sonnet.success(), sonnet.mean_ms()), (1.0, 60_000));
        let codex = &got[1];
        assert_eq!((codex.done, codex.passed, codex.at), (2, 1, 6));
        assert_eq!((codex.cost_micro, codex.pct), (0, Some(3.5)));
        assert_eq!((codex.success(), codex.mean_ms()), (0.5, 90_000));
        assert!(table(&[]).is_empty());
    }

    #[test]
    fn every_ai_is_calibrated_with_each_model_its_plan_includes() {
        let model = |id: &str, higher: bool| crate::catalog::ModelInfo {
            id: id.into(),
            label: id.to_uppercase(),
            needs_higher_plan: higher,
            tier: Tier::Mid,
            cost_cents: 0,
        };
        let got = targets(
            &[Agent::ClaudeCode, Agent::Vibe, Agent::Codex],
            |a| match a {
                Agent::ClaudeCode => vec![model("opus", false), model("sonnet", false)],
                Agent::Codex => vec![model("gpt-5", true)],
                _ => vec![],
            },
        );
        let keys: Vec<(Agent, &str)> = got.iter().map(|t| (t.agent, t.model.as_str())).collect();
        assert_eq!(
            keys,
            [
                (Agent::ClaudeCode, "opus"),
                (Agent::ClaudeCode, "sonnet"),
                (Agent::Vibe, ""),
                (Agent::Codex, ""),
            ]
        );
        assert_eq!(
            got[1].name(),
            format!("{} · SONNET", Agent::ClaudeCode.label())
        );
        assert!(got[2].name().starts_with(Agent::Vibe.label()));
        assert!(targets(&[], |_| vec![]).is_empty());
    }

    #[test]
    fn calibration_folders_are_told_apart() {
        let dir = root().join("x").join("claude-code-sonnet");
        assert!(is_calibration(&dir.display().to_string()));
        assert!(!is_calibration(""));
        assert!(!is_calibration("/Users/moi/Code/projet"));
        assert_eq!(
            slug("Claude Code · gpt-5.2 Codex"),
            "claude-code-gpt-5-2-codex"
        );
        assert_eq!(slug(""), "default");
    }

    #[test]
    fn measures_read_back_and_are_capped() {
        let m = |i: usize| Measure {
            at: i as u64,
            run: "s".into(),
            agent: Agent::Codex,
            model: String::new(),
            served: String::new(),
            exercise: "1-word-count".into(),
            version: exercises::VERSION,
            tier: Tier::Light,
            outcome: Outcome::Done,
            passed: true,
            late: false,
            ms: 0,
            tokens: 0,
            pct: None,
            cost_micro: 0,
        };
        let json = serde_json::to_string(&m(1)).unwrap();
        assert!(!json.contains("late") && !json.contains("model"));
        assert_eq!(serde_json::from_str::<Measure>(&json).unwrap(), m(1));
        let mut log = vec![];
        keep(&mut log, (0..KEPT + 3).map(m).collect());
        assert_eq!(log.len(), KEPT);
        assert_eq!(log[0].at, 3);
    }

    #[test]
    fn the_cost_before_calibrating_uses_the_last_measures_else_typical_sessions() {
        let sonnet = Target {
            agent: Agent::ClaudeCode,
            model: "claude-sonnet-5-5".into(),
            label: "Sonnet".into(),
        };
        let typical: u64 = exercises::EXERCISES
            .iter()
            .map(|ex| crate::pricing::cost_micro(&sonnet.model, crate::maestro::typical(ex.tier)))
            .sum();
        // Never calibrated: typical sessions at the model's price, no window share.
        let e = estimate(&sonnet, &[]);
        assert_eq!(
            e,
            Estimate {
                cost_micro: typical,
                pct: None,
                measured: 0
            }
        );
        // Measured once for two exercises: their figures replace the typical ones.
        let measure = |ex: &exercises::Exercise, version: u32, cost: u64, pct: f32| Measure {
            at: 1,
            run: "r".into(),
            agent: Agent::ClaudeCode,
            model: sonnet.model.clone(),
            served: String::new(),
            exercise: ex.id.into(),
            version,
            tier: ex.tier,
            outcome: Outcome::Done,
            passed: true,
            late: false,
            ms: 0,
            tokens: 0,
            pct: Some(pct),
            cost_micro: cost,
        };
        let [a, b, ..] = &exercises::EXERCISES;
        let typical_of = |ex: &exercises::Exercise| {
            crate::pricing::cost_micro(&sonnet.model, crate::maestro::typical(ex.tier))
        };
        let log = vec![
            measure(a, exercises::VERSION, 900_000, 9.0),
            measure(a, exercises::VERSION, 100_000, 1.0),
            measure(b, exercises::VERSION, 300_000, 3.0),
            // Another version of the set of exercises doesn't count.
            measure(b, exercises::VERSION + 1, 5, 50.0),
        ];
        let e = estimate(&sonnet, &log);
        assert_eq!(e.measured, 2);
        assert_eq!(
            e.cost_micro,
            typical - typical_of(a) - typical_of(b) + 400_000
        );
        // The latest of each: (1 + 3) / 2, for six exercises.
        assert_eq!(e.pct, Some(12.0));
        // Another model's measures don't count.
        let opus = Target {
            model: "claude-opus-5-5".into(),
            ..sonnet.clone()
        };
        assert_eq!(estimate(&opus, &log).measured, 0);
        // The default model, never measured: its price is unknown.
        let default = Target {
            model: String::new(),
            label: String::new(),
            ..sonnet
        };
        assert_eq!(estimate(&default, &[]).cost_micro, 0);
    }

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
            served: String::new(),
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
            served: String::new(),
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

    #[test]
    fn success_rates_are_counted_per_ai_model_and_difficulty() {
        let r = |agent, model: &str, tier, outcome, at| StepResult {
            agent,
            model: model.into(),
            tier,
            outcome,
            at,
            ..result("s", "a")
        };
        let sonnet = "claude-sonnet-5-5";
        let log = vec![
            // Claude Code, Sonnet, intermediate: 2 done (one rejected by the review), 1 blocked,
            // 1 interrupted.
            StepResult {
                tests_first: Some(true),
                review: Some(Verdict::Remarks),
                ..r(Agent::ClaudeCode, sonnet, Tier::Mid, Outcome::Done, 10)
            },
            StepResult {
                tests_first: Some(false),
                retries: 2,
                review: Some(Verdict::Blocking),
                ..r(Agent::ClaudeCode, sonnet, Tier::Mid, Outcome::Done, 30)
            },
            r(Agent::ClaudeCode, sonnet, Tier::Mid, Outcome::Blocked, 20),
            r(
                Agent::ClaudeCode,
                sonnet,
                Tier::Mid,
                Outcome::Interrupted,
                40,
            ),
            // The same AI and model on a hard step, and on its default model.
            r(Agent::ClaudeCode, sonnet, Tier::High, Outcome::Done, 5),
            r(Agent::ClaudeCode, "", Tier::Mid, Outcome::Done, 6),
            // Codex: only an interrupted step, so no rate yet.
            r(Agent::Codex, "", Tier::Light, Outcome::Interrupted, 7),
        ];
        let got = rates(&log);
        let keys: Vec<(Agent, &str, Tier)> = got
            .iter()
            .map(|x| (x.agent, x.model.as_str(), x.tier))
            .collect();
        assert_eq!(
            keys,
            [
                (Agent::ClaudeCode, "", Tier::Mid),
                (Agent::ClaudeCode, sonnet, Tier::Mid),
                (Agent::ClaudeCode, sonnet, Tier::High),
                (Agent::Codex, "", Tier::Light),
            ]
        );
        let mid = &got[1];
        assert_eq!(
            (mid.tried, mid.succeeded, mid.interrupted),
            (3, 1, 1),
            "{mid:?}"
        );
        assert_eq!(mid.success(), Some(1.0 / 3.0));
        assert_eq!((mid.checked, mid.passed_first, mid.retries), (2, 1, 2));
        assert_eq!(mid.first_try(), Some(0.5));
        assert_eq!((mid.reviewed, mid.rejected), (2, 1));
        assert_eq!(mid.last, 40);
        assert_eq!(got[2].success(), Some(1.0));
        assert_eq!(got[2].first_try(), None);
        assert_eq!((got[3].tried, got[3].interrupted), (0, 1));
        assert_eq!(got[3].success(), None);
        assert!(rates(&[]).is_empty());
    }

    #[test]
    fn results_of_an_earlier_version_of_the_model_count_less() {
        let r = |served: &str, outcome, tests_first, at| StepResult {
            model: "sonnet".into(),
            served: served.into(),
            outcome,
            tests_first: Some(tests_first),
            at,
            ..result("s", "a")
        };
        let (v1, v2, v3) = (
            "claude-sonnet-5-0",
            "claude-sonnet-5-2",
            "claude-sonnet-5-5",
        );
        let log = vec![
            // Recorded before versions were kept: taken for the first one known.
            r("", Outcome::Done, true, 1),
            r(v1, Outcome::Done, true, 2),
            // Two versions back: a quarter each.
            r(v1, Outcome::Done, true, 3),
            // One version back: a half.
            r(v2, Outcome::Blocked, false, 4),
            // Unknown, but recorded once v2 was out.
            r("", Outcome::Blocked, false, 5),
            // The latest version: full weight.
            r(v3, Outcome::Done, true, 6),
            r(v3, Outcome::Blocked, false, 7),
            // An interruption counts nowhere in the rate.
            r(v3, Outcome::Interrupted, true, 8),
        ];
        let got = rates(&log);
        assert_eq!(got.len(), 1);
        let x = &got[0];
        assert_eq!(x.version, v3);
        assert_eq!(x.older, 5);
        assert_eq!((x.tried, x.succeeded, x.interrupted), (7, 4, 1));
        // Done: 3 × ¼ + 1 = 1.75, out of 3 × ¼ + 2 × ½ + 2 = 3.75.
        assert_eq!(x.success(), Some(1.75 / 3.75));
        // First checks passed: 3 × ¼ + 1 + 1, out of 3 × ¼ + 2 × ½ + 3.
        assert_eq!(x.first_try(), Some(2.75 / 4.75));
        // Without any known version, every result counts fully, as before.
        let plain: Vec<StepResult> = log
            .iter()
            .map(|x| StepResult {
                served: String::new(),
                ..x.clone()
            })
            .collect();
        let got = rates(&plain);
        assert_eq!((got[0].version.as_str(), got[0].older), ("", 0));
        assert_eq!(got[0].success(), Some(4.0 / 7.0));
        // Another model name has versions of its own.
        let mut mixed = log.clone();
        mixed.push(StepResult {
            model: "opus".into(),
            ..r("claude-opus-5-5", Outcome::Done, true, 9)
        });
        let got = rates(&mixed);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].model.as_str(), got[0].older), ("opus", 0));
        assert_eq!(got[1].success(), Some(1.75 / 3.75));
        // The model that answered is kept when the session starts again without knowing it.
        let mut kept = vec![];
        record(&mut kept, vec![r(v3, Outcome::Interrupted, true, 1)]);
        record(&mut kept, vec![r("", Outcome::Done, true, 2)]);
        assert_eq!(kept[0].served, v3);
        let json = serde_json::to_string(&kept[0]).unwrap();
        assert!(json.contains("\"served\":\"claude-sonnet-5-5\""));
        assert_eq!(serde_json::from_str::<StepResult>(&json).unwrap(), kept[0]);
    }
}
