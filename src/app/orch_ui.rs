//! "Orchestration": AIs working alone on projects, one or several at a time, each within a
//! share of the Claude subscription and all within a global limit; and the inbox, where
//! their questions, the ends of their sessions and the reports arrive.
//!
//! Each session drives the person's Claude Code in a hidden terminal (see auto.rs for the
//! engine and its reasons). One loop per frame moves every session along (while the window
//! isn't drawn, the conductor runs it: see conductor.rs):
//! start → (trust the folder) → mission → turns → summary → report.

use super::*;
use crate::auto::{self, Agent, Screen, Signal};
use crate::project::StepIssue;
use crate::terminal::Term;
use std::collections::HashMap;
use std::time::Duration;

mod board;
mod calibrate;
mod inbox;
mod launch_section;
mod measure;
mod overview;
mod sessions;
#[cfg(test)]
mod tests;

use inbox::*;
use measure::session_use;
use overview::*;
use sessions::*;
pub(super) use board::Writable;
pub(super) use measure::Measure;
pub(super) use launch_section::{AccountPick, forget_auto_warning};
pub(super) use inbox::{AsksLook, SecurityLook, Settling, answer_draft, orch_questions, show_message};

enum Phase {
    /// Claude Code is starting.
    Starting(Instant),
    /// Text pasted; Enter follows shortly.
    Typed(Instant),
    /// A turn is running.
    Working(Instant),
    /// A command was refused, or the AI went silent: Esc sent, the note follows.
    Denied(Instant),
    /// The last turn: the summary.
    Summary(Instant),
    /// /exit sent; closing.
    Closing(Instant),
    /// Paused: the AI waits for the person's answer (see `LiveRun::waiting`).
    Waiting,
    /// A turn ended with a step done: Orchestra runs the project's build and tests before
    /// going on (see `LiveRun::check`).
    Verifying,
}

/// The checks running for the steps an AI just said are done.
struct Verification {
    job: crate::verify::Job,
    /// The steps held « doing » until the checks end: (id, title).
    steps: Vec<(String, String)>,
    /// The commands, as shown on the card.
    labels: String,
    /// What the card was last told: waiting for another Cargo, or running.
    queued: bool,
    /// The copy's commit when they started (see `LiveRun::verified_at`).
    head: String,
}

/// What a paused session waits for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wait {
    /// Claude Code asks whether the folder is safe.
    Trust,
    /// Claude Code asks to allow a command or an edit.
    Permission,
    /// Nothing drawn nor written for 3 minutes, with no question we recognise on the screen
    /// (see `LiveRun::silent`).
    Silent,
    /// The AI asked the person a question (ask_human) and has nothing else to do.
    Question,
    /// The person paused it (« Mettre en pause »): the AI asks nothing, « Reprendre » sends it on.
    Hand,
}

/// A pause asked by the person: the turn under way ends, then nothing is sent until
/// « Reprendre ».
#[derive(Default)]
struct Hold {
    asked: bool,
    /// Once paused, what the next prompt needs (see `Tick::next_prompt`): the turn finished a
    /// step, and the steps the person added during it.
    step_finished: bool,
    note: String,
}

impl Wait {
    pub fn label(self) -> &'static str {
        match self {
            Wait::Hand => crate::tr!(
                "En pause à la main : l'IA a fini son tour, « Reprendre » lui envoie la suite.",
                "Paused by hand: the AI finished its turn, « Resume » sends it on."
            ),
            Wait::Trust => crate::tr!(
                "En pause : Claude Code demande si le dossier est sûr. Répondez dans le terminal (« Regarder ») : la session repart ensuite.",
                "Paused: Claude Code asks whether the folder is safe. Answer in the terminal (« Watch »): the session goes on afterwards."
            ),
            Wait::Permission => crate::tr!(
                "En pause : Claude Code demande une autorisation. Répondez dans le terminal (« Regarder ») : la session repart ensuite.",
                "Paused: Claude Code asks for a permission. Answer in the terminal (« Watch »): the session goes on afterwards."
            ),
            Wait::Silent => crate::tr!(
                "En pause : l'IA ne répond pas depuis 3 min. Voyez le terminal (« Regarder ») : la session repart dès qu'il bouge.",
                "Paused: the AI hasn't answered for 3 min. Look at the terminal (« Watch »): the session goes on as soon as it moves."
            ),
            Wait::Question => crate::tr!(
                "En pause : l'IA attend la réponse à sa question (boîte de réception) ; elle repart dès qu'elle l'a.",
                "Paused: the AI waits for the answer to its question (inbox); it goes on as soon as it has it."
            ),
        }
    }
}

