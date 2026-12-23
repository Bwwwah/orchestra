//! Settings › IA › Sessions autonomes: the reserve kept for the person, each AI's limits,
//! what every session may do, and the calibration.

use super::*;

impl NotesApp {
    /// « Sessions autonomes »: the reserve kept for the person, each AI's limits, what every
    /// session may do, and the calibration.
    pub(super) fn tab_sessions(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Sessions autonomes", "Autonomous sessions"),
            crate::tr!(
                "Quand les IA qui travaillent seules s'arrêtent, et ce qu'elles ont le droit de faire",
                "When the AIs that work alone stop, and what they are allowed to do"
            ),
            t,
        );
        // The reserve of the week, asked once, first.
        if !self.ws.settings.orch.reserve_asked {
            ui.add_space(8.0);
            self.reserve_card(ui, t);
        }
        self.limits_of_each_ai(ui, t, l);
        self.session_settings(ui, t, l);
        self.calibration_settings(ui, t, l);
    }

    /// Each plugged AI that works alone: its windows as bars, with where its sessions stop.
    fn limits_of_each_ai(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::setup::Ai;
        section(ui, crate::tr!("Limites de chaque IA", "Each AI's limits"), t, l);
        let states = self.ais.states.lock_or_recover().clone();
        let Some(states) = states else {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "Recherche des IA installées…",
                        "Checking for installed AIs…"
                    ))
                    .size(crate::app::style::SMALL)
                    .color(t.secondary),
                );
            });
            return;
        };
        let agents: Vec<crate::auto::Agent> = Ai::ALL
            .into_iter()
            .filter(|ai| states.iter().any(|s| s.ai == *ai && s.plugged))
            .filter_map(|ai| crate::auto::Agent::ALL.into_iter().find(|a| a.ai() == ai))
            .collect();
        if agents.is_empty() {
            let mut go = false;
            row(
                ui,
                crate::tr!("Aucune IA branchée", "No AI plugged in"),
                crate::tr!(
                    "Les limites d'une IA s'affichent ici une fois qu'elle est branchée.",
                    "An AI's limits show here once it is plugged in."
                ),
                t,
                |ui| go = button(ui, crate::tr!("Brancher une IA…", "Plug in an AI…"), t, l).clicked(),
            );
            if go {
                self.settings_tab = Some(SettingsTab::Ai);
            }
            return;
        }
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Glissez la poignée d'une barre pour changer où ses sessions s'arrêtent.",
                    "Drag a bar's handle to change where its sessions stop."
                ))
                .size(crate::app::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        for agent in agents {
            ui.add_space(10.0);
            let font = Faces::in_ui(ui).strong(crate::app::style::BODY);
            ui.label(
                RichText::new(agent.label())
                    .font(font)
                    .color(t.text),
            );
            ui.add_space(4.0);
            ui.push_id(("ai-limits", agent.ai().key()), |ui| self.ai_limits(ui, agent, t));
        }
    }
}
