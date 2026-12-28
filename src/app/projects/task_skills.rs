//! « Skills », in the details of a task: those chosen for it (`skills::assign`), each with why,
//! and what keeps one from being given to its session (`skills::shelf`). The person takes one off,
//! adds one, or leaves the choice to the AI again; a finished task is only read.

use super::*;
use crate::app::parts::kit::menu;
use crate::app::style::{hues, palette, skinned};
use crate::model::Team;
use crate::project::Step;
use crate::skills::assign::{self, TaskSkills};
use crate::skills::shelf::{Ask, Shelf, Stand};

/// A click in the card.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Clicked {
    /// « Voir ce skill », its name. `ask`: with what makes it usable, for the person to confirm.
    See { name: String, ask: bool },
    /// The skills the task has from now on; None: the AI chooses them.
    Keep(Option<TaskSkills>),
}

/// The card of the task `s`. `shelf`: the project's skills; None: not read yet. `theirs`: its AI
/// is another member's to choose, on their computer. `ro`: the project can't be changed here.
pub(super) fn card(
    ui: &mut egui::Ui,
    s: &Step,
    teams: &[Team],
    shelf: Option<&Shelf>,
    theirs: bool,
    ro: bool,
    t: &Tone,
) -> Option<Clicked> {
    let open = s.status != StepStatus::Done;
    let edit = open && !theirs && !ro;
    let team = crate::team_ai::team_of(s, teams).map(|x| x.id.as_str());
    // Chosen for the team it had before: chosen again when an AI takes it.
    let kept = s.skills.as_ref().filter(|k| !open || k.holds_for(team));
    if theirs && kept.is_none() {
        return None;
    }
    let mut clicked = None;
    let frame = egui::Frame::new()
        .fill(t.card)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::symmetric(14, 12));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new("Skills").font(semibold(14.0)).color(t.text));
        let mine = kept.is_some_and(|k| k.by_person());
        if let Some(k) = kept.filter(|k| !k.list.is_empty()) {
            let accent = if skinned(ui) { palette::ACCENT_LIGHT } else { BLUE };
            say(ui, chosen_by(mine), 12.5, accent);
            // Done: what stands in the way now no longer matters.
            let stands: Vec<_> = match shelf.filter(|_| open) {
                Some(shelf) => shelf.chosen(k, team),
                None => k.list.iter().map(|c| (c.clone(), Stand::Usable)).collect(),
            };
            for (c, stand) in stands {
                ui.add_space(6.0);
                if name_line(ui, &c.name, edit, t) {
                    clicked = Some(Clicked::Keep(Some(k.without(&c.name))));
                }
                if !c.why.is_empty() {
                    say(ui, &c.why, 12.5, t.secondary);
                } else if mine {
                    say(ui, crate::tr!("Ajouté par toi.", "Added by you."), 12.5, t.secondary);
                }
                if let Some(why) = left_out(stand) {
                    say(ui, &why, 12.5, hues(ui).orange);
                    if stand != Stand::Gone && quiet_link_flush(ui, see(), t).clicked() {
                        let ask = matches!(stand, Stand::Waiting(_));
                        clicked = Some(Clicked::See { name: c.name, ask });
                    }
                }
            }
            if open && let Some((ai, _)) = crate::team_ai::by_hand(s, teams) {
                ui.add_space(6.0);
                say(ui, &not_handed(ai), 12.0, hues(ui).orange);
            }
        } else if mine && open {
            say(ui, none_by_person(), 12.5, t.tertiary);
        } else {
            say(ui, none_said(kept.is_some(), open), 12.5, t.tertiary);
        }
        if !edit {
            return;
        }
        ui.add_space(8.0);
        if let Some(k) = shelf.and_then(|shelf| add_one(ui, shelf, kept, t)) {
            clicked = Some(Clicked::Keep(Some(k)));
        }
        if mine {
            let leave = crate::tr!("Laisser l'IA choisir", "Let the AI choose");
            if quiet_link_flush(ui, leave, t).clicked() {
                clicked = Some(Clicked::Keep(None));
            }
        }
    });
    clicked
}

