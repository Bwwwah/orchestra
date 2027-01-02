//! The loop that moves the sessions along (`Tick`), phase by phase, on a session whose
//! terminal only runs `cat`: no AI, no repository, nothing read from the disk.

use super::*;
use crate::project::StepStatus;

fn ago(secs: u64) -> Instant {
    Instant::now() - Duration::from_secs(secs)
}

/// A workspace with one project that isn't code (no checks to run), and its id.
fn workspace() -> (crate::model::Workspace, String) {
    let mut ws = crate::model::Workspace::default();
    let id = ws.create_page("Site", None);
    let mut pr = crate::project::Project::new("");
    pr.code = Some(false);
    ws.page_mut(&id).unwrap().project = Some(pr);
    (ws, id)
}

/// The Design team's step waits for the person's choice even when the end of the session comes
/// before its mockups are read from the disk, and is never finished without any.
#[test]
fn a_design_session_never_finishes_its_step_by_itself() {
    let (mut ws, id) = workspace();
    let pr = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
    let step = pr.add_step("Dessiner", "moi");
    pr.set_step_team(&step, Some(crate::teams::DESIGN));
    pr.claim_step(&step, "ici#claude-code").unwrap();
    let mut rec = crate::model::RunRecord {
        id: "r".into(),
        project: id.clone(),
        step: step.clone(),
        tool: Agent::ClaudeCode.label().into(),
        ..Default::default()
    };
    let done = StepIssue::Finished;
    let blocked = |i: StepIssue| matches!(i, StepIssue::Blocked(_));
    assert!(blocked(design_issue(&mut ws, &rec, &done, None).0));
    let cut = design_issue(&mut ws, &rec, &StepIssue::Interrupted, None).0;
    assert_eq!(cut, StepIssue::Interrupted);
    // This AI can't bring any: its word is taken.
    rec.tool = Agent::Antigravity.label().into();
    assert_eq!(design_issue(&mut ws, &rec, &done, None).0, done);
    rec.tool = Agent::ClaudeCode.label().into();
    let at = crate::model::now_ms();
    design_issue(&mut ws, &rec, &done, Some(at));
    let pr = |ws: &mut crate::model::Workspace| ws.page_mut(&id).unwrap().project.clone().unwrap();
    assert!(pr(&mut ws).steps[0].awaiting_choice() && ws.inbox.len() == 1);
    assert!(!pr(&mut ws).end_step(&step, "ici#claude-code", &done));
    // Known already: nothing is said twice, nor once others were asked for.
    design_issue(&mut ws, &rec, &done, Some(at));
    assert_eq!(ws.inbox.len(), 1);
    let project = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
    project.ask_other_mockups(&step, "");
    assert!(blocked(design_issue(&mut ws, &rec, &done, Some(at)).0));
}

/// The Tests team's step isn't finished on the AI's word while the screen isn't compared with
/// its mockup, or while a difference is to fix.
#[test]
fn a_tests_session_doesn_t_finish_without_comparing_the_screen() {
    use crate::project::compared_tests::{found, project};
    let (mut ws, id) = workspace();
    let (mut pr, [design, _, tests]) = project();
    pr.claim_step(&tests, "ici#claude-code").unwrap();
    ws.page_mut(&id).unwrap().project = Some(pr);
    let mut rec = crate::model::RunRecord {
        project: id.clone(),
        step: tests.clone(),
        tool: Agent::ClaudeCode.label().into(),
        ..Default::default()
    };
    let blocked = |i: Option<StepIssue>| matches!(i, Some(StepIssue::Blocked(_)));
    assert!(blocked(tests_issue(&ws, &rec)));
    let keep = |ws: &mut crate::model::Workspace, fix: bool| {
        let pr = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
        pr.keep_comparison(&tests, found(&design, &[("Bouton gris", fix)]));
    };
    keep(&mut ws, true);
    assert!(blocked(tests_issue(&ws, &rec)));
    keep(&mut ws, false);
    assert_eq!(tests_issue(&ws, &rec), None);
    // This AI can't compare: its word is taken, and the merge says that nobody did.
    keep(&mut ws, true);
    rec.tool = Agent::Antigravity.label().into();
    assert_eq!(tests_issue(&ws, &rec), None);
}