pub struct LiveRun {
    pub id: String,
    pub project: String,
    pub title: String,
    agent: Agent,
    /// The added account it works on (its id), whose figures it is measured on; empty: the
    /// AI's usual one.
    account: String,
    term: Term,
    phase: Phase,
    /// Text to type next (sent on Starting → ready, or after a refusal).
    next: Option<String>,
    reader: auto::Reader,
    since: std::time::SystemTime,
    base: String,
    pub worktree: String,
    /// The project's repository (the copy's origin), for its trust in Claude Code.
    root: String,
    /// Started from the maestro's plan: its copy isn't sent to GitHub (`RunRecord::person_ships`).
    person_ships: bool,
    pub limit: f32,
    /// Where it stops, in absolute % of the 5-hour window (37 % used at its start and a
    /// budget of 13 %: 50 %); None until the window's figure is known (see `ceiling_from`).
    pub ceiling: Option<f32>,
    /// Its use of the subscription since it started, over every 5-hour window it went through.
    pub pct: f32,
    /// Its use of the current window only: what its limits are checked against.
    window_pct: f32,
    tokens_counted: u64,
    pub turns: u32,
    max_turns: u32,
    /// Asked to stop (by the person or a limit), with the reason.
    stop: Option<String>,
    summarizing: bool,
    pub last_line: String,
    /// The project's steps when the session started: (step id, done).
    steps_at_start: Vec<(String, bool)>,
    screen_hash: u64,
    screen_changed: Instant,
    denials: u32,
    /// « The AI hasn't answered for 3 min » and its last output, from when the silence is
    /// seen until its next prompt is sent or the pause ends; else empty.
    silent: String,
    nudged: bool,
    started_wall: u64,
    measured: bool,
    /// Stopped by the 5-hour or weekly limit: when that window resets (to start again).
    quota_reset: Option<u64>,
    /// The week's figure when the running turn began.
    week_at_turn: Option<f32>,
    /// The most one turn took from the week so far (percentage points).
    week_turn: f32,
    /// Endless mode and its end conditions (None: the usual turn limit and [[FINI]]).
    pub endless: Option<crate::model::EndConditions>,
    /// Turns in a row the AI said it had nothing left ([[FINI]]).
    done_streak: u32,
    /// Ids of the project's steps when the running turn began: steps the person adds
    /// during a turn are new to the AI, even if it then says there is nothing left.
    steps_at_turn: Vec<String>,
    /// Paused, waiting for the person (with `Phase::Waiting`).
    pub waiting: Option<Wait>,
    /// The pause asked by the person, reached (`Wait::Hand`) or still to come.
    hold: Hold,
    /// The screen when the pause began: the answer given in the terminal changes it.
    paused_screen: u64,
    /// The session's first prompt (mission and rules), given again to each new conversation.
    first_prompt: String,
    /// Steps done since the start, as counted at the end of the last turn.
    steps_done: u32,
    /// When the pause began (wall clock, ms: a Mac asleep still lets the cache expire).
    paused_wall: u64,
    /// The most it may spend in dollars (micro-dollars): only for an AI run with an API key.
    budget_micro: Option<u64>,
    /// With `Phase::Verifying`.
    check: Option<Verification>,
    /// Finished steps already checked (or that nothing could check): not run again.
    checked: Vec<String>,
    /// The steps whose last check failed, by id: how many times, and the command.
    failures: HashMap<String, (u32, String)>,
    /// Every check of the session by step, never cleared: for the calibration.
    check_log: crate::calib::CheckLog,
    /// What each step took of the session's time, tokens and window: for the calibration.
    use_log: crate::calib::UseLog,
    /// The time spent in pauses that are over, waiting for the person (ms).
    paused_ms: u64,
    /// The commit of the last checks that passed (the session's start before any): what
    /// changed since tells which tests the next ones run.
    verified_at: String,
    /// After a failed check: the next prompt, which gives the AI the error to repair.
    redo: Option<String>,
    /// The model the next conversation runs on, typed (`/model`) once the agent is ready,
    /// before its prompt: each step gets the model it needs (`catalog::step_model`).
    switch_model: Option<String>,
}

impl LiveRun {
    /// The AI it runs.
    pub(in crate::app) fn agent(&self) -> Agent {
        self.agent
    }

    /// It works on a Claude subscription, whose figures Claude Code tells (none with an API
    /// key).
    fn on_claude(&self) -> bool {
        self.agent == Agent::ClaudeCode && self.budget_micro.is_none()
    }

    /// What the AI asks of the person, when paused; None too for a pause by hand.
    fn asks(&self) -> Option<Wait> {
        self.waiting.filter(|w| *w != Wait::Hand)
    }
}

