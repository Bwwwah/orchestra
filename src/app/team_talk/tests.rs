use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

const AIS: [Ai; 2] = [Ai::ClaudeCode, Ai::Codex];

fn people() -> Vec<(String, String)> {
    [("ana", "Ana Martin"), ("bob", "Bob")]
        .map(|(id, n)| (id.to_string(), n.to_string()))
        .into()
}

/// A space with its four teams and one project, « Site ».
fn space() -> (Workspace, String) {
    let mut ws = Workspace::default();
    crate::teams::ensure_defaults(&mut ws);
    let id = ws.create_project("Site", "");
    (ws, id)
}

fn say(ws: &mut Workspace, channel: &str, ai: &str, text: &str, card: Option<MsgCard>) {
    let msg = TeamMsg {
        channel: channel.into(),
        ai: ai.into(),
        author: if ai.is_empty() { "Ana" } else { "Codex" }.into(),
        team: if ai.is_empty() { "" } else { "dev" }.into(),
        text: text.into(),
        card,
        ..Default::default()
    };
    discussion::post(ws, msg).unwrap();
}

struct S {
    ready: bool,
    ws: Workspace,
    talk: TeamTalk,
    act: Option<Act>,
}

fn harness(ws: Workspace, talk: TeamTalk) -> Harness<'static, S> {
    let mut h = Harness::builder().with_size([WIDTH, 700.0]).build_ui_state(
        |ui, s: &mut S| {
            if !s.ready {
                crate::app::setup_fonts(ui.ctx());
                s.ready = true;
                return;
            }
            let d = Data {
                ws: &s.ws,
                me: String::new(),
                shared: false,
                people: people(),
                ais: AIS.into(),
                project: None,
            };
            if let Some(a) = panel(ui, &mut s.talk, &d) {
                s.act = Some(a);
            }
        },
        S {
            ready: false,
            ws,
            talk: TeamTalk { open: true, ..talk },
            act: None,
        },
    );
    h.run_steps(5);
    h
}

fn field(h: &Harness<'static, S>) -> bool {
    h.ctx.memory(|m| m.has_focus(field_id()))
}

#[test]
fn the_commands_are_read_with_or_without_accents() {
    assert_eq!(
        typed(" /tâche Écrire le titre "),
        Typed::Task("Écrire le titre".into())
    );
    assert_eq!(typed("/tache"), Typed::Task(String::new()));
    assert_eq!(
        typed("/débat Un thème clair"),
        Typed::Debate("Un thème clair".into())
    );
    for plain in ["Bonjour /tâche", "/tâcheron", "/usr/bin", "/"] {
        assert_eq!(typed(plain), Typed::Say(plain.into()));
    }
}

#[test]
fn the_field_completes_a_mention_or_a_command() {
    let of = |text: &str| suggestions(text, text.chars().count(), &people(), &AIS);
    assert_eq!(of("Dis @co").0, 4);
    // « Claude Code » by its second word too.
    assert_eq!(
        of("Dis @co").1,
        [Suggestion::Ai(Ai::ClaudeCode), Suggestion::Ai(Ai::Codex)]
    );
    assert_eq!(of("@mart").1, [Suggestion::Person("Ana Martin".into())]);
    assert_eq!(of("@").1.len(), 4);
    for none in ["ana@bob", "@Codex ", "@co\nsuite", "Bonjour", "Oui /t"] {
        assert!(of(none).1.is_empty(), "{none}");
    }
    assert_eq!(of("/").1.len(), 2);
    assert_eq!(of("/ta").1, [Suggestion::Command(Command::Task)]);
    let (from, list) = of("Dis @co");
    let done = completed("Dis @co, merci", from, 7, &list[1].text());
    assert_eq!(done, ("Dis @Codex , merci".to_string(), 11));
}

#[test]
fn a_mention_is_a_whole_or_a_first_name() {
    let names = ["Claude Code", "Codex", "Ana Martin"];
    assert_eq!(mentioned("@claude et @Ana Martin", &names), [0, 2]);
    assert!(mentioned("codex, moi@codex.fr", &names).is_empty());
    assert_eq!(
        without_mentions("@Codex : relire  la page avec @ana, vite", &names),
        "relire la page avec , vite"
    );
    assert_eq!(
        without_mentions("écrire à moi@ana", &names),
        "écrire à moi@ana"
    );
}

