use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use std::sync::{Arc, Mutex};

const AIS: [Ai; 3] = [Ai::ClaudeCode, Ai::Codex, Ai::Vibe];

/// A space with the project « Site » and a debate about it, `rounds` rounds of it said.
fn space(rounds: u32) -> (Workspace, String) {
    let mut ws = Workspace::default();
    let site = ws.create_project("Site", "");
    let mut d = Debate::new("Un thème clair", &site);
    for (side, ai) in [(Side::First, "claude-code"), (Side::Second, "codex")] {
        d.role_mut(side).ai = ai.into();
    }
    while let Some((round, side)) = d.turn().filter(|(r, _)| *r <= rounds) {
        let ai = d.role(side).ai.clone();
        d.argue(side, &format!("Dit {round} {side:?}"), &ai)
            .unwrap();
    }
    let id = d.id.clone();
    ws.debates.push(d);
    (ws, id)
}

const ANSWER: &str = "### Points d'accord\n- Utile\n### Désaccords\n- Le délai\n### Risques\n\
                      ### Recommandation\nLe faire en deux temps.";

/// The same, its synthesis written.
fn concluded() -> (Workspace, String) {
    let (mut ws, id) = space(3);
    let mut s = ask::read_synthesis(ANSWER).unwrap();
    s.ai = "vibe".into();
    ws.debates[0].conclude(s).unwrap();
    (ws, id)
}

fn job(debate: &str, what: What, ai: Ai, answer: Option<Result<&str, &str>>) -> Job {
    let answer = answer.map(|r| r.map(str::to_string).map_err(str::to_string));
    Job {
        debate: debate.into(),
        what,
        ai,
        slot: Arc::new(Mutex::new(answer)),
    }
}

struct S {
    ready: bool,
    ws: Workspace,
    state: Debates,
    ais: Vec<Ai>,
    act: Option<Act>,
}

fn harness_of(ws: Workspace, state: Debates, ais: &[Ai], w: f32) -> Harness<'static, S> {
    let mut h = Harness::builder().with_size([w, 1600.0]).build_ui_state(
        |ui, s: &mut S| {
            if !s.ready {
                crate::app::setup_fonts(ui.ctx());
                s.ready = true;
                return;
            }
            let data = Data {
                ws: &s.ws,
                ais: s.ais.clone(),
                tasking: false,
            };
            if let Some(a) = screen(ui, &mut s.state, &data) {
                s.act = Some(a);
            }
        },
        S {
            ready: false,
            ws,
            state,
            ais: ais.to_vec(),
            act: None,
        },
    );
    h.run_steps(5);
    h
}

fn harness(ws: Workspace, id: &str) -> Harness<'static, S> {
    harness_of(ws, opened(id), &AIS, 1100.0)
}

fn opened(id: &str) -> Debates {
    Debates {
        open: Some(id.into()),
        ..Default::default()
    }
}

fn click(h: &mut Harness<'static, S>, name: &str) -> Option<Act> {
    h.get_by_role_and_label(egui::Role::Button, name).click();
    h.run_steps(24);
    h.state_mut().act.take()
}

fn enabled(h: &Harness<'static, S>, name: &str) -> bool {
    !h.get_by_role_and_label(egui::Role::Button, name)
        .accesskit_node()
        .is_disabled()
}

#[test]
fn the_ais_proposed_differ_and_the_arbiter_holds_no_role() {
    let mut d = Debate::new("?", "");
    let held = |d: &Debate, ais: &[Ai]| Side::ALL.map(|s| holder(d, s, ais));
    assert_eq!(held(&d, &AIS), [Some(Ai::ClaudeCode), Some(Ai::Codex)]);
    assert_eq!(arbiter(&d, &AIS), Some(Ai::Vibe));
    // One AI alone holds everything; none, nothing.
    assert_eq!(held(&d, &[Ai::Codex]), [Some(Ai::Codex); 2]);
    assert_eq!(arbiter(&d, &[Ai::Codex]), Some(Ai::Codex));
    assert_eq!(held(&d, &[]), [None, None]);
    // The one chosen stays, the other makes way for it.
    d.second.ai = "claude-code".into();
    assert_eq!(held(&d, &AIS), [Some(Ai::Codex), Some(Ai::ClaudeCode)]);
    assert!(cannot_ask(Some(Ai::Codex), &AIS).is_none());
    assert!(
        cannot_ask(Some(Ai::Copilot), &AIS)
            .unwrap()
            .starts_with("GitHub Copilot CLI")
    );
    assert!(
        cannot_ask(None, &[])
            .unwrap()
            .contains("Réglages › IA et comptes")
    );
}

