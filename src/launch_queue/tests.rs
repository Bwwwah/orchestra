//! Each rule of the queue, on sessions that are only their records: none is started.

use super::*;

const HOUR: u64 = 3_600_000;

/// The project « p », its line, and what its sessions left.
struct World {
    pr: Project,
    ids: Vec<String>,
    runs: Vec<RunRecord>,
    inbox: Vec<InboxMsg>,
    merging: Vec<String>,
    busy: bool,
    asks: bool,
    wall: u64,
    queue: Queue,
}

impl World {
    /// The open tasks `titles`, all in the line.
    fn new(titles: &[&str]) -> World {
        let mut pr = Project::new("/tmp/p");
        let ids: Vec<String> = titles.iter().map(|t| pr.add_step(t, "moi")).collect();
        let mut queue = Queue::default();
        // Added in another order than the project's.
        let tasks = ids.iter().rev().map(|id| Queued {
            task: id.clone(),
            agent: Some(Agent::Codex),
            at: 1,
        });
        assert_eq!(queue.add("p", tasks.collect()), titles.len());
        World {
            pr,
            ids,
            runs: vec![],
            inbox: vec![],
            merging: vec![],
            busy: false,
            asks: false,
            wall: 1_000_000,
            queue,
        }
    }

    fn line(&mut self) -> &mut Line {
        self.queue.line_mut("p").unwrap()
    }

    fn advance(&mut self) -> Option<Next> {
        let seen = Seen {
            project: "p",
            pr: &self.pr,
            runs: &self.runs,
            inbox: &self.inbox,
            busy: self.busy,
            asks: self.asks,
            merging: &self.merging,
            me: "moi",
            computer: "ici",
            wall: self.wall,
        };
        self.queue.lines.get_mut("p").unwrap().advance(&seen)
    }

    /// The line starts the task `i`, and its session goes on.
    fn starts(&mut self, i: usize) {
        match self.advance() {
            Some(Next::Start(q)) => assert_eq!(q.task, self.ids[i]),
            other => panic!("{other:?}"),
        }
        self.line().started();
        self.session(i);
        assert_eq!(self.advance(), None);
    }

    /// A session on the task `i`, live.
    fn session(&mut self, i: usize) {
        self.runs.push(RunRecord {
            id: format!("r{}", self.runs.len()),
            project: "p".into(),
            step: self.ids[i].clone(),
            started: crate::model::now_ms(),
            ..Default::default()
        });
        self.busy = true;
    }

    /// That session is over.
    fn ends(&mut self, how: How, work: bool) {
        self.busy = false;
        let rec = self.runs.last_mut().unwrap();
        rec.outcome = "arrêtée à la main".into();
        if how == How::Finished {
            let task = rec.step.clone();
            self.pr.set_step_status(&task, StepStatus::Done);
        }
        let rec = rec.clone();
        self.queue.ended(&rec, Ended { how, work });
    }

    fn stopped(&mut self) -> String {
        match self.advance() {
            Some(Next::Stop { why, .. }) => {
                assert_eq!(self.line().hold, Some(Hold::Stopped(why.clone())));
                assert_eq!(self.advance(), None, "said once");
                why
            }
            other => panic!("{other:?}"),
        }
    }
}

fn failed() -> How {
    How::Failed { why: "arrêtée à la main".into() }
}

/// Its session is over: the line goes on with what doesn't wait for the choice.
#[test]
fn mockups_to_choose_only_hold_back_what_follows_them() {
    let mut w = World::new(&["Dessiner", "Coder", "Autre"]);
    let group = w.pr.add_group("Export", None);
    let (design, dev) = (w.ids[0].clone(), w.ids[1].clone());
    assert!(w.pr.set_step_group(&design, Some(&group), &[]));
    assert!(w.pr.set_step_group(&dev, Some(&group), std::slice::from_ref(&design)));
    w.starts(0);
    w.pr.await_choice(&design, "ici");
    assert_eq!(w.advance(), None, "its session goes on");
    w.busy = false;
    let rec = w.runs.last_mut().unwrap();
    rec.outcome = "mission terminée".into();
    let rec = rec.clone();
    w.queue.ended(&rec, Ended { how: How::Finished, work: false });
    w.starts(2);
    w.ends(How::Finished, false);
    assert_eq!(w.advance(), None);
    assert!(w.line().now.contains("Dessiner"), "{}", w.line().now);
    w.pr.go_without_mockup(&design);
    w.starts(1);
}

#[test]
fn one_task_at_a_time_in_the_projects_order() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    assert_eq!(w.line().tasks.len(), 1);
    let next = w.ids[1].clone();
    assert_eq!(w.line().tasks[0].task, next);
    w.ends(How::Finished, false);
    w.starts(1);
    w.ends(How::Finished, false);
    assert_eq!(w.advance(), None);
    assert!(w.line().is_empty());
}

