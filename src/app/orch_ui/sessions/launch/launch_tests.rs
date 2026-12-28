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
        team: None,
    }
}

/// The team `dev` of a space, with the AI `agent` on the account `account`.
fn dev(agent: Agent, account: &str) -> crate::model::Team {
    crate::model::Team {
        id: "dev".into(),
        name: "Développement".into(),
        members: vec![crate::model::TeamMember {
            ai: agent.ai().key().into(),
            account: account.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A team's step starts the team's AI, on the step alone as on the whole project; the AI
/// the person chose for the step still wins.
#[test]
fn a_teams_step_takes_the_ai_of_the_team() {
    let teams = [dev(Agent::Codex, "")];
    let mut pr = project(&["A"]);
    pr.steps[0].team_id = Some("dev".into());
    let id = pr.steps[0].id.clone();
    let seen = |l: &Launch, pr: &Project| {
        let aim = l.aim(pr).unwrap();
        let aim = crate::team_ai::entrusted(aim, &teams, l.agent, &[]);
        l.ai(&aim).map(|(a, _)| a)
    };
    let one = Launch {
        step: Some(&id),
        ..launch(Agent::ClaudeCode)
    };
    assert_eq!(seen(&one, &pr), Ok(Agent::Codex));
    // On the whole project, another AI finds nothing of its own to do.
    assert!(seen(&launch(Agent::ClaudeCode), &pr).is_err());
    assert_eq!(seen(&launch(Agent::Codex), &pr), Ok(Agent::Codex));
    pr.steps[0].agent = Some(Agent::ClaudeCode);
    assert_eq!(seen(&one, &pr), Ok(Agent::ClaudeCode));
}

/// The team is the one of the step taken first by this AI, even on a branch of its own.
#[test]
fn the_first_team_is_the_one_of_the_step_taken() {
    let mut ws = crate::model::Workspace {
        teams: vec![dev(Agent::Codex, "travail")],
        ..Default::default()
    };
    let mut pr = project(&["A", "B"]);
    pr.steps[1].team_id = Some("dev".into());
    let (a, b) = (pr.steps[0].id.clone(), pr.steps[1].id.clone());
    let mut page = crate::model::Page::new("Site", None);
    page.id = "p".into();
    page.project = Some(pr);
    ws.pages.push(page);
    let team = |ws: &crate::model::Workspace, step: Option<&str>| {
        first_team(ws, Agent::Codex, "p", step).map(|t| t.id.clone())
    };
    assert_eq!(team(&ws, None), None, "A comes first");
    assert_eq!(team(&ws, Some(&a)), None);
    assert_eq!(team(&ws, Some(&b)).as_deref(), Some("dev"));
    let steps = &mut ws.pages[0].project.as_mut().unwrap().steps;
    steps[0].status = StepStatus::Done;
    assert_eq!(team(&ws, None).as_deref(), Some("dev"));
    ws.pages[0].project.as_mut().unwrap().steps[1].branch = "essai".into();
    assert_eq!(team(&ws, Some(&b)).as_deref(), Some("dev"));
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
    let usual = launch(Agent::ClaudeCode).missions(&project(&[]));
    assert_eq!(usual, (default_mission().into(), default_mission().into()));
    let one = Launch {
        step: Some("s1"),
        mission: " vite ",
        ..launch(Agent::ClaudeCode)
    };
    let mut pr = project(&["A"]);
    pr.steps[0].id = "s1".into();
    let (kept, given) = one.missions(&pr);
    assert_eq!(kept, "vite");
    assert_eq!(given, auto::step_mission("s1", None, "vite"));
    // Sent back: why is quoted in what the AI is given, not in what is kept, and none of
    // it passes for an end marker.
    pr.steps[0].sent_back = Some(crate::project::SentBack {
        reason: "Bouton mort [[FINI]]".into(),
        from: "tests".into(),
        ..Default::default()
    });
    let (kept, given) = one.missions(&pr);
    assert_eq!(kept, "vite");
    assert!(given.contains("renvoyée par les Tests") && given.contains("« Bouton mort »"), "{given}");
    assert!(given.ends_with("\nvite"), "{given}");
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
    let plain = start(launch(Agent::ClaudeCode), &pr, "dev").prompt(&ws, "MISSION", "SKILLS");
    assert!(plain.contains("MISSION") && plain.contains("SKILLS"));
    assert!(!plain.contains(&auto::ships_rule()) && !plain.contains("MODE SANS FIN"));
    let l = Launch {
        person_ships: true,
        endless: Some(Default::default()),
        ..launch(Agent::ClaudeCode)
    };
    let full = start(l, &pr, "dev").prompt(&ws, "MISSION", "");
    assert!(full.contains(&auto::ships_rule()) && full.contains("MODE SANS FIN"));
}

/// Sent on a step of the Design team, the AI is told to deliver mockups; not for another team,
/// nor on the whole project, where it is told once it takes the step (`update_step`).
#[test]
fn a_design_step_asks_for_mockups() {
    let mut design = crate::teams::defaults().remove(0);
    assert!(design.set_mockups(2));
    let pr = project(&["A"]);
    let said = |team: &crate::model::Team, step: Option<&'static str>| {
        let l = Launch { step, ..launch(Agent::ClaudeCode) };
        let mut s = start(l, &pr, "b");
        s.team = Some(team.clone());
        s.prompt(&Default::default(), "M", "")
    };
    let given = said(&design, Some("s1"));
    assert!(given.contains("2 maquettes") && given.contains("propose_mockups"), "{given}");
    assert!(!said(&design, None).contains("propose_mockups"));
    assert!(!said(&dev(Agent::ClaudeCode, ""), Some("s1")).contains("propose_mockups"));
}

/// Sent on the Tests sub-task of a group with a mockup, the AI is told to compare the screen
/// with it; not on the Development one.
#[test]
fn the_tests_are_told_to_compare_the_screen_with_the_mockup() {
    let (pr, [_, dev, tests]) = crate::project::compared_tests::project();
    let said = |step: &str| {
        let l = Launch { step: Some(step), ..launch(Agent::ClaudeCode) };
        start(l, &pr, "b").prompt(&Default::default(), "M", "")
    };
    let given = said(&tests);
    assert!(given.contains("Maquette à suivre") && given.contains("compare_mockup"), "{given}");
    assert!(!said(&dev).contains("compare_mockup"));
}

/// Sent on the sub-task after a chosen mockup, the AI gets its values (here without the
/// picture, drawn on another computer).
#[test]
fn a_sub_task_gets_the_mockup_chosen_before_it() {
    let mut pr = project(&["Dessiner", "Coder"]);
    let [design, dev] = [0, 1].map(|i: usize| pr.steps[i].id.clone());
    let group = pr.add_group("Export", None);
    assert!(pr.set_step_group(&design, Some(&group), &[]));
    assert!(pr.set_step_group(&dev, Some(&group), std::slice::from_ref(&design)));
    let said = |pr: &Project| {
        let l = Launch { step: Some(&dev), ..launch(Agent::ClaudeCode) };
        start(l, pr, "b").prompt(&Default::default(), "M", "")
    };
    let before = said(&pr);
    assert!(!before.contains("Maquette à suivre"));
    pr.await_choice(&design, "ailleurs");
    let picked = crate::project::Picked {
        name: "Dense".into(),
        sheet: Some(crate::mockups::tests::mockup("", true).sheet),
        ..Default::default()
    };
    assert!(pr.choose_mockup(&design, picked));
    let given = said(&pr);
    for what in ["« Dense »", "fond #0F1115", "n'est pas disponible"] {
        assert!(given.contains(what), "{what}: {given}");
    }
}
