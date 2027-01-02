use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

struct S {
    ready: bool,
    ws: Workspace,
    chats: Chats,
    asking: Vec<Asking>,
    no_ai: bool,
    state: AskUi,
    act: Option<Act>,
    /// The dashboard's card in place of the screen.
    board: bool,
    tools: Vec<Tool>,
    chosen: HashMap<String, ChatAi>,
    prefer: Option<Tool>,
    no_web: std::collections::HashSet<String>,
    sessions: usize,
    reader: bool,
    debaters: usize,
    /// The debate an AI is speaking in.
    speaking: String,
}

fn exchange(q: &str, a: &str) -> SavedExchange {
    SavedExchange {
        question: q.into(),
        answer: a.into(),
        by: "Claude Code".into(),
        ..Default::default()
    }
}

fn chat(id: &str, project: &str, at: u64, q: &str) -> SavedChat {
    SavedChat {
        id: id.into(),
        project: project.into(),
        started: at,
        at,
        exchanges: vec![exchange(q, &format!("Réponse à {id}"))],
        ..Default::default()
    }
}

/// Two projects, « Atelier » and « Site », a page outside any, and a conversation on each.
fn space() -> (S, [String; 3]) {
    let mut ws = Workspace::default();
    let site = ws.create_project("Site", "/tmp/site");
    let atelier = ws.create_project("Atelier", "/tmp/atelier");
    let page = ws.create_page("Recettes", None);
    let mut one = chat("c1", &site, 10, "Faut-il un thème clair ?");
    one.tasks = vec!["a".into(), "b".into(), "c".into()];
    let chats = Chats {
        chats: vec![
            one,
            chat("c2", &atelier, 30, "Par quoi commencer ?"),
            chat("c3", &page, 20, "Et au four ?"),
            chat("c4", "disparue", 40, "Une page effacée ?"),
        ],
        ..Default::default()
    };
    let s = S {
        ready: false,
        ws,
        chats,
        asking: vec![],
        no_ai: false,
        state: AskUi::default(),
        act: None,
        board: false,
        tools: vec![],
        chosen: HashMap::new(),
        prefer: None,
        no_web: Default::default(),
        sessions: 0,
        reader: false,
        debaters: 2,
        speaking: String::new(),
    };
    (s, [site, atelier, page])
}

fn harness(s: S, w: f32, h: f32) -> Harness<'static, S> {
    let mut h = Harness::builder().with_size([w, h]).build_ui_state(
        |ui, s: &mut S| {
            if !s.ready {
                crate::app::setup_fonts(ui.ctx());
                s.ready = true;
                return;
            }
            crate::app::style::skin(ui);
            let data = Data {
                ws: &s.ws,
                chats: &s.chats,
                asking: s.asking.clone(),
                no_ai: s.no_ai,
                tools: s.tools.clone(),
                chosen: &s.chosen,
                prefer: &|_| s.prefer,
                no_web: &s.no_web,
                effort: &|_| Default::default(),
                sessions: s.sessions,
                reader: s.reader,
                debaters: s.debaters,
                debating: &|id| s.speaking == id,
            };
            let act = if s.board {
                card(ui, &mut s.state, &data)
            } else {
                screen(ui, &mut s.state, &data)
            };
            // What is done to the tasks proposed is done at once, as the app does.
            let now = crate::model::now_ms();
            match act {
                Some(Act::Proposal {
                    chat,
                    at,
                    proposal,
                    then,
                }) => {
                    let c = s.chats.get_mut(&chat).unwrap();
                    c.exchanges[at].proposal = *proposal;
                    match then {
                        Then::Nothing => {}
                        Then::Add => {
                            proposal::add(&mut s.ws, c, at, s.reader, now).unwrap();
                        }
                        Then::Draw => {
                            onward::draw(&mut s.ws, c, at, s.reader, now).unwrap();
                        }
                        Then::Debate => {
                            onward::debate(&mut s.ws, c, at, s.reader).unwrap();
                        }
                    }
                }
                Some(Act::UndoDebate { chat, at }) => {
                    let c = s.chats.get_mut(&chat).unwrap();
                    assert!(onward::undo_debate(&mut s.ws, c, at, |_| false));
                }
                Some(Act::UndoTasks { chat, at }) => {
                    let c = s.chats.get_mut(&chat).unwrap();
                    assert!(proposal::undo(&mut s.ws, c, at, now) > 0);
                }
                Some(a) => s.act = Some(a),
                None => {}
            }
        },
        s,
    );
    h.run_steps(6);
    h
}

fn click(h: &mut Harness<'static, S>, name: &str) {
    h.get_by_role_and_label(egui::Role::Button, name).click();
    h.run_steps(24);
}

/// The row of the conversation whose first question is `q`.
fn open(h: &mut Harness<'static, S>, q: &str) {
    let start = format!("{q}, ");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with(&start)))
        .click();
    h.run_steps(24);
}

fn write(h: &mut Harness<'static, S>, text: &str) {
    h.get_by_role(egui::Role::MultilineTextInput).focus();
    h.run_steps(3);
    h.get_by_role(egui::Role::MultilineTextInput)
        .type_text(text);
    h.run_steps(3);
}

fn data(s: &S) -> Data<'_> {
    Data {
        ws: &s.ws,
        chats: &s.chats,
        asking: s.asking.clone(),
        no_ai: s.no_ai,
        tools: s.tools.clone(),
        chosen: &s.chosen,
        prefer: &|_| None,
        no_web: &s.no_web,
        effort: &|_| Default::default(),
        sessions: s.sessions,
        reader: s.reader,
        debaters: s.debaters,
        debating: &|_| false,
    }
}

fn asking(project: &str, question: &str, chat: &str) -> Asking {
    Asking {
        project: project.into(),
        question: question.into(),
        pictures: vec![],
        chat: chat.into(),
    }
}

#[test]
fn the_list_says_the_project_the_date_and_what_each_one_gave() {
    let (mut s, [site, atelier, _]) = space();
    let rows = data(&s).rows(None);
    let titles: Vec<&str> = rows.iter().map(|r| r.title.as_str()).collect();
    // The latest first; the one of a page that is gone stays out of the list.
    assert_eq!(
        titles,
        [
            "Par quoi commencer ?",
            "Et au four ?",
            "Faut-il un thème clair ?"
        ]
    );
    assert!(rows[0].under.starts_with("Atelier · il y a "));
    assert_eq!((rows[0].foot.as_str(), rows[0].gave), ("1 échange", false));
    assert_eq!(
        (rows[2].foot.as_str(), rows[2].gave),
        ("3 tâches ajoutées", true)
    );
    let of = |s: &S, id: &str| data(s).rows(Some(id)).len();
    assert_eq!((of(&s, &site), of(&s, &atelier)), (1, 1));

    // A first question on its way comes on top, a reply shows on its conversation.
    s.asking = vec![
        asking(&site, "Une autre ?", ""),
        asking(&atelier, "Et puis ?", "c2"),
    ];
    let rows = data(&s).rows(None);
    assert_eq!(rows[0].open, Open::Asking(site.clone()));
    assert!(rows[0].busy && rows[1].busy && !rows[2].busy);
    assert_eq!(rows[1].foot, "L'IA répond…");
    assert_eq!(data(&s).rows(Some(&site)).len(), 2);
    // A project in the trash takes its conversations out of sight.
    s.ws.page_mut(&site).unwrap().trashed = true;
    assert!(data(&s).rows(Some(&site)).is_empty());
}