#[test]
fn two_projects_go_on_together() {
    let (mut a, mut b) = (World::new(&["A"]), World::new(&["B"]));
    let other = b.queue.lines.remove("p").unwrap();
    a.queue.lines.insert("q".into(), other);
    a.starts(0);
    let seen = Seen {
        project: "q",
        pr: &b.pr,
        runs: &a.runs,
        inbox: &[],
        busy: false,
        asks: false,
        merging: &[],
        me: "moi",
        computer: "ici",
        wall: 0,
    };
    let next = a.queue.lines.get_mut("q").unwrap().advance(&seen);
    assert!(matches!(next, Some(Next::Start(q)) if q.task == b.ids[0]));
}

#[test]
fn the_next_one_waits_for_the_work_to_be_merged() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    w.ends(How::Finished, true);
    w.merging = vec!["r0".into()];
    assert_eq!(w.advance(), None);
    assert!(w.line().now.contains("en cours de fusion"));
    // The person's to merge.
    w.merging.clear();
    assert_eq!(w.advance(), None);
    assert!(w.line().now.contains("soit fusionné"));
    w.runs[0].closed = "fusionné".into();
    w.starts(1);
}

#[test]
fn a_merge_that_fails_stops_the_line_until_it_is_made() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    w.ends(How::Finished, true);
    let rec = w.runs[0].clone();
    assert!(w.queue.failed(&rec, "conflit".into()).is_some());
    assert!(w.queue.failed(&rec, "conflit".into()).is_none(), "said once");
    assert_eq!(w.advance(), None);
    // Sent on: the work is still to merge.
    w.line().act(&Act::Resume);
    assert_eq!(w.advance(), None);
    assert!(w.line().now.contains("soit fusionné"));
    w.runs[0].closed = "fusionné".into();
    w.starts(1);
    // Another session's merge isn't the line's.
    assert!(w.queue.failed(&rec, "conflit".into()).is_none());
}

#[test]
fn work_discarded_stops_the_line() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    w.ends(How::Finished, true);
    w.runs[0].closed = "abandonné".into();
    assert!(w.stopped().contains("abandonné"));
    w.line().act(&Act::Resume);
    w.starts(1);
}

#[test]
fn a_question_stops_the_line_but_not_its_session() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    let question = |at: u64| InboxMsg {
        kind: "question".into(),
        project: "p".into(),
        at,
        ..Default::default()
    };
    w.inbox = vec![question(1)];
    assert_eq!(w.advance(), None, "asked before this session");
    w.inbox.push(question(crate::model::now_ms()));
    assert!(w.stopped().contains("question"));
    // Sent on without an answer: this session's question no longer stops it.
    w.line().act(&Act::Resume);
    assert_eq!(w.advance(), None);
    assert_eq!(w.line().hold, None);
    // But its failure does, even so.
    w.ends(failed(), false);
    w.stopped();
}

/// The session went on once the question was answered.
#[test]
fn a_task_done_and_merged_leaves_a_stopped_line() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    w.asks = true;
    w.stopped();
    w.ends(How::Finished, true);
    assert_eq!(w.advance(), None);
    assert!(w.line().current.is_some(), "still to merge");
    w.runs[0].closed = "fusionné".into();
    assert_eq!(w.advance(), None);
    assert!(w.line().current.is_none());
    assert_eq!(w.line().hold, Some(Hold::Paused));
    assert_eq!(w.line().tasks.len(), 1);
    w.asks = false;
    w.line().act(&Act::Resume);
    w.starts(1);
}

/// It reaches the person only if the responder can't answer it.
#[test]
fn a_question_with_the_responder_stops_nothing() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    w.inbox.push(InboxMsg {
        kind: "question".into(),
        project: "p".into(),
        at: crate::model::now_ms(),
        triage: crate::model::TRIAGE_RUNNING.into(),
        ..Default::default()
    });
    assert_eq!(w.advance(), None);
    assert_eq!(w.line().hold, None);
    assert!(w.line().now.contains("Une autre IA"));
    w.inbox[0].triage = crate::model::TRIAGE_ANSWERED.into();
    w.inbox[0].answer = "B".into();
    assert_eq!(w.advance(), None);
    assert_eq!((w.line().hold.clone(), w.line().now.as_str()), (None, ""));
    w.inbox[0].triage = crate::model::TRIAGE_CHOICE.into();
    w.inbox[0].answer.clear();
    assert!(w.stopped().contains("question"));
}