#[test]
fn a_task_typed_goes_to_the_project_the_team_and_the_ai() {
    let (mut ws, id) = space();
    let text = "@Codex Accueil : revoir le titre @Ana\nPlus court.";
    let card = add_task(&mut ws, &id, "dev", text, &people(), &AIS).unwrap();
    let step = ws.page(&id).unwrap().project.as_ref().unwrap().steps[0].clone();
    assert_eq!(step.title, "Accueil : revoir le titre");
    assert_eq!(step.description, "Plus court.");
    assert_eq!(step.team_id.as_deref(), Some("dev"));
    assert_eq!(step.agent, Some(crate::auto::Agent::Codex));
    assert_eq!(step.assignee, "ana");
    assert_eq!((card.id, card.title), (step.id, step.title));
    // In the general channel: no team. Nothing to add, or nowhere: refused, nothing added.
    add_task(&mut ws, &id, GENERAL, "Seule", &people(), &AIS).unwrap();
    assert!(add_task(&mut ws, &id, GENERAL, " @Codex ", &people(), &AIS).is_err());
    assert!(add_task(&mut ws, "absent", GENERAL, "A", &people(), &AIS).is_err());
    let pr = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
    assert_eq!((pr.steps.len(), pr.steps[1].team_id.clone()), (2, None));
    pr.read_only = true;
    assert!(add_task(&mut ws, &id, GENERAL, "B", &people(), &AIS).is_err());
}

#[test]
fn only_the_ais_that_answer_and_are_allowed_are_offered() {
    let all = askable(&Ai::ALL, |_| true);
    assert_eq!(all, [Ai::ClaudeCode, Ai::Codex, Ai::Vibe, Ai::Copilot]);
    assert_eq!(askable(&Ai::ALL, |k| k == "codex"), [Ai::Codex]);
}

#[test]
fn the_request_says_where_it_comes_from_and_reads_only() {
    let before = [("Bob".to_string(), "x".repeat(900))];
    let p = prompt(
        "Codex",
        "Ana",
        "Tests",
        "Wiki · Site",
        "@Codex on en est où ?",
        &before,
        None,
    );
    for part in [
        "Codex",
        "« Tests »",
        "Wiki · Site",
        "on en est où ?",
        "Ne modifie rien",
        "- Bob : ",
    ] {
        assert!(p.contains(part), "{part}");
    }
    assert!(!p.contains(&"x".repeat(CONTEXT_CHARS + 1)));
    assert!(!p.contains("lire les fichiers"));
    assert!(prompt("Codex", "Ana", "Tests", "", "?", &[], Some("/site")).contains("« /site »"));
    for tool in TOOLS.split(',').chain(FILE_TOOLS.split(',')) {
        let name = tool.trim_start_matches("mcp__orchestra__");
        assert!(
            ["search_", "read_", "list_", "get_", "Read", "Glob", "Grep"]
                .iter()
                .any(|p| name.starts_with(p)),
            "{tool} only reads"
        );
    }
}

#[test]
fn the_channels_show_what_is_unread_and_switch() {
    let (mut ws, _) = space();
    say(&mut ws, GENERAL, "", "Bonjour à tous", None);
    say(&mut ws, "dev", "codex", "C'est prêt.", None);
    let mut h = harness(ws, TeamTalk::default());
    h.get_by_label("Bonjour à tous");
    assert!(h.query_by_label("C'est prêt.").is_none());
    h.get_by_label("Canal Général");
    h.get_by_label("Canal Développement, 1 non lu").click();
    h.run_steps(5);
    assert_eq!(h.state().talk.channel, "dev");
    h.get_by_label("C'est prêt.");
    // Who speaks: the AI's name, its team and what it is.
    h.get_by_label("Codex (IA)");
    h.get_by_label("Développement · IA");
    // Every pill stays inside the panel.
    for c in ["Design", "Tests", "Sécurité"] {
        let r = h.get_by_label(&format!("Canal {c}")).rect();
        assert!(r.right() <= WIDTH, "{c}");
    }
    h.get_by_label("Fermer la discussion").click();
    h.run_steps(3);
    assert!(!h.state().talk.open);
}

#[test]
fn a_step_card_opens_its_task_and_says_its_state() {
    let (mut ws, id) = space();
    let card = add_task(&mut ws, &id, "dev", "Accueil : revoir", &people(), &AIS).unwrap();
    let step = card.id.clone();
    let lost = MsgCard {
        id: "absent".into(),
        title: "Perdue".into(),
        ..card.clone()
    };
    say(&mut ws, GENERAL, "", "Nouvelle tâche", Some(card));
    say(&mut ws, GENERAL, "", "Et", Some(lost));
    let mut h = harness(ws, TeamTalk::default());
    h.get_by_label("À faire · Site");
    h.get_by_label("Tâche introuvable");
    assert!(h.query_by_label("Ouvrir la tâche « Perdue »").is_none());
    h.get_by_label("Ouvrir la tâche « Accueil : revoir »")
        .click();
    h.run_steps(3);
    assert_eq!(h.state().act, Some(Act::OpenStep { project: id, step }));
}

