//! The launch queue: tasks the person chose to run one after the other, each in a session of its
//! own (`app/orch_ui/sessions/queue.rs` starts them, with every check of a usual start).
//!
//! One line per project. A line runs one task at a time, in the project's order; the lines of
//! different projects go on together. The next task starts once the session before it is over
//! and its work integrated. A line stops, and says why, when its session asks a question, fails,
//! is stopped by the person or can't be merged; it only waits when a limit of the subscription
//! is reached.
//!
//! It is kept in `launch-queue.json`, beside the space's workspace and on this computer only: a
//! shared project never brings tasks to run. The file is read when Orchestra opens (or changes
//! space), and what it holds is then paused until a click. Only the person's clicks add to it,
//! never a tool of the MCP server.

use crate::auto::Agent;
use crate::model::{InboxMsg, RunRecord};
use crate::project::{Module, Project, Step, StepStatus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A limit that refused a start is looked at again after this long.
const LOOK_AGAIN_MS: u64 = 60_000;

/// `RunRecord::closed` of a copy the person discarded, in both languages.
const DISCARDED: [&str; 2] = ["abandonné", "discarded"];

/// A task to run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Queued {
    /// The step's id.
    pub task: String,
    /// The AI meant to do it when it was added; the queue never takes another by itself.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::lenient::or_default"
    )]
    pub agent: Option<Agent>,
    /// When it was added.
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub at: u64,
}

/// How the session of a task ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Finished,
    /// A limit of the subscription: nothing starts before `until`.
    Limit { until: u64 },
    Failed { why: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ended {
    pub how: How,
    /// It left commits or files to integrate.
    #[serde(default)]
    pub work: bool,
}

/// The task started last, until its work is integrated.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Current {
    pub queued: Queued,
    /// Its session is the latest one on this task started from then on (a session a limit
    /// stopped starts again under another id).
    #[serde(default)]
    since: u64,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    ended: Option<Ended>,
    /// The person sent the line on although this session asks something.
    #[serde(skip)]
    asked_ok: bool,
}

/// Why a line starts nothing until the person's click.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    /// By the person, or because Orchestra was closed.
    Paused,
    Stopped(String),
}

/// The tasks of one project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    #[serde(default, deserialize_with = "crate::lenient::vec")]
    pub tasks: Vec<Queued>,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub current: Option<Current>,
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    pub hold: Option<Hold>,
    /// A limit was reached: nothing starts before (ms, wall clock).
    #[serde(default, deserialize_with = "crate::lenient::or_default")]
    until: u64,
    /// What it waits for, or does, for the person.
    #[serde(skip)]
    pub now: String,
    /// The limit that refused the last start.
    #[serde(skip)]
    limit: String,
    /// « Reprendre » was just clicked: what stopped the line is behind it.
    #[serde(skip)]
    go: bool,
}

/// What a line sees of its project now.
pub struct Seen<'a> {
    pub project: &'a str,
    pub pr: &'a Project,
    pub runs: &'a [RunRecord],
    pub inbox: &'a [InboxMsg],
    /// A session is live on the project, started by the queue or not.
    pub busy: bool,
    /// The task's session is paused on something it asks in its terminal (its questions in
    /// the inbox are read there).
    pub asks: bool,
    /// The sessions being merged, or about to be (their ids).
    pub merging: &'a [String],
    /// The person (`ProjectMember::id`) and this computer.
    pub me: &'a str,
    pub computer: &'a str,
    /// The wall clock.
    pub wall: u64,
}

/// What a line asks of the app.
#[derive(Debug, PartialEq)]
pub enum Next {
    /// A session on this task; `Line::refused` if it doesn't start.
    Start(Queued),
    /// The line stopped, on this task (empty: none in particular): to tell the person.
    Stop { task: String, why: String },
}

/// Why a session didn't start.
#[derive(Debug, PartialEq)]
pub enum Refusal {
    /// A limit of the subscription: later.
    Limit(String),
    Other(String),
}

/// What the person's clicks do to a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Resume,
    Pause,
    /// Takes this task out.
    Remove(String),
}

/// What becomes of the task whose session is followed.
enum Follow {
    Wait(String),
    Stop(String),
    /// To start again, not before then.
    Again(u64),
    Over,
}

fn finished(pr: &Project, task: &str) -> bool {
    let s = pr.steps.iter().find(|s| s.id == task);
    s.is_none_or(|s| s.status == StepStatus::Done || s.awaiting_merge())
}

/// Nothing is left for its AI to do: finished, or its mockups wait for the person's choice. The
/// line then goes on with the tasks that don't wait for that choice.
fn delivered(pr: &Project, task: &str) -> bool {
    finished(pr, task) || pr.steps.iter().any(|s| s.id == task && s.awaiting_choice())
}

