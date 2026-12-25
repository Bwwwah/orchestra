//! Settings › IA › IA et comptes: one card per known AI, with its MCP connection's state in
//! colour, the buttons that plug it in or install it, then one line per account with what it
//! has used and its role (`kit_accounts`).

use super::ai::{AiActs, ai_state_text, login_button, plug_buttons};
use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};

/// The colour of an AI's connection to Orchestra's MCP server: green when plugged into this
/// app, orange when it needs a hand (plugged into another Orchestra, or installed only),
/// violet while it installs, grey when absent or not known yet.
fn mcp_color(st: Option<&crate::setup::AiState>, installing: bool) -> Color32 {
    match st {
        Some(x) if x.plugged && x.elsewhere.is_none() => palette::DONE,
        Some(x) if x.installed => palette::BLOCKED,
        Some(_) if installing => palette::ACCENT,
        _ => palette::TEXT_FAINT,
    }
}

impl NotesApp {
    pub(super) fn ai_cards(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::setup::Ai;
        let states = self.ais.states.lock_or_recover().clone();
        let busy = self.ais.busy.lock_or_recover().clone();
        let ctx = ui.ctx().clone();
        let mut acts = AiActs::default();
        let installing = self.ais.installing.map(|(a, ..)| a);
        let signing_in = self.ais.signing_in.is_some();
        ui.add_space(8.0);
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
            self.ai_settings_rows(ui, t, l);
            return;
        };
        // The cards have no title: the search shows the first one.
        let first = egui::vec2(ui.available_width(), 60.0);
        let first = egui::Rect::from_min_size(ui.cursor().min, first);
        reveal_if_asked(ui, crate::tr!("Vos IA", "Your AIs"), first);
        for ai in Ai::ALL {
            let st = states.iter().find(|x| x.ai == ai).cloned();
            let state = ai_state_text(ai, st.as_ref(), installing);
            let color = mcp_color(st.as_ref(), installing == Some(ai));
            ui.push_id(("ai-card", ai.key()), |ui| {
                kit::card(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.horizontal_top(|ui| {
                        // On the name's line: under the row's top room, half a line down.
                        ui.vertical(|ui| {
                            ui.add_space(f32::from(kit::ROW_PAD) + 5.0);
                            kit::status_dot(ui, color, &state);
                        });
                        ui.add_space(4.0);
                        let help = format!("{} · {state}", ai.what());
                        kit::setting_row(ui, ai.label(), Some(&help), |ui| {
                            if busy.as_deref() == Some(ai.key()) {
                                ui.add(egui::Spinner::new().size(16.0));
                            } else if let Some(x) = &st {
                                plug_buttons(ui, x, installing, &mut acts);
                            }
                        });
                    });
                    let Some(x) = st.as_ref().filter(|x| x.installed) else {
                        return;
                    };
                    // The accounts, under a line.
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 1.0),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .hline(r.x_range(), r.center().y, (1.0, palette::BORDER));
                    ui.label(
                        RichText::new(crate::tr!("Comptes", "Accounts"))
                            .font(typo::semibold(typo::CAPTION))
                            .color(palette::TEXT_FAINT),
                    );
                    let usual = match &x.account {
                        Some(_) if ai == Ai::ClaudeCode && signing_in => crate::tr!(
                            "connexion en cours : terminez-la dans votre navigateur",
                            "signing in: finish in your browser"
                        )
                        .to_string(),
                        Some(a) => a.describe(),
                        None => String::new(),
                    };
                    let used = self.usual_used(ai);
                    // An older Claude Code can't tell its account, nor sign in to one by a
                    // command.
                    let more = ai != Ai::ClaudeCode || x.account.is_some();
                    self.kit_accounts(ui, ai, &usual, &used, more, |ui| {
                        login_button(ui, x, &mut acts);
                    });
                });
            });
            ui.add_space(12.0);
        }
        self.own_ai_cards(ui, t, l);
        ui.add_space(24.0);
        self.ai_settings_rows(ui, t, l);
        self.apply_ai_acts(&ctx, acts);
    }

    /// What the usual account of `ai` has used, in a few words (« 5 h 34 % · 7 j 12 % »), or
    /// why it can't be told; empty while not read.
    fn usual_used(&self, ai: crate::setup::Ai) -> String {
        use crate::auto::Agent;
        let Some(agent) = Agent::ALL.into_iter().find(|a| a.ai() == ai) else {
            return String::new();
        };
        let usage = if agent == Agent::ClaudeCode {
            self.ais.usage.as_ref()
        } else {
            let other = self.ais.others.iter().find(|(a, _)| *a == agent);
            other.and_then(|(_, u)| u.as_ref())
        };
        match usage {
            Some(u) => crate::app::ai_ui::figures_text(u),
            None => crate::usage::unreadable_reason(agent)
                .unwrap_or_default()
                .to_string(),
        }
    }
}