#[test]
fn a_new_question_goes_to_the_project_chosen_then_named_then_filtered_then_last_used() {
    let (mut s, [site, atelier, page]) = space();
    // A general question asked since is not a project used.
    s.chats
        .chats
        .push(chat("c5", NO_PROJECT, 50, "Quel temps ?"));
    let mut state = AskUi::default();
    let target = |state: &AskUi| data(&s).target(state);
    // The last conversation in the list is a page's or a lost one: not a project.
    assert_eq!(target(&state), atelier);
    state.filter = Some(site.clone());
    assert_eq!(target(&state), site);
    let says = |state: &mut AskUi, text: &str| {
        state.drafts.insert(String::new(), text.into());
    };
    says(&mut state, "Et dans l'atelier ?");
    assert_eq!(target(&state), atelier, "named: before the filter");
    says(&mut state, "De l'atelier au site ?");
    assert_eq!(target(&state), site, "two named: nothing changes");
    // By hand, whatever the text names.
    says(&mut state, "Et dans l'atelier ?");
    state.project = Some(site.clone());
    assert_eq!(target(&state), site);
    state.project = Some(NO_PROJECT.into());
    assert_eq!(target(&state), NO_PROJECT);
    says(&mut state, "");
    state.filter = Some(NO_PROJECT.into());
    state.project = Some(page);
    assert_eq!(
        target(&state),
        NO_PROJECT,
        "a page is not a project: the filter's"
    );
    let empty = Workspace::default();
    let none = Data {
        ws: &empty,
        ..data(&s)
    };
    assert_eq!(none.target(&AskUi::default()), NO_PROJECT);
}

/// Debates of every origin and state: on « Site », « Atelier », a project that is gone, none.
fn debated(s: &mut S, [site, atelier, _]: &[String; 3]) {
    use crate::debate::{Debate, Status, start};
    let mut add = |subject: &str, project: &str, status: Status, updated: u64| {
        let d = Debate::new(subject, project);
        let (id, question) = (subject.to_string(), format!("question {subject}"));
        s.ws.debates.push(Debate { id, question, status, updated, ..d });
    };
    add("Un thème clair", site, Status::ToDecide, 10);
    add("Un mode hors ligne", atelier, Status::Debating, 50);
    add("Un export", "disparu", Status::Accepted, 60);
    add("Des raccourcis", "", Status::Dropped, 40);
    // From an idea, a task, the discussion.
    s.ws.debates[1].idea = Some(start::Idea::default());
    let pr = s.ws.page_mut(site).unwrap().project.as_mut().unwrap();
    pr.add_group("Thème", Some("Un thème clair"));
}

/// Clicks one of the two filters over the list.
fn filter(h: &mut Harness<'static, S>, name: &str) {
    h.get_by_role_and_label(egui::Role::Tab, name).click();
    h.run_steps(24);
}

/// The names of the rows of the list, from the top, by how they begin.
fn in_order(h: &Harness<'static, S>, names: &[&str]) {
    let mut last = 0.0;
    for name in names {
        let start = format!("{name}, ");
        let row = h.get_by(|n| n.label().is_some_and(|l| l.starts_with(&start)));
        assert!(row.rect().top() > last, "{name}");
        last = row.rect().top();
    }
}

#[test]
fn the_debates_are_a_filter_of_the_list_what_waits_for_a_decision_first() {
    let (mut s, ids) = space();
    debated(&mut s, &ids);
    let mut h = harness(s, 1300.0, 800.0);
    // The questions first, with how many debates wait.
    in_order(&h, &["Par quoi commencer ?", "Et au four ?"]);
    assert!(h.query_by_label_contains("Un thème clair, ").is_none());
    filter(&mut h, "Débats 1");
    assert!(h.query_by_label_contains("Par quoi commencer ?, ").is_none());
    // All of them, whatever they come from, the one of a project that is gone too.
    let all = ["Un thème clair", "Un mode hors ligne", "Un export", "Des raccourcis"];
    in_order(&h, &all);
    h.get_by_label_contains("Un thème clair, Site · il y a ");
    h.get_by_label_contains(", À trancher");
    h.get_by_label_contains(", En débat · Tour 1 sur 3");
    open(&mut h, "Un mode hors ligne");
    assert_eq!(h.state_mut().act.take(), Some(Act::Debate("Un mode hors ligne".into())));
    // An AI speaking in one shows.
    h.state_mut().speaking = "Un mode hors ligne".into();
    h.run_steps(3);
    h.get_by_label_contains(", Une IA répond…");
    // With the filter by project.
    h.state_mut().state.filter = Some(ids[1].clone());
    h.run_steps(3);
    in_order(&h, &["Un mode hors ligne"]);
    assert!(h.query_by_label_contains("Un export, ").is_none());
    h.get_by_role_and_label(egui::Role::Tab, "Débats");
    // A new question brings the questions back.
    click(&mut h, "+ Nouvelle question");
    in_order(&h, &["Par quoi commencer ?"]);
}

#[test]
fn a_debate_starts_without_a_question() {
    let (s, [site, atelier, _]) = space();
    let mut h = harness(s, 1300.0, 800.0);
    filter(&mut h, "Débats");
    h.get_by_label("Aucun débat pour l'instant.");
    click(&mut h, "Idées");
    assert_eq!(h.state_mut().act.take(), Some(Act::Ideas));
    click(&mut h, "+ Nouveau débat");
    click(&mut h, "Lancer le débat");
    assert_eq!(h.state_mut().act.take(), None, "nothing written");
    assert!(on_project(&h, "Atelier"));
    write(&mut h, "Un mode hors ligne pour le site");
    assert!(on_project(&h, "Site"), "the project it names");
    click(&mut h, "Lancer le débat");
    let text = "Un mode hors ligne pour le site".to_string();
    let asked = Act::StartDebate { project: site.clone(), text: text.clone() };
    assert_eq!(h.state_mut().act.take(), Some(asked.clone()));
    // Kept until the debate is there: it may be refused.
    click(&mut h, "Lancer le débat");
    assert_eq!(h.state_mut().act.take(), Some(asked));

    let s = h.state_mut();
    assert!(debates::start(&mut s.ws, &site, &text, true).is_err(), "a reader");
    let read_only = |ws: &mut Workspace, on| {
        ws.page_mut(&atelier).unwrap().project.as_mut().unwrap().read_only = on
    };
    read_only(&mut s.ws, true);
    assert!(debates::start(&mut s.ws, &atelier, &text, false).is_err());
    assert!(s.ws.debates.is_empty());
    let id = debates::start(&mut s.ws, &site, &text, false).unwrap();
    assert_eq!((&s.ws.debates[0].id, &s.ws.debates[0].project), (&id, &site));
    debates::start(&mut s.ws, NO_PROJECT, &text, false).unwrap();
    assert_eq!(s.ws.debates[1].project, "");
}

#[test]
fn a_reader_sees_the_debates_but_starts_none() {
    let (mut s, ids) = space();
    debated(&mut s, &ids);
    s.reader = true;
    let mut h = harness(s, 1300.0, 800.0);
    filter(&mut h, "Débats 1");
    in_order(&h, &["Un thème clair", "Un mode hors ligne"]);
    assert!(h.query_by_label("+ Nouveau débat").is_none());
}

#[test]
fn in_a_narrow_window_the_debates_take_the_place_of_the_conversation() {
    let (mut s, ids) = space();
    debated(&mut s, &ids);
    s.state.show_debates();
    let mut h = harness(s, 420.0, 800.0);
    in_order(&h, &["Un thème clair", "Un mode hors ligne"]);
    click(&mut h, "+ Nouveau débat");
    assert!(h.query_by_label_contains("Un mode hors ligne, ").is_none());
    let launch = h.get_by_role_and_label(egui::Role::Button, "Lancer le débat");
    assert!(launch.rect().right() <= 420.0);
}

#[test]
fn a_project_s_tab_lists_its_own_debates() {
    let (mut s, ids) = space();
    debated(&mut s, &ids);
    s.state = AskUi::of(&ids[0]);
    let mut h = harness(s, 1300.0, 800.0);
    filter(&mut h, "Débats 1");
    in_order(&h, &["Un thème clair"]);
    assert!(h.query_by_label_contains("Un mode hors ligne, ").is_none());
    click(&mut h, "+ Nouveau débat");
    write(&mut h, "Un export");
    click(&mut h, "Lancer le débat");
    let asked = Act::StartDebate { project: ids[0].clone(), text: "Un export".into() };
    assert_eq!(h.state_mut().act.take(), Some(asked));
}

/// The button of the new question's project, by the name it shows.
fn on_project(h: &Harness<'static, S>, name: &str) -> bool {
    h.query_by_role_and_label(egui::Role::Button, &format!("{name} ▾"))
        .is_some()
}

