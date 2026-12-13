//! Who a task is for, in its details and on its row: the person responsible, and the AI (with
//! its model) it is entrusted to.

use super::*;

/// The width of a field (a menu) in a task's details, after its name.
pub(super) const FIELD_W: f32 = 180.0;

/// A field's name in a task's details, in a column of the same width so the fields line up.
pub(super) fn field_label(ui: &mut egui::Ui, text: &str, t: &Tone) {
    ui.allocate_ui_with_layout(
        egui::vec2(84.0, 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(egui::vec2(84.0, 22.0));
            ui.label(RichText::new(text).size(12.5).color(t.tertiary));
        },
    );
}

/// The name of a step's responsible person, « (vous) » for oneself; None when `id` is
/// nobody among the members (gone from the space, or not received yet).
pub(super) fn assignee_name(members: &[ProjectMember], id: &str, me: &str) -> Option<String> {
    let m = members.iter().find(|m| m.id == id && m.ai.is_empty())?;
    Some(if m.id == me {
        crate::trf!("{} (vous)", "{} (you)", m.name)
    } else {
        m.name.clone()
    })
}

fn unknown_assignee() -> &'static str {
    crate::tr!("Membre inconnu", "Unknown member")
}

/// The responsible person on a step's row: their initial in their colour (a grey « ? » for
/// someone not among the members), their name on hover.
pub(super) fn assignee_face(ui: &mut egui::Ui, members: &[ProjectMember], id: &str, me: &str, t: &Tone) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::hover());
    let name = assignee_name(members, id, me);
    // The colour follows the name alone, as on the members card.
    let (color, initial) = match members.iter().find(|m| m.id == id && m.ai.is_empty()) {
        Some(m) => (
            crate::app::side::person_color(&m.name),
            m.name.chars().next().map(|c| c.to_uppercase().collect()),
        ),
        None => (t.tertiary, Some("?".to_string())),
    };
    ui.painter().circle_filled(r.center(), 9.0, color);
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        initial.unwrap_or_default(),
        semibold(10.5),
        Color32::WHITE,
    );
    let said = crate::trf!(
        "Responsable : {}",
        "Responsible: {}",
        name.as_deref().unwrap_or(unknown_assignee())
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
    resp.on_hover_text(said);
}

/// « Responsable »: the person in charge of a step, among the project's people (its AIs are
/// chosen with « Confiée à »).
pub(super) fn step_assignee_pick(
    ui: &mut egui::Ui,
    step_id: &str,
    members: &[ProjectMember],
    me: &str,
    who: &mut String,
    t: &Tone,
) {
    let nobody = crate::tr!("Personne", "Nobody");
    let shown = if who.is_empty() {
        nobody.to_string()
    } else {
        assignee_name(members, who, me).unwrap_or_else(|| unknown_assignee().to_string())
    };
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Responsable", "Responsible"), t);
        egui::ComboBox::from_id_salt(("step-assignee", step_id))
            .selected_text(RichText::new(shown).size(12.0))
            .width(FIELD_W)
            .show_ui(ui, |ui| {
                ui.set_min_width(200.0);
                if ui
                    .add(egui::Button::selectable(who.is_empty(), nobody))
                    .clicked()
                {
                    who.clear();
                }
                for m in members.iter().filter(|m| m.ai.is_empty()) {
                    let name = assignee_name(members, &m.id, me).unwrap_or_default();
                    if ui
                        .add(egui::Button::selectable(*who == m.id, name))
                        .clicked()
                    {
                        *who = m.id.clone();
                    }
                }
            })
            .response
            .on_hover_text(crate::tr!(
                "La personne responsable de cette tâche, vue par toute l'équipe.",
                "The person responsible for this task, seen by the whole team."
            ));
    });
}

/// « Confiée à »: who takes a step, in one menu. « N'importe quelle IA » (the project's choice:
/// its AI, or Orchestra's pick), an AI with its model chosen by Orchestra, or an AI and one
/// of its models. Only the AIs able to work alone are offered.
pub(super) fn step_assign_pick(
    ui: &mut egui::Ui,
    step_id: &str,
    agent: &mut Option<crate::auto::Agent>,
    model: &mut String,
    t: &Tone,
) {
    use crate::auto::Agent;
    let shown = match (&agent, model.is_empty()) {
        (None, true) => crate::tr!("N'importe quelle IA", "Any AI").to_string(),
        (None, false) => model.clone(),
        (Some(a), true) => a.label().to_string(),
        (Some(a), false) => format!("{} · {}", a.label(), model),
    };
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Confiée à", "Entrusted to"), t);
        egui::ComboBox::from_id_salt(("step-assign", step_id))
            .selected_text(RichText::new(shown).size(12.0))
            .width(FIELD_W)
            .show_ui(ui, |ui| {
                ui.set_min_width(240.0);
                if ui
                    .add(egui::Button::selectable(
                        agent.is_none() && model.is_empty(),
                        crate::tr!("✨ N'importe quelle IA", "✨ Any AI"),
                    ))
                    .on_hover_text(crate::tr!(
                        "Une tâche libre : la session lancée par « Lancer une IA » la prend, avec l'IA des réglages de lancement du projet. Une tâche confiée à une IA n'est faite que par elle.",
                        "A free task: the session started by « Start an AI » takes it, with the AI of the project's launch settings. A task entrusted to an AI is done by that AI only."
                    ))
                    .clicked()
                {
                    *agent = None;
                    model.clear();
                }
                // Read only while open: the lists come from the AIs' files.
                for a in Agent::ALL.into_iter().filter(|a| a.ready()) {
                    ui.separator();
                    let whole = *agent == Some(a) && model.is_empty();
                    if ui
                        .add(egui::Button::selectable(
                            whole,
                            RichText::new(a.label()).strong(),
                        ))
                        .on_hover_text(crate::tr!(
                            "Cette IA, le modèle choisi par Orchestra",
                            "This AI, the model picked by Orchestra"
                        ))
                        .clicked()
                    {
                        *agent = Some(a);
                        model.clear();
                    }
                    for m in crate::catalog::available(a) {
                        let on = *agent == Some(a) && *model == m.id;
                        let text = RichText::new(format!("    {} · {}", m.label, m.tier.label()))
                            .size(12.5);
                        let r = ui.add_enabled(!m.needs_higher_plan, egui::Button::selectable(on, text));
                        if r.clicked() {
                            *agent = Some(a);
                            *model = m.id.clone();
                        }
                    }
                }
            })
            .response
            .on_hover_text(crate::tr!(
                "L'IA (et le modèle) de la session qui prendra cette tâche. « Automatique » : comme le projet.",
                "The AI (and model) of the session that takes this task. « Automatic »: as the project."
            ));
    });
}