#[derive(Clone)]
struct Draft {
    mission: String,
    /// Where the next session stops, in absolute % of the 5-hour window, as chosen (None:
    /// the default, see `ceiling_choice`).
    ceiling: Option<f32>,
    /// The ceiling was changed in the launch settings since Orchestra opened: it then wins over
    /// that of a session already running (see `draft_ceiling`).
    touched: bool,
    commits: bool,
    /// Endless mode, and its end conditions as set in the launch settings.
    endless: bool,
    end: crate::model::EndConditions,
    /// The AI the session is started with (the fallback when `auto`).
    agent: Agent,
    /// « Automatique »: the AI is picked at the start (see `pick_agent`).
    auto: bool,
    /// The model imposed for the project's sessions (empty: Orchestra chooses).
    model: String,
    saving: crate::model::Saving,
    /// Prudent (the default) or auto.
    mode: crate::project::SessionMode,
}

impl Draft {
    /// A project's launch choices, with those the person last made for it
    /// (kept in the project), else the settings' defaults (`commits`).
    fn new(pr: Option<&crate::project::Project>, commits: bool) -> Self {
        let prefs = pr
            .and_then(|x| x.launch.clone())
            .unwrap_or_else(|| default_prefs(commits));
        Draft {
            mission: String::new(),
            ceiling: pr.and_then(|x| x.session_ceiling),
            touched: false,
            commits: prefs.commits,
            endless: prefs.endless,
            end: prefs.end,
            agent: prefs.agent.unwrap_or(Agent::ClaudeCode),
            auto: prefs.auto_agent,
            model: prefs.model,
            saving: prefs.saving,
            mode: prefs.mode,
        }
    }

    /// The choices kept in the project for its next sessions.
    fn prefs(&self) -> crate::project::LaunchPrefs {
        crate::project::LaunchPrefs {
            commits: self.commits,
            endless: self.endless,
            end: self.end.clone(),
            // Claude Code, the default, isn't written.
            agent: (self.agent != Agent::ClaudeCode).then_some(self.agent),
            model: self.model.clone(),
            saving: self.saving,
            auto_agent: self.auto,
            mode: self.mode,
        }
    }
}

/// The launch choices of a project the person hasn't set yet: commits as in the settings,
/// not endless, and 4 hours when endless is switched on.
fn default_prefs(commits: bool) -> crate::project::LaunchPrefs {
    crate::project::LaunchPrefs {
        commits,
        endless: false,
        end: crate::model::EndConditions {
            hours: Some(4.0),
            ..Default::default()
        },
        agent: None,
        model: String::new(),
        saving: Default::default(),
        // A project never set: Orchestra picks its AI at each start.
        auto_agent: true,
        // Prudent until the person chooses otherwise.
        mode: crate::project::SessionMode::Careful,
    }
}

/// What to do with a finished session's copy.
#[derive(Clone, Copy, PartialEq)]
enum CopyOp {
    /// Into the branch open in the project's folder (asked by the person).
    Merge,
    /// By itself, only when the project's folder is on main.
    ToMain,
    /// A session on the shared `dev` branch: its work stays there, its copy goes.
    Park,
    Discard,
    /// A session with nothing left to merge: its copy and its branch go, if that is so.
    Tidy,
}

/// A merge or a discard of a finished session's copy, running on its own thread.
struct CopyJob {
    id: String,
    merge: bool,
    /// Kept on `dev` rather than merged.
    park: bool,
    /// Nothing to merge (`CopyOp::Tidy`).
    tidy: bool,
    title: String,
    /// The project's repository.
    root: String,
    done: std::sync::mpsc::Receiver<Result<String, String>>,
    /// The cross review's opinion, set by the thread when there was one.
    review: std::sync::Arc<std::sync::Mutex<Option<crate::review::Review>>>,
    /// The session's copy: never freed while its merge, or the tests before it, run.
    worktree: String,
    /// How the full suite run before a merge went, set by the thread when it ran.
    tests: std::sync::Arc<std::sync::Mutex<Option<crate::verify::Outcome>>>,
    /// Stops those tests (the app quits): nothing is then merged.
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl CopyJob {
    /// 0: discarded, 1: merged, 2: kept on `dev`, 3: nothing to merge.
    fn kind(&self) -> u8 {
        match self {
            j if j.tidy => 3,
            j if j.park => 2,
            j => j.merge as u8,
        }
    }
}

/// A subscription: an AI, and the id of its added account (empty: its usual one). Each has
/// its own windows; nothing read on one counts for another.
type Meter = (Agent, String);

/// The figures of one subscription, as last read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures {
    pub five: Option<f32>,
    pub week: Option<f32>,
    pub five_reset: Option<u64>,
    pub week_reset: Option<u64>,
}