/// A session on `project` whose turn just ended on the answer `text`.
pub(in crate::app::orch_ui) fn session(project: &str, text: &str) -> LiveRun {
    let mut reader = auto::Reader::on(None);
    reader.turn_over = true;
    reader.last_text = text.into();
    reader.last_growth = Some(ago(10));
    LiveRun {
        id: "r".into(),
        project: project.into(),
        title: "Site".into(),
        agent: Agent::ClaudeCode,
        account: String::new(),
        term: Term::spawn_once("tick", "", "cat", || {}).unwrap(),
        phase: Phase::Working(ago(20)),
        next: None,
        reader,
        since: std::time::SystemTime::now(),
        base: String::new(),
        worktree: String::new(),
        root: "/nowhere/site".into(),
        // Nothing sent to GitHub at the end of a turn.
        person_ships: true,
        limit: 50.0,
        ceiling: Some(80.0),
        pct: 0.0,
        window_pct: 0.0,
        tokens_counted: 0,
        turns: 0,
        max_turns: 10,
        stop: None,
        summarizing: false,
        last_line: String::new(),
        steps_at_start: vec![],
        screen_hash: 0,
        screen_changed: ago(10),
        denials: 0,
        silent: String::new(),
        nudged: false,
        started_wall: 0,
        measured: true,
        quota_reset: None,
        week_at_turn: None,
        week_turn: 0.0,
        endless: None,
        done_streak: 0,
        steps_at_turn: vec![],
        waiting: None,
        hold: Default::default(),
        paused_screen: 0,
        first_prompt: "MISSION".into(),
        steps_done: 0,
        paused_wall: 0,
        budget_micro: None,
        check: None,
        checked: vec![],
        failures: HashMap::new(),
        check_log: Default::default(),
        use_log: Default::default(),
        paused_ms: 0,
        verified_at: String::new(),
        redo: None,
        switch_model: None,
    }
}

fn seen(screen: &str) -> Seen {
    Seen {
        i: 0,
        screen: screen.into(),
        idle: Duration::from_secs(10),
        fig: Figures::default(),
        global: 90.0,
        week_limit: 90.0,
    }
}

/// Run `f` in one frame; what paused and what ended.
fn frame(
    ws: &mut crate::model::Workspace,
    pause: bool,
    f: impl FnOnce(&mut Tick),
) -> (Vec<Paused>, Vec<Finished>) {
    let ctx = egui::Context::default();
    let mut tick = Tick {
        ws,
        dirty_since: &mut None,
        ctx: &ctx,
        now: Instant::now(),
        pause,
        paused: vec![],
        finished: vec![],
    };
    f(&mut tick);
    (tick.paused, tick.finished)
}

#[test]
fn a_turn_that_goes_on_gets_the_next_prompt() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "Une étape faite.\n[[CONTINUER]]");
    let out = frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert_eq!(out, (vec![], vec![]));
    assert!(matches!(r.phase, Phase::Typed(_)));
    assert_eq!((r.turns, r.summarizing), (1, false));
    assert_eq!(r.last_line, "Une étape faite.");
}

#[test]
fn a_turn_still_running_is_left_alone() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "");
    r.reader.turn_over = false;
    let out = frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert_eq!(out, (vec![], vec![]));
    assert!(matches!(r.phase, Phase::Working(_)));
    assert_eq!(r.turns, 0);
}

