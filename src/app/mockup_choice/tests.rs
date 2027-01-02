//! Each way out of the choice, in the workspace then on the screen.

use super::*;
use crate::mockups::Proposal;
use crate::mockups::tests::mockup;
use crate::project::{Project, ProjectMember};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

/// Proposals of these many mockups, whose names say where they are. No picture on the disk.
fn proposals(sizes: &[usize]) -> Vec<Kept> {
    let one = |(n, size): (usize, &usize)| {
        let mut list: Vec<Mockup> = (0..*size)
            .map(|i| mockup("", i == 1 || *size == 1))
            .collect();
        for (i, m) in list.iter_mut().enumerate() {
            m.name = format!("Piste {}.{}", n + 1, i + 1);
        }
        let number = n as u32 + 1;
        let folder = std::env::temp_dir()
            .join("orch-no-mockup")
            .join(number.to_string());
        Kept {
            number,
            folder,
            proposal: Proposal {
                mockups: list,
                ..Default::default()
            },
        }
    };
    sizes.iter().enumerate().map(one).collect()
}

/// A project whose Design step waits for the choice, before a Development one.
struct World {
    ws: Workspace,
    project: String,
    design: String,
    dev: String,
}

impl World {
    fn new() -> World {
        let mut ws = Workspace {
            teams: crate::teams::defaults(),
            ..Default::default()
        };
        let project = ws.create_project("Site", "");
        let pr = ws.page_mut(&project).unwrap().project.as_mut().unwrap();
        let group = pr.add_group("Export", None);
        let design = pr.add_step("Dessiner", "moi");
        let dev = pr.add_step("Coder", "moi");
        pr.set_step_team(&design, Some(crate::teams::DESIGN));
        pr.set_step_team(&dev, Some("dev"));
        pr.set_step_group(&design, Some(&group), &[]);
        pr.set_step_group(&dev, Some(&group), std::slice::from_ref(&design));
        ws.mockups_brought(&project, &design);
        World {
            ws,
            project,
            design,
            dev,
        }
    }

    fn pr(&mut self) -> &mut Project {
        self.ws
            .page_mut(&self.project)
            .unwrap()
            .project
            .as_mut()
            .unwrap()
    }

    fn ask(&mut self, me: &str, asked: &Asked) -> Result<String, String> {
        let kept = proposals(&[3]);
        let on = (self.project.as_str(), self.design.as_str());
        settle(
            &mut self.ws,
            &Default::default(),
            on,
            me,
            asked,
            &kept,
            "Damien",
        )
    }

    fn dev_waits(&mut self) -> bool {
        let dev = self.dev.clone();
        let pr = self.pr();
        pr.steps
            .iter()
            .find(|s| s.id == dev)
            .is_some_and(|s| !pr.waiting_on(s).is_empty())
    }

    fn decisions(&mut self) -> Vec<String> {
        self.pr().decisions.iter().map(|d| d.text.clone()).collect()
    }
}

fn choose(place: usize, detail: &str) -> Asked {
    Asked::Choose {
        proposal: 1,
        place,
        detail: detail.into(),
    }
}

#[test]
fn a_choice_unlocks_the_next_team_and_is_noted_then_undone() {
    let mut w = World::new();
    assert!(w.dev_waits());
    assert_eq!(w.ws.unread(), 1, "the message of the mockups");
    w.ask("", &choose(2, "Bouton plus grand")).unwrap();
    assert!(!w.dev_waits());
    let noted = w.decisions();
    assert!(
        noted[0].contains("« Piste 1.3 »") && noted[0].contains("Bouton plus grand"),
        "{noted:?}"
    );
    // Its message is read; the one of the team that takes over is new.
    let unread: Vec<&str> =
        w.ws.inbox
            .iter()
            .filter(|m| !m.read)
            .map(|m| m.kind.as_str())
            .collect();
    assert_eq!(unread, [crate::teams::RELAY_KIND]);
    assert!(w.ask("", &choose(0, "")).is_err(), "chosen once");
    w.ask("", &Asked::Undo).unwrap();
    assert!(w.dev_waits());
    assert_eq!(w.decisions().len(), 2);
    // Too late once the next team has started.
    w.ask("", &choose(0, "")).unwrap();
    let dev = w.dev.clone();
    w.pr().claim_step(&dev, "ici#codex").unwrap();
    assert!(w.ask("", &Asked::Undo).is_err());
}