#[test]
fn a_project_named_while_typing_is_chosen_but_never_over_a_choice_by_hand() {
    let (s, [site, ..]) = space();
    let mut h = harness(s, 1300.0, 800.0);
    assert!(on_project(&h, "Atelier"));
    write(&mut h, "Un thème clair pour le site ?");
    assert!(on_project(&h, "Site"));
    click(&mut h, "Site ▾");
    h.get_by_label("Atelier").click();
    h.run_steps(24);
    assert!(on_project(&h, "Atelier"));
    // Elsewhere and back, the choice stays with the text not sent.
    open(&mut h, "Faut-il un thème clair ?");
    click(&mut h, "+ Nouvelle question");
    assert!(on_project(&h, "Atelier"));
    click(&mut h, "Demander");
    assert!(matches!(h.state_mut().act.take(), Some(Act::Ask { project, .. }) if project != site));
    // Sent: the next question chooses anew.
    write(&mut h, "Et le site ?");
    assert!(on_project(&h, "Site"));
}

#[test]
fn without_any_project_a_general_question_is_asked() {
    let (s, _) = space();
    let mut h = harness(s, 1300.0, 800.0);
    click(&mut h, "Atelier ▾");
    h.get_by_label("Aucun projet").click();
    h.run_steps(24);
    assert!(on_project(&h, "Aucun projet"));
    h.get_by_label_contains("ne lira aucun de tes dossiers");
    write(&mut h, "Comment nommer un site ?");
    click(&mut h, "Demander");
    let Some(Act::Ask { project, .. }) = h.state_mut().act.take() else {
        panic!("nothing sent");
    };
    assert_eq!(project, NO_PROJECT);

    // Answered, it is kept in the list, and goes on without a project.
    h.state_mut()
        .chats
        .chats
        .push(chat("c5", NO_PROJECT, 50, "Comment nommer un site ?"));
    h.run_steps(4);
    let under = data(h.state()).rows(None)[0].under.clone();
    assert!(under.starts_with("Aucun projet · "), "{under}");
    assert_eq!(data(h.state()).rows(Some(NO_PROJECT)).len(), 1);
    open(&mut h, "Comment nommer un site ?");
    h.get_by_label("Réponse à c5");
    h.get_by_label("Aucun projet");
    assert!(!on_project(&h, "Aucun projet"), "fixed once sent");
    assert!(h.query_by_label("+ Tâche").is_none());
    write(&mut h, "Et en anglais ?");
    click(&mut h, "Demander");
    assert!(matches!(h.state_mut().act.take(), Some(Act::Reply { chat, .. }) if chat == "c5"));
}

#[test]
fn a_question_sent_shows_its_project_without_a_button() {
    let (mut s, [site, ..]) = space();
    s.asking = vec![asking(&site, "Une autre ?", "")];
    s.state.open = Open::Asking(site);
    let mut h = harness(s, 1300.0, 800.0);
    // Its name alone: the list's row says it with the question.
    h.get_by_label("Site");
    assert!(!on_project(&h, "Site"));
    open(&mut h, "Par quoi commencer ?");
    h.get_by_label("Atelier");
    assert!(!on_project(&h, "Atelier"));
}

#[test]
fn what_the_ai_will_read_is_said_before_sending() {
    let dir = std::env::temp_dir().join(format!("orchestra-ask-{}", crate::model::new_id()));
    let (code, docs) = (dir.join("code"), dir.join("docs"));
    std::fs::create_dir_all(&code).unwrap();
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(code.join("Cargo.toml"), "").unwrap();
    let gone = dir.join("parti").display().to_string();
    let (mut s, [site, ..]) = space();
    s.state.project = Some(site.clone());
    let mut h = harness(s, 1300.0, 800.0);
    let mut says = |folder: &str, want: &str| {
        let page = h.state_mut().ws.page_mut(&site).unwrap();
        page.project.as_mut().unwrap().folder = folder.into();
        h.run_steps(4);
        h.get_by_label_contains(want);
    };
    says(
        &code.display().to_string(),
        "L'IA lira le code et les décisions du projet Site",
    );
    says(
        &docs.display().to_string(),
        "L'IA lira les documents et les décisions du projet Site",
    );
    says("", "Le projet Site n'a pas de dossier");
    says(&gone, "Le dossier du projet Site est introuvable");
    says(&gone, &gone);
    // It can still be asked: the AI has what Orchestra knows.
    write(&mut h, "Où en est-on ?");
    click(&mut h, "Demander");
    assert!(matches!(h.state().act, Some(Act::Ask { .. })));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_project_starts_from_the_idea_written() {
    for board in [false, true] {
        crate::store::test_data_dir();
        let (mut s, _) = space();
        s.board = board;
        let mut h = harness(s, 1100.0, 700.0);
        write(&mut h, "Suivre mes dépenses");
        click(&mut h, "Atelier ▾");
        h.get_by_label("Nouveau projet…").click();
        h.run_steps(24);
        let new = Act::NewProject("Suivre mes dépenses".into());
        assert_eq!(h.state_mut().act.take(), Some(new), "{board}");
        // The question stays, to be asked once the project is there.
        assert_eq!(h.state().state.drafts[""], "Suivre mes dépenses");
    }
}

#[test]
fn wide_the_list_is_beside_the_conversation() {
    let (s, _) = space();
    let mut h = harness(s, 1300.0, 800.0);
    h.get_by_label("Une idée, une question, un problème ?");
    open(&mut h, "Faut-il un thème clair ?");
    assert_eq!(h.state().state.open, Open::Chat("c1".into()));
    let answer = h.get_by_label("Réponse à c1").rect();
    assert!(answer.left() > LIST_W, "{answer:?}");
    let new = h.get_by_role_and_label(egui::Role::Button, "+ Nouvelle question");
    assert!(new.rect().right() <= LIST_W);
    let field = h.get_by_role(egui::Role::MultilineTextInput).rect();
    assert!(field.width() <= MAX_W && field.left() > LIST_W);
    let send = h
        .get_by_role_and_label(egui::Role::Button, "Demander")
        .rect();
    assert!(send.bottom() <= 800.0 && send.bottom() > 740.0, "{send:?}");
    // « Mes questions » is for a narrow window.
    assert!(h.query_by_label("Mes questions").is_none());
    click(&mut h, "+ Nouvelle question");
    assert_eq!(h.state().state.open, Open::New);
}

#[test]
fn the_conversation_is_900_wide_at_most() {
    let (mut s, _) = space();
    s.state.open = Open::Chat("c1".into());
    let h = harness(s, 1900.0, 800.0);
    let field = h.get_by_role(egui::Role::MultilineTextInput).rect();
    assert!(field.width() <= MAX_W && field.width() > MAX_W - 60.0);
    // Centred in what the list leaves.
    let middle = (LIST_W + 1900.0) / 2.0;
    assert!((field.center().x - middle).abs() < 12.0, "{field:?}");
}

#[test]
fn narrow_the_list_and_the_conversation_take_turns() {
    for w in [340.0, 560.0] {
        let (s, _) = space();
        let mut h = harness(s, w, 480.0);
        assert!(h.query_by_label("+ Nouvelle question").is_none());
        let send = h
            .get_by_role_and_label(egui::Role::Button, "Demander")
            .rect();
        assert!(send.right() <= w && send.bottom() <= 480.0, "{w}: {send:?}");
        let opinion = h.get_by_role_and_label(egui::Role::Button, "Avis d'abord");
        assert!(opinion.rect().height() <= kit::BUTTON_H + 1.0, "{w}");
        assert!(opinion.rect().right() <= w, "{w}");
        click(&mut h, "Mes questions");
        assert!(h.query_by_role(egui::Role::MultilineTextInput).is_none());
        open(&mut h, "Par quoi commencer ?");
        let answer = h.get_by_label("Réponse à c2").rect();
        assert!(answer.right() <= w, "{w}: {answer:?}");
        assert!(h.query_by_label("+ Nouvelle question").is_none());
    }
}

#[test]
fn enter_or_the_button_sends_and_what_is_typed_stays_with_its_conversation() {
    let (s, [_, atelier, _]) = space();
    let mut h = harness(s, 1300.0, 800.0);
    write(&mut h, "Un mode hors ligne ?");
    // Elsewhere and back: still there.
    open(&mut h, "Faut-il un thème clair ?");
    let value = |h: &Harness<'static, S>| {
        h.get_by_role(egui::Role::MultilineTextInput)
            .accesskit_node()
            .value()
            .unwrap_or_default()
    };
    assert_eq!(value(&h), "");
    write(&mut h, "Et en sombre ?");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let reply = Act::Reply {
        chat: "c1".into(),
        text: "Et en sombre ?".into(),
        pictures: vec![],
    };
    assert_eq!(h.state_mut().act.take(), Some(reply));
    click(&mut h, "+ Nouvelle question");
    assert_eq!(value(&h), "Un mode hors ligne ?");
    click(&mut h, "Demander");
    let ask = |opinion| Act::Ask {
        project: atelier.clone(),
        text: "Un mode hors ligne ?".into(),
        opinion,
        pictures: vec![],
    };
    assert_eq!(h.state_mut().act.take(), Some(ask(false)));
    assert_eq!(value(&h), "", "sent once");
    write(&mut h, "Un mode hors ligne ?");
    click(&mut h, "Avis d'abord");
    assert_eq!(h.state_mut().act.take(), Some(ask(true)));
}