#[test]
fn the_second_role_answers_the_first_then_the_round_stops() {
    let (mut ws, id) = space(0);
    let mut state = Debates::default();
    let first = What::Argue(1, Side::First);
    state.jobs.push(job(&id, first, Ai::ClaudeCode, None));
    assert_eq!(receive(&mut ws, &mut state), (false, vec![]));
    assert_eq!(state.jobs.len(), 1, "still answering");
    state.jobs = vec![job(&id, first, Ai::ClaudeCode, Some(Ok("Oui")))];
    assert_eq!(receive(&mut ws, &mut state), (true, vec![id.clone()]));
    assert!(state.jobs.is_empty());
    let (what, ai) = next(&ws.debates[0], &AIS).unwrap();
    assert_eq!((what, ai), (What::Argue(1, Side::Second), Some(Ai::Codex)));
    state.jobs = vec![job(&id, what, Ai::Codex, Some(Ok("Non")))];
    assert_eq!(receive(&mut ws, &mut state), (true, vec![]));
    let said = &ws.debates[0].arguments;
    assert_eq!((said.len(), said[1].ai.as_str()), (2, "codex"));
}

#[test]
fn a_failure_is_kept_and_a_late_answer_is_dropped() {
    let (mut ws, id) = space(0);
    let mut state = Debates::default();
    let first = What::Argue(1, Side::First);
    state.jobs = vec![job(&id, first, Ai::ClaudeCode, Some(Err("délai")))];
    assert_eq!(receive(&mut ws, &mut state), (false, vec![]));
    assert_eq!(state.failed[&id], "Claude Code n'a pas répondu : délai");
    assert_eq!(ws.debates[0].turn(), Some((1, Side::First)), "to ask again");
    // Given up while an AI was answering.
    state.failed.clear();
    ws.debates[0].decide(false).unwrap();
    state.jobs = vec![job(&id, first, Ai::ClaudeCode, Some(Ok("Oui")))];
    assert_eq!(receive(&mut ws, &mut state), (false, vec![]));
    assert!(state.failed.is_empty() && state.jobs.is_empty());
    assert!(ws.debates[0].arguments.is_empty());
    // Its debate isn't in the space shown: the answer waits.
    state.jobs = vec![job("ailleurs", first, Ai::Codex, Some(Ok("Oui")))];
    receive(&mut ws, &mut state);
    assert!(state.jobs[0].slot.lock_or_recover().is_some());
}

#[test]
fn the_synthesis_is_written_or_says_why_it_cannot_be_read() {
    let (mut ws, id) = space(3);
    let mut state = Debates::default();
    assert_eq!(
        next(&ws.debates[0], &AIS),
        Some((What::Conclude, Some(Ai::Vibe)))
    );
    state.jobs = vec![job(&id, What::Conclude, Ai::Vibe, Some(Ok("Bof.")))];
    receive(&mut ws, &mut state);
    assert!(state.failed[&id].contains("n'a pas pu être lue"));
    state.jobs = vec![job(&id, What::Conclude, Ai::Vibe, Some(Ok(ANSWER)))];
    assert_eq!(receive(&mut ws, &mut state), (true, vec![]));
    let d = &ws.debates[0];
    assert_eq!(d.status, Status::ToDecide);
    assert_eq!(d.synthesis.as_ref().unwrap().ai, "vibe");
    assert_eq!(next(d, &AIS), None);
}