#[test]
fn a_mockup_replaced_meanwhile_is_not_chosen() {
    let mut w = World::new();
    let gone = Asked::Choose {
        proposal: 9,
        place: 0,
        detail: String::new(),
    };
    assert!(w.ask("", &gone).unwrap_err().contains("remplacer"));
    assert!(w.dev_waits() && w.decisions().is_empty());
}

#[test]
fn others_are_asked_for_three_times_at_most() {
    let mut w = World::new();
    let design = w.design.clone();
    for _ in 0..MAX_ROUNDS {
        w.ask("", &Asked::Others("Plus sobre".into())).unwrap();
        assert!(
            w.dev_waits()
                && w.pr()
                    .steps
                    .iter()
                    .any(|s| s.id == design && s.wants_others())
        );
        let project = w.project.clone();
        w.ws.mockups_brought(&project, &design);
    }
    assert!(w.ask("", &Asked::Others(String::new())).is_err());
    w.ask("", &Asked::Without).unwrap();
    assert!(!w.dev_waits());
    assert!(w.decisions()[0].contains("sans maquette"));
}

#[test]
fn another_member_doesn_t_choose() {
    let mut w = World::new();
    let member = |id: &str, role| ProjectMember {
        id: id.into(),
        name: id.into(),
        role,
        ai: String::new(),
    };
    w.pr().members = vec![
        member("ana", crate::team::Role::Admin),
        member("bo", crate::team::Role::Member),
    ];
    for asked in [choose(0, ""), Asked::Others(String::new()), Asked::Without] {
        assert!(w.ask("bo", &asked).is_err());
    }
    assert!(w.dev_waits());
    w.ask("ana", &choose(0, "")).unwrap();
    // Nor in a project in read-only.
    let mut w = World::new();
    w.pr().read_only = true;
    assert!(w.ask("", &choose(0, "")).is_err());
}

struct S {
    page: Page,
    draft: Draft,
    inbox: bool,
    asked: Option<Asked>,
}

type Drawn = Harness<'static, S>;

fn page(sizes: &[usize]) -> Page {
    Page {
        task: "Dessiner l'écran".into(),
        project: "Site".into(),
        stage: Stage::Waiting,
        may: true,
        rounds: 0,
        picked: None,
        sheet: None,
        made: None,
        kept: Arc::new(proposals(sizes)),
    }
}

/// The task after the choice shows the mockup it follows, whose picture isn't here.
#[test]
fn the_next_task_shows_the_mockup_it_follows() {
    let mut w = World::new();
    let (project, design, dev) = (w.project.clone(), w.design.clone(), w.dev.clone());
    let shown = |w: &mut World, step: &str| {
        let (pr, project, step) = (w.pr().clone(), project.clone(), step.to_string());
        let mut h = Harness::builder().with_size([320.0, 500.0]).build_ui_state(
            move |ui, open: &mut Option<String>| {
                if !crate::app::fonts_ready(ui) {
                    return;
                }
                let s = pr.steps.iter().find(|s| s.id == step).unwrap();
                *open = followed(ui, &project, &pr, s).or(open.take());
            },
            None,
        );
        h.run_steps(6);
        h
    };
    assert!(shown(&mut w, &dev).query_by_label("Voir la maquette").is_none());
    w.ask("", &choose(2, "Bouton plus grand")).unwrap();
    assert!(shown(&mut w, &design).query_by_label("Voir la maquette").is_none());
    let mut h = shown(&mut w, &dev);
    h.get_by_label("Piste 1.3");
    h.get_by_label("Détail à changer : Bouton plus grand");
    h.get_by_label("L'image est restée sur l'ordinateur où l'IA l'a dessinée.");
    h.get_by_label("Voir la maquette").click();
    h.run_steps(24);
    assert_eq!(h.state().as_ref(), Some(&design));
}

#[test]
fn the_values_chosen_are_shown_without_the_picture() {
    let chosen = Page {
        stage: Stage::Picked("Dense".into(), false),
        sheet: Some(mockup("", true).sheet),
        ..page(&[])
    };
    let h = drawn(chosen, false, 700.0);
    h.get_by_label("L'image est restée sur l'ordinateur où l'IA l'a dessinée.");
    h.get_by_label("fond #0F1115");
}