#[test]
fn what_was_typed_in_the_bubble_waits_in_the_tab() {
    let (mut s, [site, ..]) = space();
    s.state = AskUi::of(&site);
    add_typed(&mut s.state.drafts, &site, " Un mode hors ligne ? ");
    s.state.show(Open::New);
    let mut h = harness(s, 1300.0, 800.0);
    click(&mut h, "Demander");
    let asked = |h: &mut Harness<'static, S>| match h.state_mut().act.take() {
        Some(Act::Ask { project, text, .. }) => (project, text),
        other => panic!("{other:?}"),
    };
    let first = "Un mode hors ligne ?".to_string();
    assert_eq!(asked(&mut h), (site.clone(), first));
    // Never in place of a question already begun there.
    let drafts = &mut h.state_mut().state.drafts;
    add_typed(drafts, &site, "Et la nuit ?");
    add_typed(drafts, &site, "Et en voyage ?");
    h.run_steps(3);
    click(&mut h, "Demander");
    assert_eq!(asked(&mut h).1, "Et la nuit ?\nEt en voyage ?");
}

#[test]
fn a_project_whose_ai_answers_takes_no_other_question_yet() {
    let (mut s, [site, ..]) = space();
    s.asking = vec![asking(&site, "Et en sombre ?", "c1")];
    s.state.open = Open::Chat("c1".into());
    let mut h = harness(s, 1300.0, 800.0);
    // Its own conversation shows the reply on its way.
    h.get_by_label("Et en sombre ?");
    h.get_by_label_contains("sa réponse t'attendra ici");
    assert!(h.query_by_label_contains("une autre question").is_none());
    write(&mut h, "Encore ?");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(h.state().act, None);

    // A new question about it says why it waits; another project's goes.
    h.state_mut().state.project = Some(site);
    h.state_mut().state.open = Open::New;
    h.run_steps(4);
    h.get_by_label_contains("une autre question sur ce projet");
    open(&mut h, "Par quoi commencer ?");
    assert!(h.query_by_label_contains("une autre question").is_none());
    write(&mut h, "Et ensuite ?");
    click(&mut h, "Demander");
    assert!(matches!(h.state().act, Some(Act::Reply { .. })));
}

#[test]
fn a_first_question_shows_at_once_and_a_failed_one_can_be_sent_again() {
    let (mut s, [site, ..]) = space();
    s.asking = vec![asking(&site, "Une autre ?", "")];
    s.state.open = Open::Asking(site.clone());
    let h = harness(s, 1300.0, 800.0);
    h.get_by_label("Une autre ?");
    h.get_by_label_contains("sa réponse t'attendra ici");
    assert!(h.query_by_role(egui::Role::MultilineTextInput).is_none());

    let (mut s, _) = space();
    s.chats.chats[0].exchanges[0].failed = true;
    s.chats.chats[0].exchanges[0].pictures = vec!["a.png".into()];
    s.state.open = Open::Chat("c1".into());
    let mut h = harness(s, 1300.0, 800.0);
    h.get_by_label("Pas de réponse : Réponse à c1");
    click(&mut h, "Réessayer");
    let again = Act::Reply {
        chat: "c1".into(),
        text: "Faut-il un thème clair ?".into(),
        pictures: vec!["a.png".into()],
    };
    assert_eq!(h.state().act, Some(again));
}

#[test]
fn the_filter_keeps_one_project_and_a_conversation_gone_gives_way() {
    let (s, [site, ..]) = space();
    let mut h = harness(s, 1300.0, 800.0);
    click(&mut h, "Tous les projets ▾");
    h.get_by_label("Site").click();
    h.run_steps(24);
    assert_eq!(h.state().state.filter.as_ref(), Some(&site));
    assert!(
        h.query_by_label_contains("Par quoi commencer ?, ")
            .is_none()
    );
    open(&mut h, "Faut-il un thème clair ?");
    h.state_mut().chats.remove("c1");
    h.state_mut().ws.page_mut(&site).unwrap().trashed = true;
    h.run_steps(4);
    assert_eq!(h.state().state.open, Open::New);
    assert_eq!(h.state().state.filter, None);
}

#[test]
fn deleting_asks_first() {
    let (mut s, _) = space();
    s.state.open = Open::Chat("c1".into());
    let mut h = harness(s, 1300.0, 800.0);
    h.get_by_label("Autres actions").click();
    h.run_steps(24);
    h.get_by_label("Supprimer la conversation").click();
    h.run_steps(24);
    assert_eq!(h.state().act, None);
    h.get_by_label("Supprimer").click();
    h.run_steps(24);
    assert_eq!(h.state().act, Some(Act::Forget("c1".into())));
}

fn board(w: f32) -> (Harness<'static, S>, [String; 3]) {
    crate::store::test_data_dir();
    let (mut s, ids) = space();
    s.board = true;
    (harness(s, w, 700.0), ids)
}

#[test]
fn the_dashboard_card_sends_and_shares_its_text_with_the_screen() {
    let (mut h, [site, ..]) = board(1100.0);
    h.get_by_label("Une idée, une question, un problème ?");
    let field = |h: &Harness<'static, S>| h.get_by_role(egui::Role::MultilineTextInput).rect();
    let two_lines = field(&h).height();
    assert!(two_lines > 30.0, "{two_lines}");
    // It never takes the cursor by itself, even with a focus asked for by the screen.
    h.state_mut().state.focus = true;
    h.run_steps(3);
    assert!(
        !h.get_by_role(egui::Role::MultilineTextInput)
            .accesskit_node()
            .is_focused()
    );
    assert!(h.query_by_label("Avis d'abord").is_none());

    click(&mut h, "Atelier ▾");
    h.get_by_label("Site").click();
    h.run_steps(24);
    write(&mut h, &"Un mode hors ligne pour le site ? ".repeat(12));
    assert!(field(&h).height() > two_lines, "it grows with its text");
    // Not sent: it is there on the screen, for the same project, then back here.
    for on_board in [false, true] {
        h.state_mut().board = on_board;
        h.run_steps(4);
        let node = h.get_by_role(egui::Role::MultilineTextInput);
        let value = node.accesskit_node().value().unwrap_or_default();
        assert!(value.starts_with("Un mode hors ligne"), "{on_board}");
        h.get_by_role_and_label(egui::Role::Button, "Site ▾");
    }
    click(&mut h, "Mes questions");
    assert_eq!(h.state_mut().act.take(), Some(Act::Questions));
    click(&mut h, "Demander");
    let Some(Act::Ask {
        project, opinion, ..
    }) = h.state_mut().act.take()
    else {
        panic!("nothing sent");
    };
    assert_eq!((project, opinion), (site, false));
    assert!(h.state().state.drafts.is_empty(), "sent once");
}