#[test]
fn a_question_in_the_terminal_stops_the_line_too() {
    let mut w = World::new(&["A"]);
    w.starts(0);
    w.asks = true;
    assert!(w.stopped().contains("question"));
}

#[test]
fn a_session_that_fails_or_is_stopped_stops_the_line() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    w.ends(failed(), true);
    assert_eq!(w.stopped(), "arrêtée à la main");
    // « Reprendre » gives the task another session.
    w.line().act(&Act::Resume);
    w.starts(0);
    // Over, but the task isn't finished (its checks failed).
    w.ends(How::Finished, false);
    let id = w.ids[0].clone();
    w.pr.set_step_status(&id, StepStatus::Todo);
    assert!(w.stopped().contains("la tâche ne l'est pas"));
}

#[test]
fn a_limit_makes_the_line_wait_for_it() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    let until = w.wall + HOUR;
    w.ends(How::Limit { until }, false);
    assert_eq!(w.advance(), None);
    assert_eq!(w.line().hold, None);
    assert!(w.line().now.starts_with("Limite de l'abonnement atteinte"));
    // Paused then sent on: the limit still holds.
    w.line().act(&Act::Pause);
    w.line().act(&Act::Resume);
    assert_eq!(w.advance(), None);
    w.wall = until;
    w.starts(0);
}

/// Orchestra starts that session again itself: the line follows the new one.
#[test]
fn a_planned_restart_is_followed() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    w.ends(How::Limit { until: 0 }, false);
    w.runs[0].resume_at = w.wall + HOUR;
    assert_eq!(w.advance(), None);
    assert!(w.line().now.starts_with("Limite de l'abonnement atteinte"));
    w.runs[0].resume_at = 0;
    w.session(0);
    assert_eq!(w.advance(), None);
    w.ends(How::Finished, false);
    w.starts(1);
}

/// The limit came once the task was done: its work is integrated like the others'.
#[test]
fn a_task_done_at_the_limit_is_not_done_again() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    let id = w.ids[0].clone();
    w.pr.set_step_status(&id, StepStatus::Done);
    w.ends(How::Limit { until: 0 }, true);
    assert_eq!(w.advance(), None);
    assert!(w.line().now.contains("soit fusionné"));
    w.runs[0].closed = "fusionné".into();
    w.starts(1);
}

#[test]
fn a_start_refused_by_a_limit_waits_and_is_said_once() {
    let mut w = World::new(&["A"]);
    let wall = w.wall;
    let refuse = |w: &mut World, wall: u64| {
        assert!(matches!(w.advance(), Some(Next::Start(_))));
        w.line().refused(Refusal::Limit("la réserve est atteinte".into()), wall)
    };
    assert!(refuse(&mut w, wall).is_some());
    assert_eq!((w.line().hold.clone(), w.line().tasks.len()), (None, 1));
    assert_eq!(w.advance(), None, "not at once");
    assert_eq!(w.line().now, "En attente : la réserve est atteinte.");
    w.wall += LOOK_AGAIN_MS;
    let wall = w.wall;
    assert!(refuse(&mut w, wall).is_none());
    w.wall += LOOK_AGAIN_MS;
    w.starts(0);
    assert_eq!(w.line().tasks.len(), 0);
}

#[test]
fn another_refusal_stops_the_line_and_keeps_the_task() {
    let mut w = World::new(&["A"]);
    assert!(matches!(w.advance(), Some(Next::Start(_))));
    let told = w.line().refused(Refusal::Other("pas de dossier".into()), 0);
    assert!(matches!(told, Some(Next::Stop { task, .. }) if task == w.ids[0]));
    assert_eq!(w.line().tasks.len(), 1);
    assert_eq!(w.advance(), None);
}

#[test]
fn a_subtask_keeps_its_turn_until_the_other_team_is_done() {
    let mut w = World::new(&["Coder", "Tester", "Autre"]);
    let g = w.pr.add_group("Demande", None);
    let (code, test) = (w.ids[0].clone(), w.ids[1].clone());
    assert!(w.pr.set_step_group(&code, Some(&g), &[]));
    assert!(w.pr.set_step_group(&test, Some(&g), std::slice::from_ref(&code)));
    // « Coder » isn't in the line: « Tester » waits, « Autre » goes.
    w.line().act(&Act::Remove(code.clone()));
    w.starts(2);
    w.ends(How::Finished, false);
    assert_eq!(w.advance(), None);
    assert_eq!(w.line().now, "« Tester » attend « Coder ».");
    w.pr.set_step_status(&code, StepStatus::Done);
    w.starts(1);
}

