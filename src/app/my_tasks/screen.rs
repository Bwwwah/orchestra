//! « Mes tâches » on screen: a card for what waits for the person, a card per project for the
//! tasks ready to start, a card for what is under way. The parts are sorted in `my_tasks.rs`.

use super::*;
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::launch_queue::Act;

/// Around the screen (less on a narrow window), and the screen's widest.
const PAD: f32 = 24.0;
const MAX_W: f32 = 960.0;
/// Between two cards.
const GAP: f32 = 16.0;

/// The three parts, as drawn.
struct Parts<'a> {
    waiting: Vec<Waiting<'a>>,
    ready: Vec<Ready<'a>>,
    running: Vec<Running>,
}

impl<'a> Parts<'a> {
    fn of(ws: &'a Workspace, me: &str, now: &Now) -> Parts<'a> {
        Parts {
            waiting: waiting(ws, me, now),
            ready: ready(ws, me, now),
            running: running(ws, now),
        }
    }
}

/// What a click on the screen asks, done once it is drawn.
#[derive(Debug, PartialEq)]
enum Asked {
    /// A task's box: (project, step) done.
    Tick(String, String),
    /// (project, step): its details.
    Open(String, String),
    /// All the tasks of a project.
    All(String),
    /// A message, in the inbox.
    Message(String),
    Debate(String),
    Watch(String),
    /// Takes the task out of its project's queue.
    Remove(String, String),
}

impl NotesApp {
    pub(in crate::app) fn my_tasks_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let me = crate::app::members_ui::my_id(&ctx);
        let asked = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("my-tasks")
            .show(ui, |ui| {
                let parts = Parts::of(&self.ws, &me, &self.my_tasks_now());
                screen(ui, &parts)
            })
            .inner;
        match asked {
            Some(Asked::Tick(project, step)) => {
                if let Some(pr) = self.ws.page_mut(&project).and_then(|p| p.project.as_mut()) {
                    // Only a manager merges.
                    crate::app::projects::set_status(pr, &step, StepStatus::Done, &me);
                }
            }
            Some(Asked::Open(project, step)) => {
                crate::app::projects::show_step_details(&ctx, &project, &step);
                actions.push(Action::Open(project));
            }
            Some(Asked::All(project)) => {
                crate::app::projects::show_steps(&ctx, &project);
                actions.push(Action::Open(project));
            }
            Some(Asked::Message(id)) => {
                crate::app::orch_ui::show_message(&ctx, &id);
                actions.push(Action::ShowInbox);
            }
            Some(Asked::Debate(id)) => actions.push(Action::OpenDebate(id)),
            Some(Asked::Watch(run)) => actions.push(Action::WatchRun(run)),
            Some(Asked::Remove(project, step)) => {
                actions.push(Action::Queue(project, Act::Remove(step)));
            }
            None => {}
        }
    }
}

/// The whole screen, centred.
fn screen(ui: &mut egui::Ui, parts: &Parts) -> Option<Asked> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let mut asked = None;
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - width) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 8.0;
            let title = RichText::new(crate::tr!("Mes tâches", "My tasks"))
                .font(typo::title(typo::SCREEN_TITLE));
            ui.label(title.color(palette::TEXT));
            ui.add_space(12.0);
            if parts.waiting.is_empty() && parts.ready.is_empty() && parts.running.is_empty() {
                kit::card(ui, |ui| {
                    ui.label(
                        RichText::new(crate::tr!(
                            "Aucune tâche ouverte dans tes projets.",
                            "No open task in your projects."
                        ))
                        .font(typo::text(typo::TEXT))
                        .color(palette::TEXT_FAINT),
                    );
                });
            }
            asked = waiting_card(ui, &parts.waiting);
            asked = ready_cards(ui, &parts.ready).or(asked.take());
            asked = running_card(ui, &parts.running).or(asked.take());
            ui.add_space(PAD);
        });
    });
    asked
}