/// Pastes a picture in the field, which has the cursor.
fn paste(h: &mut Harness<'static, S>) {
    let shot = egui::ColorImage::filled([5, 3], egui::Color32::RED);
    h.event(egui::Event::PasteImage(std::sync::Arc::new(shot)));
    h.run_steps(1);
    for _ in 0..500 {
        if h.query_by_label("Une image arrive…").is_none() {
            h.run_steps(2);
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.run_steps(1);
    }
    panic!("the picture never comes");
}

/// Whether « Demander » can be clicked.
fn can_send(h: &Harness<'static, S>) -> bool {
    let send = h.get_by_role_and_label(egui::Role::Button, "Demander");
    !send.accesskit_node().is_disabled()
}

#[test]
fn a_long_text_goes_whole_and_one_too_long_waits_with_the_reason() {
    let (s, _) = space();
    let mut h = harness(s, 1300.0, 800.0);
    let draft = |h: &mut Harness<'static, S>, text: String| {
        h.state_mut().state.drafts.insert(String::new(), text);
        h.run_steps(4);
    };
    draft(&mut h, "é".repeat(1_999));
    assert!(h.query_by_label_contains("caractères").is_none());
    draft(&mut h, "é".repeat(50_000));
    h.get_by_label("50000 caractères sur 50000 au plus");
    assert!(can_send(&h));
    draft(&mut h, "é".repeat(50_012));
    h.get_by_label_contains("50012 caractères, 50000 au plus. Retires-en 12");
    assert!(!can_send(&h));
    h.get_by_role(egui::Role::MultilineTextInput).focus();
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(h.state().act, None);
    // Nothing is cut: it is all there, to be shortened.
    assert_eq!(h.state().state.drafts[""].chars().count(), 50_012);
    draft(&mut h, "é".repeat(50_000));
    click(&mut h, "Demander");
    let Some(Act::Ask { text, .. }) = h.state_mut().act.take() else {
        panic!("nothing sent");
    };
    assert_eq!(text.chars().count(), 50_000);
}

#[test]
fn an_ai_that_reads_no_pictures_is_said_before_sending() {
    crate::store::test_data_dir();
    let (mut s, [_, atelier, _]) = space();
    s.tools = vec![Tool::Vibe, Tool::ClaudeCode];
    s.chats.chats[1].tool = Tool::Vibe.name().into();
    let mut h = harness(s, 1300.0, 800.0);
    write(&mut h, "Pourquoi ce rouge ?");
    paste(&mut h);
    // Automatic: one of them reads pictures.
    assert!(can_send(&h));
    h.state_mut().tools = vec![Tool::Vibe];
    h.run_steps(4);
    h.get_by_label_contains("Aucune IA de cet ordinateur ne lit les images");
    assert!(!can_send(&h));
    h.state_mut().tools = vec![Tool::Vibe, Tool::ClaudeCode];
    let vibe = ChatAi {
        tool: Some(Tool::Vibe),
        model: None,
    };
    h.state_mut().chosen.insert(atelier, vibe);
    h.run_steps(4);
    h.get_by_label_contains("ne lit pas les images : retire-les, ou choisis une autre IA");
    assert!(!can_send(&h));
    click(&mut h, "Retirer l'image 1");
    assert!(can_send(&h));

    // Its conversation can't change AI.
    open(&mut h, "Par quoi commencer ?");
    write(&mut h, "Et là ?");
    paste(&mut h);
    h.get_by_label_contains("ou pose une nouvelle question à une autre IA");
    assert!(!can_send(&h));
    click(&mut h, "Retirer l'image 1");
    assert!(can_send(&h));
}

#[test]
fn a_reply_takes_its_own_pictures_and_the_thread_shows_them() {
    crate::store::test_data_dir();
    let (mut s, [site, ..]) = space();
    s.state.open = Open::Chat("c1".into());
    let mut h = harness(s, 1300.0, 800.0);
    write(&mut h, "Et comme ça ?");
    paste(&mut h);
    click(&mut h, "Demander");
    let Some(Act::Reply { pictures, .. }) = h.state_mut().act.take() else {
        panic!("nothing sent");
    };
    assert_eq!(pictures.len(), 1);
    assert!(h.query_by_label("Ouvrir l'image 1").is_none());
    // On its way, then in the thread.
    h.state_mut().asking = vec![Asking {
        pictures: pictures.clone(),
        ..asking(&site, "Et comme ça ?", "c1")
    }];
    h.run_steps(4);
    h.get_by_label("Ouvrir l'image 1");
    h.state_mut().asking.clear();
    h.run_steps(4);
    assert!(h.query_by_label("Ouvrir l'image 1").is_none());
    h.state_mut().chats.chats[0].exchanges[0].pictures = pictures.clone();
    h.run_steps(4);
    h.get_by_label("Ouvrir l'image 1");
    crate::task_images::remove(&crate::task_images::dir(), &pictures);
    h.run_steps(4);
    h.get_by_label("1 image(s) introuvable(s)");
}

#[test]
fn the_ai_can_be_stopped_while_it_answers() {
    let (mut s, [site, ..]) = space();
    s.asking = vec![asking(&site, "Une autre ?", "")];
    s.state.open = Open::Asking(site.clone());
    let mut h = harness(s, 1300.0, 800.0);
    click(&mut h, "Arrêter");
    let stop = Act::Stop(site.clone());
    assert_eq!(h.state_mut().act.take(), Some(stop.clone()));
    // A reply too, in its conversation only.
    h.state_mut().asking = vec![asking(&site, "Et en sombre ?", "c1")];
    h.state_mut().state.open = Open::Chat("c1".into());
    h.run_steps(4);
    click(&mut h, "Arrêter");
    assert_eq!(h.state_mut().act.take(), Some(stop));
    open(&mut h, "Par quoi commencer ?");
    assert!(h.query_by_label("Arrêter").is_none());
}

#[test]
fn a_long_question_is_folded_in_its_thread() {
    let (mut s, _) = space();
    let long = format!("Voici mon idée.\n{}Fin.", "Une ligne.\n".repeat(200));
    s.chats.chats[0].exchanges[0].question = long.clone();
    s.state.open = Open::Chat("c1".into());
    let mut h = harness(s, 1300.0, 800.0);
    let whole = |h: &Harness<'static, S>| h.query_by_label(&long).is_some();
    assert!(!whole(&h));
    let all = format!("Tout afficher ({} caractères)", long.chars().count());
    h.get_by_role_and_label(egui::Role::Button, &all)
        .scroll_to_me();
    h.run_steps(24);
    click(&mut h, &all);
    assert!(whole(&h));
    assert_eq!(start_of("Une question ?"), None);
    assert!(start_of(&"mot ".repeat(400)).unwrap().ends_with("mot…"));
}

#[test]
fn pictures_go_with_the_new_question() {
    let (mut h, _) = board(1100.0);
    write(&mut h, "Pourquoi ce rouge ?");
    paste(&mut h);
    h.get_by_label("Ouvrir l'image 1");
    paste(&mut h);
    click(&mut h, "Retirer l'image 2");
    // The screen has them too; a reply has its own.
    h.state_mut().board = false;
    h.run_steps(4);
    h.get_by_label("Ouvrir l'image 1");
    open(&mut h, "Par quoi commencer ?");
    assert!(h.query_by_label("Ouvrir l'image 1").is_none());
    h.get_by_role_and_label(egui::Role::Button, "Image");
    h.state_mut().board = true;
    h.run_steps(4);
    click(&mut h, "Demander");
    let Some(Act::Ask { pictures, text, .. }) = h.state_mut().act.take() else {
        panic!("nothing sent");
    };
    assert_eq!((text.as_str(), pictures.len()), ("Pourquoi ce rouge ?", 1));
    let file = crate::task_images::dir().join(&pictures[0]);
    assert!(file.is_file());
    assert!(h.query_by_label("Ouvrir l'image 1").is_none());
    crate::task_images::remove(&crate::task_images::dir(), &pictures);
}

#[test]
fn the_dashboard_card_fits_a_narrow_window_and_works_without_an_ai() {
    let (mut h, _) = board(320.0);
    for name in ["Atelier ▾", "Image", "Mes questions", "Demander"] {
        let r = h.get_by_role_and_label(egui::Role::Button, name).rect();
        assert!(r.right() <= 320.0 && r.left() >= 0.0, "{name}: {r:?}");
        assert!(r.height() <= kit::BUTTON_H + 1.0, "{name}: {r:?}");
    }
    h.state_mut().no_ai = true;
    h.run_steps(4);
    assert!(h.query_by_role(egui::Role::MultilineTextInput).is_none());
    h.get_by_label_contains("Réglages › IA et comptes");
    click(&mut h, "Brancher une IA");
    assert_eq!(h.state_mut().act.take(), Some(Act::PlugAi));
    // What was asked before can still be read.
    click(&mut h, "Mes questions");
    assert_eq!(h.state_mut().act.take(), Some(Act::Questions));
}