/// The screen made, compared by the Tests team: `gaps`, each to fix or accepted.
fn made(gaps: &[(&str, bool)]) -> Made {
    use crate::project::compared_tests::{found, project};
    let (mut pr, [design, _, tests]) = project();
    let c = crate::project::Comparison {
        on: crate::store::computer_id(),
        ..found(&design, gaps)
    };
    pr.keep_comparison(&tests, c);
    let step = pr.steps.iter().find(|s| s.id == design).unwrap();
    Made::with("p", &pr, step).unwrap()
}

fn merging(made: Made) -> Page {
    Page {
        stage: Stage::Picked("Piste 1.2".into(), false),
        picked: Some((1, 1)),
        made: Some(made),
        ..page(&[3])
    }
}

#[test]
fn the_screen_made_is_shown_beside_its_mockup_with_the_differences() {
    for width in [1300.0, 500.0] {
        let m = made(&[("Marge de 14 px", false), ("Bouton gris", true)]);
        let wide = m.pictures[0].clone().unwrap();
        let mut h = drawn(merging(m), false, width);
        h.get_by_label("Avant la fusion");
        h.get_by_label("Écarts à corriger : 1");
        h.get_by_label("À corriger : Bouton gris");
        h.get_by_label("Accepté : Marge de 14 px");
        let at = |h: &Drawn, name: &str| h.get_by_label(&format!("Ouvrir l'image : {name}")).rect();
        let (mockup, screen) = (at(&h, "Maquette choisie"), at(&h, "Écran réalisé"));
        at(&h, "Écran réalisé, en étroit");
        if width > 1000.0 {
            assert!(mockup.right() <= screen.left() && mockup.top() == screen.top());
        } else {
            assert!(mockup.bottom() <= screen.top() && screen.right() <= width);
        }
        let asked = click(&mut h, "Ouvrir l'image : Écran réalisé");
        assert_eq!(asked, Some(Asked::View(wide)));
    }
}

#[test]
fn a_screen_nobody_saw_is_said_so_before_the_merge() {
    use crate::project::compared_tests::project;
    // Never compared, once the group waits for the merge; nothing is said before.
    let (mut pr, [design, _, tests]) = project();
    let with = |pr: &Project| {
        let step = pr.steps.iter().find(|s| s.id == design).unwrap();
        Made::with("p", pr, step)
    };
    assert!(with(&pr).is_none());
    pr.finish_step(&tests);
    let h = drawn(merging(with(&pr).unwrap()), false, 1300.0);
    h.get_by_label("Écran non comparé à la maquette");
    h.get_by_label_contains("Personne n'a comparé l'écran");
    // Compared without a picture.
    let unseen = Made {
        verdict: crate::project::Verdict::Unseen,
        pictures: [None, None],
        missing: "Serveur arrêté".into(),
        ..made(&[])
    };
    let h = drawn(merging(unseen), false, 1300.0);
    h.get_by_label("Écran non comparé à la maquette");
    h.get_by_label("Ce que l'IA n'a pas pu voir : Serveur arrêté");
    assert!(h.query_by_label("Aucun écart trouvé avec la maquette").is_none());
    // Both seen, without any difference.
    drawn(merging(made(&[])), false, 1300.0).get_by_label("Aucun écart trouvé avec la maquette");
}

fn drawn(page: Page, inbox: bool, width: f32) -> Drawn {
    let s = S {
        page,
        draft: Draft::default(),
        inbox,
        asked: None,
    };
    let mut h = Harness::builder()
        .with_size([width, 2400.0])
        .build_ui_state(
            |ui, s: &mut S| {
                if !crate::app::fonts_ready(ui) {
                    return;
                }
                let asked = match s.inbox {
                    true => inbox_card(ui, &s.page),
                    false => screen(ui, &s.page, &mut s.draft),
                };
                s.asked = asked.or(s.asked.take());
            },
            s,
        );
    h.run_steps(6);
    h
}

fn click(h: &mut Drawn, label: &str) -> Option<Asked> {
    h.state_mut().asked = None;
    // Its name is also written beside it.
    let button = egui::Role::Button;
    let of = |h: &Drawn| h.query_by_role_and_label(button, label).is_some();
    let role = if of(h) {
        button
    } else {
        egui::Role::RadioButton
    };
    h.get_by_role_and_label(role, label).click();
    h.run_steps(24);
    h.state_mut().asked.take()
}

