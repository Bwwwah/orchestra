//! The tasks being debated (`Project::debated`), over the cards of both views of the « Tâches »
//! tab: they have no sub-task yet, so no team has started. Each says where its debate stands
//! and opens it; once that debate is gone, it can be held again, or the task goes to the teams
//! with what the AI had proposed.

use super::task_cards::{Board, words};
use super::team_steps::Asked;
use super::*;
use crate::app::debate_ui::status_color;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::debate::Status;
use crate::project::TaskGroup;

/// Between two cards.
const GAP: f32 = 12.0;

/// The cards of the tasks debated in the project of `b`; returns what a click asked.
pub(super) fn debated_cards(ui: &mut egui::Ui, b: &Board) -> Option<Asked> {
    // Nothing drawn, no space taken.
    b.pr.debated().next()?;
    let mut asked = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        for g in b.pr.debated() {
            let got = ui.push_id(&g.id, |ui| card(ui, b, g)).inner;
            asked = asked.take().or(got);
        }
    });
    asked
}

/// Where the debate of `g` stands; None: it is nowhere in this space.
fn status(b: &Board, g: &TaskGroup) -> Option<Status> {
    let id = g.debate.as_ref()?;
    b.debates.iter().find(|(d, _)| d == id).map(|(_, s)| *s)
}

/// A task: its title, where its debate stands, and what can be done now.
fn card(ui: &mut egui::Ui, b: &Board, g: &TaskGroup) -> Option<Asked> {
    let status = status(b, g);
    let mut asked = None;
    let row = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        // Accepted, or without a debate to wait for: the teams can start.
        let teams = matches!(status, None | Some(Status::Accepted));
        let to_teams = crate::tr!("Passer aux équipes", "Go to the teams");
        if teams && !b.pr.read_only && kit::button(ui, to_teams, false).clicked() {
            asked = Some(Asked::ToTeams(g.id.clone()));
        }
        let (ink, said) = match (status, &g.debate) {
            (Some(s), Some(id)) => {
                let open = crate::tr!("Ouvrir le débat", "Open the debate");
                if kit::button(ui, open, false).clicked() {
                    asked = Some(Asked::OpenDebate(id.clone()));
                }
                (status_color(s), s.label().to_lowercase())
            }
            _ => {
                let again = crate::tr!("Relancer un débat", "Start another debate");
                if !b.pr.read_only && kit::button(ui, again, false).clicked() {
                    asked = Some(Asked::Debate(g.id.clone()));
                }
                let said = crate::tr!("débat introuvable", "debate not found");
                (palette::BLOCKED, said.to_string())
            }
        };
        ui.label(words(said, typo::medium(13.0), ink));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let title = words(&g.title, typo::semibold(typo::CARD_TITLE), palette::TEXT);
            let title = ui.add(egui::Label::new(title).truncate());
            if let Some(plan) = g.plan.as_ref().filter(|p| !p.text.is_empty()) {
                title.on_hover_text(&plan.text);
            }
        });
    };
    kit::card(ui, |ui| {
        let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, row);
    });
    asked
}