/// A long turn goes on while the AI works; it is cut once nothing is written any more, or a
/// limit is reached.
#[test]
fn a_long_turn_is_cut_only_when_stuck_or_at_a_limit() {
    let (mut ws, p) = workspace();
    let hours = 3 * 3600;
    let long = |p: &str| {
        let mut r = session(p, "");
        r.reader.turn_over = false;
        r
    };
    let mut r = long(&p);
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(hours)));
    assert!(matches!(r.phase, Phase::Working(_)));
    assert_eq!((r.turns, r.stop.as_ref()), (0, None));

    let mut cut = |mut r: LiveRun, why: Stop| {
        frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(hours)));
        assert_eq!((r.turns, r.summarizing), (1, true));
        assert_eq!(r.stop, Some(why.text()));
    };
    let mut r = long(&p);
    r.reader.last_growth = Some(ago(26 * 60));
    cut(r, Stop::TooLong);
    let mut r = long(&p);
    r.window_pct = 50.0;
    cut(r, Stop::Budget(50.0));
    let mut r = long(&p);
    r.measured = false;
    cut(r, Stop::Unmeasured);
}

/// The case reported: a session of 10 hours took 9 % of a 5-hour window, then 90 % of another.
/// Its ceiling of 95 % holds for one window: the two are never added up against it.
#[test]
fn a_new_window_starts_the_limits_of_a_session_again() {
    let win = |pct: f32, reset: u64| crate::usage::Window {
        label: "5h".into(),
        pct,
        resets_at: Some(reset),
    };
    let (mut ws, p) = workspace();
    let mut r = session(&p, "Je continue.");
    (r.limit, r.ceiling) = (55.0, Some(95.0));
    let meter = r.meter();
    let mut runs = [r];
    let mut last = None;
    let hour = 3_600_000;
    for (at, five) in [
        (1, win(40.0, 5 * hour)),
        (2, win(49.0, 5 * hour)),
        (3, win(1.0, 12 * hour)),
        (4, win(90.0, 12 * hour)),
    ] {
        apply_reading(&mut runs, &meter, &mut last, at, &five);
    }
    let [r] = runs;
    assert_eq!((r.pct, r.window_pct, r.limit), (99.0, 90.0, 95.0));
    let mut stop = |five: Option<f32>| {
        let mut s = seen("");
        (s.global, s.fig.five) = (100.0, five);
        let mut out = None;
        frame(&mut ws, true, |t| out = stop_reason(&t.turn_end(&r, &s, Signal::Continue)));
        out
    };
    // Right after a reset the window's figure is unknown: its own use of this window counts.
    assert_eq!(stop(None), None);
    assert_eq!(stop(Some(90.0)), None);
    assert_eq!(stop(Some(95.0)), Some(Stop::Ceiling(95.0)));
}

/// The mission done: the AI writes its summary, and the session ends with it.
#[test]
fn a_finished_mission_is_summed_up_then_ends() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "[[FINI]]");
    let out = frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert_eq!(out, (vec![], vec![]));
    let why = Stop::MissionDone.text();
    assert!(r.summarizing && matches!(r.phase, Phase::Typed(_)));
    assert_eq!(r.stop.as_ref(), Some(&why));

    frame(&mut ws, true, |t| t.typed(&mut r, &seen(""), ago(1)));
    assert!(matches!(r.phase, Phase::Summary(_)));
    r.reader.turn_over = true;
    r.reader.last_text = "### Fait".into();
    let (_, ended) = frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert_eq!(ended, vec![(0, why, "### Fait".to_string())]);
}

/// A step done: the next one starts from the mission, in a new conversation.
#[test]
fn a_finished_step_opens_a_new_conversation() {
    let (mut ws, p) = workspace();
    let pr = ws.page_mut(&p).unwrap().project.as_mut().unwrap();
    let step = pr.add_step("Technique : une étape", "claude-code");
    pr.set_step_status(&step, StepStatus::Done);
    let mut r = session(&p, "[[CONTINUER]]");
    r.steps_at_start = vec![(step.clone(), false)];
    r.steps_at_turn = vec![step];
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert!(matches!(r.phase, Phase::Starting(_)));
    assert_eq!(r.steps_done, 1);
    assert_eq!(
        r.next,
        Some(format!("{}MISSION", auto::fresh_conversation_note(false)))
    );
}