#[test]
fn accepting_notes_the_decision_in_the_project() {
    let (mut ws, id) = concluded();
    let site = ws.debates[0].project.clone();
    let project = |ws: &mut Workspace, read_only: bool| {
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        pr.read_only = read_only;
        pr.decisions.clone()
    };
    project(&mut ws, true);
    assert!(settle(&mut ws, &id, true, "Ana").is_err());
    assert_eq!(ws.debates[0].status, Status::ToDecide, "nothing half done");
    assert!(project(&mut ws, false).is_empty());
    settle(&mut ws, &id, true, "Ana").unwrap();
    assert_eq!(ws.debates[0].status, Status::Accepted);
    let noted = project(&mut ws, false);
    assert_eq!(noted.len(), 1);
    assert_eq!(
        noted[0].text,
        "**Un thème clair**\n\nLe faire en deux temps."
    );
    assert_eq!(
        (noted[0].author.as_str(), noted[0].ai.as_str()),
        ("Ana", "Mistral Vibe")
    );
    assert!(settle(&mut ws, &id, true, "Ana").is_err(), "once");
    // Without a project, it is only accepted.
    let (mut ws, id) = concluded();
    ws.debates[0].project.clear();
    settle(&mut ws, &id, true, "Ana").unwrap();
    assert_eq!(ws.debates[0].status, Status::Accepted);
}

#[test]
fn the_list_puts_what_waits_for_a_decision_first_and_opens_it() {
    let (mut ws, id) = concluded();
    let mut later = Debate::new("Un mode hors ligne", "");
    later.updated += 60_000;
    ws.debates.push(later);
    assert_eq!(open_count(&ws), 2);
    let mut h = harness_of(ws, Debates::default(), &AIS, 1100.0);
    let top = |h: &Harness<'static, S>, name: &str| h.get_by_label(name).rect().top();
    assert!(
        top(&h, "Ouvrir le débat « Un thème clair »")
            < top(&h, "Ouvrir le débat « Un mode hors ligne »")
    );
    let act = click(&mut h, "Ouvrir le débat « Un thème clair »");
    assert_eq!(act, Some(Act::Open(id)));
    let h = harness_of(Workspace::default(), Debates::default(), &AIS, 1100.0);
    h.get_by_label("Aucun débat pour l'instant.");
}

#[test]
fn the_two_roles_are_side_by_side_round_by_round() {
    let (ws, id) = space(2);
    let mut h = harness(ws.clone(), &id);
    let rect = |h: &Harness<'static, S>, name: &str| h.get_by_label(name).rect();
    let (a, b) = (rect(&h, "Dit 1 First"), rect(&h, "Dit 1 Second"));
    assert!(b.left() > a.left() + 400.0, "{a:?} {b:?}");
    assert!((a.top() - b.top()).abs() < 1.0);
    assert!(rect(&h, "Dit 2 First").top() > a.bottom());
    assert!(rect(&h, "Développement et sécurité").left() > a.left() + 400.0);
    h.get_by_role_and_label(
        egui::Role::ComboBox,
        "IA de « Produit et design » : Claude Code",
    );
    assert!(h.query_by_label("Synthèse").is_none());
    assert!(h.query_by_label("En faire une décision").is_none());
    assert_eq!(click(&mut h, "Tour suivant"), Some(Act::Next));
    assert_eq!(click(&mut h, "Tous les débats"), Some(Act::Back));
    // On a narrow screen, one under the other, inside the screen.
    let h = harness_of(ws, opened(&id), &AIS, 420.0);
    let (a, b) = (rect(&h, "Dit 1 First"), rect(&h, "Dit 1 Second"));
    assert!(b.top() > a.bottom() && (a.left() - b.left()).abs() < 1.0);
    let last = rect(&h, "Abandonner la proposition");
    assert!(last.right() <= 420.0, "{last:?}");
}

#[test]
fn an_ai_at_work_shows_in_its_place_and_nothing_else_is_asked() {
    let (ws, id) = space(1);
    let mut state = opened(&id);
    state
        .jobs
        .push(job(&id, What::Argue(2, Side::First), Ai::ClaudeCode, None));
    let h = harness_of(ws, state, &AIS, 1100.0);
    h.get_by_label("Tour 2");
    h.get_by_label("Claude Code prépare son argument…");
    assert!(h.query_by_label("Tour suivant").is_none());
    let menus = h.query_all_by_role(egui::Role::ComboBox).count();
    assert_eq!(menus, 0, "its AI can't change meanwhile");
}

#[test]
fn without_an_ai_the_screen_says_what_to_do() {
    let (mut ws, id) = space(0);
    ws.debates[0].first.ai.clear();
    ws.debates[0].second.ai.clear();
    let h = harness_of(ws, opened(&id), &[], 1100.0);
    assert!(!enabled(&h, "Tour suivant"));
    h.get_by_label_contains("branche-en une dans Réglages");
}

