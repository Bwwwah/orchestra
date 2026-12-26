//! The project's launch queue, over its tasks: the one at work, those that follow, what it
//! waits for or why it stopped, and « Reprendre ».

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::launch_queue::{Act, Hold, Line, Queued};
use crate::project::Step;

/// What the line is at, and whether it is stopped.
fn status(line: &Line) -> (String, bool) {
    match &line.hold {
        Some(Hold::Stopped(why)) => {
            (crate::trf!("Arrêtée : {why}.", "Stopped: {why}."), true)
        }
        Some(Hold::Paused) => (
            crate::tr!(
                "En pause : rien d'autre ne part avant que tu cliques sur « Reprendre ».",
                "Paused: nothing else starts until you click « Resume »."
            )
            .into(),
            true,
        ),
        None => (line.now.clone(), false),
    }
}

/// The line of the project of `cx`; nothing when it is empty.
pub(super) fn queue_strip(ui: &mut egui::Ui, cx: &mut Cx) {
    let Some(line) = cx.queue.as_ref() else {
        return;
    };
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        let (said, held) = status(line);
        ui.horizontal(|ui| {
            let title = crate::tr!("File de lancement", "Launch queue");
            ui.label(RichText::new(title).font(typo::semibold(typo::TEXT)).color(palette::TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if cx.pr.read_only {
                    return;
                }
                if held {
                    if kit::accent_button(ui, crate::tr!("Reprendre", "Resume")).clicked() {
                        asked = Some(Act::Resume);
                    }
                } else {
                    let help = crate::tr!(
                        "La session en cours continue, la tâche suivante attend",
                        "The session under way goes on, the next task waits"
                    );
                    let r = kit::button(ui, crate::tr!("Mettre en pause", "Pause"), false);
                    if r.on_hover_text(help).clicked() {
                        asked = Some(Act::Pause);
                    }
                }
            });
        });
        if !said.is_empty() {
            let ink = if held { palette::BLOCKED } else { palette::TEXT_SECOND };
            ui.add(egui::Label::new(RichText::new(said).font(typo::text(typo::TEXT)).color(ink)).wrap());
        }
        ui.add_space(4.0);
        // The current one first, then the others in the order they start in.
        let current = line.current.as_ref().map(|c| &c.queued);
        for s in &cx.pr.steps {
            if current.is_some_and(|q| q.task == s.id) {
                let state = crate::tr!("en cours", "under way");
                let state = if line.current_over() { "" } else { state };
                asked = asked.take().or(row(ui, s, current, state, line.current_over()));
            }
        }
        for s in &cx.pr.steps {
            if let Some(q) = line.tasks.iter().find(|q| q.task == s.id) {
                asked = asked.take().or(row(ui, s, Some(q), "", true));
            }
        }
    });
    ui.add_space(12.0);
    if let Some(act) = asked {
        cx.actions.push(Action::Queue(cx.page_id.to_string(), act));
    }
}

/// A task of the line: its title, its AI, where it stands, and « Retirer » when it can go.
fn row(ui: &mut egui::Ui, s: &Step, q: Option<&Queued>, state: &str, out: bool) -> Option<Act> {
    let mut asked = None;
    let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if out {
            let r = kit::button(ui, crate::tr!("Retirer", "Remove"), false);
            let help = crate::trf!("Retirer « {} » de la file", "Take « {} » out of the queue", s.title);
            if r.on_hover_text(help).clicked() {
                asked = Some(Act::Remove(s.id.clone()));
            }
        }
        let ai = s.agent.or(q.and_then(|q| q.agent)).map_or("", |a| a.label());
        let side = [ai, state].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>();
        let side = RichText::new(side.join(" · ")).font(typo::text(typo::CAPTION));
        ui.label(side.color(palette::TEXT_SECOND));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let title = RichText::new(&s.title).font(typo::text(typo::TEXT));
            ui.add(egui::Label::new(title.color(palette::TEXT)).truncate());
        });
    });
    asked
}
