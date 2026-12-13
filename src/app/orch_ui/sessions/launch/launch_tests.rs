//! What refuses a session, and what is drawn from one ready to start: no AI, no repository.

use super::super::tick_tests::session;
use super::*;

/// A project with the open steps `titles`.
fn project(titles: &[&str]) -> Project {
    let mut pr = Project::new("");
    for t in titles {
        pr.add_step(t, "moi");
    }
    pr
}

fn launch(agent: Agent) -> Launch<'static> {
    Launch::new("p", agent, 50.0)
}

/// A session of `l` on `pr`, its copy on the branch `branch`.
fn start<'a>(l: Launch<'a>, pr: &'a Project, branch: &str) -> Start<'a> {
    Start {
        agent: l.agent,
        commits: l.commits,
        l,
        pr,
        title: "Site".into(),
        account: None,
        space_ai: None,
        picked: Picked {
            model: "opus".into(),
            reason: "choisi".into(),
            saving: Default::default(),
            difficulty: "moyen · étape ordinaire".into(),
        },
        ceiling: 50.0,
        limit: 20.0,
        copy: auto::Copy {
            root: "/nowhere/site".into(),
            worktree: "/nowhere/copy".into(),
            branch: branch.into(),
            base: "abc".into(),
        },
        craft: vec![],
    }
}

#[test]
fn a_project_without_folder_is_refused() {
    let mut pr = project(&[]);
    assert!(folder_of(&pr).unwrap_err().contains("dossier"));
    pr.folder = "  /nowhere/site ".into();
    assert_eq!(folder_of(&pr).unwrap(), "/nowhere/site");
}

#[test]
fn a_session_needs_an_open_step_unless_endless() {
    let mut pr = project(&["A"]);
    assert!(launch(Agent::ClaudeCode).aim(&pr).is_ok());
    pr.steps[0].status = StepStatus::Done;
    let no = launch(Agent::ClaudeCode).aim(&pr).unwrap_err();
    assert!(no.starts_with("aucune étape ouverte"), "{no}");
    let endless = Launch {
        endless: Some(Default::default()),
        ..launch(Agent::ClaudeCode)
    };
    assert!(endless.aim(&pr).is_ok());
}

/// Sent on one step: only that one is seen, and its own AI does it.
#[test]
fn a_session_on_one_step_takes_its_ai() {
    let mut pr = project(&["A", "B"]);
    pr.steps[1].agent = Some(Agent::Codex);
    let id = pr.steps[1].id.clone();
    let one = Launch {
        step: Some(&id),
        ..launch(Agent::ClaudeCode)
    };
    let aim = one.aim(&pr).unwrap();
    assert_eq!(aim.steps.len(), 1);
    assert_eq!(one.ai(&aim).unwrap().0, Agent::Codex);
    let gone = Launch {
        step: Some("gone"),
        ..launch(Agent::ClaudeCode)
    };
    assert!(
        gone.aim(&pr)
            .unwrap_err()
            .starts_with("cette étape est terminée")
    );
}

#[test]
fn steps_of_another_ai_only_stop_a_usual_session() {
    let mut pr = project(&["A"]);
    pr.steps[0].agent = Some(Agent::Codex);
    let no = launch(Agent::ClaudeCode).ai(&pr).unwrap_err();
    assert!(no.starts_with("aucune étape pour Claude Code"), "{no}");
    assert!(launch(Agent::Codex).ai(&pr).is_ok());
    let fix = Launch {
        fix: true,
        ..launch(Agent::ClaudeCode)
    };
    assert!(fix.ai(&pr).is_ok());
}

#[test]
fn the_same_work_is_not_started_twice() {
    let pr = project(&["A"]);
    let id = pr.steps[0].id.clone();
    let runs = [session("p", "")];
    let same = launch(Agent::ClaudeCode);
    let no = same.not_running(&pr, Agent::ClaudeCode, &runs, &[]);
    assert!(no.unwrap_err().starts_with("une session tourne déjà"));
    // Another AI goes in parallel, but not on the step the first one was sent on.
    let other = Launch {
        step: Some(&id),
        ..launch(Agent::Codex)
    };
    assert!(other.not_running(&pr, Agent::Codex, &runs, &[]).is_ok());
    let rec = crate::model::RunRecord {
        id: "r".into(),
        step: id.clone(),
        ..Default::default()
    };
    let no = other.not_running(&pr, Agent::Codex, &runs, &[rec]);
    assert!(no.unwrap_err().starts_with("une session travaille déjà"));
}

