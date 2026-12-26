//! « Mes tâches »: the open tasks of every project of the space, sorted in three parts without
//! any drawing. « Ce qui t'attend » (`waiting`): what only the person can move on. « Prêtes à
//! lancer » (`ready`): the next tasks of each project. « En cours » (`running`): the sessions
//! and the launch queue.
//!
//! In a project of one's own, every open task is the person's. In a shared one, those they are
//! responsible for and those nobody is, never another member's. The projects in read-only, paused
//! or finished give nothing.

use super::nav_column::NavTeam;
use super::*;
use crate::debate::Status;
use crate::launch_queue::{Hold, Queue};
use crate::project::{Project, ProjectStatus, Step, StepStatus};

pub(super) mod going;
mod screen;

/// The tasks shown at first for a project in « Prêtes à lancer ».
const NEXT: usize = 3;

/// What moves on outside the workspace.
pub(super) struct Now<'a> {
    /// The live sessions.
    pub sessions: Vec<Session>,
    pub queue: &'a Queue,
    /// The sessions being merged, or about to be (their ids).
    pub merging: Vec<String>,
    pub at: u64,
}

/// A live session.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Session {
    pub run: String,
    pub project: String,
    /// The task it is on; empty: the whole project.
    pub step: String,
    pub ai: String,
    /// « tour 2 », « en pause »…
    pub state: String,
}

/// A project whose tasks are shown, with those that are the person's, in the project's order.
struct Mine<'a> {
    id: &'a str,
    name: String,
    pr: &'a Project,
    steps: Vec<&'a Step>,
}

/// What the person does about a thing that waits for them.
#[derive(Clone, Debug, PartialEq)]
enum Todo {
    /// A question: its message in the inbox.
    Answer(String),
    /// The mockups of the task are there: one is to be chosen.
    Choose { project: String, step: String },
    /// Every team finished the task.
    Merge { project: String, step: String },
    /// The launch queue waits for the work of this session: its message, if it is still there.
    MergeRun { project: String, step: String, message: Option<String> },
    /// A debate whose synthesis is there.
    Decide(String),
    Unblock { project: String, step: String },
}

#[derive(Debug)]
struct Waiting<'a> {
    todo: Todo,
    title: String,
    /// Empty: about the whole space.
    project: String,
    team: Option<&'a crate::model::Team>,
    /// What blocks the task, in one line; empty for the others.
    why: String,
}

/// A project in « Prêtes à lancer ».
#[derive(Debug)]
struct Ready<'a> {
    id: &'a str,
    name: String,
    /// All its open tasks, wherever they are on the screen.
    open: usize,
    /// The `NEXT` first: those that can start, then those that wait.
    tasks: Vec<Next<'a>>,
}

#[derive(Debug)]
struct Next<'a> {
    step: &'a Step,
    team: Option<&'a crate::model::Team>,
    /// Why it can't start yet.
    waits: Option<String>,
    /// The question it waits for: its message in the inbox.
    question: Option<String>,
}

#[derive(Debug, PartialEq)]
enum Running {
    /// `run`: the live session to watch; empty: a limit stopped it and it starts again by itself.
    Session { run: String, title: String, project: String, ai: String, state: String },
    /// A task in the launch queue; `out`: it can be taken out. `said`: what the line waits for,
    /// or why it is stopped, on its first task, with `held` when only a click sends it on.
    Queued {
        project_id: String,
        step: String,
        title: String,
        project: String,
        said: String,
        held: bool,
        out: bool,
    },
}

/// The team `s` is at; the one that finished it when it waits for the merge.
fn team_of<'a>(s: &Step, teams: &'a [crate::model::Team]) -> Option<&'a crate::model::Team> {
    if s.awaiting_merge() {
        return teams.iter().find(|t| Some(&t.id) == s.finished_by.as_ref());
    }
    crate::team_ai::team_of(s, teams)
}

fn name_of(page: &crate::model::Page) -> String {
    format!("{} {}", page_icon(page), page.display_title()).trim().to_string()
}

/// The projects shown, the most recently active first. `me`: a `ProjectMember::id`, empty when
/// it isn't known.
fn mine<'a>(ws: &'a Workspace, me: &str) -> Vec<Mine<'a>> {
    let shown = |page: &'a crate::model::Page| {
        let pr = page.project.as_ref()?;
        if pr.read_only || matches!(pr.status, ProjectStatus::Paused | ProjectStatus::Done) {
            return None;
        }
        let shared = pr.shared || pr.members.iter().any(|m| m.ai.is_empty() && m.id != me);
        let open = pr.steps.iter().filter(|s| s.status != StepStatus::Done);
        let steps = open.filter(|s| !shared || !s.ai_reserved_from(me)).collect();
        Some(Mine { id: &page.id, name: name_of(page), pr, steps })
    };
    ws.projects().into_iter().filter_map(shown).collect()
}