#[derive(Default)]
pub struct Orch {
    pub runs: Vec<LiveRun>,
    drafts: HashMap<String, Draft>,
    watching: Option<String>,
    /// The figures of the subscriptions other than Claude Code's usual account (whose own are
    /// the fields below, shown on the cards), and their last reading: each session is
    /// measured and stopped on the subscription it works on, never on another's.
    others: HashMap<Meter, Figures>,
    others_reading: HashMap<Meter, (u64, f32, Option<u64>)>,
    /// (time of the reading, 5-hour %, its reset time).
    last_reading: Option<(u64, f32, Option<u64>)>,
    pub five: Option<f32>,
    pub week: Option<f32>,
    /// When the 5-hour and the weekly windows start again (ms since epoch).
    pub five_reset: Option<u64>,
    pub week_reset: Option<u64>,
    /// What was seen of each Claude subscription: whether its figures still come.
    watches: HashMap<Meter, measure::Watch>,
    /// « Réparer » on the alert of this subscription: whether its status line leads here.
    link_seen: Option<(Meter, bool)>,
    /// The 5-hour windows of the last 24 hours, added up.
    pub day_total: Option<f32>,
    /// What went from the week in the last 24 hours, and over how long the readings go back.
    pub day_week: Option<(f32, u64)>,
    /// Time of the reading the 24-hour figures were worked out from.
    history_at: u64,
    usage_polled: Option<Instant>,
    resume_checked: Option<Instant>,
    daily_checked: Option<Instant>,
    /// A finished session's copy waiting for its second click: (run id, "merge" | "discard").
    confirm: Option<(String, &'static str)>,
    /// Copies being merged or discarded in the background (git can take a while).
    copy_jobs: Vec<CopyJob>,
    /// The window was closed during one of them: close it once they are all done.
    quit_after_jobs: bool,
    /// An endless session on main waiting for the person to confirm the warning: its
    /// project id.
    confirm_main: Option<String>,
    started: bool,
    /// Finished sessions to merge into main by themselves, once their terminal is closed.
    to_main: Vec<String>,
    /// Among them, those on dev that changed no file (a Design step): nothing to say of them.
    unchanged: HashSet<String>,
    /// Among them too, those with nothing to merge: only their copy and branch go.
    tidy: HashSet<String>,
    /// Keeps the computer awake while sessions run.
    awake: crate::awake::Awake,
    /// When closing the window last only hid it because sessions were running.
    close_held: Option<Instant>,
    /// The « Screen Recording » permission at the last reading, and when it was read.
    screen: Option<(bool, Instant)>,
    /// The person put the permission card away for this launch.
    screen_dismissed: bool,
    /// The tasks to run one after the other.
    queue: crate::launch_queue::Queue,
    /// What the AIs of the teams that choose by themselves can do and have left.
    team_ais: std::cell::RefCell<Vec<sessions::team_pick::Read>>,
    /// « Calibrer mes IA » (calibrate.rs).
    calib: calibrate::Calibration,
}

impl Orch {
    /// The running sessions of `project`, each with the step it is on, for that step's row.
    pub(super) fn step_sessions(
        &self,
        project: &str,
        steps: &[crate::project::Step],
        records: &[crate::model::RunRecord],
    ) -> Vec<super::projects::StepSession> {
        let me = crate::store::computer_id();
        self.runs
            .iter()
            .filter(|r| r.project == project)
            .filter_map(|r| {
                let step = session_step(sent_on(records, &r.id), steps, &holder_of(r.agent, &me))?;
                Some(super::projects::StepSession {
                    run: r.id.clone(),
                    step: step.id.clone(),
                    ai: r.agent.label().to_string(),
                    state: r.state_text(),
                    // « Tour 2 en cours… » only says the state again.
                    detail: if r.last_line == turn_running(r.turns) {
                        String::new()
                    } else {
                        r.last_line.clone()
                    },
                    waiting: r.waiting.is_some(),
                })
            })
            .collect()
    }

    /// The autonomous sessions at work on `project` now, on a step or on the whole project,
    /// for the overview of its page.
    pub(super) fn live_sessions(
        &self,
        project: &str,
        steps: &[crate::project::Step],
        records: &[crate::model::RunRecord],
    ) -> Vec<super::projects::LiveSession> {
        let me = crate::store::computer_id();
        self.runs
            .iter()
            .filter(|r| r.project == project)
            .map(|r| {
                let step = session_step(sent_on(records, &r.id), steps, &holder_of(r.agent, &me));
                super::projects::LiveSession {
                    run: r.id.clone(),
                    title: step.map_or_else(
                        || crate::tr!("Tout le projet", "The whole project").to_string(),
                        |s| s.title.clone(),
                    ),
                    team: String::new(),
                    state: r.state_text(),
                    ai: r.agent.label().to_string(),
                    since: r.started_wall,
                    waiting: r.waiting.is_some(),
                }
            })
            .collect()
    }
}