/// The name of a skill, and « Retirer » at its right when it can be: true once clicked.
fn name_line(ui: &mut egui::Ui, name: &str, edit: bool, t: &Tone) -> bool {
    let name = crate::richtext::one_line(name, 80);
    let label = egui::Label::new(RichText::new(name).font(semibold(13.0)).color(t.text)).wrap();
    if !edit {
        ui.add(label);
        return false;
    }
    let take_off = |ui: &mut egui::Ui| {
        let r = quiet_link(ui, crate::tr!("Retirer", "Remove"), t);
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            // On the line of the link, whose box is taller than its words.
            ui.add_space(4.0);
            ui.add(label);
        });
        r.clicked()
    };
    // From the right: the name takes what is left, on as many lines as it needs.
    let room = egui::vec2(ui.available_width(), 0.0);
    let line = egui::Layout::right_to_left(egui::Align::Min);
    ui.allocate_ui_with_layout(room, line, take_off).inner
}

/// « Ajouter un skill », whose menu has those of the project the task `kept` them for doesn't
/// have: the task's skills with the one picked. Only words when none can be added.
fn add_one(
    ui: &mut egui::Ui,
    shelf: &Shelf,
    kept: Option<&TaskSkills>,
    t: &Tone,
) -> Option<TaskSkills> {
    let has = kept.map_or(0, |k| k.list.len());
    if has >= assign::MAX {
        let max = assign::MAX;
        let full = crate::trf!(
            "{max} skills au plus par tâche : retires-en un pour en ajouter un autre.",
            "{max} skills at most for a task: remove one to add another."
        );
        say(ui, &full, 12.0, t.tertiary);
        return None;
    }
    let more = shelf.to_add(kept);
    if more.is_empty() {
        if has == 0 {
            let none = crate::tr!(
                "Ce projet n'a aucun skill à ajouter : l'écran Skills en propose.",
                "This project has no skill to add: the Skills screen offers some."
            );
            say(ui, none, 12.0, t.tertiary);
        }
        return None;
    }
    let button = quiet_link_flush(ui, crate::tr!("Ajouter un skill", "Add a skill"), t);
    let picked = menu::show(&button, |m| {
        let mut picked = None;
        for s in &more {
            let name = crate::richtext::one_line(&s.name, 80);
            let says = crate::richtext::one_line(&s.description, 240);
            let mut row = menu::Item::new(&name).help(&says);
            if matches!(s.stand, Stand::Waiting(_)) {
                row = row.value(crate::tr!("attend ton accord", "waits for your consent"));
            }
            if m.item(row) {
                picked = Some(kept.cloned().unwrap_or_default().with(&s.name));
            }
        }
        picked
    });
    picked.and_then(|r| r.inner)
}

/// Said over the skills of a task: who chose them.
fn chosen_by(mine: bool) -> &'static str {
    if mine {
        crate::tr!("Choisis par toi pour cette tâche", "Chosen by you for this task")
    } else {
        crate::tr!(
            "Choisis par l'IA pour l'équipe et la tâche",
            "Chosen by the AI for the team and the task"
        )
    }
}

/// Said once the person took them all off.
fn none_by_person() -> &'static str {
    crate::tr!(
        "Tu as choisi de faire cette tâche sans skill.",
        "You chose to have this task done without a skill."
    )
}

fn say(ui: &mut egui::Ui, text: &str, size: f32, ink: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(ink)).wrap());
}

fn see() -> &'static str {
    crate::tr!("Voir ce skill", "See this skill")
}

/// Said of a task without a skill; `chosen`: none was found useful, rather than not looked for.
fn none_said(chosen: bool, open: bool) -> &'static str {
    match (chosen, open) {
        (true, true) => crate::tr!(
            "L'IA n'a trouvé aucun skill utile pour cette tâche.",
            "The AI found no useful skill for this task."
        ),
        (true, false) => {
            crate::tr!("Cette tâche a été faite sans skill.", "This task was done without a skill.")
        }
        (false, true) => crate::tr!(
            "Pas encore choisis : ils le seront quand une IA prendra la tâche.",
            "Not chosen yet: they will be when an AI takes the task."
        ),
        (false, false) => {
            crate::tr!("Aucun skill noté pour cette tâche.", "No skill noted for this task.")
        }
    }
}

