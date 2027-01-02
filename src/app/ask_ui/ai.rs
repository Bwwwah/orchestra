//! « IA : Automatique ▾ », by the field: the AI and the model that answer. Before the first
//! question, every AI of this computer with its models, and « Automatique »; once a
//! conversation has begun its AI stays (its session can't move to another one) and only its
//! model changes, for the next replies.

use super::*;
use crate::app::conversation::{model_label, models_of, reread_models};

/// The most of the AI's and the model's names the button shows.
const SHOWN_CHARS: usize = 34;

/// The AI and model of a kept conversation; the default when its AI isn't known.
pub(super) fn of(c: &SavedChat) -> ChatAi {
    match Tool::from_name(&c.tool) {
        Some(tool) => ChatAi {
            tool: Some(tool),
            model: Some(c.model.clone()).filter(|m| !m.is_empty()),
        },
        None => ChatAi::default(),
    }
}

/// Whether the AI of a question about `project` can search the web: `tool`, or the one
/// « Automatique » takes. Never for a page outside any project, whose text stays with the AI.
/// `begun`: the conversation has begun.
pub(super) fn has_web(data: &Data, project: &str, tool: Option<Tool>, begun: bool) -> bool {
    let in_project = data.page(project).is_some_and(|p| p.project.is_some());
    if project != NO_PROJECT && !in_project {
        return false;
    }
    // A conversation no AI kept a session of goes to the model of the settings, if there is one.
    let route = || data.ws.settings.task_route(crate::model::AiTask::Chat, None).1;
    if begun && in_project && tool.is_none() && route() {
        return false;
    }
    let usual = (data.prefer)(project).filter(|t| data.tools.contains(t));
    tool.or(usual)
        .or(data.tools.first().copied())
        .is_some_and(crate::sync::web::searches)
}

/// « Recherche web », lit when it is `on`; whether it was clicked.
pub(super) fn web(ui: &mut egui::Ui, on: bool) -> bool {
    let label = crate::tr!("Recherche web", "Web search");
    let button = if on {
        kit::choice_button(ui, label, Some(palette::DONE))
    } else {
        kit::button(ui, label, false)
    };
    button.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    let hint = if on {
        crate::tr!(
            "Allumée : l'IA peut chercher sur le web pour répondre. Aucun code ni secret ne doit y partir. Clique pour l'éteindre.",
            "On: the AI may search the web to answer. No code nor secret is to go there. Click to switch it off."
        )
    } else {
        crate::tr!(
            "Éteinte : l'IA répond sans chercher sur le web. Clique pour l'allumer.",
            "Off: the AI answers without searching the web. Click to switch it on."
        )
    };
    button.on_hover_text(hint).clicked()
}

fn default_model(tool: Tool) -> ChatAi {
    ChatAi {
        tool: Some(tool),
        model: None,
    }
}

/// `tool`'s models as rows of the menu, its default one first; the one picked.
fn models(m: &mut menu::Menu, tool: Tool, now: &ChatAi) -> Option<ChatAi> {
    let mut picked = None;
    let default = default_model(tool);
    let label = crate::tr!("Modèle par défaut", "Default model");
    if m.choice(Item::new(label), *now == default) {
        picked = Some(default);
    }
    let list = models_of(m.ctx(), tool);
    for (id, label) in list {
        let on = now.tool == Some(tool) && now.model.as_ref() == Some(&id);
        // Its id in grey when the name doesn't say it (« Opus » / opus-4-5).
        let detail = if label.eq_ignore_ascii_case(&id) {
            ""
        } else {
            &id
        };
        if m.choice(Item::new(&label).value(detail), on) {
            picked = Some(ChatAi {
                tool: Some(tool),
                model: Some(id.clone()),
            });
        }
    }
    picked
}

/// The button and its menu: `now` is the choice in force, `begun` whether the conversation has
/// its AI already, else `tools` are those to choose from. Another choice, once picked.
pub(super) fn choice(
    ui: &mut egui::Ui,
    now: &ChatAi,
    begun: bool,
    tools: &[Tool],
) -> Option<ChatAi> {
    let auto = crate::tr!("Automatique", "Automatic");
    let shown = match (now.tool, &now.model) {
        (None, _) => auto.to_string(),
        (Some(tool), None) => tool.label().to_string(),
        (Some(tool), Some(m)) => {
            format!("{} · {}", tool.label(), model_label(ui.ctx(), tool, m))
        }
    };
    let shown = crate::richtext::one_line(&shown, SHOWN_CHARS);
    let label = crate::trf!("IA : {shown} ▾", "AI: {shown} ▾");
    let button = kit::button(ui, &label, false).on_hover_text(if begun {
        crate::tr!(
            "Le modèle des prochaines réponses. L'IA d'une conversation commencée ne change pas : pose une nouvelle question pour en choisir une autre.",
            "The model of the next replies. The AI of a conversation under way doesn't change: ask a new question to choose another one."
        )
    } else {
        crate::tr!(
            "L'IA et le modèle qui répondront. Automatique : l'IA qui a travaillé sur le projet, sinon la première branchée, avec son modèle par défaut.",
            "The AI and model that will answer. Automatic: the AI that worked on the project, else the first one plugged in, on its default model."
        )
    });
    if button.clicked() {
        // An AI may have updated its own list since.
        reread_models(ui.ctx());
    }
    let mut picked = None;
    menu::show(&button, |m| {
        if let (true, Some(tool)) = (begun, now.tool) {
            picked = models(m, tool, now);
            return;
        }
        if m.choice(Item::new(auto), *now == ChatAi::default()) {
            picked = Some(ChatAi::default());
        }
        m.separator();
        for tool in tools {
            let mut item = Item::new(tool.label());
            if now.tool == Some(*tool) {
                item = item.value(crate::tr!("choisie", "chosen"));
            }
            if let Some(p) = m.sub(item, |m| models(m, *tool, now)).flatten() {
                picked = Some(p);
            }
        }
    });
    picked.filter(|p| p != now)
}