fn latest<'a>(project: &str, runs: &'a [RunRecord], cur: &Current) -> Option<&'a RunRecord> {
    runs.iter().rev().find(|r| {
        r.project == project && r.step == cur.queued.task && r.started >= cur.since
    })
}

fn limit_text(until: u64, wall: u64) -> String {
    let left = crate::usage::left_text(until.saturating_sub(wall));
    crate::trf!(
        "Limite de l'abonnement atteinte : la file repart dans {left}.",
        "The subscription's limit is reached: the queue goes on in {left}."
    )
}

impl Current {
    /// Its task is finished, and nothing of its session is left to merge.
    fn integrated(&self, seen: &Seen) -> bool {
        let Some(Ended { how: How::Finished, work }) = &self.ended else {
            return false;
        };
        let closed = |r: &RunRecord| {
            !r.closed.is_empty() && !DISCARDED.contains(&r.closed.as_str())
        };
        delivered(seen.pr, &self.queued.task)
            && (!work || latest(seen.project, seen.runs, self).is_some_and(closed))
    }

    fn follow(&mut self, seen: &Seen, go: bool) -> Follow {
        let Some(rec) = latest(seen.project, seen.runs, self) else {
            return if go {
                Follow::Again(0)
            } else {
                let why = crate::tr!("sa session est introuvable", "its session can't be found");
                Follow::Stop(why.into())
            };
        };
        if rec.outcome.is_empty() {
            self.ended = None;
            self.asked_ok |= go;
            let asks = seen.asks
                || crate::model::question_for_person(seen.inbox, seen.project, rec.started);
            if asks && !self.asked_ok {
                return Follow::Stop(asks_text().into());
            }
            // Still with the responder, which may answer it without the person.
            let sorted = crate::model::question_pending(seen.inbox, seen.project, rec.started);
            let said = if sorted && !asks {
                crate::tr!(
                    "Une autre IA cherche la réponse à la question posée.",
                    "Another AI looks for the answer to the question asked."
                )
            } else {
                ""
            };
            return Follow::Wait(said.into());
        }
        if rec.resume_at > 0 {
            return Follow::Wait(limit_text(rec.resume_at, seen.wall));
        }
        if seen.merging.contains(&rec.id) {
            let said = crate::tr!("Son travail est en cours de fusion.", "Its work is being merged.");
            return Follow::Wait(said.into());
        }
        let done = delivered(seen.pr, &self.queued.task);
        let work = self.ended.as_ref().is_none_or(|e| e.work);
        let how = self.ended.as_ref().map(|e| e.how.clone());
        match how {
            Some(How::Finished | How::Limit { .. }) if done => {}
            Some(How::Limit { until }) => return Follow::Again(until),
            Some(How::Finished) if !go => {
                let why = crate::tr!(
                    "sa session est finie, mais la tâche ne l'est pas",
                    "its session is over, but the task isn't finished"
                );
                return Follow::Stop(why.into());
            }
            how if !go => {
                return Follow::Stop(match how {
                    Some(How::Failed { why }) => why,
                    _ => rec.outcome.clone(),
                });
            }
            _ if !done => return Follow::Again(0),
            // Sent on by the person: its work is still to integrate.
            _ => {
                let how = How::Finished;
                self.ended = Some(Ended { how, work });
            }
        }
        if DISCARDED.contains(&rec.closed.as_str()) {
            if go {
                return Follow::Over;
            }
            let why = crate::tr!("son travail a été abandonné", "its work was discarded");
            return Follow::Stop(why.into());
        }
        if !work || !rec.closed.is_empty() {
            return Follow::Over;
        }
        let said = crate::tr!(
            "Attend que le travail de cette tâche soit fusionné.",
            "Waits for this task's work to be merged."
        );
        Follow::Wait(said.into())
    }
}

/// Still true once the question is answered: only « Reprendre » sends the line on.
fn asks_text() -> &'static str {
    crate::tr!("l'IA t'a posé une question", "the AI asked you a question")
}