/// Said when the person opens the task's AI by hand (Antigravity…): such a conversation doesn't
/// get `use_skill`, thus not the skills chosen.
fn not_handed(ai: crate::auto::Agent) -> String {
    let ai = ai.label();
    crate::trf!(
        "Orchestra ne peut pas transmettre ces skills à {ai}.",
        "Orchestra can't hand these skills over to {ai}."
    )
}

/// Why a skill chosen isn't given to the task's session. None: it is.
fn left_out(stand: Stand) -> Option<String> {
    let said = match stand {
        Stand::Usable => return None,
        Stand::Waiting(ask) => {
            let why = waits_for(ask);
            return Some(crate::trf!("Attend ton accord : {why}.", "Waits for your consent: {why}."));
        }
        Stand::Danger(rule) => {
            let found = rule.label();
            return Some(crate::trf!(
                "Plus sûr, l'IA ne le reçoit pas : le contrôle y a trouvé un danger ({found}).",
                "No longer safe, the AI doesn't get it: the check found a danger in it ({found})."
            ));
        }
        Stand::Unchecked => crate::tr!(
            "L'IA ne le reçoit pas : ses fichiers ont changé depuis leur contrôle.",
            "The AI doesn't get it: its files changed since they were checked."
        ),
        Stand::Refused => crate::tr!(
            "L'IA ne le reçoit pas : tu l'as refusé.",
            "The AI doesn't get it: you refused it."
        ),
        Stand::NotGiven => crate::tr!(
            "L'IA ne le reçoit pas : le projet est en Manuel et l'équipe de la tâche n'a pas ce skill.",
            "The AI doesn't get it: the project is on Manual and the task's team doesn't have this skill."
        ),
        Stand::Off => crate::tr!(
            "L'IA ne le reçoit pas : il est éteint dans ce projet.",
            "The AI doesn't get it: it is switched off in this project."
        ),
        Stand::Gone => crate::tr!(
            "L'IA ne le reçoit pas : il n'est plus dans Orchestra.",
            "The AI doesn't get it: it is no longer in Orchestra."
        ),
    };
    Some(said.into())
}