#[test]
fn the_synthesis_shows_its_blocks_and_what_to_do_with_it() {
    let (ws, id) = concluded();
    let mut h = harness(ws, &id);
    let blocks = ["Points d'accord", "Désaccords", "Risques"].map(|b| h.get_by_label(b).rect());
    assert!(blocks.windows(2).all(|b| b[0].right() < b[1].left()));
    h.get_by_label("Rien à signaler.");
    h.get_by_label("Le faire en deux temps.");
    h.get_by_label("par Mistral Vibe");
    assert!(h.query_by_label("Tour suivant").is_none());
    assert_eq!(click(&mut h, "En faire une décision"), Some(Act::Accept));
    assert_eq!(click(&mut h, "Créer les tâches"), Some(Act::Tasks));
    // Giving up is for good: asked twice.
    assert_eq!(click(&mut h, "Abandonner la proposition"), None);
    assert_eq!(click(&mut h, "Garder"), None);
    assert_eq!(click(&mut h, "Abandonner la proposition"), None);
    assert_eq!(click(&mut h, "Confirmer l'abandon"), Some(Act::Drop));
}

#[test]
fn a_debate_given_up_only_starts_again() {
    let (mut ws, id) = concluded();
    ws.debates[0].decide(false).unwrap();
    let mut h = harness(ws, &id);
    for gone in [
        "En faire une décision",
        "Créer les tâches",
        "Abandonner la proposition",
    ] {
        assert!(h.query_by_label(gone).is_none(), "{gone}");
    }
    assert_eq!(click(&mut h, "Relancer avec d'autres rôles"), None);
    assert!(!enabled(&h, "Relancer le débat"), "the same two roles");
    h.state_mut().state.again = Some(["Client".into(), "Client ".into()]);
    h.run_steps(3);
    assert!(!enabled(&h, "Relancer le débat"), "twice the same role");
    h.state_mut().state.again = Some(["Client".into(), "Exploitation".into()]);
    h.run_steps(3);
    assert_eq!(
        click(&mut h, "Relancer le débat"),
        Some(Act::Again("Client".into(), "Exploitation".into()))
    );
}

/// The buttons at the very bottom of the window: the form they open must not stay below it.
#[test]
fn the_form_to_start_again_scrolls_into_view() {
    let (ws, id) = concluded();
    let relaunch = "Relancer avec d'autres rôles";
    let bottom = harness(ws.clone(), &id)
        .get_by_label(relaunch)
        .rect()
        .bottom();
    let height = bottom + 10.0;
    let mut h = Harness::builder()
        .with_size([1100.0, height])
        .build_ui_state(
            |ui, s: &mut S| {
                if !s.ready {
                    crate::app::setup_fonts(ui.ctx());
                    s.ready = true;
                    return;
                }
                let data = Data {
                    ws: &s.ws,
                    ais: s.ais.clone(),
                    tasking: false,
                };
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| screen(ui, &mut s.state, &data));
            },
            S {
                ready: false,
                ws,
                state: opened(&id),
                ais: AIS.to_vec(),
                act: None,
            },
        );
    h.run_steps(5);
    click(&mut h, relaunch);
    let start = h.get_by_label("Relancer le débat").rect();
    assert!(start.bottom() <= height, "{start:?} in {height}");
}

#[test]
fn tasks_need_a_project_that_can_change() {
    let (mut ws, id) = concluded();
    let site = ws.debates[0].project.clone();
    ws.page_mut(&site).unwrap().trashed = true;
    assert!(!enabled(&harness(ws.clone(), &id), "Créer les tâches"));
    let d = &mut ws.debates[0];
    let mut s = d.synthesis.clone().unwrap();
    s.risks = vec!["Le contraste".into()];
    let text = tasks_text(d, &s);
    assert_eq!(
        text,
        "Un thème clair\n\nLe faire en deux temps.\n\nRisques à couvrir :\n- Le contraste"
    );
}