impl Line {
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty() && self.current.is_none()
    }

    pub fn has(&self, task: &str) -> bool {
        self.tasks.iter().any(|q| q.task == task) || self.on(task)
    }

    /// Its current task is this one.
    pub fn on(&self, task: &str) -> bool {
        self.current.as_ref().is_some_and(|c| c.queued.task == task)
    }

    /// The current task's session is over: the task can be taken out of the line.
    pub fn current_over(&self) -> bool {
        self.current.as_ref().is_some_and(|c| c.ended.is_some())
    }

    /// The session of the current task, over, whose work the person has to merge before the line
    /// goes on. `merging`: see `Seen::merging`.
    pub fn to_merge<'a>(
        &self,
        project: &str,
        pr: &Project,
        runs: &'a [RunRecord],
        merging: &[String],
    ) -> Option<&'a RunRecord> {
        let cur = self.current.as_ref()?;
        if !cur.ended.as_ref().is_some_and(|e| e.work) || !delivered(pr, &cur.queued.task) {
            return None;
        }
        latest(project, runs, cur).filter(|r| {
            let over = !r.outcome.is_empty() && r.resume_at == 0;
            over && r.closed.is_empty() && !merging.contains(&r.id)
        })
    }

    /// What the line sees of the project moves it on: at most one thing to do.
    pub fn advance(&mut self, seen: &Seen) -> Option<Next> {
        self.tasks.retain(|q| !finished(seen.pr, &q.task));
        if self.hold.is_some() {
            // Nothing starts, but what is done and integrated leaves the line, with what
            // stopped it.
            if self.current.as_ref().is_some_and(|c| c.integrated(seen)) {
                self.current = None;
                self.hold = Some(Hold::Paused);
            }
            return None;
        }
        self.now.clear();
        let go = std::mem::take(&mut self.go);
        if let Some(cur) = &mut self.current {
            match cur.follow(seen, go) {
                Follow::Wait(said) => {
                    self.now = said;
                    return None;
                }
                Follow::Stop(why) => {
                    let task = cur.queued.task.clone();
                    return Some(self.stop(task, why));
                }
                Follow::Again(until) => {
                    self.until = until;
                    self.put_back();
                }
                Follow::Over => self.current = None,
            }
        }
        self.start(seen)
    }

    fn start(&mut self, seen: &Seen) -> Option<Next> {
        let pr = seen.pr;
        if self.tasks.is_empty() {
            return None;
        }
        if pr.read_only || !pr.has_module(Module::Autonomous) {
            let why = crate::tr!(
                "le travail autonome n'est plus permis dans ce projet",
                "autonomous work is no longer allowed in this project"
            );
            return Some(self.stop(String::new(), why.into()));
        }
        let mut ours = seen.runs.iter().filter(|r| r.project == seen.project);
        if seen.busy || ours.any(|r| r.resume_at > 0 || seen.merging.contains(&r.id)) {
            self.now = crate::tr!(
                "Attend la fin d'une autre session de ce projet.",
                "Waits for another session of this project to end."
            )
            .into();
            return None;
        }
        if self.until > seen.wall {
            self.now = if self.limit.is_empty() {
                limit_text(self.until, seen.wall)
            } else {
                let why = &self.limit;
                crate::trf!("En attente : {why}.", "Waiting: {why}.")
            };
            return None;
        }
        let queued = pr.steps.iter().filter(|s| self.tasks.iter().any(|q| q.task == s.id));
        let mut waits = None;
        for s in queued {
            match blocked(pr, s, seen) {
                Some(why) => waits = waits.or(Some(why)),
                None => {
                    let i = self.tasks.iter().position(|q| q.task == s.id)?;
                    let queued = self.tasks.remove(i);
                    self.current = Some(Current {
                        queued: queued.clone(),
                        since: crate::model::now_ms(),
                        ..Default::default()
                    });
                    return Some(Next::Start(queued));
                }
            }
        }
        self.now = waits.unwrap_or_default();
        None
    }

    fn put_back(&mut self) {
        if let Some(c) = self.current.take() {
            self.tasks.insert(0, c.queued);
        }
    }

    /// The line stops until « Reprendre ».
    pub fn stop(&mut self, task: String, why: String) -> Next {
        self.hold = Some(Hold::Stopped(why.clone()));
        Next::Stop { task, why }
    }

    /// The session asked for by `Next::Start` didn't start. What to tell the person, if
    /// anything: a limit is said once, not at each try.
    pub fn refused(&mut self, why: Refusal, wall: u64) -> Option<Next> {
        let task = self.current.as_ref().map(|c| c.queued.task.clone());
        self.put_back();
        match why {
            Refusal::Limit(why) => {
                self.until = wall + LOOK_AGAIN_MS;
                let new = self.limit.is_empty();
                self.limit = why.clone();
                new.then(|| Next::Stop { task: task.unwrap_or_default(), why })
            }
            Refusal::Other(why) => Some(self.stop(task.unwrap_or_default(), why)),
        }
    }

    /// The session asked for started.
    pub fn started(&mut self) {
        self.limit.clear();
        self.until = 0;
    }

    pub fn act(&mut self, act: &Act) {
        match act {
            Act::Resume => self.go = self.hold.take().is_some(),
            Act::Pause => self.hold = self.hold.take().or(Some(Hold::Paused)),
            Act::Remove(task) => {
                self.tasks.retain(|q| q.task != *task);
                if self.on(task) && self.current_over() {
                    self.current = None;
                }
            }
        }
    }
}