fn waits_for(ask: Ask) -> String {
    match ask {
        Ask::NewVersion => crate::tr!(
            "ses fichiers ont changé depuis que tu l'as autorisé",
            "its files changed since you allowed it"
        ),
        Ask::Found(rule, 1) => {
            let found = rule.label();
            return crate::trf!("le contrôle a relevé un point ({found})", "the check found a point ({found})");
        }
        Ask::Found(rule, n) => {
            let found = rule.label();
            return crate::trf!(
                "le contrôle a relevé {n} points, dont : {found}",
                "the check found {n} points, among them: {found}"
            );
        }
        Ask::Author => crate::tr!(
            "Orchestra ne connaît pas son auteur",
            "Orchestra doesn't know its author"
        ),
        Ask::Files => crate::tr!(
            "rien ne dit que ses fichiers sont ceux de son auteur",
            "nothing says its files are its author's"
        ),
        Ask::Manual => crate::tr!(
            "le projet est en Manuel",
            "the project is on Manual"
        ),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::assign::{Chosen, TaskSkills};
    use crate::skills::picker::Picker;
    use crate::skills::scan::Rule;
    use crate::skills::shelf::OnShelf;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct S {
        step: Step,
        shelf: Option<Shelf>,
        theirs: bool,
        ro: bool,
        clicked: Option<Clicked>,
    }

    /// The card of a task with these skills, in a room `width` wide.
    fn drawn(width: f32, names: Option<&[&str]>, shelf: &[(&str, Stand)]) -> Harness<'static, S> {
        let mut pr = Project::default();
        let id = pr.add_step("Export : écrire les tests", "moi");
        let one = |n: &&str| Chosen { name: n.to_string(), why: format!("Utile pour {n}.") };
        pr.set_step_skills(&id, names.map(|names| TaskSkills {
            list: names.iter().map(one).collect(),
            ..Default::default()
        }));
        let on = |(name, stand): &(&str, Stand)| OnShelf {
            name: name.to_string(),
            description: String::new(),
            stand: *stand,
        };
        let shelf = Shelf::of(shelf.iter().map(on).collect(), Picker::Auto, &[]);
        let step = pr.steps.remove(0);
        let state = S { step, shelf: Some(shelf), theirs: false, ro: false, clicked: None };
        let mut h = Harness::builder().with_size([width, 700.0]).build_ui_state(
            |ui, s: &mut S| {
                if crate::app::fonts_ready(ui) {
                    let t = tone(ui.visuals().dark_mode);
                    let shelf = s.shelf.as_ref();
                    let clicked = card(ui, &s.step, &[], shelf, s.theirs, s.ro, &t);
                    // As the tab does with it.
                    if let Some(Clicked::Keep(k)) = &clicked {
                        s.step.skills = k.clone();
                    }
                    s.clicked = clicked.or(s.clicked.take());
                }
            },
            state,
        );
        h.run();
        h
    }

    /// Each skill with why it was chosen, and what keeps one from being given, wide or narrow.
    #[test]
    fn a_skill_left_out_is_never_silent() {
        let long = "un-skill-au-nom-vraiment-tres-long-qui-ne-tient-pas-sur-une-seule-ligne";
        let shelf = [
            ("tdd", Stand::Usable),
            ("pdf", Stand::Waiting(Ask::Found(Rule::Network, 1))),
            (long, Stand::Danger(Rule::RemoteScript)),
        ];
        for width in [900.0, 280.0] {
            let mut h = drawn(width, Some(&["tdd", "pdf", long]), &shelf);
            h.get_by_label("Choisis par l'IA pour l'équipe et la tâche");
            h.get_by_label("Utile pour tdd.");
            h.get_by_label("Attend ton accord : le contrôle a relevé un point (Accède à Internet).");
            let danger = h.get_by_label_contains("le contrôle y a trouvé un danger").rect();
            let name = h.get_by_label(long).rect();
            for r in [danger, name] {
                assert!(r.left() >= 0.0 && r.right() <= width, "{r:?} in {width}");
            }
            // One link for each of the two left out; the first opens what the person can allow.
            assert_eq!(h.get_all_by_label("Voir ce skill").count(), 2);
            h.get_all_by_label("Voir ce skill").next().unwrap().click();
            h.run();
            let see = Clicked::See { name: "pdf".into(), ask: true };
            assert_eq!(h.state().clicked, Some(see));
        }
    }

    /// Clicks the first « `label` ».
    fn click(h: &mut Harness<'static, S>, label: &str) {
        h.get_all_by_label(label).next().unwrap().click();
        // Slow enough for two clicks not to make a double one.
        h.run_steps(24);
    }

    fn has(h: &Harness<'static, S>) -> Vec<String> {
        let k = h.state().step.skills.as_ref();
        k.map(|k| k.list.iter().map(|c| c.name.clone()).collect()).unwrap_or_default()
    }

    /// Taken off, added, then left to the AI again, wide or narrow.
    #[test]
    fn the_person_changes_the_skills() {
        let shelf = [
            ("tdd", Stand::Usable),
            ("pdf", Stand::Usable),
            ("lint", Stand::Usable),
            ("ask", Stand::Waiting(Ask::Author)),
            ("bad", Stand::Danger(Rule::RemoteScript)),
        ];
        for width in [900.0, 280.0] {
            let mut h = drawn(width, Some(&["tdd", "pdf"]), &shelf);
            let (name, off) = (h.get_by_label("tdd").rect(), h.get_all_by_label("Retirer").next());
            let off = off.unwrap().rect();
            assert!(off.right() <= width && name.right() <= off.left(), "{name:?} {off:?}");
            assert!(h.query_by_label("Laisser l'IA choisir").is_none());
            click(&mut h, "Retirer");
            assert_eq!(has(&h), ["pdf"]);
            h.get_by_label("Choisis par toi pour cette tâche");
            h.get_by_label("Utile pour pdf.");

            click(&mut h, "Ajouter un skill");
            // Neither the one it has nor a danger; one that waits says so.
            h.get_by_label("lint");
            assert_eq!(h.get_all_by_label("pdf").count(), 1);
            assert!(h.query_by_label("bad").is_none());
            h.get_by_label_contains("ask").click();
            h.run_steps(24);
            assert_eq!(has(&h), ["pdf", "ask"]);
            h.get_by_label("Ajouté par toi.");
            h.get_by_label("Attend ton accord : Orchestra ne connaît pas son auteur.");
            click(&mut h, "Ajouter un skill");
            click(&mut h, "lint");
            // Three: no more.
            assert_eq!(has(&h), ["pdf", "ask", "lint"]);
            assert!(h.query_by_label("Ajouter un skill").is_none());
            h.get_by_label_contains("3 skills au plus par tâche");

            for _ in 0..3 {
                click(&mut h, "Retirer");
            }
            h.get_by_label("Tu as choisi de faire cette tâche sans skill.");
            click(&mut h, "Laisser l'IA choisir");
            assert_eq!(h.state().step.skills, None);
            h.get_by_label_contains("Pas encore choisis");
            h.get_by_label("Ajouter un skill");
        }
    }

    /// Finished, another member's or in a project that can't be changed: only read.
    #[test]
    fn the_skills_are_only_read_where_the_task_is_not_ours_to_change() {
        let cases: [fn(&mut S); 3] = [
            |s| s.step.status = StepStatus::Done,
            |s| s.theirs = true,
            |s| s.ro = true,
        ];
        for set in cases {
            let mut h = drawn(400.0, Some(&["tdd"]), &[("tdd", Stand::Usable), ("pdf", Stand::Usable)]);
            h.state_mut().step.skills.as_mut().unwrap().by = assign::By::Person;
            set(h.state_mut());
            h.run();
            h.get_by_label("Choisis par toi pour cette tâche");
            for button in ["Retirer", "Ajouter un skill", "Laisser l'IA choisir"] {
                assert!(h.query_by_label(button).is_none(), "{button}");
            }
        }
    }

    /// A project without a skill says where to find some.
    #[test]
    fn a_project_without_a_skill_offers_none() {
        let h = drawn(280.0, None, &[("off", Stand::Off)]);
        h.get_by_label_contains("l'écran Skills en propose");
        assert!(h.query_by_label("Ajouter un skill").is_none());
    }

    #[test]
    fn a_task_without_a_skill_says_so() {
        let said = |names, done: bool| {
            let mut h = drawn(400.0, names, &[]);
            if done {
                h.state_mut().step.status = StepStatus::Done;
                h.run();
            }
            h
        };
        said(None, false).get_by_label_contains("Pas encore choisis");
        said(Some(&[]), false).get_by_label_contains("aucun skill utile");
        said(None, true).get_by_label("Aucun skill noté pour cette tâche.");
        said(Some(&[]), true).get_by_label("Cette tâche a été faite sans skill.");
        // Another member's: their computer chooses.
        let mut h = drawn(400.0, None, &[]);
        h.state_mut().theirs = true;
        h.run();
        assert!(h.query_by_label("Skills").is_none());
    }

    /// Of a finished task, what was used; not what became of it since.
    #[test]
    fn a_finished_task_only_says_what_was_chosen() {
        let mut h = drawn(400.0, Some(&["tdd"]), &[]);
        h.get_by_label("L'IA ne le reçoit pas : il n'est plus dans Orchestra.");
        h.state_mut().step.status = StepStatus::Done;
        h.run();
        h.get_by_label("Utile pour tdd.");
        assert!(h.query_by_label_contains("L'IA ne le reçoit pas").is_none());
    }

    /// Skills an AI can't get are said, never left to be thought of use.
    #[test]
    fn a_task_says_when_its_ai_gets_no_skill() {
        use crate::auto::Agent;
        let mut h = drawn(400.0, Some(&["tdd"]), &[("tdd", Stand::Usable)]);
        assert!(h.query_by_label_contains("ne peut pas transmettre").is_none());
        h.state_mut().step.agent = Some(Agent::Antigravity);
        h.run();
        h.get_by_label("Orchestra ne peut pas transmettre ces skills à Antigravity CLI.");
        h.state_mut().step.agent = Some(Agent::ClaudeCode);
        h.run();
        assert!(h.query_by_label_contains("ne peut pas transmettre").is_none());
    }
}