/// The question of the project that waits for the person's answer: its message.
fn question_in<'a>(ws: &'a Workspace, project: &str) -> Option<&'a str> {
    let m = ws.inbox.iter().find(|m| m.project == project && m.waits_for_person())?;
    Some(&m.id)
}

/// « Ce qui t'attend »: the questions, the mockups to choose, the merges, the debates to decide,
/// then the blocked tasks.
/// One blocked in a project where a question waits isn't there: the answer is what unblocks it.
fn waiting<'a>(ws: &'a Workspace, me: &str, now: &Now) -> Vec<Waiting<'a>> {
    let projects = mine(ws, me);
    let name = |id: &str| match projects.iter().find(|p| p.id == id) {
        Some(p) => Some(p.name.clone()),
        None => id.is_empty().then(String::new),
    };
    let mut out = vec![];
    for m in ws.inbox.iter().rev().filter(|m| m.waits_for_person()) {
        if let Some(project) = name(&m.project) {
            // The question itself: its title only names the project, already under it.
            let asked = crate::richtext::one_line(crate::model::split_analysis(&m.text).0, 200);
            let title = Some(asked).filter(|t| !t.trim().is_empty());
            let title = title.unwrap_or_else(|| crate::richtext::one_line(&m.title, 200));
            out.push(Waiting { todo: Todo::Answer(m.id.clone()), title, project, team: None, why: String::new() });
        }
    }
    let on = |p: &Mine, s: &Step, todo: Todo| Waiting {
        todo,
        title: s.title.clone(),
        project: p.name.clone(),
        team: team_of(s, &ws.teams),
        why: crate::richtext::one_line(&s.blocked, 200),
    };
    for p in &projects {
        for s in p.steps.iter().filter(|s| s.awaiting_choice() && p.pr.may_choose(s, me)) {
            out.push(on(p, s, Todo::Choose { project: p.id.into(), step: s.id.clone() }));
        }
        let merges = p.pr.role_of(me).may_merge();
        let to_merge = |s: &&&Step| s.awaiting_merge() && s.sent_back.is_none();
        for s in p.steps.iter().filter(to_merge).filter(|_| merges) {
            let mut w = on(p, s, Todo::Merge { project: p.id.into(), step: s.id.clone() });
            // The last sub-task waits for its whole group.
            if let Some(g) = p.pr.group_of(s) {
                w.title = g.title.clone();
            }
            out.push(w);
        }
        let line = now.queue.line(p.id);
        let run = line.and_then(|l| l.to_merge(p.id, p.pr, &ws.runs, &now.merging));
        let step = run.and_then(|r| p.pr.steps.iter().find(|s| s.id == r.step));
        if let (Some(r), Some(s)) = (run, step.filter(|s| !s.awaiting_merge())) {
            let report = |m: &&crate::model::InboxMsg| m.kind == "fin" && m.page.is_some() && m.page == r.report;
            let message = ws.inbox.iter().find(report).map(|m| m.id.clone());
            out.push(on(p, s, Todo::MergeRun { project: p.id.into(), step: s.id.clone(), message }));
        }
    }
    for d in ws.debates.iter().filter(|d| d.status == Status::ToDecide) {
        if let Some(project) = name(&d.project) {
            let title = crate::richtext::one_line(&d.subject, 200);
            out.push(Waiting { todo: Todo::Decide(d.id.clone()), title, project, team: None, why: String::new() });
        }
    }
    for p in projects.iter().filter(|p| question_in(ws, p.id).is_none()) {
        for s in p.steps.iter().filter(|s| blocked(s)) {
            out.push(on(p, s, Todo::Unblock { project: p.id.into(), step: s.id.clone() }));
        }
    }
    out
}

fn blocked(s: &Step) -> bool {
    !s.blocked.trim().is_empty() && !s.awaiting_merge()
}