#[test]
fn without_a_project_or_an_ai_the_field_says_what_to_do() {
    let (mut s, _) = space();
    s.no_ai = true;
    let mut h = harness(s, 1300.0, 800.0);
    assert!(h.query_by_role(egui::Role::MultilineTextInput).is_none());
    click(&mut h, "Brancher une IA");
    assert_eq!(h.state().act, Some(Act::PlugAi));

    let (mut s, _) = space();
    s.ws = Workspace::default();
    s.chats = Chats::default();
    let mut h = harness(s, 1300.0, 800.0);
    h.get_by_label("Tes questions et leurs réponses resteront ici.");
    assert!(on_project(&h, "Aucun projet"));
    write(&mut h, "Par quoi commencer ?");
    click(&mut h, "Demander");
    assert!(matches!(&h.state().act, Some(Act::Ask { project, .. }) if project == NO_PROJECT));
}

/// The screen as the « Demander à l'IA » tab of project « Site ».
fn tab(w: f32, h: f32) -> (Harness<'static, S>, [String; 3]) {
    let (mut s, ids) = space();
    s.chats.chats[0].tool = Tool::ClaudeCode.name().into();
    s.chats.chats[0].resume = Some(crate::sync::Resume {
        session: "s1".into(),
        cwd: "/tmp/site".into(),
        cmd: "claude --resume s1".into(),
    });
    s.state = AskUi::of(&ids[0]);
    (harness(s, w, h), ids)
}

#[test]
fn a_project_s_tab_has_its_conversations_only_and_no_project_to_choose() {
    let (mut h, [site, atelier, _]) = tab(1300.0, 600.0);
    // One asked elsewhere (the main screen, the dashboard) is there.
    h.get_by(|n| {
        n.label()
            .is_some_and(|l| l.starts_with("Faut-il un thème clair ?, "))
    });
    assert!(
        h.query_by_label_contains("Par quoi commencer ?, ")
            .is_none()
    );
    assert!(h.query_by_label("Tous les projets ▾").is_none());
    assert!(!on_project(&h, "Site") && !on_project(&h, "Atelier"));
    // Whatever the text names, and whatever is chosen on the main screen.
    write(&mut h, "Comme dans l'atelier ?");
    click(&mut h, "Demander");
    let asked = h.state_mut().act.take();
    assert!(
        matches!(&asked, Some(Act::Ask { project, .. }) if *project == site),
        "{asked:?}"
    );
    // Its question on its way, then another project's: only the first one shows.
    h.state_mut().asking = vec![
        asking(&site, "Et là ?", ""),
        asking(&atelier, "Ailleurs ?", ""),
    ];
    h.run_steps(4);
    h.get_by_label_contains("Et là ?, ");
    assert!(h.query_by_label_contains("Ailleurs ?").is_none());
    // In a conversation, nothing says the project again nor leads to it.
    open(&mut h, "Faut-il un thème clair ?");
    h.get_by_label("Réponse à c1");
    assert!(h.query_by_label("Site").is_none());
    h.get_by_label("Autres actions").click();
    h.run_steps(24);
    assert!(h.query_by_label("Ouvrir le projet").is_none());
    h.get_by_label("Continuer dans un terminal").click();
    h.run_steps(24);
    assert_eq!(h.state().act, Some(Act::Terminal("c1".into())));
}

#[test]
fn a_new_question_of_the_tab_is_not_the_main_screen_s() {
    let (mut h, [site, ..]) = tab(1300.0, 600.0);
    write(&mut h, "Pour ce projet ?");
    // The replies being typed are the same everywhere, by conversation.
    open(&mut h, "Faut-il un thème clair ?");
    write(&mut h, "Et en sombre ?");
    let drafts = std::mem::take(&mut h.state_mut().state.drafts);
    assert_eq!(drafts.get(&site).unwrap(), "Pour ce projet ?");
    assert_eq!(drafts.get("c1").unwrap(), "Et en sombre ?");
    assert!(!drafts.contains_key(""));
}

#[test]
fn a_narrow_tab_keeps_its_field_and_reaches_its_questions() {
    let (mut h, _) = tab(420.0, 420.0);
    let send = h
        .get_by_role_and_label(egui::Role::Button, "Demander")
        .rect();
    assert!(send.right() <= 420.0 && send.bottom() <= 420.0, "{send:?}");
    click(&mut h, "Mes questions");
    open(&mut h, "Faut-il un thème clair ?");
    h.get_by_label("Réponse à c1");
}

#[test]
fn the_ai_and_its_model_are_chosen_by_the_field() {
    let (mut h, [site, ..]) = tab(1300.0, 800.0);
    h.state_mut().tools = vec![Tool::ClaudeCode, Tool::Codex];
    h.run_steps(4);
    click(&mut h, "IA : Automatique ▾");
    h.get_by_label("Codex").click();
    h.run_steps(24);
    h.get_by_label("Modèle par défaut").click();
    h.run_steps(24);
    let codex = ChatAi {
        tool: Some(Tool::Codex),
        model: None,
    };
    let chosen = Act::Ai {
        project: site.clone(),
        chat: String::new(),
        ai: codex.clone(),
    };
    assert_eq!(h.state_mut().act.take(), Some(chosen));
    h.state_mut().chosen.insert(site, codex);
    h.run_steps(4);
    h.get_by_role_and_label(egui::Role::Button, "IA : Codex ▾");

    // A conversation keeps its AI: only its model changes.
    open(&mut h, "Faut-il un thème clair ?");
    click(&mut h, "IA : Claude Code ▾");
    assert!(h.query_by_label("Codex").is_none());
    assert!(h.query_by_label("Automatique").is_none());
    h.get_by_label("Modèle par défaut");
    let (id, name) = crate::app::conversation::models_of(&h.ctx, Tool::ClaudeCode)[0].clone();
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with(&name)))
        .click();
    h.run_steps(24);
    let Some(Act::Ai { chat, ai, .. }) = h.state_mut().act.take() else {
        panic!("nothing chosen");
    };
    assert_eq!((chat.as_str(), ai.model), ("c1", Some(id)));
}