#[test]
fn the_limits_refuse_or_give_the_share_left() {
    let o = crate::model::OrchSettings::default();
    let a = Agent::ClaudeCode;
    let global = o.five_limit(a);
    let five = |f: f32| Figures {
        five: Some(f),
        ..Default::default()
    };
    let no = room(a, five(global), &o, 50.0).unwrap_err();
    assert!(no.starts_with("la limite de Claude Code"), "{no}");
    let no = room(a, five(30.0), &o, 20.0).unwrap_err();
    assert!(no.starts_with("le plafond choisi (20 %)"), "{no}");
    let week = Figures {
        week: Some(o.week_limit_of(a)),
        ..Default::default()
    };
    let no = room(a, week, &o, 50.0).unwrap_err();
    assert!(no.starts_with("la réserve minimum"), "{no}");
    assert_eq!(room(a, five(30.0), &o, 50.0), Ok((50.0, 20.0)));
    // At the limit: kept as 100 %, to follow it when it changes.
    assert_eq!(room(a, five(30.0), &o, global), Ok((100.0, 70.0)));
    assert_eq!(room(a, Figures::default(), &o, 500.0), Ok((100.0, 100.0)));
}

#[test]
fn an_ai_that_is_not_plugged_in_is_refused() {
    let no = usable(Agent::ClaudeCode, &[]).unwrap_err();
    assert!(no.starts_with("Claude Code n'est pas branché"), "{no}");
}

#[test]
fn the_options_of_the_space_go_around_the_command() {
    let run = crate::space::SpaceAiRun {
        env: vec![],
        args: vec!["-a".into()],
        late_args: vec!["-z".into()],
    };
    let q = crate::sessions::launch_quote;
    assert_eq!(
        with_space_options("codex --x".into(), &run),
        format!("codex {} --x {}", q("-a"), q("-z"))
    );
    // Only Codex takes options after its name.
    assert_eq!(
        with_space_options("claude --x".into(), &run),
        format!("claude --x {}", q("-z"))
    );
}

/// The record keeps what starts the session again: on one step, only what completes it.
#[test]
fn the_mission_kept_is_the_one_given_back() {
    let usual = launch(Agent::ClaudeCode).missions();
    assert_eq!(usual, (default_mission().into(), default_mission().into()));
    let one = Launch {
        step: Some("s1"),
        mission: " vite ",
        ..launch(Agent::ClaudeCode)
    };
    let (kept, given) = one.missions();
    assert_eq!(kept, "vite");
    assert_eq!(given, auto::step_mission("s1", "vite"));
}

#[test]
fn the_record_and_the_live_state_say_the_same() {
    let mut pr = project(&["A", "B"]);
    pr.steps[0].status = StepStatus::Done;
    let l = Launch {
        person_ships: true,
        ..launch(Agent::ClaudeCode)
    };
    let s = start(l, &pr, "dev");
    let rec = s.record("r", "M".into());
    assert_eq!((rec.limit, rec.ceiling), (20.0, 50.0));
    assert_eq!((rec.branch.as_str(), rec.mission.as_str()), ("dev", "M"));
    assert_eq!(rec.model_reason, "choisi");
    assert!(rec.person_ships && rec.commits_allowed && rec.outcome.is_empty());
    let term = Term::spawn_once("launch", "", "cat", || {}).unwrap();
    let live = s.live("r".into(), term, "PROMPT".into(), &Default::default());
    assert_eq!((&live.id, &live.project), (&rec.id, &rec.project));
    assert_eq!((live.limit, live.ceiling), (20.0, Some(50.0)));
    assert_eq!(live.next.as_deref(), Some("PROMPT"));
    assert_eq!(live.first_prompt, "PROMPT");
    assert!(matches!(live.phase, Phase::Starting(_)));
    let done: Vec<bool> = live.steps_at_start.iter().map(|(_, d)| *d).collect();
    assert_eq!(done, [true, false]);
    assert_eq!(live.steps_at_turn.len(), 2);
    assert_eq!(
        (live.base.as_str(), live.verified_at.as_str()),
        ("abc", "abc")
    );
    assert_eq!(live.last_line, "Démarrage de Claude Code…");
}

/// The space's own AI has its model: none is named.
#[test]
fn the_ai_of_the_space_is_given_no_model() {
    let pr = project(&["A"]);
    let mut s = start(launch(Agent::ClaudeCode), &pr, "b");
    assert_eq!(s.model(), "opus");
    s.space_ai = Some(Default::default());
    assert_eq!(s.model(), "");
    assert_eq!(s.record("r", String::new()).model, "");
}

#[test]
fn the_prompt_only_has_the_rules_of_this_session() {
    let pr = project(&["A"]);
    let ws = crate::model::Workspace::default();
    let plain = start(launch(Agent::ClaudeCode), &pr, "dev").prompt(&ws, "MISSION");
    assert!(plain.contains("MISSION"));
    assert!(!plain.contains(&auto::ships_rule()) && !plain.contains("MODE SANS FIN"));
    let l = Launch {
        person_ships: true,
        endless: Some(Default::default()),
        ..launch(Agent::ClaudeCode)
    };
    let full = start(l, &pr, "dev").prompt(&ws, "MISSION");
    assert!(full.contains(&auto::ships_rule()) && full.contains("MODE SANS FIN"));
}