/// « Prêtes à lancer »: the next tasks of each project, without those shown in the two other
/// parts.
fn ready<'a>(ws: &'a Workspace, me: &str, now: &Now) -> Vec<Ready<'a>> {
    let of = |p: Mine<'a>| {
        let question = question_in(ws, p.id);
        let line = now.queue.line(p.id);
        let elsewhere = |s: &Step| {
            s.awaiting_merge()
                || (s.awaiting_choice() && p.pr.may_choose(s, me))
                || (blocked(s) && question.is_none())
                || line.is_some_and(|l| l.has(&s.id))
                || at_work(ws, now, p.id, &s.id)
        };
        // A session on the whole project takes its tasks one by one.
        let whole = now.sessions.iter().any(|x| x.project == p.id && x.step.is_empty());
        let waits = |s: &Step| {
            if s.held_elsewhere("", now.at) || (whole && s.status == StepStatus::Doing) {
                return Some(crate::tr!("Une IA travaille déjà sur cette tâche.", "An AI is already at work on this task.").into());
            }
            if blocked(s) {
                return Some(crate::tr!("Attend ta réponse à une question.", "Waits for your answer to a question.").into());
            }
            if s.awaiting_choice() {
                return Some(crate::tr!("Attend le choix d'une maquette.", "Waits for a mockup to be chosen.").into());
            }
            let teams = crate::teams::waits_for(p.pr, s, &ws.teams)?;
            Some(crate::trf!("Attend {teams}.", "Waits for {teams}."))
        };
        let left = p.steps.iter().filter(|s| !elsewhere(s));
        let next = |s: &'a Step| Next {
            step: s,
            team: team_of(s, &ws.teams),
            waits: waits(s),
            question: question.filter(|_| blocked(s)).map(str::to_string),
        };
        let mut tasks: Vec<Next> = left.map(|s| next(s)).collect();
        tasks.sort_by_key(|t| t.waits.is_some());
        tasks.truncate(NEXT);
        (!tasks.is_empty()).then(|| Ready { id: p.id, open: p.steps.len(), name: p.name, tasks })
    };
    mine(ws, me).into_iter().filter_map(of).collect()
}

/// A session is on this task, live or stopped by a limit until it starts again.
fn at_work(ws: &Workspace, now: &Now, project: &str, step: &str) -> bool {
    now.sessions.iter().any(|x| x.project == project && x.step == step)
        || ws.runs.iter().any(|r| r.resume_at > 0 && r.project == project && r.step == step)
}

/// « En cours »: the sessions on this computer, whatever their project, then the launch queue in
/// the order it runs.
fn running(ws: &Workspace, now: &Now) -> Vec<Running> {
    let whole = || crate::tr!("Tout le projet", "The whole project").to_string();
    let title = |project: &str, step: &str| {
        let pr = ws.page(project).and_then(|p| p.project.as_ref());
        let s = pr.and_then(|pr| pr.steps.iter().find(|s| s.id == step));
        s.map_or_else(whole, |s| s.title.clone())
    };
    let name = |project: &str| ws.page(project).map(name_of).unwrap_or_default();
    let mut out: Vec<Running> = now
        .sessions
        .iter()
        .map(|x| Running::Session {
            run: x.run.clone(),
            title: title(&x.project, &x.step),
            project: name(&x.project),
            ai: x.ai.clone(),
            state: x.state.clone(),
        })
        .collect();
    out.extend(ws.runs.iter().filter(|r| r.resume_at > 0).map(|r| Running::Session {
        run: String::new(),
        title: title(&r.project, &r.step),
        project: name(&r.project),
        ai: r.tool.clone(),
        state: {
            let left = crate::usage::left_text(r.resume_at.saturating_sub(now.at));
            crate::trf!("limite, reprend dans {left}", "limit, goes on in {left}")
        },
    }));
    for page in ws.projects() {
        let (Some(line), Some(pr)) = (now.queue.line(&page.id), page.project.as_ref()) else {
            continue;
        };
        let mut said = match &line.hold {
            Some(Hold::Stopped(why)) => crate::trf!("File arrêtée : {why}.", "Queue stopped: {why}."),
            Some(Hold::Paused) => crate::tr!("File en pause.", "Queue paused.").into(),
            None => line.now.clone(),
        };
        let mut held = line.hold.is_some();
        let current = pr.steps.iter().filter(|s| line.on(&s.id) && !at_work(ws, now, &page.id, &s.id));
        let next = pr.steps.iter().filter(|s| !line.on(&s.id) && line.has(&s.id));
        for s in current.chain(next) {
            out.push(Running::Queued {
                project_id: page.id.clone(),
                step: s.id.clone(),
                title: s.title.clone(),
                project: name_of(page),
                said: std::mem::take(&mut said),
                held: std::mem::take(&mut held),
                out: !line.on(&s.id) || line.current_over(),
            });
        }
    }
    out
}

/// What the sidebar counts for « Mes tâches »: « Ce qui t'attend » only.
pub(super) fn sidebar_count(ws: &Workspace, me: &str, now: &Now) -> usize {
    waiting(ws, me, now).len()
}

#[cfg(test)]
mod tests;