/// An endless session stops on the steps done since its start, or on too many steps the AI
/// added and left open; below both, it goes on.
#[test]
fn an_endless_session_ends_on_its_steps() {
    let end = |done: usize, open: usize| {
        let (mut ws, p) = workspace();
        let pr = ws.page_mut(&p).unwrap().project.as_mut().unwrap();
        for n in 0..done + open {
            let step = pr.add_step(&format!("Technique : étape {n}"), "claude-code");
            if n < done {
                pr.set_step_status(&step, StepStatus::Done);
            }
        }
        let mut r = session(&p, "[[CONTINUER]]");
        r.started_wall = crate::model::wall_ms();
        r.endless = Some(crate::model::EndConditions {
            steps: Some(2),
            ..Default::default()
        });
        frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
        assert_eq!(r.steps_done, done as u32);
        r.stop
    };
    let most = 2 * auto::SELF_STEPS_MAX as usize;
    assert_eq!(end(1, most), None);
    assert!(end(2, 0).unwrap().contains('2'));
    let too_many = (most + 1).to_string();
    assert!(end(0, most + 1).unwrap().contains(&too_many));
}

/// A comment on the diff of the session « r », sent between two turns.
fn queue_comment(ws: &mut crate::model::Workspace) {
    ws.diff_comments = vec![crate::changes::comments::DiffComment {
        id: "c1".into(),
        run: "r".into(),
        text: "Renomme".into(),
        ..Default::default()
    }];
    ws.queue_diff_comments("r");
}

/// The comments sent between two turns go with the next one, even when the AI had nothing
/// left or was blocked; a session that stops leaves them.
#[test]
fn comments_on_the_diff_go_with_the_next_turn() {
    for said in ["[[CONTINUER]]", "[[FINI]]", "[[BLOQUÉ]]"] {
        let (mut ws, p) = workspace();
        queue_comment(&mut ws);
        let mut r = session(&p, said);
        frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
        assert!(matches!(r.phase, Phase::Typed(_)), "{said}");
        assert!(!r.summarizing && r.stop.is_none(), "{said}");
        assert!(!ws.has_queued_comments("r"), "{said}");
    }

    let (mut ws, p) = workspace();
    queue_comment(&mut ws);
    let mut r = session(&p, "[[CONTINUER]]");
    r.stop = Some("arrêtée à la main".into());
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert!(r.summarizing && ws.has_queued_comments("r"));
}

/// In a new conversation they wait for its prompt; after a question, they go with the answer.
#[test]
fn comments_on_the_diff_go_with_a_new_conversation_or_an_answer() {
    let (mut ws, p) = workspace();
    queue_comment(&mut ws);
    let mut r = session(&p, "");
    r.new_conversation("", "", ago(5));
    assert!(ws.has_queued_comments("r"));
    frame(&mut ws, true, |t| t.starting(&mut r, &seen(""), ago(5)));
    assert!(matches!(r.phase, Phase::Typed(_)) && !ws.has_queued_comments("r"));

    queue_comment(&mut ws);
    let mut r = session(&p, "");
    r.pause(Wait::Question);
    r.resume(&mut ws);
    assert!(matches!(r.phase, Phase::Typed(_)) && !ws.has_queued_comments("r"));
}

/// After a failed check the AI gets the error, even if it said it was done.
#[test]
fn a_failed_check_goes_back_to_the_ai() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "[[FINI]]");
    r.redo = Some("réparer".into());
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert!(matches!(r.phase, Phase::Typed(_)));
    assert_eq!((r.redo, r.stop, r.summarizing), (None, None, false));
}