#[test]
fn the_option_looked_at_is_the_one_chosen_with_its_detail() {
    let mut h = drawn(page(&[3]), false, 1300.0);
    h.get_by_label("Choix d'une maquette");
    // The advised one first.
    assert_eq!(click(&mut h, "Choisir cette maquette"), Some(choose(1, "")));
    assert_eq!(click(&mut h, "Piste 1.3"), None);
    h.get_by_role_and_label(egui::Role::TextInput, "Un détail à changer ?");
    h.get_by_role(egui::Role::TextInput).focus();
    h.run_steps(2);
    h.get_by_role(egui::Role::TextInput)
        .type_text(" Bouton plus grand ");
    h.run_steps(4);
    assert_eq!(
        click(&mut h, "Choisir cette maquette"),
        Some(choose(2, "Bouton plus grand"))
    );
}

#[test]
fn the_words_of_an_option_choose_it_too() {
    let mut h = drawn(page(&[3]), false, 1300.0);
    h.get_by_role_and_label(egui::Role::Label, "Piste 1.3").click();
    h.run_steps(24);
    assert_eq!(click(&mut h, "Choisir cette maquette"), Some(choose(2, "")));
}

#[test]
fn a_choice_undone_is_there_to_be_changed() {
    let picked = Picked {
        proposal: 1,
        place: 2,
        detail: "Bouton plus grand".into(),
        ..Default::default()
    };
    let mut h = drawn(page(&[3, 2]), false, 1300.0);
    h.state_mut().draft = Draft::after(Some(picked));
    h.run_steps(4);
    let again = Asked::Choose {
        proposal: 1,
        place: 2,
        detail: "Bouton plus grand".into(),
    };
    assert_eq!(click(&mut h, "Choisir cette maquette"), Some(again));
    let after = Draft::after(None);
    assert!(after.top && after.detail.is_empty() && after.place.is_none());
}