#[test]
fn a_debate_card_opens_its_debate_and_says_its_state() {
    let (mut ws, _) = space();
    let debate = crate::debate::Debate::new("Un thème clair ?", "");
    let id = debate.id.clone();
    ws.debates.push(debate);
    for (id, title) in [(id.as_str(), "Un thème clair ?"), ("absent", "Perdu")] {
        let card = MsgCard {
            kind: CARD_DEBATE.into(),
            id: id.into(),
            title: title.into(),
            ..Default::default()
        };
        say(&mut ws, GENERAL, "", title, Some(card));
    }
    let mut h = harness(ws, TeamTalk::default());
    h.get_by_label("Débat · En débat");
    h.get_by_label("Débat introuvable");
    h.get_by_label("Ouvrir le débat « Un thème clair ? »")
        .click();
    h.run_steps(3);
    assert_eq!(h.state().act, Some(Act::OpenDebate(id)));
}

#[test]
fn enter_picks_the_suggestion_then_sends() {
    let (ws, _) = space();
    let mut h = harness(
        ws,
        TeamTalk {
            focus: true,
            ..Default::default()
        },
    );
    assert!(field(&h), "the cursor waits in the field");
    h.event(egui::Event::Text("Salut @cod".into()));
    h.run_steps(3);
    h.get_by_label("Codex IA");
    h.key_press(Key::ArrowDown);
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(3);
    // « Claude Code » came first, « Codex » after it.
    assert_eq!(h.state().talk.draft, "Salut @Codex ");
    assert_eq!(h.state().act, None, "this Enter only picked");
    h.event(egui::Event::Text("ça va ?".into()));
    h.run_steps(3);
    assert_eq!(h.state().talk.draft, "Salut @Codex ça va ?");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(
        h.state().act,
        Some(Act::Send("Salut @Codex ça va ?".into()))
    );
}

#[test]
fn a_task_being_typed_says_its_project() {
    let (ws, id) = space();
    let h = harness(
        ws.clone(),
        TeamTalk {
            draft: "/tâche Écrire".into(),
            ..Default::default()
        },
    );
    h.get_by_role_and_label(egui::Role::ComboBox, "Projet de la tâche : Site");
    // The one chosen, unless it is gone.
    let d = Data {
        ws: &ws,
        me: String::new(),
        shared: false,
        people: vec![],
        ais: vec![],
        project: None,
    };
    let talk = TeamTalk {
        task_project: Some("absent".into()),
        ..Default::default()
    };
    assert_eq!(task_project(&talk, &d), Some(id));
}

#[test]
fn an_ai_that_fails_says_why_and_can_be_asked_again() {
    let (ws, _) = space();
    let asked = |ai, failed: Option<&str>| Asked {
        channel: GENERAL.into(),
        ai,
        text: "?".into(),
        slot: Default::default(),
        failed: failed.map(Into::into),
    };
    let mut h = harness(
        ws,
        TeamTalk {
            asked: vec![asked(Ai::Codex, None), asked(Ai::ClaudeCode, Some("délai"))],
            ..Default::default()
        },
    );
    h.get_by_label("Codex répond…");
    h.get_by_label("Claude Code n'a pas répondu : délai");
    h.get_by_label("Réessayer").click();
    h.run_steps(24);
    assert_eq!(h.state().act, Some(Act::Retry(1)));
    h.get_by_label("Ignorer").click();
    h.run_steps(3);
    assert_eq!(h.state().talk.asked.len(), 1);
}

#[test]
fn a_typed_debate_is_held_by_the_ais_mentioned() {
    let (mut ws, id) = space();
    let card = add_debate(&mut ws, &id, "@Codex Un thème clair\nPour l'été", &AIS).unwrap();
    let d = &ws.debates[0];
    assert_eq!((&card.id, card.title.as_str()), (&d.id, "Un thème clair"));
    assert_eq!((card.kind.as_str(), &d.project), (CARD_DEBATE, &id));
    assert_eq!((d.first.ai.as_str(), d.second.ai.as_str()), ("codex", ""));
    assert_eq!(d.details, "Un thème clair\nPour l'été");
    // Without a project, and with nothing to debate.
    add_debate(&mut ws, "", "Un mode hors ligne", &AIS).unwrap();
    assert!(add_debate(&mut ws, "", " @Codex ", &AIS).is_err());
    assert_eq!(ws.debates.len(), 2);
}

#[test]
fn a_debate_being_typed_says_its_project() {
    let (ws, _) = space();
    let h = harness(
        ws,
        TeamTalk {
            draft: "/débat Un thème clair".into(),
            ..Default::default()
        },
    );
    h.get_by_label("Projet du débat : Site");
}