/// The error of a failed check is its session's, waits in « À traiter », and leaves it once the
/// checks of the same step pass: neither a check of nothing nor another step's settles it.
#[test]
fn a_failed_check_is_settled_by_the_next_one_that_passes() {
    use crate::attention::{Live, Rule};
    use crate::verify::{Failure, Job, Outcome};
    let (mut ws, p) = workspace();
    let pr = ws.page_mut(&p).unwrap().project.as_mut().unwrap();
    let (step, other) = (pr.add_step("Coder", "moi"), pr.add_step("Tester", "moi"));
    // Started again after a limit: still the first session's messages.
    ws.runs = vec![crate::model::RunRecord {
        id: "r".into(),
        goes_on: "r0".into(),
        ..Default::default()
    }];
    let mut r = session(&p, "");
    let mut check = |ws: &mut crate::model::Workspace, step: &str, outcome: Outcome| {
        r.check = Some(Verification {
            job: Job::over(outcome),
            steps: vec![(step.to_string(), "Une étape".into())],
            labels: String::new(),
            queued: false,
            head: String::new(),
        });
        frame(ws, true, |t| t.verifying(&mut r));
    };
    let waits = |ws: &crate::model::Workspace| {
        Rule::new(ws, &Live::default()).waiting(&ws.inbox).len()
    };
    let (command, output) = ("cargo test".to_string(), String::new());
    let failure = Failure { command, timed_out: false, output };
    check(&mut ws, &step, Outcome { failed: Some(failure), ..Default::default() });
    assert_eq!((ws.inbox.len(), ws.inbox[0].session.as_str()), (1, "r0"));
    assert_eq!(waits(&ws), 1);
    let passed = || Outcome { passed: vec!["cargo test".into()], ..Default::default() };
    check(&mut ws, &step, Outcome { skipped: vec!["rien".into()], ..Default::default() });
    check(&mut ws, &other, passed());
    assert_eq!(waits(&ws), 1);
    check(&mut ws, &step, passed());
    assert_eq!(waits(&ws), 0);
    assert!(ws.inbox[0].settled_alone && ws.inbox[0].settled_at > 0);
}

#[test]
fn an_open_question_pauses_only_when_set_so() {
    let (mut ws, p) = workspace();
    ws.notify("question", &p, "?", "A ou B ?", None);
    let mut r = session(&p, "[[CONTINUER]]");
    let (paused, _) = frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert_eq!(
        paused,
        vec![(p.clone(), "Site".to_string(), Wait::Question)]
    );
    assert!(matches!(r.phase, Phase::Waiting));

    let mut r = session(&p, "[[CONTINUER]]");
    let (paused, _) = frame(&mut ws, false, |t| t.running(&mut r, &seen(""), ago(20)));
    assert_eq!(paused, vec![]);
    assert!(matches!(r.phase, Phase::Typed(_)));
}

/// A session whose turn ended with a pause asked by the person, and paused for it.
fn held(ws: &mut crate::model::Workspace, p: &str) -> LiveRun {
    let mut r = session(p, "[[CONTINUER]]");
    r.hold();
    let out = frame(ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    // Nothing for the inbox: the person asked for it.
    assert_eq!(out, (vec![], vec![]));
    assert_eq!((r.waiting, r.turns), (Some(Wait::Hand), 1));
    assert!(matches!(r.phase, Phase::Waiting));
    r
}

/// « Mettre en pause »: the turn under way goes to its end, then nothing is sent until
/// « Reprendre », whatever the screen shows.
#[test]
fn a_pause_by_hand_waits_for_resume() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "");
    r.hold();
    r.reader.turn_over = false;
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert!(matches!(r.phase, Phase::Working(_)));

    let mut r = held(&mut ws, &p);
    r.screen_hash = 7;
    frame(&mut ws, true, |t| t.advance(&mut r, &seen("autre chose")));
    assert_eq!(r.waiting, Some(Wait::Hand));

    r.resume(&mut ws);
    frame(&mut ws, true, |t| t.advance(&mut r, &seen("")));
    assert!(matches!(r.phase, Phase::Typed(_)));
    assert_eq!((r.waiting, r.hold.asked, r.summarizing), (None, false, false));
}

