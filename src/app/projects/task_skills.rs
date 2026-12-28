//! « Skills », in the details of a task: those chosen for it (`skills::assign`), each with why,
//! and what keeps one from being given to its session (`skills::shelf`).

use super::*;
use crate::app::style::{hues, palette, skinned};
use crate::model::Team;
use crate::project::Step;
use crate::skills::shelf::{Ask, Shelf, Stand};

/// The card of the task `s`. `shelf`: the project's skills; None: not read yet. `theirs`: its AI
/// is another member's to choose, on their computer.
pub(super) fn card(
    ui: &mut egui::Ui,
    (page_id, s): (&str, &Step),
    teams: &[Team],
    shelf: Option<&Shelf>,
    theirs: bool,
    t: &Tone,
    actions: &mut Vec<Action>,
) {
    let open = s.status != StepStatus::Done;
    let team = crate::team_ai::team_of(s, teams).map(|x| x.id.as_str());
    // Chosen for the team it had before: chosen again when an AI takes it.
    let kept = s.skills.as_ref().filter(|k| !open || k.team.as_deref() == team);
    if theirs && kept.is_none() {
        return;
    }
    let frame = egui::Frame::new()
        .fill(t.card)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::symmetric(14, 12));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new("Skills").font(semibold(14.0)).color(t.text));
        let Some(k) = kept.filter(|k| !k.list.is_empty()) else {
            say(ui, none_said(kept.is_some(), open), 12.5, t.tertiary);
            return;
        };
        let accent = if skinned(ui) { palette::ACCENT_LIGHT } else { BLUE };
        let by = crate::tr!(
            "Choisis par l'IA pour l'équipe et la tâche",
            "Chosen by the AI for the team and the task"
        );
        say(ui, by, 12.5, accent);
        // Done: what stands in the way now no longer matters.
        let stands: Vec<_> = match shelf.filter(|_| open) {
            Some(shelf) => shelf.chosen(k, team),
            None => k.list.iter().map(|c| (c.clone(), Stand::Usable)).collect(),
        };
        for (c, stand) in stands {
            ui.add_space(6.0);
            let name = crate::richtext::one_line(&c.name, 80);
            ui.add(egui::Label::new(RichText::new(&name).font(semibold(13.0)).color(t.text)).wrap());
            if !c.why.is_empty() {
                say(ui, &c.why, 12.5, t.secondary);
            }
            if let Some(why) = left_out(stand) {
                say(ui, &why, 12.5, hues(ui).orange);
                if stand != Stand::Gone && quiet_link(ui, see(), t).clicked() {
                    let ask = matches!(stand, Stand::Waiting(_));
                    actions.push(Action::ShowSkill { project: page_id.into(), name: c.name, ask });
                }
            }
        }
        if open && let Some((ai, _)) = crate::team_ai::by_hand(s, teams) {
            ui.add_space(6.0);
            say(ui, &not_handed(ai), 12.0, hues(ui).orange);
        }
    });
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
        actions: Vec<Action>,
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
        let state = S { step: pr.steps.remove(0), shelf: Some(shelf), theirs: false, actions: vec![] };
        let mut h = Harness::builder().with_size([width, 700.0]).build_ui_state(
            |ui, s: &mut S| {
                if crate::app::fonts_ready(ui) {
                    let t = tone(ui.visuals().dark_mode);
                    let shelf = s.shelf.as_ref();
                    card(ui, ("p1", &s.step), &[], shelf, s.theirs, &t, &mut s.actions);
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
            assert!(matches!(
                &h.state().actions[..],
                [Action::ShowSkill { project, name, ask: true }] if project == "p1" && name == "pdf"
            ));
        }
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