fn waiting_card(ui: &mut egui::Ui, list: &[Waiting]) -> Option<Asked> {
    if list.is_empty() {
        return None;
    }
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        card_head(ui, crate::tr!("Ce qui t'attend", "Waiting for you"), &list.len().to_string());
        for w in list {
            ui.separator();
            let open = |project: &String, step: &String| Asked::Open(project.clone(), step.clone());
            let merge = crate::tr!("Relire et fusionner", "Review and merge");
            let (label, to) = match &w.todo {
                Todo::Answer(id) => (crate::tr!("Répondre", "Answer"), Asked::Message(id.clone())),
                Todo::Merge { project, step } => (merge, open(project, step)),
                Todo::MergeRun { message: Some(id), .. } => (merge, Asked::Message(id.clone())),
                Todo::MergeRun { project, step, .. } => (merge, open(project, step)),
                Todo::Decide(id) => (crate::tr!("Trancher", "Decide"), Asked::Debate(id.clone())),
                Todo::Unblock { project, step } => {
                    (crate::tr!("Débloquer", "Unblock"), open(project, step))
                }
            };
            let facts = [(w.project.as_str(), palette::TEXT_SECOND), (&w.why, palette::BLOCKED)];
            if row(ui, &w.title, w.team, &facts, Some((label, true))).0 {
                asked = Some(to);
            }
        }
    });
    ui.add_space(GAP);
    asked
}

fn ready_cards(ui: &mut egui::Ui, list: &[Ready]) -> Option<Asked> {
    let mut asked = None;
    if !list.is_empty() {
        let title = RichText::new(crate::tr!("Prêtes à lancer", "Ready to start"));
        ui.label(title.font(typo::semibold(typo::CARD_TITLE)).color(palette::TEXT));
    }
    for p in list {
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::button(ui, crate::tr!("Voir tout", "See all"), false).clicked() {
                        asked = Some(Asked::All(p.id.to_string()));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let open = match p.open {
                            1 => crate::tr!("1 tâche ouverte", "1 open task").to_string(),
                            n => crate::trf!("{n} tâches ouvertes", "{n} open tasks"),
                        };
                        card_head(ui, &p.name, &open);
                    });
                });
            });
            for t in &p.tasks {
                ui.separator();
                let key = || (p.id.to_string(), t.step.id.clone());
                let waits = t.waits.as_deref().unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if crate::app::projects::check_box(ui, false, true, &t.step.title).clicked() {
                        asked = Some(Asked::Tick(key().0, key().1));
                    }
                    let label = crate::tr!("Ouvrir", "Open");
                    let facts = [(waits, palette::BLOCKED)];
                    let (button, title) =
                        row(ui, &t.step.title, t.team, &facts, Some((label, false)));
                    if button || title {
                        asked = Some(Asked::Open(key().0, key().1));
                    }
                });
            }
        });
        ui.add_space(GAP);
    }
    asked
}

fn running_card(ui: &mut egui::Ui, list: &[Running]) -> Option<Asked> {
    if list.is_empty() {
        return None;
    }
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        card_head(ui, crate::tr!("En cours", "Under way"), &list.len().to_string());
        for r in list {
            ui.separator();
            match r {
                Running::Session { run, title, project, ai, state } => {
                    let watch = (crate::tr!("Regarder", "Watch"), false);
                    let facts = [project, ai, state].map(|t| (t.as_str(), palette::TEXT_SECOND));
                    if row(ui, title, None, &facts, (!run.is_empty()).then_some(watch)).0 {
                        asked = Some(Asked::Watch(run.clone()));
                    }
                }
                Running::Queued { project_id, step, title, project, said, out } => {
                    let queued = crate::tr!("dans la file de lancement", "in the launch queue");
                    let facts = [
                        (project.as_str(), palette::TEXT_SECOND),
                        (queued, palette::TEXT_SECOND),
                        (said, palette::BLOCKED),
                    ];
                    let remove = (crate::tr!("Retirer", "Remove"), false);
                    if row(ui, title, None, &facts, out.then_some(remove)).0 {
                        asked = Some(Asked::Remove(project_id.clone(), step.clone()));
                    }
                }
            }
        }
    });
    asked
}

/// A card's name, and how many tasks it is about.
fn card_head(ui: &mut egui::Ui, name: &str, count: &str) {
    ui.horizontal(|ui| {
        let name = RichText::new(name).font(typo::semibold(typo::CARD_TITLE));
        ui.add(egui::Label::new(name.color(palette::TEXT)).truncate());
        let count = RichText::new(count).font(typo::medium(typo::CAPTION));
        ui.label(count.color(palette::TEXT_FAINT));
    });
}