/// Called off before the turn ends: the session goes on as if never asked.
#[test]
fn a_pause_called_off_changes_nothing() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "[[CONTINUER]]");
    r.hold();
    r.resume(&mut ws);
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert!(r.waiting.is_none() && matches!(r.phase, Phase::Typed(_)));
}

/// The pause never keeps a session from stopping: its mission done, a limit, or « Arrêter »
/// during the pause, which goes straight to the summary.
#[test]
fn a_pause_by_hand_never_holds_back_a_stop() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "[[FINI]]");
    r.hold();
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert!(r.waiting.is_none() && r.summarizing);

    let mut r = session(&p, "[[CONTINUER]]");
    r.hold();
    let mut s = seen("");
    s.fig.five = Some(85.0);
    frame(&mut ws, true, |t| t.running(&mut r, &s, ago(20)));
    assert!(r.waiting.is_none() && r.summarizing);

    let mut r = held(&mut ws, &p);
    r.stop = Some("arrêtée à la main".into());
    frame(&mut ws, true, |t| t.advance(&mut r, &seen("")));
    assert!(r.waiting.is_none() && r.summarizing);
    assert_eq!(r.stop.as_deref(), Some("arrêtée à la main"));
}

/// What the turn's end had to do is done on « Reprendre »: the new conversation after a
/// finished step, the error of a failed check, the wait for an answer.
#[test]
fn a_pause_by_hand_loses_nothing() {
    let (mut ws, p) = workspace();
    let pr = ws.page_mut(&p).unwrap().project.as_mut().unwrap();
    let step = pr.add_step("Technique : une étape", "claude-code");
    pr.set_step_status(&step, StepStatus::Done);
    let mut r = session(&p, "[[CONTINUER]]");
    r.steps_at_start = vec![(step.clone(), false)];
    r.steps_at_turn = vec![step];
    r.hold();
    frame(&mut ws, true, |t| t.running(&mut r, &seen(""), ago(20)));
    assert!(r.next.is_none());
    r.resume(&mut ws);
    frame(&mut ws, true, |t| t.advance(&mut r, &seen("")));
    assert!(matches!(r.phase, Phase::Starting(_)));
    assert_eq!(
        r.next,
        Some(format!("{}MISSION", auto::fresh_conversation_note(false)))
    );

    // Paused past the cache's life with an error to repair: both in a new conversation.
    let mut r = held(&mut ws, &p);
    r.redo = Some("réparer".into());
    r.paused_wall -= CACHE_LIFE_MS + 1000;
    r.resume(&mut ws);
    frame(&mut ws, true, |t| t.advance(&mut r, &seen("")));
    assert!(r.redo.is_none() && r.paused_ms > CACHE_LIFE_MS);
    assert!(r.next.unwrap().contains("réparer"));

    // A question asked meanwhile, or during the turn, still waits for its answer.
    let mut r = held(&mut ws, &p);
    ws.notify("question", &p, "?", "A ou B ?", None);
    r.resume(&mut ws);
    let (paused, _) = frame(&mut ws, true, |t| t.advance(&mut r, &seen("")));
    assert_eq!(paused.len(), 1);
    assert_eq!(r.waiting, Some(Wait::Question));
}

#[test]
fn a_permission_is_waited_for_or_refused() {
    let (mut ws, p) = workspace();
    let s = seen("Bash command\nDo you want to proceed?");
    let mut r = session(&p, "");
    let (paused, _) = frame(&mut ws, true, |t| t.running(&mut r, &s, ago(20)));
    assert_eq!(paused.len(), 1);
    assert_eq!(r.waiting, Some(Wait::Permission));

    let mut r = session(&p, "");
    let (paused, _) = frame(&mut ws, false, |t| t.running(&mut r, &s, ago(20)));
    assert_eq!(paused, vec![]);
    assert!(matches!(r.phase, Phase::Denied(_)));
    assert_eq!((r.denials, r.last_line), (1, refused_line()));
}