/// Why `s` can't start yet; None: its turn has come.
fn blocked(pr: &Project, s: &Step, seen: &Seen) -> Option<String> {
    let title = crate::richtext::one_line(&s.title, 80);
    if s.awaiting_choice() {
        return Some(crate::trf!(
            "« {title} » attend le choix d'une maquette.",
            "« {title} » waits for a mockup to be chosen."
        ));
    }
    if let Some(before) = pr.waiting_titles(s) {
        return Some(crate::trf!(
            "« {title} » attend {before}.",
            "« {title} » waits for {before}."
        ));
    }
    if s.held_by_other_computer(seen.computer, crate::model::now_ms()) {
        return Some(crate::trf!(
            "Une IA d'un autre ordinateur a réservé « {title} ».",
            "An AI on another computer has reserved « {title} »."
        ));
    }
    s.ai_reserved_from(seen.me).then(|| {
        crate::trf!(
            "« {title} » est confiée à un autre membre.",
            "« {title} » is given to another member."
        )
    })
}

/// The lines of a space, by project (its page id).
#[derive(Default)]
pub struct Queue {
    /// The space they were read for; empty: not read yet.
    space: String,
    file: PathBuf,
    lines: BTreeMap<String, Line>,
    /// The file as last written or read.
    saved: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default, deserialize_with = "crate::lenient::map")]
    projects: BTreeMap<String, Line>,
}

impl Queue {
    /// Reads the queue of `space`, unless it is the one already here. How many tasks were left,
    /// now paused.
    pub fn open(&mut self, space: &str) -> usize {
        if self.space == space {
            return 0;
        }
        let file = crate::space::dir_of(space).join("launch-queue.json");
        *self = Queue::read(&file);
        self.space = space.to_string();
        let left = self.lines.values();
        left.map(|l| l.tasks.len() + usize::from(l.current.is_some())).sum()
    }

    fn read(file: &Path) -> Queue {
        let saved = std::fs::read_to_string(file).unwrap_or_default();
        let kept: Kept = serde_json::from_str(&saved).unwrap_or_default();
        let mut lines = kept.projects;
        lines.retain(|_, l| !l.is_empty());
        for l in lines.values_mut() {
            l.hold.get_or_insert(Hold::Paused);
        }
        Queue {
            file: file.to_path_buf(),
            lines,
            saved,
            ..Default::default()
        }
    }

    /// Writes what changed since the last time. False: nothing to write.
    pub fn save(&mut self) -> Result<bool, String> {
        self.lines.retain(|_, l| !l.is_empty());
        if self.lines.is_empty() && self.saved.is_empty() {
            return Ok(false);
        }
        let kept = Kept {
            projects: std::mem::take(&mut self.lines),
        };
        let json = serde_json::to_string_pretty(&kept);
        self.lines = kept.projects;
        let json = json.map_err(|e| e.to_string())?;
        if json == self.saved {
            return Ok(false);
        }
        // Kept even when it can't be written: said once, not at every look.
        self.saved = json;
        crate::store::write_atomic(&self.file, self.saved.as_bytes()).map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn line(&self, project: &str) -> Option<&Line> {
        self.lines.get(project)
    }

    pub fn line_mut(&mut self, project: &str) -> Option<&mut Line> {
        self.lines.get_mut(project)
    }

    pub fn projects(&self) -> Vec<String> {
        self.lines.keys().cloned().collect()
    }

    /// Whether a line may start something by itself.
    pub fn moves(&self) -> bool {
        self.lines.values().any(|l| l.hold.is_none())
    }

    /// Adds `tasks` to the line of `project`, those already there left out: how many joined it.
    pub fn add(&mut self, project: &str, tasks: Vec<Queued>) -> usize {
        let line = self.lines.entry(project.to_string()).or_default();
        let before = line.tasks.len();
        for q in tasks {
            if !line.has(&q.task) {
                line.tasks.push(q);
            }
        }
        line.tasks.len() - before
    }

    /// The session `rec` is over.
    pub fn ended(&mut self, rec: &RunRecord, ended: Ended) {
        let line = self.lines.get_mut(&rec.project);
        let cur = line.and_then(|l| l.current.as_mut());
        if let Some(c) = cur.filter(|c| c.queued.task == rec.step && rec.started >= c.since) {
            c.ended = Some(ended);
        }
    }

    /// The work of the session `rec` couldn't be integrated, or its planned restart was
    /// cancelled: the line following it stops.
    pub fn failed(&mut self, rec: &RunRecord, why: String) -> Option<Next> {
        let line = self.lines.get_mut(&rec.project)?;
        let ours = line.current.as_ref().is_some_and(|c| {
            c.queued.task == rec.step && rec.started >= c.since
        });
        (ours && !matches!(line.hold, Some(Hold::Stopped(_))))
            .then(|| line.stop(rec.step.clone(), why))
    }
}

#[cfg(test)]
mod tests;
