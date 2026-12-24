//! The tasks being debated (`Project::debated`), over the cards of both views of the « Tâches »
//! tab: they have no sub-task yet, so no team has started. Each says where its debate stands
//! and opens it; once that debate is accepted, or gone, the task goes to the teams. One whose
//! sub-tasks are being worked out or proposed is in new_task.rs instead. Under the cards, those
//! given up after their debate (`Project::dropped`), folded, which can be opened again.

use super::task_cards::{Board, fold, words};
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
    let shown: Vec<&TaskGroup> = b.pr.debated().filter(|g| !b.busy.contains(&g.id)).collect();
    // Nothing drawn, no space taken.
    shown.first()?;
    let mut asked = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        for g in shown {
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
        // Accepted, without a debate to wait for, or opened again: the teams can start.
        let teams = matches!(status, None | Some(Status::Accepted | Status::Dropped));
        let to_teams = crate::tr!("Passer aux équipes", "Go to the teams");
        if teams && !b.pr.read_only && kit::button(ui, to_teams, false).clicked() {
            asked = Some(Asked::ToTeams(g.id.clone()));
        }
        let (ink, said) = match (status, &g.debate) {
            (Some(s), Some(id)) => {
                asked = asked.take().or(open_button(ui, id));
                let said = match s {
                    // The task is open, whatever became of its debate.
                    Status::Dropped => crate::tr!("rouverte", "opened again").to_string(),
                    _ => s.label().to_lowercase(),
                };
                (status_color(s), said)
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
        title(ui, g, words(&g.title, typo::semibold(typo::CARD_TITLE), palette::TEXT));
    };
    kit::card(ui, |ui| line(ui, row));
    asked
}

/// One line, drawn from its right.
fn line(ui: &mut egui::Ui, row: impl FnOnce(&mut egui::Ui)) {
    let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, row);
}

/// « Ouvrir le débat », for debate `id`.
fn open_button(ui: &mut egui::Ui, id: &str) -> Option<Asked> {
    let open = crate::tr!("Ouvrir le débat", "Open the debate");
    let clicked = kit::button(ui, open, false).clicked();
    clicked.then(|| Asked::OpenDebate(id.to_string()))
}

/// The title of `g` in what is left of its line; what the person wrote, on hover.
fn title(ui: &mut egui::Ui, g: &TaskGroup, said: RichText) {
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let title = ui.add(egui::Label::new(said).truncate());
        if let Some(plan) = g.plan.as_ref().filter(|p| !p.text.is_empty()) {
            title.on_hover_text(&plan.text);
        }
    });
}

/// The tasks given up after their debate, folded under how many they are; returns what a click
/// asked.
pub(super) fn dropped_card(ui: &mut egui::Ui, b: &Board) -> Option<Asked> {
    let n = b.pr.dropped().count();
    if n == 0 {
        return None;
    }
    let key = egui::Id::unique(("tasks-dropped-open", b.page_id));
    let mut open: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
    let mut asked = None;
    ui.add_space(GAP);
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let said = match n {
                1 => crate::tr!("1 tâche abandonnée", "1 task given up").to_string(),
                n => crate::trf!("{n} tâches abandonnées", "{n} tasks given up"),
            };
            let head = words(&said, typo::medium(typo::TEXT), palette::TEXT_SECOND);
            fold(ui, &mut open, &said, egui::Label::new(head));
        });
        for g in b.pr.dropped().filter(|_| open) {
            ui.push_id(&g.id, |ui| line(ui, |ui| dropped_row(ui, b, g, &mut asked)));
        }
    });
    ui.data_mut(|d| d.insert_temp(key, open));
    asked
}

/// A task given up: its title, why it is closed, its debate, and « Rouvrir ».
fn dropped_row(ui: &mut egui::Ui, b: &Board, g: &TaskGroup, asked: &mut Option<Asked>) {
    ui.spacing_mut().item_spacing.x = 10.0;
    let reopen = crate::tr!("Rouvrir", "Open again");
    if !b.pr.read_only && kit::button(ui, reopen, false).clicked() {
        *asked = Some(Asked::Reopen(g.id.clone()));
    }
    if let Some(id) = g.debate.as_ref().filter(|_| status(b, g).is_some()) {
        *asked = asked.take().or(open_button(ui, id));
    }
    let said = crate::tr!("Abandonnée après débat", "Given up after a debate");
    ui.label(words(said, typo::medium(13.0), palette::TEXT_FAINT));
    title(ui, g, words(&g.title, typo::text(typo::TEXT), palette::TEXT_FAINT));
}