/// A screen still for 3 minutes with nothing written: the silence is said, not a refusal.
#[test]
fn a_silence_is_not_a_refusal() {
    let (mut ws, p) = workspace();
    let mut s = seen("…");
    s.idle = Duration::from_secs(200);
    let mut r = session(&p, "");
    r.reader.turn_over = false;
    r.reader.last_growth = None;
    frame(&mut ws, false, |t| t.running(&mut r, &s, ago(200)));
    assert!(matches!(r.phase, Phase::Denied(_)));
    assert_eq!(r.denials, 0);
    assert!(!r.silent.is_empty() && r.last_line == r.silent);
}

/// The subscription's own limit: no summary, and the time it starts again is kept.
#[test]
fn the_subscription_limit_ends_the_session() {
    let (mut ws, p) = workspace();
    let mut r = session(&p, "");
    r.reader.limit_hit = Some("limit".into());
    let mut s = seen("");
    let reset = crate::model::wall_ms() + 7_200_000;
    s.fig.five_reset = Some(reset);
    let (_, ended) = frame(&mut ws, true, |t| t.running(&mut r, &s, ago(20)));
    let why = Stop::SubscriptionLimit.text();
    assert_eq!(ended, vec![(0, why.clone(), String::new())]);
    assert_eq!((r.quota_reset, r.stop), (Some(reset), Some(why)));
}

/// Written to from another screen: only during a turn, never over a question of the AI.
#[test]
fn another_screen_writes_to_the_ai_only_while_it_works() {
    let shows = |r: &LiveRun, words: &str| {
        let end = Instant::now() + Duration::from_secs(10);
        while !r.term.text().contains(words) {
            assert!(Instant::now() < end, "« {words} » never shown");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let mut r = session("p", "");
    assert!(r.tell("trop tard").is_err(), "its turn is over");
    r.reader.turn_over = false;
    r.waiting = Some(Wait::Hand);
    assert!(r.tell("en pause").is_err());
    r.waiting = None;
    assert_eq!(r.tell("plus grand"), Ok(()));
    shows(&r, "plus grand");
    r.term.write(b"Do you want to proceed?\r");
    shows(&r, "Do you want to proceed?");
    assert!(r.tell("oui").is_err(), "it would answer the question");
    let text = r.term.text();
    assert!(!text.contains("trop tard") && !text.contains("en pause") && !text.contains("oui"));
}

/// The folder's trust is never given for the person; a start that lasts ends the session.
#[test]
fn a_start_asks_for_trust_types_the_prompt_or_gives_up() {
    let (mut ws, p) = workspace();
    let trust = seen("Do you trust the files in this folder?");
    let mut r = session(&p, "");
    let (paused, _) = frame(&mut ws, true, |t| t.starting(&mut r, &trust, ago(5)));
    assert_eq!(paused.len(), 1);
    assert_eq!(r.waiting, Some(Wait::Trust));

    let mut r = session(&p, "");
    let (_, ended) = frame(&mut ws, false, |t| t.starting(&mut r, &trust, ago(5)));
    assert_eq!(ended.len(), 1);
    assert!(ended[0].1.contains("/nowhere/site"));

    let mut r = session(&p, "");
    r.next = Some("MISSION".into());
    frame(&mut ws, true, |t| t.starting(&mut r, &seen(""), ago(5)));
    assert!(r.next.is_none() && matches!(r.phase, Phase::Typed(_)));

    let (_, ended) = frame(&mut ws, true, |t| t.starting(&mut r, &seen(""), ago(91)));
    assert_eq!(ended.len(), 1);
}