#[test]
fn another_session_of_the_project_goes_first() {
    let mut w = World::new(&["A"]);
    w.busy = true;
    assert_eq!(w.advance(), None);
    assert!(w.line().now.contains("autre session"));
    w.busy = false;
    w.starts(0);
}

#[test]
fn a_task_finished_or_gone_leaves_the_line() {
    let mut w = World::new(&["A", "B", "C"]);
    let id = w.ids[0].clone();
    w.pr.set_step_status(&id, StepStatus::Done);
    w.pr.steps.retain(|s| s.title != "B");
    w.starts(2);
    assert!(w.line().tasks.is_empty());
}

#[test]
fn a_project_without_autonomous_work_starts_nothing() {
    let mut w = World::new(&["A"]);
    w.pr.set_module(Module::Autonomous, Some(false));
    w.stopped();
    let mut w = World::new(&["A"]);
    w.pr.read_only = true;
    w.stopped();
}

#[test]
fn the_person_pauses_and_takes_tasks_out() {
    let mut w = World::new(&["A", "B"]);
    w.starts(0);
    let (a, b) = (w.ids[0].clone(), w.ids[1].clone());
    w.line().act(&Act::Remove(a.clone()));
    assert!(w.line().on(&a), "its session is live");
    w.line().act(&Act::Pause);
    w.ends(How::Finished, false);
    assert_eq!(w.advance(), None);
    w.line().act(&Act::Remove(b));
    w.line().act(&Act::Remove(a));
    assert!(w.line().is_empty());
}

#[test]
fn a_task_joins_the_line_once() {
    let mut w = World::new(&["A"]);
    let again = |w: &World| vec![Queued { task: w.ids[0].clone(), ..Default::default() }];
    let q = again(&w);
    assert_eq!(w.queue.add("p", q), 0);
    w.starts(0);
    let q = again(&w);
    assert_eq!(w.queue.add("p", q), 0, "at work");
}

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Tmp {
        let dir = std::env::temp_dir().join(format!("orchestra-queue-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join("launch-queue.json")
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn once_orchestra_was_closed_the_line_waits_for_a_click() {
    let tmp = Tmp::new();
    let mut w = World::new(&["A", "B"]);
    w.queue.file = tmp.file();
    w.starts(0);
    w.queue.save().unwrap();
    // Closed: the session is cut (`first_tick`).
    w.runs[0].outcome = "interrompue (Orchestra fermé)".into();
    w.busy = false;
    w.queue = Queue::read(&tmp.file());
    assert_eq!(w.line().hold, Some(Hold::Paused));
    assert_eq!(w.line().tasks[0].agent, Some(Agent::Codex));
    assert!(!w.queue.moves());
    assert_eq!(w.advance(), None);
    w.line().act(&Act::Resume);
    w.starts(0);
    // Why it had stopped is kept.
    w.ends(failed(), false);
    w.stopped();
    w.queue.save().unwrap();
    w.queue = Queue::read(&tmp.file());
    assert_eq!(w.line().hold, Some(Hold::Stopped("arrêtée à la main".into())));
}

#[test]
fn nothing_is_written_without_a_queue_and_an_empty_line_goes() {
    let tmp = Tmp::new();
    let mut q = Queue::read(&tmp.file());
    q.save().unwrap();
    assert!(!tmp.file().exists());
    q.add("p", vec![Queued { task: "a".into(), ..Default::default() }]);
    q.save().unwrap();
    assert!(tmp.file().exists());
    q.line_mut("p").unwrap().act(&Act::Remove("a".into()));
    q.save().unwrap();
    assert!(q.line("p").is_none());
    assert!(Queue::read(&tmp.file()).projects().is_empty());
}

#[test]
fn the_file_is_read_whatever_another_version_wrote() {
    let tmp = Tmp::new();
    let json = r#"{"later": 1, "projects": {
        "p": {"tasks": [{"task": "a"}, {"task": "b", "agent": "from_the_future", "at": "?"}, 3],
              "current": {"queued": 4}, "hold": {"from_the_future": 1}, "until": null},
        "q": 5, "r": {"tasks": null}}}"#;
    std::fs::write(tmp.file(), json).unwrap();
    let q = Queue::read(&tmp.file());
    assert_eq!(q.projects(), ["p"]);
    let line = q.line("p").unwrap();
    assert_eq!(line.tasks.len(), 2);
    assert_eq!((line.tasks[1].agent, line.tasks[1].at), (None, 0));
    assert_eq!((line.current.clone(), line.hold.clone()), (None, Some(Hold::Paused)));
    for broken in ["", "[1]", "{", r#"{"projects": null}"#] {
        std::fs::write(tmp.file(), broken).unwrap();
        assert!(Queue::read(&tmp.file()).projects().is_empty(), "{broken}");
    }
}