/// « Recherche web »: whether it is lit, None when it isn't there.
fn web_lit(h: &Harness<'static, S>) -> Option<bool> {
    let button = h.query_by_role_and_label(egui::Role::CheckBox, "Recherche web")?;
    Some(button.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
}

fn click_web(h: &mut Harness<'static, S>) -> Option<Act> {
    h.get_by_role_and_label(egui::Role::CheckBox, "Recherche web")
        .click();
    h.run_steps(24);
    h.state_mut().act.take()
}

#[test]
fn the_web_search_is_lit_until_switched_off_for_the_ais_that_have_one() {
    let (mut h, [site, ..]) = tab(1300.0, 800.0);
    let web = |chat: &str, on: bool| {
        Some(Act::Web {
            project: site.clone(),
            chat: chat.into(),
            on,
        })
    };
    h.state_mut().tools = vec![Tool::ClaudeCode, Tool::Vibe];
    h.run_steps(4);
    assert_eq!(web_lit(&h), Some(true));
    assert_eq!(click_web(&mut h), web("", false));
    h.state_mut().no_web.insert(site.clone());
    h.run_steps(4);
    assert_eq!(web_lit(&h), Some(false));
    assert_eq!(click_web(&mut h), web("", true));
    // « Automatique » takes the AI that worked on the project: this one has no web search.
    h.state_mut().prefer = Some(Tool::Vibe);
    h.run_steps(4);
    assert_eq!(web_lit(&h), None);
    let codex = ChatAi {
        tool: Some(Tool::Codex),
        model: None,
    };
    h.state_mut().chosen.insert(site.clone(), codex);
    h.run_steps(4);
    assert!(web_lit(&h).is_some());
    // A conversation has its own, which the next question's doesn't change.
    open(&mut h, "Faut-il un thème clair ?");
    assert_eq!(web_lit(&h), Some(true));
    assert_eq!(click_web(&mut h), web("c1", false));
    h.state_mut().chats.chats[0].no_web = true;
    h.run_steps(4);
    assert_eq!(web_lit(&h), Some(false));

    // Nothing of a page outside any project goes to the web; a general question may.
    let (mut s, _) = space();
    s.tools = vec![Tool::ClaudeCode];
    s.chats.chats[2].tool = Tool::ClaudeCode.name().into();
    s.state.open = Open::Chat("c3".into());
    let mut h = harness(s, 1300.0, 800.0);
    assert_eq!(web_lit(&h), None);
    h.state_mut().state.project = Some(NO_PROJECT.into());
    h.state_mut().state.open = Open::New;
    h.run_steps(4);
    assert_eq!(web_lit(&h), Some(true));
    // On the dashboard too, whatever its width.
    let (mut h, _) = board(320.0);
    h.state_mut().tools = vec![Tool::ClaudeCode];
    h.run_steps(4);
    let r = h
        .get_by_role_and_label(egui::Role::CheckBox, "Recherche web")
        .rect();
    assert!(r.left() >= 0.0 && r.right() <= 320.0, "{r:?}");
}

#[test]
fn an_answer_says_what_the_ai_read_and_lists_it_once_clicked() {
    use crate::sync::reads::{Kind, Read};
    let (mut s, _) = space();
    let read = |kind, what: &str| Read {
        kind,
        what: what.into(),
    };
    s.chats.chats[0].exchanges[0].reads = vec![
        read(Kind::File, "src/main.rs"),
        read(Kind::File, "README.md"),
        read(Kind::Decision, "Un seul thème, sombre."),
        read(Kind::WebSearch, "egui dark mode"),
    ];
    s.state.open = Open::Chat("c1".into());
    let mut h = harness(s, 1300.0, 800.0);
    let said = "A lu 2 fichiers et 1 décision · 1 recherche web";
    assert!(h.query_by_label_contains("src/main.rs").is_none());
    click(&mut h, &format!("{said} ▸"));
    for line in [
        "Fichier : src/main.rs",
        "Décision : Un seul thème, sombre.",
        "Recherche web : egui dark mode",
    ] {
        h.get_by_label(line);
    }
    click(&mut h, &format!("{said} ▾"));
    assert!(h.query_by_label_contains("src/main.rs").is_none());
    // Nothing known: nothing said.
    open(&mut h, "Par quoi commencer ?");
    h.get_by_label("Réponse à c2");
    assert!(h.query_by_label_contains("A lu").is_none());
}

#[test]
fn a_project_s_conversation_leads_to_tasks_a_plan_and_the_effort() {
    let (mut h, [site, ..]) = tab(1300.0, 800.0);
    open(&mut h, "Faut-il un thème clair ?");
    click(&mut h, "Proposer les tâches");
    assert_eq!(
        h.state_mut().act.take(),
        Some(Act::ProposeTasks("c1".into()))
    );
    click(&mut h, "Valider le plan");
    assert_eq!(h.state_mut().act.take(), Some(Act::WritePlan("c1".into())));
    h.get_by_label("Autres actions").click();
    h.run_steps(24);
    h.get_by_label("Effort des prochaines sessions : Équilibré")
        .click();
    h.run_steps(24);
    h.get_by_label("Qualité").click();
    h.run_steps(24);
    let effort = Act::Effort(site.clone(), crate::model::Saving::Quality);
    assert_eq!(h.state_mut().act.take(), Some(effort));
    // Not while the AI answers.
    h.state_mut().asking = vec![asking(&site, "Et en sombre ?", "c1")];
    h.run_steps(4);
    assert!(h.query_by_label("Valider le plan").is_none());

    // A page outside any project has neither tasks nor a plan.
    let (mut s, _) = space();
    s.state.open = Open::Chat("c3".into());
    let h = harness(s, 1300.0, 800.0);
    h.get_by_label("Réponse à c3");
    assert!(h.query_by_label("Proposer les tâches").is_none());
}

/// The screen on conversation `id`, whose answer proposes three tasks, the first of which
/// « Site » has already; the ids of the projects.
fn proposing(id: &str, about: Option<&str>, w: f32) -> (Harness<'static, S>, [String; 3]) {
    let (mut s, ids) = space();
    s.ws.teams = vec![crate::model::Team {
        id: "t1".into(),
        name: "Tests".into(),
        ..Default::default()
    }];
    let pr = s.ws.page_mut(&ids[0]).unwrap().project.as_mut().unwrap();
    pr.add_step("Export : ajouter un bouton PDF", "moi");
    let answer = "Voici.\n\n```etapes\n### Export : ajouter le bouton PDF\n### Tests : vérifier l'export\n\
                  Équipe : Tests\nConstat : rien ne le teste.\n### Docs : décrire l'export\n```";
    let (text, found) = crate::sync::proposed::split(answer);
    assert_eq!((text.as_str(), found.len()), ("Voici.", 3));
    let c = s.chats.get_mut(id).unwrap();
    c.tasks.clear();
    if let Some(about) = about {
        c.project = about.into();
    }
    c.exchanges[0].proposal = proposal::Proposal::of(found, &s.ws.teams);
    s.state.open = Open::Chat(id.into());
    (harness(s, w, 1000.0), ids)
}

fn steps<'a>(h: &'a Harness<'static, S>, id: &str) -> &'a [crate::project::Step] {
    &h.state().ws.page(id).unwrap().project.as_ref().unwrap().steps
}

#[test]
fn the_tasks_proposed_are_added_by_a_click_then_taken_away_again() {
    let (mut h, [site, ..]) = proposing("c1", None, 1300.0);
    h.get_by_label("Je propose 3 tâches");
    h.get_by_label("Existe déjà, ouverte : « Export : ajouter un bouton PDF »");
    h.get_by_label("Équipe de « Tests : vérifier l'export » : Tests");
    assert_eq!(steps(&h, &site).len(), 1, "nothing without a click");
    click(&mut h, "Ajouter les 2 tâches");
    assert_eq!(steps(&h, &site).len(), 3);
    assert!(steps(&h, &site)[1].description.contains("rien ne le teste"));
    h.get_by_label("2 tâches ajoutées au projet Site");
    assert_eq!(data(h.state()).rows(Some(&site))[0].foot, "2 tâches ajoutées");
    assert!(h.query_by_label("Je propose 3 tâches").is_none());

    // The link leads to the task.
    let step = steps(&h, &site)[1].id.clone();
    click(&mut h, "Tests : vérifier l'export");
    assert_eq!(h.state_mut().act.take(), Some(Act::Step(site.clone(), step)));

    click(&mut h, "Annuler");
    assert_eq!(steps(&h, &site).len(), 1);
    h.get_by_label("Je propose 3 tâches");
}

#[test]
fn a_task_proposed_is_unticked_changed_or_turned_down() {
    let (mut h, [site, ..]) = proposing("c1", None, 1300.0);
    h.get_by_role_and_label(egui::Role::CheckBox, "Tests : vérifier l'export")
        .click();
    h.run_steps(24);
    h.get_by_label("Ajouter la tâche");
    h.get_by_label("Équipe de « Docs : décrire l'export » : Sans équipe")
        .click();
    h.run_steps(24);
    h.get_by_label("Tests").click();
    h.run_steps(24);
    h.get_by_label("Équipe de « Docs : décrire l'export » : Tests");

    // Its details unfold, and are changed there.
    let folded = h.get_all_by_role_and_label(egui::Role::Button, "Détails ▸");
    folded.last().unwrap().click();
    h.run_steps(24);
    let field = "Détails de « Docs : décrire l'export »";
    h.get_by_label(field).focus();
    h.run_steps(3);
    h.get_by_label(field).type_text("Dans le guide.");
    h.run_steps(3);

    click(&mut h, "Annuler");
    assert_eq!(steps(&h, &site).len(), 1);
    h.get_by_label("Tâches proposées écartées : rien n'a été ajouté.");
    click(&mut h, "Revoir les 3 tâches non ajoutées");
    // As they were left.
    click(&mut h, "Ajouter la tâche");
    let s = &steps(&h, &site)[1];
    assert_eq!(
        (s.title.as_str(), s.team_id.as_deref()),
        ("Docs : décrire l'export", Some("t1"))
    );
    assert_eq!(s.description, "Dans le guide.");
}

#[test]
fn nothing_can_be_added_by_a_reader_or_to_a_read_only_project() {
    for reader in [true, false] {
        let (mut h, [site, ..]) = proposing("c1", None, 1300.0);
        h.state_mut().reader = reader;
        let pr = h.state_mut().ws.page_mut(&site).unwrap();
        pr.project.as_mut().unwrap().read_only = !reader;
        h.run_steps(4);
        h.get_by_label_contains(if reader { "Tu es lecteur" } else { "en lecture seule" });
        click(&mut h, "Ajouter les 2 tâches");
        assert_eq!(steps(&h, &site).len(), 1);
    }
}

#[test]
fn the_tasks_of_a_question_without_a_project_ask_which_one() {
    // On a narrow window too.
    for w in [1300.0, 760.0] {
        let (mut h, [_, atelier, _]) = proposing("c2", Some(NO_PROJECT), w);
        h.get_by_label("Dans quel projet les mettre ?");
        click(&mut h, "Ajouter les 3 tâches");
        assert!(steps(&h, &atelier).is_empty());
        click(&mut h, "Choisir un projet ▾");
        h.get_by_label("Atelier").click();
        h.run_steps(24);
        click(&mut h, "Ajouter les 3 tâches");
        assert_eq!(steps(&h, &atelier).len(), 3);
        h.get_by_label("3 tâches ajoutées au projet Atelier");
    }
}

/// The same, in a space with the usual teams, the first task (a button) wanted all the same.
fn on_a_screen(w: f32) -> (Harness<'static, S>, String) {
    let (mut h, [site, ..]) = proposing("c1", None, w);
    let s = h.state_mut();
    s.ws.teams = crate::teams::defaults();
    s.chats.get_mut("c1").unwrap().exchanges[0].proposal.tasks[0].keep = Some(true);
    h.run_steps(4);
    (h, site)
}

fn has(h: &Harness<'static, S>, button: &str) -> bool {
    h.query_by_role_and_label(egui::Role::Button, button).is_some()
}

#[test]
fn the_tasks_wait_for_a_drawing_taken_back_by_a_click() {
    for w in [1300.0, 420.0] {
        let (mut h, site) = on_a_screen(w);
        h.get_by_label_contains("pour 3 maquettes");
        for name in ["Ajouter les 3 tâches", "Dessiner d'abord", "Lancer un débat"] {
            let r = h.get_by_role_and_label(egui::Role::Button, name).rect();
            assert!(r.right() <= w, "{name}: {r:?}");
        }
        click(&mut h, "Dessiner d'abord");
        assert_eq!(steps(&h, &site).len(), 5);
        h.get_by_label_contains("4 tâches ajoutées au projet Site. L'équipe Design passe en premier");
        // The link leads to the step to start.
        let design = steps(&h, &site)[1].clone();
        assert_eq!(design.title, "Export : dessiner l'écran");
        click(&mut h, &design.title);
        let opened = Act::Step(site.clone(), design.id.clone());
        assert_eq!(h.state_mut().act.take(), Some(opened));
        click(&mut h, "Annuler");
        assert_eq!(steps(&h, &site).len(), 1);
        assert!(has(&h, "Dessiner d'abord"));
    }
}

#[test]
fn the_mockups_received_lead_to_their_comparison() {
    let (mut h, site) = on_a_screen(1300.0);
    click(&mut h, "Dessiner d'abord");
    let design = steps(&h, &site)[1].id.clone();
    assert!(!has(&h, "Voir le choix"));
    let pr = h.state_mut().ws.page_mut(&site).unwrap();
    pr.project.as_mut().unwrap().await_choice(&design, "ailleurs");
    h.run_steps(4);
    h.get_by_label("Des maquettes attendent ton choix.");
    assert!(!has(&h, "Annuler"), "it has begun");
    click(&mut h, "Voir le choix");
    assert_eq!(h.state_mut().act.take(), Some(Act::Mockups(site, design)));
}

#[test]
fn a_debate_is_opened_followed_or_taken_back_from_the_answer() {
    let (mut h, site) = on_a_screen(1300.0);
    click(&mut h, "Lancer un débat");
    let id = h.state().ws.debates[0].id.clone();
    assert_eq!(h.state().chats.get("c1").unwrap().debate, id);
    assert_eq!(data(h.state()).rows(Some(&site))[0].foot, "débat ouvert");
    assert!(!has(&h, "Lancer un débat"), "one at a time");
    click(&mut h, "Ouvrir le débat");
    assert_eq!(h.state_mut().act.take(), Some(Act::Debate(id.clone())));

    // An AI is speaking: it can't be taken back any more.
    h.state_mut().speaking = id;
    h.run_steps(4);
    h.get_by_label("Débat sur cette idée : en débat");
    h.state_mut().speaking.clear();
    h.run_steps(4);
    // The first « Annuler » is the card's, which turns the tasks down.
    let undo = h.get_all_by_role_and_label(egui::Role::Button, "Annuler");
    undo.last().unwrap().click();
    h.run_steps(24);
    assert!(h.state().chats.get("c1").unwrap().debate.is_empty());
    assert!(has(&h, "Lancer un débat"));

    // Given up later: where it ended is said, and another one can be opened.
    click(&mut h, "Lancer un débat");
    h.state_mut().ws.debates[1].decide(false).unwrap();
    h.run_steps(4);
    h.get_by_label("Débat sur cette idée : abandonnée");
    assert!(has(&h, "Lancer un débat"));
}

#[test]
fn a_way_on_that_makes_no_sense_is_not_shown() {
    let (mut h, _) = on_a_screen(1300.0);
    // A single AI has nobody to debate with.
    h.state_mut().debaters = 1;
    h.run_steps(4);
    assert!(has(&h, "Dessiner d'abord") && !has(&h, "Lancer un débat"));
    // The task about a button left out, no screen is left to draw.
    h.get_by_role_and_label(egui::Role::CheckBox, "Export : ajouter le bouton PDF")
        .click();
    h.run_steps(24);
    assert!(!has(&h, "Dessiner d'abord"));
    assert!(h.query_by_label_contains("abonnement").is_none());

    // Shown, but not for who can't add anything.
    let (mut h, site) = on_a_screen(1300.0);
    h.state_mut().reader = true;
    h.run_steps(4);
    click(&mut h, "Dessiner d'abord");
    click(&mut h, "Lancer un débat");
    assert_eq!(steps(&h, &site).len(), 1);
    assert!(h.state().ws.debates.is_empty());
}

#[test]
fn a_question_without_a_project_can_be_debated_but_not_drawn() {
    let (mut h, [_, atelier, _]) = proposing("c2", Some(NO_PROJECT), 1300.0);
    h.state_mut().ws.teams = crate::teams::defaults();
    h.run_steps(4);
    click(&mut h, "Dessiner d'abord");
    assert!(steps(&h, &atelier).is_empty());
    click(&mut h, "Lancer un débat");
    assert_eq!(h.state().ws.debates[0].project, "");
}

#[test]
fn the_tab_is_dark_on_a_light_page_even_where_its_text_fades() {
    let seen = std::cell::Cell::new(egui::Color32::TRANSPARENT);
    let mut h = Harness::builder().build_ui(|ui| {
        ui.ctx().set_theme(egui::Theme::Light);
        let room = ui.max_rect();
        // The colour a scroll area fades its text into.
        seen.set(dark_place(ui, room, "p1").stack().bg_color());
    });
    h.run_steps(4);
    drop(h);
    assert_eq!(seen.get(), palette::BG);
}

#[test]
fn the_tab_leads_to_the_ai_s_own_sessions() {
    let (mut h, _) = tab(1300.0, 800.0);
    assert!(h.query_by_label_contains("Sessions de l'IA").is_none());
    h.state_mut().sessions = 3;
    h.run_steps(4);
    click(&mut h, "Sessions de l'IA (3)");
    assert_eq!(h.state_mut().act.take(), Some(Act::Sessions));
    open(&mut h, "Faut-il un thème clair ?");
    h.get_by_label("Autres actions").click();
    h.run_steps(24);
    h.get_by_label("Voir la session de l'IA").click();
    h.run_steps(24);
    assert_eq!(h.state_mut().act.take(), Some(Act::Session("c1".into())));
}
