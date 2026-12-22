//! « Nouvelle session » on a project's page: the AI and its model, opened in the built-in
//! terminal.

use super::*;

/// Start a new AI session in the project's folder, in the built-in terminal: its AI and
/// model, then « Ouvrir ». A card of its own, apart from the sessions' list (`sessions_card`);
/// shown only once the project has a folder.
pub(super) fn new_session_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let (page_id, pr, t) = (cx.page_id, &*cx.pr, cx.t);
    card(ui, t, extra, |ui| {
        card_title(ui, crate::tr!("Nouvelle session", "New session"), "", t);
        new_session_line(ui, page_id, pr.folder.trim(), &cx.launchers, t);
    })
}

/// The line that starts a new session in the built-in terminal: the AI, its model, « Ouvrir ».
pub(super) fn new_session_line(
    ui: &mut egui::Ui,
    page_id: &str,
    folder: &str,
    launchers: &[(&'static str, Option<&'static str>, Color32)],
    t: &Tone,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let name = std::path::Path::new(folder)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let (ai_key, model_key) = (
            egui::Id::unique(("session-ai", page_id)),
            egui::Id::unique(("session-model", page_id)),
        );
        let (mut ai, mut model) = ui.ctx().data(|d| {
            (
                d.get_temp::<String>(ai_key).unwrap_or_default(),
                d.get_temp::<String>(model_key).unwrap_or_default(),
            )
        });
        let pick = new_session_pick(launchers, &ai, &model);
        // The AI.
        let before = ai.clone();
        egui::ComboBox::from_id_salt(("session-ai-list", page_id))
            .selected_text(pick.label)
            .width(130.0)
            .show_ui(ui, |ui| {
                for (label, _, _) in launchers {
                    ui.selectable_value(&mut ai, label.to_string(), *label);
                }
            })
            .response
            .on_hover_text(crate::tr!("L'IA à ouvrir", "The AI to open"));
        if ai != before {
            // Another AI: its own models, so back to « par défaut ».
            model.clear();
        }
        let pick = new_session_pick(launchers, &ai, &model);
        // A model this AI doesn't offer (or no longer): back to « par défaut ».
        model = pick.model.clone();
        // Its model: « par défaut » (the AI's own choice), then those it offers. None for the
        // plain terminal, which runs no AI.
        if pick.cmd.is_some() {
            ui.add_enabled_ui(!pick.models.is_empty(), |ui| {
                egui::ComboBox::from_id_salt(("session-model-list", page_id))
                    .selected_text(if model.is_empty() {
                        crate::tr!("Modèle par défaut", "Default model")
                    } else {
                        model.as_str()
                    })
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut model, String::new(), crate::tr!("Par défaut", "Default"));
                        for m in &pick.models {
                            ui.selectable_value(&mut model, m.clone(), m);
                        }
                    })
                    .response
                    .on_hover_text(crate::tr!(
                        "Le modèle de la session ; « par défaut » laisse l'IA choisir",
                        "The session's model; « default » lets the AI choose"
                    ))
                    .on_disabled_hover_text(crate::tr!(
                        "Cette IA choisit son modèle dans ses propres réglages",
                        "This AI picks its model in its own settings"
                    ));
            });
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(ai_key, ai.clone());
            d.insert_temp(model_key, model.clone());
        });
        // The model just chosen in the list, if any.
        let pick = new_session_pick(launchers, &ai, &model);
        let label = pick.label;
        let accent = if pick.cmd.is_none() {
            t.secondary
        } else {
            pick.accent
        };
        if launch_pill(ui, crate::tr!("Ouvrir", "Open"), accent, t)
            .on_hover_text(crate::trf!(
                "Ouvrir {label} dans {name}, dans le terminal intégré",
                "Open {label} in {name}, in the built-in terminal"
            ))
            .clicked()
        {
            let title = if pick.model.is_empty() {
                format!("{label} · {name}")
            } else {
                format!("{label} ({}) · {name}", pick.model)
            };
            crate::app::term_ui::request(ui.ctx(), &title, folder, pick.command());
        }
    });
}

/// "Nouvelle session" buttons: a small terminal mark tinted per tool, then the name.
/// What the « Nouvelle session » line of the « Sessions IA » card opens.
#[derive(Debug, PartialEq)]
pub(super) struct SessionPick {
    pub(super) label: &'static str,
    pub(super) cmd: Option<&'static str>,
    accent: Color32,
    /// The models offered for it (empty: only « par défaut »).
    pub(super) models: Vec<String>,
    /// The model chosen; empty for « par défaut ».
    pub(super) model: String,
}

/// The AI chosen by its label among `launchers` (the first one when that label is gone, an
/// AI unplugged meanwhile), and the model chosen if that AI offers it (else « par défaut »).
pub(super) fn new_session_pick(
    launchers: &[(&'static str, Option<&'static str>, Color32)],
    ai: &str,
    model: &str,
) -> SessionPick {
    let (label, cmd, accent) = launchers
        .iter()
        .find(|(l, _, _)| *l == ai)
        .or(launchers.first())
        .copied()
        .unwrap_or(("Terminal", None, Color32::GRAY));
    let models: Vec<String> = match crate::setup::Ai::from_label(label) {
        // Its own list, kept in memory: it refuses the names of older models.
        Some(crate::setup::Ai::Antigravity) => {
            crate::catalog::available(crate::auto::Agent::Antigravity)
                .into_iter()
                .map(|m| m.id)
                .collect()
        }
        Some(a) => a.models().iter().map(|m| m.to_string()).collect(),
        None => Vec::new(),
    };
    let model = if models.iter().any(|m| m == model) {
        model.to_string()
    } else {
        String::new()
    };
    SessionPick {
        label,
        cmd,
        accent,
        models,
        model,
    }
}

impl SessionPick {
    /// The command opened in the terminal: the AI's program, with `--model <name>` (an option
    /// Claude Code, Codex and Gemini CLI all take) for a chosen model, and nothing added for
    /// « par défaut ». None: the shell.
    pub(super) fn command(&self) -> Option<String> {
        let cmd = self.cmd?;
        Some(if self.model.is_empty() {
            cmd.to_string()
        } else {
            format!(
                "{cmd} --model {}",
                crate::sessions::launch_quote(&self.model)
            )
        })
    }
}

fn launch_pill(ui: &mut egui::Ui, label: &str, accent: Color32, t: &Tone) -> egui::Response {
    let font = FontId::proportional(12.5);
    let g = ui.painter().layout_no_wrap(label.to_string(), font, t.text);
    let size = egui::vec2(g.size().x + 40.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 13.0, if resp.hovered() { t.hover } else { t.card });
    p.rect_stroke(
        rect,
        13.0,
        egui::Stroke::new(
            1.0,
            if resp.hovered() {
                accent.gamma_multiply(0.8)
            } else {
                t.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    // Terminal mark: a rounded square with "›_".
    let m = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::vec2(16.0, 14.0),
    );
    p.rect_filled(m, 3.0, accent.gamma_multiply(0.22));
    let c = m.center();
    let s = egui::Stroke::new(1.4, accent);
    p.line_segment([c + egui::vec2(-4.5, -3.0), c + egui::vec2(-1.5, 0.0)], s);
    p.line_segment([c + egui::vec2(-1.5, 0.0), c + egui::vec2(-4.5, 3.0)], s);
    p.line_segment([c + egui::vec2(0.5, 3.5), c + egui::vec2(4.5, 3.5)], s);
    p.galley(
        egui::pos2(rect.left() + 30.0, rect.center().y - g.size().y / 2.0),
        g,
        t.text,
    );
    resp
}