#[test]
fn a_decision_brings_the_idea_up_to_date_and_is_noted_both_ways() {
    for (accept, said, noted) in [
        (
            true,
            "Acceptée",
            "**Un thème clair**\n\nLe faire en deux temps.",
        ),
        (
            false,
            "Refusée",
            "Proposition abandonnée après débat : **Un thème clair**",
        ),
    ] {
        let (mut ws, id) = concluded();
        let page = start::create_ideas(&mut ws);
        let db = ws.page_mut(&page).unwrap().database.as_mut().unwrap();
        let row = db.add_row("Un thème clair");
        ws.debates[0].idea = Some(start::Idea {
            page: page.clone(),
            row,
        });
        settle(&mut ws, &id, accept, "Ana").unwrap();
        let db = ws.page(&page).unwrap().database.as_ref().unwrap();
        assert_eq!(db.cell_named(&db.rows[0], &["statut"]), Some(said));
        let site = ws.debates[0].project.clone();
        let pr = ws.page(&site).unwrap().project.as_ref().unwrap();
        assert_eq!(pr.decisions.len(), 1);
        assert_eq!(pr.decisions[0].text, noted);
    }
    // Given up in a read-only project: nothing noted there, but given up all the same.
    let (mut ws, id) = concluded();
    let site = ws.debates[0].project.clone();
    let project = |ws: &mut Workspace| ws.page_mut(&site).unwrap().project.clone().unwrap();
    ws.page_mut(&site)
        .unwrap()
        .project
        .as_mut()
        .unwrap()
        .read_only = true;
    settle(&mut ws, &id, false, "Ana").unwrap();
    assert_eq!(ws.debates[0].status, Status::Dropped);
    assert!(project(&mut ws).decisions.is_empty());
}

#[test]
fn the_task_debated_closes_only_when_its_proposal_is_given_up() {
    for accept in [true, false] {
        let (mut ws, id) = concluded();
        let site = ws.debates[0].project.clone();
        let pr = ws.page_mut(&site).unwrap().project.as_mut().unwrap();
        let g = pr.add_group("Thème clair", Some(&id));
        pr.set_group_plan(&g, Some(Default::default()));
        settle(&mut ws, &id, accept, "Ana").unwrap();
        let pr = ws.page(&site).unwrap().project.as_ref().unwrap();
        let (open, closed) = (pr.debated().count(), pr.dropped().count());
        assert_eq!((open, closed), if accept { (1, 0) } else { (0, 1) });
        // Nothing is added without the person, and the decision is noted as before.
        assert!(pr.steps.is_empty());
        assert_eq!(pr.decisions.len(), 1);
    }
}

#[test]
fn the_list_leads_to_the_ideas_and_a_debate_shows_its_details() {
    let mut h = harness_of(Workspace::default(), Debates::default(), &AIS, 1100.0);
    assert_eq!(click(&mut h, "Idées de fonctionnalités"), Some(Act::Ideas));
    let (mut ws, id) = space(0);
    ws.debates[0].details = "Auteur : Ana".into();
    let mut h = harness(ws, &id);
    assert!(h.query_by_label("Auteur : Ana").is_none(), "folded");
    h.get_by_label("Précisions données aux IA").click();
    h.run_steps(24);
    h.get_by_label("Auteur : Ana");
}

#[test]
fn an_accepted_debate_drafts_the_answer_to_its_question() {
    let (mut ws, _) = concluded();
    let ctx = egui::Context::default();
    assert!(!draft_answer(&ctx, &ws, &ws.debates[0]), "no question");
    ws.notify("question", "", "Question", "Un thème clair ?", None);
    let id = ws.inbox[0].id.clone();
    ws.debates[0].question = id.clone();
    let draft = || ctx.data(|d| d.get_temp::<String>(orch_ui::answer_draft(&id)));
    assert!(draft_answer(&ctx, &ws, &ws.debates[0]));
    assert_eq!(draft().as_deref(), Some("Le faire en deux temps."));
    // An answer being written is left as it is.
    ctx.data_mut(|d| d.insert_temp(orch_ui::answer_draft(&id), "Non".to_string()));
    assert!(!draft_answer(&ctx, &ws, &ws.debates[0]));
    assert_eq!(draft().as_deref(), Some("Non"));
    // Answered meanwhile.
    ws.inbox[0].answer = "Oui".into();
    assert!(!draft_answer(&ctx, &ws, &ws.debates[0]));
}