/// One line of a card: its title, under it its team and `facts` (the empty ones left out), and
/// its button on the right (its words, and whether it is the main one). Whether the button,
/// then the title, was clicked.
fn row(
    ui: &mut egui::Ui,
    title: &str,
    team: Option<&crate::model::Team>,
    facts: &[(&str, Color32)],
    button: Option<(&str, bool)>,
) -> (bool, bool) {
    let mut clicked = (false, false);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if let Some((label, main)) = button {
            clicked.0 = kit::button(ui, label, main).clicked();
        }
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(title).font(typo::text(typo::TEXT)).color(palette::TEXT);
            let title = egui::Label::new(title).truncate().sense(egui::Sense::click());
            clicked.1 = ui.add(title).clicked();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let caption = |ui: &mut egui::Ui, text: &str, ink: Color32| {
                    let text = RichText::new(text).font(typo::text(typo::CAPTION)).color(ink);
                    ui.add(egui::Label::new(text).truncate());
                };
                let mut first = true;
                if let Some(team) = team.map(NavTeam::of) {
                    kit::status_dot(ui, team.color, &team.name);
                    caption(ui, &team.name, palette::TEXT_SECOND);
                    first = false;
                }
                for (text, ink) in facts.iter().filter(|(text, _)| !text.is_empty()) {
                    if !std::mem::take(&mut first) {
                        caption(ui, "·", palette::TEXT_FAINT);
                    }
                    caption(ui, text, *ink);
                }
            });
        });
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::super::tests::{World, step_id};
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn harness(world: World) -> Harness<'static, Option<Asked>> {
        Harness::builder().with_size([900.0, 1100.0]).build_ui_state(
            move |ui, asked: &mut Option<Asked>| {
                if !crate::app::fonts_ready(ui) {
                    return;
                }
                let parts = Parts::of(&world.ws, "moi", &world.now());
                if let Some(a) = screen(ui, &parts) {
                    *asked = Some(a);
                }
            },
            None,
        )
    }

    #[test]
    fn each_part_has_its_card_and_its_buttons() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu", "Pied", "Bloquée"]);
        w.step(&site, "Bloquée").blocked = "Il manque un accès".into();
        w.step(&site, "Menu").team_id = Some("dev".into());
        w.session(&site, "Pied");
        let (menu, stuck) = (step_id(&w.ws, &site, "Menu"), step_id(&w.ws, &site, "Bloquée"));
        let mut h = harness(w);
        h.run_steps(3);
        h.get_by_label("Ce qui t'attend");
        h.get_by_label("Prêtes à lancer");
        h.get_by_label("En cours");
        h.get_by_label("3 tâches ouvertes");
        h.get_by_label("Il manque un accès");
        assert!(h.query_all_by_label("Développement").count() > 0, "the task's real team");
        let mut click = |label: &str, want: Asked| {
            h.get_by_label(label).click();
            // Two clicks close to each other would be a double one.
            h.run_steps(24);
            assert_eq!(h.state_mut().take(), Some(want));
        };
        click("Débloquer", Asked::Open(site.clone(), stuck));
        click("Ouvrir", Asked::Open(site.clone(), menu));
        click("Voir tout", Asked::All(site.clone()));
        click("Regarder", Asked::Watch("run".into()));
    }

    #[test]
    fn a_task_of_the_queue_can_be_taken_out() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu"]);
        w.queue(&site, &["Menu"]);
        let menu = step_id(&w.ws, &site, "Menu");
        let mut h = harness(w);
        h.run_steps(3);
        h.get_by_label("dans la file de lancement");
        h.get_by_label("Retirer").click();
        h.run_steps(3);
        assert_eq!(*h.state(), Some(Asked::Remove(site, menu)));
    }

    #[test]
    fn no_task_anywhere_says_so() {
        let mut h = harness(World::new());
        h.run_steps(3);
        h.get_by_label("Aucune tâche ouverte dans tes projets.");
    }
}