#[test]
fn the_keyboard_compares_the_options_in_full_screen() {
    let mut h = drawn(page(&[3]), false, 1300.0);
    click(&mut h, "Voir en plein écran");
    assert!(h.state().draft.full);
    h.get_by_label("Piste 1.2 · 2 / 3");
    for (key, name) in [
        (egui::Key::ArrowRight, "Piste 1.3 · 3 / 3"),
        (egui::Key::ArrowRight, "Piste 1.1 · 1 / 3"),
        (egui::Key::ArrowLeft, "Piste 1.3 · 3 / 3"),
    ] {
        h.key_press(key);
        h.run_steps(4);
        h.get_by_label(name);
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(!h.state().draft.full && h.state().asked.is_none());
}

#[test]
fn a_single_mockup_is_approved() {
    let mut h = drawn(page(&[1]), false, 700.0);
    h.get_by_label("Valider cette maquette ?");
    assert_eq!(click(&mut h, "Valider cette maquette"), Some(choose(0, "")));
}

#[test]
fn earlier_options_can_still_be_chosen() {
    let mut h = drawn(page(&[3, 2]), false, 1300.0);
    h.get_by_role_and_label(egui::Role::Button, "Piste 2.1");
    click(&mut h, "Proposition 1");
    assert_eq!(click(&mut h, "Choisir cette maquette"), Some(choose(1, "")));
}

#[test]
fn others_are_asked_for_with_a_remark_and_going_without_is_confirmed() {
    let mut h = drawn(page(&[3]), false, 1300.0);
    assert_eq!(click(&mut h, "Demander d'autres pistes"), None);
    h.get_by_role_and_label(egui::Role::TextInput, "Que veux-tu voir changer ?");
    assert_eq!(
        click(&mut h, "Envoyer la demande"),
        Some(Asked::Others(String::new()))
    );
    assert_eq!(click(&mut h, "Continuer sans maquette"), None);
    assert_eq!(
        click(&mut h, "Confirmer : continuer sans maquette"),
        Some(Asked::Without)
    );
    // Three times already: said, and no longer offered.
    let h = drawn(
        Page {
            rounds: MAX_ROUNDS,
            ..page(&[3])
        },
        false,
        1300.0,
    );
    h.get_by_label_contains("Tu as déjà demandé d'autres pistes 3 fois");
    assert!(h.query_by_label("Demander d'autres pistes").is_none());
}

#[test]
fn who_can_t_choose_or_see_is_told_why() {
    let h = drawn(
        Page {
            may: false,
            ..page(&[3])
        },
        false,
        1300.0,
    );
    h.get_by_label_contains("Le choix revient à la personne responsable");
    assert!(h.query_by_label("Choisir cette maquette").is_none());
    assert!(h.query_by_label("Continuer sans maquette").is_none());
    // Drawn on another computer: the person can still decide.
    let h = drawn(page(&[]), false, 700.0);
    h.get_by_label_contains("Les images ne sont pas sur cet ordinateur");
    h.get_by_label("Continuer sans maquette");
    assert!(h.query_by_label("Choisir cette maquette").is_none());
}

#[test]
fn a_choice_made_can_be_undone_while_it_is_possible() {
    for inbox in [true, false] {
        let done = |undo| Page {
            stage: Stage::Picked("Dense".into(), undo),
            ..page(&[3])
        };
        let mut h = drawn(done(true), inbox, 1300.0);
        assert_eq!(click(&mut h, "Annuler"), Some(Asked::Undo));
        let h = drawn(done(false), inbox, 1300.0);
        h.get_by_label("Maquette choisie : « Dense ».");
        assert!(h.query_by_label("Annuler").is_none());
    }
}

#[test]
fn the_message_chooses_or_opens_the_comparison() {
    for width in [320.0, 700.0] {
        let mut h = drawn(page(&[1, 3]), true, width);
        let got = click(&mut h, "Choisir cette maquette : Piste 2.3");
        assert_eq!(
            got,
            Some(Asked::Choose {
                proposal: 2,
                place: 2,
                detail: String::new()
            })
        );
        assert_eq!(
            click(&mut h, "Comparer les maquettes en grand"),
            Some(Asked::Open)
        );
        assert_eq!(
            click(&mut h, "Voir « Piste 2.1 » en grand"),
            Some(Asked::Open)
        );
        let r = h.get_by_label("Comparer les maquettes en grand").rect();
        assert!(r.right() <= width, "{r:?}");
    }
}

#[test]
fn where_they_were_asked_for_the_mockups_show_in_small_and_lead_to_the_choice() {
    let strip_of = |w: &World, sizes: &[usize], width: f32| {
        let pr = w.ws.page(&w.project).unwrap().project.as_ref().unwrap();
        let step = pr.steps.iter().find(|s| s.id == w.design).unwrap().clone();
        let kept = proposals(sizes);
        let mut h = Harness::builder()
            .with_size([width, 900.0])
            .build_ui_state(
                move |ui, open: &mut bool| {
                    if crate::app::fonts_ready(ui) {
                        *open |= strip(ui, &step, &kept);
                    }
                },
                false,
            );
        h.run_steps(6);
        h
    };
    let mut w = World::new();
    for width in [320.0, 900.0] {
        for name in ["Comparer les maquettes en grand", "Voir « Piste 2.3 » en grand"] {
            let mut h = strip_of(&w, &[1, 3], width);
            h.get_by_label("Des maquettes attendent ton choix.");
            let button = h.get_by_role_and_label(egui::Role::Button, name);
            assert!(button.rect().right() <= width);
            button.click();
            h.run_steps(24);
            assert!(*h.state(), "{name}");
        }
    }
    strip_of(&w, &[1], 900.0).get_by_label("Une maquette attend ton accord.");
    // Chosen: its proposal is shown, even after another one.
    w.ask("", &choose(2, "")).unwrap();
    let h = strip_of(&w, &[3, 2], 900.0);
    h.get_by_label("Maquette choisie : « Piste 1.3 ».");
    h.get_by_label("Voir « Piste 1.1 » en grand");
}

#[test]
fn the_one_chosen_is_the_one_shown_until_another_is_looked_at() {
    let p = Page {
        picked: Some((1, 2)),
        ..page(&[3, 2])
    };
    let shown = |d: &Draft| looked(&p, d).map(|(k, i)| (k.number, i));
    let mut d = Draft::default();
    assert_eq!(shown(&d), Some((1, 2)));
    (d.proposal, d.place) = (Some(2), Some(0));
    assert_eq!(shown(&d), Some((2, 0)));
    // Gone since: the last proposal, on its advised one.
    d.proposal = Some(9);
    assert_eq!(shown(&d), Some((2, 1)));
}
