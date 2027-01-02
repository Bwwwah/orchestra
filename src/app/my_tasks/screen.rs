//! « Mes tâches » on screen: a card for what waits for the person; under it, a card per project
//! for the tasks ready to start beside what is under way; at the bottom, once a task is chosen,
//! the bar that starts them. The parts are sorted in `my_tasks.rs`, what the bar does in
//! `going.rs`.

use super::going::{Chosen, Going, Plan, Plans, going};
use super::*;
use crate::app::icons::{self, Icon};
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::auto::Agent;
use crate::launch_queue::Act;
use std::collections::HashMap;
use std::sync::Arc;

/// Around the screen (less on a narrow window), and the screen's widest.
const PAD: f32 = 24.0;
const MAX_W: f32 = 1600.0;
/// Between two cards.
const GAP: f32 = 16.0;
/// Below this width, a single column.
const TWO_COLUMNS: f32 = 1000.0;
/// « En cours »: a quarter of the width, at least this.
const RUNNING_W: f32 = 320.0;
/// Below this width, a task's team and AI go under its title.
const ONE_LINE: f32 = 620.0;
/// The columns of a task's row: its team, its AI, its button.
const TEAM_W: f32 = 130.0;
const AI_W: f32 = 150.0;
const BUTTON_W: f32 = 120.0;
/// The AIs planned, and what they have used, are read again after this long.
const PLANS_MS: u64 = 2_000;

/// All the screen shows.
struct Seen<'a> {
    waiting: Vec<Waiting<'a>>,
    ready: Vec<Ready<'a>>,
    running: Vec<Running>,
    plans: Arc<Plans>,
    going: Going,
    /// Several tasks were never started at once: the bar says what it means.
    first: bool,
}

/// What a click on the screen asks, done once it is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    /// (project, step): chosen, or no longer.
    Choose(String, String),
    /// (project, step): the AI to give it (None: any).
    Ai(String, String, Option<Agent>),
    /// (project, step): a session on it.
    Launch(String, String),
    /// The tasks chosen.
    LaunchChosen,
    /// None is chosen any more.
    Clear,
    /// (project, step): its details.
    Open(String, String),
    /// All the tasks of a project.
    All(String),
    /// The projects.
    Projects,
    /// A message, in the inbox.
    Message(String),
    Debate(String),
    /// (project, step): its mockups.
    Mockups(String, String),
    Watch(String),
    /// Takes the task out of its project's queue.
    Remove(String, String),
    /// Sends the queue of the project on.
    Resume(String),
}

fn chosen_key() -> egui::Id {
    egui::Id::unique("my-tasks-chosen")
}

/// The plans last read, when, and for what.
#[derive(Clone)]
struct Kept {
    at: u64,
    shown: Vec<going::Key>,
    chosen: Chosen,
    plans: Arc<Plans>,
}

fn plans_key() -> egui::Id {
    egui::Id::unique("my-tasks-plans")
}

impl NotesApp {
    /// What each task shown would start with, read again every `PLANS_MS`.
    fn my_tasks_plans(&self, ctx: &egui::Context, list: &[Ready], chosen: &Chosen) -> Arc<Plans> {
        let now = crate::model::now_ms();
        let of = |p: &Ready| {
            let turn = |t: &&Next| t.waits.is_none();
            let key = |t: &Next| (p.id.to_string(), t.step.id.clone());
            p.tasks.iter().filter(turn).map(key).collect::<Vec<_>>()
        };
        let shown: Vec<going::Key> = list.iter().flat_map(of).collect();
        let kept: Option<Kept> = ctx.data(|d| d.get_temp(plans_key()));
        let fresh = |k: &Kept| {
            now.saturating_sub(k.at) < PLANS_MS && k.shown == shown && k.chosen == *chosen
        };
        if let Some(k) = kept.filter(fresh) {
            return k.plans;
        }
        let mut figures = HashMap::new();
        let mut plans = Plans::new();
        for t in list.iter().flat_map(|p| p.tasks.iter().map(move |t| (p.id, t.step))) {
            let key = (t.0.to_string(), t.1.id.clone());
            if shown.contains(&key) {
                let figures = chosen.contains(&key).then_some(&mut figures);
                if let Some(plan) = self.task_plan(t.0, t.1, figures) {
                    plans.insert(key, plan);
                }
            }
        }
        let plans = Arc::new(plans);
        let kept = Kept { at: now, shown, chosen: chosen.clone(), plans: plans.clone() };
        ctx.data_mut(|d| d.insert_temp(plans_key(), kept));
        plans
    }

    pub(in crate::app) fn my_tasks_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let ctx = ui.ctx().clone();
        let me = crate::app::members_ui::my_id(&ctx);
        let mut chosen: Chosen = ctx.data(|d| d.get_temp(chosen_key())).unwrap_or_default();
        let mut measure = None;
        let asked = {
            let now = self.my_tasks_now();
            let ready = ready(&self.ws, &me, &now);
            let plans = self.my_tasks_plans(&ctx, &ready, &chosen);
            // Only what can still start stays chosen.
            chosen.retain(|k| plans.get(k).is_some_and(|p| p.block.is_none()));
            let seen = Seen {
                waiting: waiting(&self.ws, &me, &now),
                going: going(&self.ws, &now, &ready, &plans, &chosen),
                running: running(&self.ws, &now),
                ready,
                plans,
                first: !self.ws.settings.orch.group_started,
            };
            let asked = screen(ui, &seen, &chosen, |ui| measure = self.measure_cards(ui));
            match asked {
                Some(Asked::LaunchChosen) => {
                    let tasks = seen.going.tasks;
                    match &tasks[..] {
                        [(p, one)] if seen.going.direct && one.len() == 1 => {
                            actions.push(Action::LaunchStep(p.clone(), one[0].clone()));
                        }
                        [] => {}
                        _ => actions.push(Action::QueueChosen(tasks)),
                    }
                    chosen.clear();
                    None
                }
                Some(Asked::Launch(p, s)) => {
                    // As if it were the only one chosen.
                    let key = (p.clone(), s.clone());
                    let one = Chosen::from([key.clone()]);
                    let g = going(&self.ws, &now, &seen.ready, &seen.plans, &one);
                    actions.push(if g.direct {
                        Action::LaunchStep(p, s)
                    } else {
                        Action::QueueChosen(vec![(p, vec![s])])
                    });
                    chosen.remove(&key);
                    None
                }
                other => other,
            }
        };
        if let Some(act) = measure {
            self.measure_act(act);
        }
        let escape = !egui::Popup::is_any_open(&ctx)
            && !chosen.is_empty()
            && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            chosen.clear();
        }
        match asked {
            Some(Asked::Choose(project, step)) => {
                let key = (project, step);
                if !chosen.remove(&key) {
                    chosen.insert(key);
                }
            }
            Some(Asked::Clear) => chosen.clear(),
            Some(Asked::Ai(project, step, ai)) => {
                if let Some(pr) = self.ws.page_mut(&project).and_then(|p| p.project.as_mut()) {
                    crate::app::projects::set_ai(pr, &step, ai, &me);
                }
                ctx.data_mut(|d| d.remove::<Kept>(plans_key()));
            }
            Some(Asked::Open(project, step)) => {
                crate::app::projects::show_step_details(&ctx, &project, &step);
                actions.push(Action::Open(project));
            }
            Some(Asked::All(project)) => {
                crate::app::projects::show_steps(&ctx, &project);
                actions.push(Action::Open(project));
            }
            Some(Asked::Projects) => actions.push(Action::ShowProjects),
            Some(Asked::Message(id)) => {
                crate::app::orch_ui::show_message(&ctx, &id);
                actions.push(Action::ShowInbox);
            }
            Some(Asked::Debate(id)) => actions.push(Action::OpenDebate(id)),
            Some(Asked::Mockups(project, step)) => actions.push(Action::ShowMockups(project, step)),
            Some(Asked::Watch(run)) => actions.push(Action::WatchRun(run)),
            Some(Asked::Remove(project, step)) => {
                actions.push(Action::Queue(project, Act::Remove(step)));
            }
            Some(Asked::Resume(project)) => actions.push(Action::Queue(project, Act::Resume)),
            Some(Asked::Launch(..) | Asked::LaunchChosen) | None => {}
        }
        ctx.data_mut(|d| d.insert_temp(chosen_key(), chosen));
    }
}

/// The whole screen, centred, and the bar over its bottom; `alerts` draws what keeps the AIs
/// from being measured.
fn screen(
    ui: &mut egui::Ui,
    seen: &Seen,
    chosen: &Chosen,
    alerts: impl FnOnce(&mut egui::Ui),
) -> Option<Asked> {
    let avail = ui.available_width();
    let margin = if avail < 600.0 { 16.0 } else { PAD };
    let width = (avail - 2.0 * margin).clamp(240.0, MAX_W);
    let left = ((avail - width) / 2.0).max(0.0);
    let x = ui.max_rect().left() + left;
    let (bar_h, mut asked) = bar(ui, egui::Rangef::new(x, x + width), seen, chosen.len());
    let page = |ui: &mut egui::Ui| {
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(left);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 8.0;
                let title = RichText::new(crate::tr!("Mes tâches", "My tasks"))
                    .font(typo::title(typo::SCREEN_TITLE));
                ui.label(title.color(palette::TEXT));
                ui.add_space(12.0);
                alerts(ui);
                asked = asked.take().or(body(ui, seen, chosen, avail));
                // The last card can be scrolled over the bar and the AI bubble.
                ui.add_space(crate::app::parts::BALL_ROOM.max(bar_h + 40.0));
            });
        });
    };
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("my-tasks").show(ui, page);
    asked
}

fn body(ui: &mut egui::Ui, seen: &Seen, chosen: &Chosen, avail: f32) -> Option<Asked> {
    if seen.waiting.is_empty() && seen.ready.is_empty() && seen.running.is_empty() {
        return empty(ui);
    }
    let mut asked = waiting_card(ui, &seen.waiting);
    if avail < TWO_COLUMNS {
        asked = ready_cards(ui, seen, chosen).or(asked);
        return running_card(ui, &seen.running).or(asked);
    }
    let width = ui.available_width();
    let side = ((width - GAP) / 4.0).max(RUNNING_W);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let column = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
            ui.vertical(|ui| {
                ui.set_width(w);
                add(ui);
            });
        };
        column(ui, width - GAP - side, &mut |ui| {
            asked = ready_cards(ui, seen, chosen).or(asked.take());
        });
        column(ui, side, &mut |ui| {
            asked = running_card(ui, &seen.running).or(asked.take());
        });
    });
    asked
}

/// No task anywhere: what to do.
fn empty(ui: &mut egui::Ui) -> Option<Asked> {
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let title = crate::tr!("Aucune tâche ouverte dans tes projets.", "No open task in your projects.");
        let title = RichText::new(title).font(typo::semibold(typo::CARD_TITLE));
        ui.add(egui::Label::new(title.color(palette::TEXT)).wrap());
        let how = crate::tr!(
            "Ouvre un projet et décris ce que tu veux : l'IA le découpe en tâches, que tu pourras lancer d'ici.",
            "Open a project and describe what you want: the AI splits it into tasks, which you can start from here."
        );
        let how = RichText::new(how).font(typo::text(typo::TEXT));
        ui.add(egui::Label::new(how.color(palette::TEXT_SECOND)).wrap());
        if kit::button(ui, crate::tr!("Voir les projets", "See the projects"), true).clicked() {
            asked = Some(Asked::Projects);
        }
    });
    asked
}

fn waiting_card(ui: &mut egui::Ui, list: &[Waiting]) -> Option<Asked> {
    if list.is_empty() {
        return None;
    }
    let mut asked = None;
    let frame = kit::card_frame()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::AI_BORDER));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        head(ui, crate::tr!("Ce qui t'attend", "Waiting for you"), &list.len().to_string());
        for w in list {
            line(ui, palette::AI_BORDER);
            let open = |project: &String, step: &String| Asked::Open(project.clone(), step.clone());
            let merge = crate::tr!("Relire et fusionner", "Review and merge");
            let (label, to) = match &w.todo {
                Todo::Answer(id) => (crate::tr!("Répondre", "Answer"), Asked::Message(id.clone())),
                Todo::Choose { project, step } => {
                    let label = crate::tr!("Choisir la maquette", "Choose the mockup");
                    (label, Asked::Mockups(project.clone(), step.clone()))
                }
                Todo::Merge { project, step } => (merge, open(project, step)),
                Todo::MergeRun { message: Some(id), .. } => (merge, Asked::Message(id.clone())),
                Todo::MergeRun { project, step, .. } => (merge, open(project, step)),
                Todo::Decide(id) => (crate::tr!("Trancher", "Decide"), Asked::Debate(id.clone())),
                Todo::Unblock { project, step } => {
                    (crate::tr!("Débloquer", "Unblock"), open(project, step))
                }
            };
            let facts = [(w.project.as_str(), palette::TEXT_SECOND), (&w.why, palette::BLOCKED)];
            row(ui, |ui| {
                if kit::button(ui, label, true).clicked() {
                    asked = Some(to);
                }
                words(ui, &w.title, |ui| {
                    let team = w.team.map(NavTeam::of);
                    if let Some(team) = &team {
                        kit::status_dot(ui, team.color, &team.name);
                        caption(ui, &team.name, palette::TEXT_SECOND);
                    }
                    captions(ui, &facts, team.is_none());
                });
            });
        }
    });
    ui.add_space(GAP);
    asked
}

fn ready_cards(ui: &mut egui::Ui, seen: &Seen, chosen: &Chosen) -> Option<Asked> {
    let mut asked = None;
    head(ui, crate::tr!("Prêtes à lancer", "Ready to start"), "");
    if seen.ready.is_empty() {
        kit::card(ui, |ui| {
            caption(ui, crate::tr!("Aucune autre tâche à lancer.", "No other task to start."), palette::TEXT_FAINT);
        });
        ui.add_space(GAP);
    }
    for p in &seen.ready {
        kit::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            row(ui, |ui| {
                if kit::button(ui, crate::tr!("Voir tout", "See all"), false).clicked() {
                    asked = Some(Asked::All(p.id.to_string()));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let open = match p.open {
                        1 => crate::tr!("1 tâche ouverte", "1 open task").to_string(),
                        n => crate::trf!("{n} tâches ouvertes", "{n} open tasks"),
                    };
                    head(ui, &p.name, &open);
                });
            });
            for t in &p.tasks {
                line(ui, palette::BORDER);
                let key = (p.id.to_string(), t.step.id.clone());
                let on = chosen.contains(&key);
                let plan = seen.plans.get(&key);
                let got = ui.push_id(&t.step.id, |ui| task_row(ui, p.id, t, plan, on)).inner;
                asked = got.or(asked.take());
            }
        });
        ui.add_space(GAP);
    }
    asked
}

/// A task of a project: its box, its title, its team, its AI and « Lancer »; one whose turn
/// hasn't come has why instead, and no box.
fn task_row(ui: &mut egui::Ui, project: &str, t: &Next, plan: Option<&Plan>, on: bool) -> Option<Asked> {
    let mut asked = None;
    let key = || (project.to_string(), t.step.id.clone());
    let block = plan.and_then(|p| p.block.as_deref());
    // Why this AI, when its team chose it.
    let chosen = plan.filter(|_| t.waits.is_none() && block.is_none());
    let chosen = chosen.and_then(|p| p.why.as_ref());
    let chosen = chosen.map(|why| crate::trf!("Choix de l'IA : {why}", "Choice of the AI: {why}"));
    let wide = ui.available_width() >= ONE_LINE;
    let team = t.team.map(NavTeam::of);
    let fill = if on { palette::CHOSEN_ROW } else { Color32::TRANSPARENT };
    let frame = egui::Frame::new()
        .fill(fill)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 6));
    let show_team = |ui: &mut egui::Ui| {
        if let Some(team) = &team {
            kit::status_dot(ui, team.color, &team.name);
            caption(ui, &team.name, palette::TEXT_SECOND);
        }
    };
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        row(ui, |ui| {
            let right = ui.max_rect().right();
            match &t.waits {
                Some(_) => {
                    let why = crate::tr!("Voir pourquoi", "See why");
                    if kit::button(ui, why, false).clicked() {
                        asked = Some(match &t.question {
                            Some(id) => Asked::Message(id.clone()),
                            None => Asked::Open(key().0, key().1),
                        });
                    }
                }
                None => {
                    let start = crate::tr!("Lancer", "Start");
                    let r = ui.add_enabled_ui(block.is_none() && plan.is_some(), |ui| {
                        kit::button(ui, start, false)
                    });
                    let r = r.inner.on_disabled_hover_text(block.unwrap_or_default());
                    if r.clicked() {
                        asked = Some(Asked::Launch(key().0, key().1));
                    }
                }
            }
            let mut ai = |ui: &mut egui::Ui| {
                if let Some(ai) = plan.filter(|_| t.waits.is_none()).and_then(|p| ai_menu(ui, p, t.step)) {
                    asked = Some(Asked::Ai(key().0, key().1, ai));
                }
            };
            if wide {
                // The columns stay aligned from a row to the next, whatever its button.
                ui.add_space((BUTTON_W - (right - ui.cursor().right())).max(0.0));
                column(ui, AI_W, &mut ai);
                column(ui, TEAM_W, show_team);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if t.waits.is_some() {
                    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
                    icons::paint(ui.painter(), rect, Icon::Lock, palette::BLOCKED);
                } else if crate::app::projects::pick_box(ui, on, block, &t.step.title) {
                    asked = Some(Asked::Choose(key().0, key().1));
                }
                // Alone on its row, the title is centred on it.
                let alone = t.waits.is_none()
                    && block.is_none()
                    && chosen.is_none()
                    && (wide || team.is_none());
                let under = |ui: &mut egui::Ui| {
                    if !wide {
                        show_team(ui);
                    }
                    let waits = t.waits.as_deref().unwrap_or_default();
                    let grey = block.or(chosen.as_deref()).unwrap_or_default();
                    let facts = [(waits, palette::BLOCKED), (grey, palette::TEXT_FAINT)];
                    captions(ui, &facts, wide || team.is_none());
                };
                let opened = if alone {
                    title(ui, &t.step.title)
                } else {
                    words(ui, &t.step.title, under)
                };
                if opened {
                    asked = Some(Asked::Open(key().0, key().1));
                }
            });
        });
        // Under the title, on a line of its own: a button is higher than a caption.
        if !wide && t.waits.is_none() {
            ui.horizontal(|ui| {
                ui.add_space(30.0);
                if let Some(ai) = plan.and_then(|p| ai_menu(ui, p, t.step)) {
                    asked = Some(Asked::Ai(key().0, key().1, ai));
                }
            });
        }
    });
    asked
}

/// The AI planned for `s`, which a click changes. The one picked (Some(None): any).
fn ai_menu(ui: &mut egui::Ui, plan: &Plan, s: &Step) -> Option<Option<Agent>> {
    let name = plan.agent.label();
    kit::member_chip(ui, &kit::Member { name, ai: Some(palette::ai(plan.agent.ai())) }, 20.0);
    let text = RichText::new(name).font(typo::medium(13.0)).color(palette::TEXT_SECOND);
    let button = egui::Button::new(text)
        .fill(palette::BUTTON)
        .stroke(egui::Stroke::new(1.0, palette::BUTTON_BORDER))
        .corner_radius(8.0)
        .min_size(egui::vec2(0.0, 28.0));
    let help = if s.agent.is_some() {
        crate::tr!("L'IA choisie pour cette tâche. Clique pour en changer.", "The AI chosen for this task. Click to change it.")
    } else {
        crate::tr!(
            "L'IA prévue par l'équipe ou les réglages du projet. Clique pour en choisir une autre.",
            "The AI planned by the team or the project's settings. Click to choose another one."
        )
    };
    let r = ui.add(button).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(help);
    kit::menu::show(&r, crate::app::projects::ai_choices)?.inner
}

fn running_card(ui: &mut egui::Ui, list: &[Running]) -> Option<Asked> {
    let mut asked = None;
    let count = if list.is_empty() { String::new() } else { list.len().to_string() };
    head(ui, crate::tr!("En cours", "Under way"), &count);
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        if list.is_empty() {
            caption(ui, crate::tr!("Aucune IA ne travaille.", "No AI is at work."), palette::TEXT_FAINT);
        }
        for (i, r) in list.iter().enumerate() {
            if i > 0 {
                line(ui, palette::BORDER);
            }
            row(ui, |ui| match r {
                Running::Session { run, title, project, ai, state } => {
                    let watch = crate::tr!("Regarder", "Watch");
                    if !run.is_empty() && kit::button(ui, watch, false).clicked() {
                        asked = Some(Asked::Watch(run.clone()));
                    }
                    let (ink, says) = match run.is_empty() {
                        true => (palette::BLOCKED, crate::tr!("en attente", "waiting")),
                        false => (palette::DONE, crate::tr!("en session", "in a session")),
                    };
                    // The project first: the end is what a narrow card cuts. When a session
                    // at a limit goes on is said under it, in full.
                    let state = if run.is_empty() { "" } else { state.as_str() };
                    let facts = [project.as_str(), ai, state].map(|t| (t, palette::TEXT_SECOND));
                    words(ui, title, |ui| {
                        kit::status_dot(ui, ink, says);
                        captions(ui, &facts, true);
                    });
                }
                Running::Queued { project_id, step, title, project, out, .. } => {
                    let remove = crate::tr!("Retirer", "Remove");
                    if *out && kit::button(ui, remove, false).clicked() {
                        asked = Some(Asked::Remove(project_id.clone(), step.clone()));
                    }
                    let queued = crate::tr!("dans la file de lancement", "in the launch queue");
                    words(ui, title, |ui| {
                        kit::status_dot(ui, palette::TEXT_FAINT, queued);
                        captions(ui, &[(project, palette::TEXT_SECOND)], true);
                    });
                }
            });
            // What the session at a limit or the whole queue waits for, in full.
            let waits = match r {
                Running::Session { run, state, .. } if run.is_empty() => state.as_str(),
                Running::Session { .. } => "",
                Running::Queued { said, .. } => said,
            };
            if !waits.is_empty() {
                let waits = RichText::new(waits).font(typo::text(typo::CAPTION));
                ui.add(egui::Label::new(waits.color(palette::BLOCKED)).wrap());
            }
            if let Running::Queued { project_id, held, .. } = r {
                let resume = crate::tr!("Reprendre", "Resume");
                if *held && kit::accent_button(ui, resume).clicked() {
                    asked = Some(Asked::Resume(project_id.clone()));
                }
            }
        }
    });
    asked
}

/// The bar of the `n` tasks chosen, over the bottom of the screen: what starts at once, what
/// waits, and what each AI may still use. Its height, 0 without any.
fn bar(ui: &egui::Ui, room: egui::Rangef, seen: &Seen, n: usize) -> (f32, Option<Asked>) {
    if n == 0 {
        return (0.0, None);
    }
    let g = &seen.going;
    let mut asked = None;
    let id = egui::Id::unique("my-tasks-bar");
    let h = crate::app::projects::bar_frame(ui, id, room, |ui, w| {
        let mut buttons = |ui: &mut egui::Ui| {
            if kit::button(ui, &crate::app::projects::launch_label(n), true).clicked() {
                asked = Some(Asked::LaunchChosen);
            }
            if kit::button(ui, crate::tr!("Tout décocher", "Clear"), false).clicked() {
                asked = Some(Asked::Clear);
            }
        };
        let wide = w >= ONE_LINE;
        if wide {
            row(ui, |ui| {
                buttons(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    crate::app::projects::chosen_count(ui, n);
                    caption(ui, &g.said(), palette::TEXT_SECOND);
                });
            });
        } else {
            crate::app::projects::chosen_count(ui, n);
            caption(ui, &g.said(), palette::TEXT_SECOND);
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        let mut said = |text: &str, ink: Color32| {
            let text = RichText::new(text).font(typo::text(typo::CAPTION)).color(ink);
            ui.add(egui::Label::new(text).wrap());
        };
        for (text, full) in &g.uses {
            said(text, if *full { palette::BLOCKED } else { palette::TEXT_SECOND });
        }
        if let Some(held) = g.held_line() {
            said(&held, palette::BLOCKED);
        }
        if seen.first && n > 1 {
            let alone = crate::tr!(
                "Les IA travailleront seules, chacune dans sa copie du projet, sans te demander ton accord à chaque étape.",
                "The AIs will work alone, each in its own copy of the project, without asking for your approval at each step."
            );
            said(alone, palette::ACCENT_LIGHT);
        }
        if !wide {
            ui.horizontal(buttons);
        }
    });
    (h, asked)
}

/// A name, and how many things it holds.
fn head(ui: &mut egui::Ui, name: &str, count: &str) {
    ui.horizontal(|ui| {
        let name = RichText::new(name).font(typo::semibold(typo::CARD_TITLE));
        ui.add(egui::Label::new(name.color(palette::TEXT)).truncate());
        if !count.is_empty() {
            let count = RichText::new(count).font(typo::medium(typo::CAPTION));
            ui.label(count.color(palette::TEXT_FAINT));
        }
    });
}

/// Between two rows.
fn line(ui: &mut egui::Ui, ink: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, ink));
}

/// A row as high as its buttons, drawn from the right.
fn row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), add);
}

/// A column of a row, `w` wide whatever it holds.
fn column(ui: &mut egui::Ui, w: f32, add: impl FnOnce(&mut egui::Ui)) {
    let size = egui::vec2(w, kit::BUTTON_H);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(w);
        ui.spacing_mut().item_spacing.x = 6.0;
        add(ui);
    });
}

fn caption(ui: &mut egui::Ui, text: &str, ink: Color32) {
    let text = RichText::new(text).font(typo::text(typo::CAPTION)).color(ink);
    ui.add(egui::Label::new(text).truncate());
}

/// `facts` one after the other, the empty ones left out. `first`: nothing comes before them.
fn captions(ui: &mut egui::Ui, facts: &[(&str, Color32)], mut first: bool) {
    for (text, ink) in facts.iter().filter(|(text, _)| !text.is_empty()) {
        if !std::mem::take(&mut first) {
            caption(ui, "·", palette::TEXT_FAINT);
        }
        caption(ui, text, *ink);
    }
}

/// The title of a row. Whether it was clicked.
fn title(ui: &mut egui::Ui, text: &str) -> bool {
    let text = RichText::new(text).font(typo::text(14.5)).color(palette::TEXT);
    let label = egui::Label::new(text).truncate().sense(egui::Sense::click());
    ui.add(label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The title of a row and, under it, what `under` draws in a line. Whether the title was
/// clicked.
fn words(ui: &mut egui::Ui, title: &str, under: impl FnOnce(&mut egui::Ui)) -> bool {
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let clicked = self::title(ui, title);
        ui.horizontal(|ui| {
            // No higher than its words: both lines hold in the height of a button.
            ui.set_height(14.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            under(ui);
        });
        clicked
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::super::going::{StopAt, Using};
    use super::super::tests::{World, step_id};
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    #[derive(Default)]
    struct State {
        chosen: Chosen,
        asked: Option<Asked>,
        /// « Lancer » is greyed out, with this.
        block: Option<String>,
        /// Why the team chose the AI by itself.
        why: Option<String>,
        done_before: bool,
    }

    fn harness(world: World, width: f32, state: State) -> Harness<'static, State> {
        Harness::builder().with_size([width, 900.0]).build_ui_state(
            move |ui, state: &mut State| {
                if !crate::app::fonts_ready(ui) {
                    return;
                }
                let now = world.now();
                let ready = ready(&world.ws, "moi", &now);
                let stop = StopAt { at: 60.0, full: None };
                let using = Using {
                    name: "Codex".into(),
                    used: crate::app::orch_ui::Measure::Read(12.0),
                    queued: stop.clone(),
                    alone: stop,
                };
                let (block, why) = (state.block.clone(), state.why.clone());
                let plan = Plan { agent: Agent::Codex, why, block, using: Some(using) };
                let keys = ready.iter().flat_map(|p| {
                    p.tasks.iter().map(|t| (p.id.to_string(), t.step.id.clone()))
                });
                let plans: Plans = keys.map(|k| (k, plan.clone())).collect();
                let seen = Seen {
                    waiting: waiting(&world.ws, "moi", &now),
                    going: going(&world.ws, &now, &ready, &plans, &state.chosen),
                    running: running(&world.ws, &now),
                    ready,
                    plans: Arc::new(plans),
                    first: !state.done_before,
                };
                match screen(ui, &seen, &state.chosen, |_| {}) {
                    Some(Asked::Choose(p, s)) => {
                        state.chosen.insert((p, s));
                    }
                    None => {}
                    other => state.asked = other,
                }
            },
            state,
        )
    }

    fn click(h: &mut Harness<'static, State>, label: &str) -> Option<Asked> {
        h.get_by_label(label).click();
        // Two clicks close to each other would be a double one.
        h.run_steps(24);
        h.state_mut().asked.take()
    }

    #[test]
    fn each_part_has_its_buttons() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu", "Pied", "Bloquée"]);
        w.step(&site, "Bloquée").blocked = "Il manque un accès".into();
        w.step(&site, "Menu").team_id = Some("dev".into());
        w.session(&site, "Pied");
        let (menu, stuck) = (step_id(&w.ws, &site, "Menu"), step_id(&w.ws, &site, "Bloquée"));
        let mut h = harness(w, 1300.0, State::default());
        h.run_steps(3);
        for label in ["Ce qui t'attend", "Prêtes à lancer", "En cours", "3 tâches ouvertes", "Il manque un accès"] {
            h.get_by_label(label);
        }
        assert!(h.query_all_by_label("Développement").count() > 0, "the task's real team");
        assert_eq!(click(&mut h, "Débloquer"), Some(Asked::Open(site.clone(), stuck)));
        assert_eq!(click(&mut h, "Lancer"), Some(Asked::Launch(site.clone(), menu)));
        assert_eq!(click(&mut h, "Voir tout"), Some(Asked::All(site)));
        assert_eq!(click(&mut h, "Regarder"), Some(Asked::Watch("run".into())));
    }

    /// A team that chooses by itself: why is under the title, and the AI can still be changed.
    #[test]
    fn why_the_team_chose_the_ai_is_said() {
        const WHY: &str = "Choix de l'IA : tâche courte";
        for width in [1300.0, 480.0] {
            let mut w = World::new();
            let site = w.project("Site", &["Menu"]);
            let menu = step_id(&w.ws, &site, "Menu");
            let mut h = harness(w, width, State { why: Some("tâche courte".into()), ..Default::default() });
            h.run_steps(3);
            assert!(h.get_by_label(WHY).rect().right() <= width, "{width}");
            click(&mut h, "Codex");
            let asked = click(&mut h, "Claude Code");
            assert_eq!(asked, Some(Asked::Ai(site, menu, Some(Agent::ClaudeCode))));
            // What keeps it from starting comes first.
            h.state_mut().block = Some("limite atteinte".into());
            h.run_steps(3);
            assert!(h.query_by_label(WHY).is_none());
        }
    }

    #[test]
    fn the_columns_become_one_on_a_narrow_screen() {
        for (width, beside) in [(1300.0, true), (960.0, false), (480.0, false)] {
            let mut w = World::new();
            let site = w.project("Site", &["Menu", "Pied"]);
            w.session(&site, "Pied");
            let mut h = harness(w, width, State::default());
            h.run_steps(3);
            let ready = h.get_by_label("Prêtes à lancer").rect();
            let running = h.get_by_label("En cours").rect();
            assert_eq!(running.left() > ready.right(), beside, "{width}");
            assert_eq!(running.top() > ready.bottom(), !beside, "{width}");
            // Nothing runs out of the screen.
            for label in ["Lancer", "Regarder", "Voir tout"] {
                assert!(h.get_by_label(label).rect().right() <= width, "{label} at {width}");
            }
        }
    }

    #[test]
    fn the_tasks_chosen_are_started_from_the_bar() {
        for width in [1300.0, 480.0] {
            let mut w = World::new();
            let site = w.project("Site", &["Menu", "Pied"]);
            let blog = w.project("Blog", &["Article"]);
            let key = |p: &str, t: &str| (p.to_string(), step_id(&w.ws, p, t));
            let chosen = Chosen::from([key(&site, "Menu"), key(&site, "Pied")]);
            let all = Chosen::from([key(&site, "Menu"), key(&site, "Pied"), key(&blog, "Article")]);
            let mut h = harness(w, width, State { chosen, ..Default::default() });
            h.run_steps(3);
            h.get_by_label("2 tâches choisies");
            h.get_by_label("1 part tout de suite, 1 attend dans la file");
            h.get_by_label("Codex : 12 % utilisés, arrêt à 60 %");
            // Its box, not its title.
            h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Article").click();
            h.run_steps(24);
            assert_eq!(h.state().chosen, all, "{width}");
            h.get_by_label("2 partent tout de suite, 1 attend dans la file");
            assert!(h.query_by_label_contains("travailleront seules").is_some());
            assert_eq!(click(&mut h, "Tout décocher"), Some(Asked::Clear));
            assert_eq!(click(&mut h, "Lancer les 3"), Some(Asked::LaunchChosen));
        }
    }

    #[test]
    fn the_bar_says_the_ais_work_alone_only_the_first_time() {
        for (done_before, tasks, said) in [(false, 2, true), (true, 2, false), (false, 1, false)] {
            let mut w = World::new();
            let site = w.project("Site", &["Menu", "Pied"]);
            let ids = ["Menu", "Pied"].map(|t| (site.clone(), step_id(&w.ws, &site, t)));
            let chosen = ids.into_iter().take(tasks).collect();
            let mut h = harness(w, 1300.0, State { chosen, done_before, ..Default::default() });
            h.run_steps(3);
            assert_eq!(h.query_by_label_contains("travailleront seules").is_some(), said);
        }
    }

    #[test]
    fn a_task_that_can_t_start_says_why_and_can_t_be_chosen() {
        let mut w = World::new();
        w.project("Site", &["Menu"]);
        let block = Some("Indique d'abord le dossier.".to_string());
        let mut h = harness(w, 1300.0, State { block, ..Default::default() });
        h.run_steps(3);
        h.get_by_label("Indique d'abord le dossier.");
        assert!(h.get_by_label("Lancer").accesskit_node().is_disabled());
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Menu").click();
        h.run_steps(24);
        assert!(h.state().chosen.is_empty());
        assert_eq!(click(&mut h, "Lancer"), None);
    }

    #[test]
    fn a_task_that_waits_has_no_box_and_leads_to_why() {
        let mut w = World::new();
        let site = w.project("Site", &["Bloquée"]);
        w.step(&site, "Bloquée").blocked = "Quelle base ?".into();
        w.question("q", &site);
        let mut h = harness(w, 1300.0, State::default());
        h.run_steps(3);
        h.get_by_label("Attend ta réponse à une question.");
        assert!(h.query_by_label("Lancer").is_none());
        assert!(h.query_by_role(egui::accesskit::Role::CheckBox).is_none());
        assert_eq!(click(&mut h, "Voir pourquoi"), Some(Asked::Message("q".into())));
    }

    #[test]
    fn the_ai_of_a_task_is_changed_from_its_row() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu"]);
        let menu = step_id(&w.ws, &site, "Menu");
        let mut h = harness(w, 1300.0, State::default());
        h.run_steps(3);
        assert_eq!(click(&mut h, "Codex"), None);
        let got = click(&mut h, "Claude Code");
        assert_eq!(got, Some(Asked::Ai(site, menu, Some(Agent::ClaudeCode))));
    }

    #[test]
    fn a_stopped_queue_can_go_on_and_its_tasks_be_taken_out() {
        let mut w = World::new();
        let site = w.project("Site", &["Menu"]);
        w.queue(&site, &["Menu"]);
        w.act(&site, &Act::Pause);
        let menu = step_id(&w.ws, &site, "Menu");
        let mut h = harness(w, 1300.0, State::default());
        h.run_steps(3);
        h.get_by_label("dans la file de lancement");
        h.get_by_label("File en pause.");
        assert_eq!(click(&mut h, "Reprendre"), Some(Asked::Resume(site.clone())));
        assert_eq!(click(&mut h, "Retirer"), Some(Asked::Remove(site, menu)));
    }

    #[test]
    fn when_a_session_at_a_limit_goes_on_is_never_cut() {
        for width in [1500.0, 1300.0, 1000.0, 480.0] {
            let mut w = World::new();
            let site = w.project("Boutique en ligne de démonstration", &["Suspendue"]);
            let step = step_id(&w.ws, &site, "Suspendue");
            let resume_at = w.now().at + 125 * 60_000 + 30_000;
            let tool = "Claude Code".into();
            let run = crate::model::RunRecord { project: site, step, tool, resume_at, ..Default::default() };
            w.ws.runs.push(run);
            let mut h = harness(w, width, State::default());
            h.run_steps(3);
            let shown = h.output().shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with("limite, ") => Some(&t.galley),
                _ => None,
            });
            let shown = shown.expect("said on its own line");
            assert!(shown.text().contains("reprend dans 2 h 0"), "{}", shown.text());
            assert!(!shown.elided, "cut at {width}");
        }
    }

    #[test]
    fn no_task_anywhere_leads_to_the_projects() {
        let mut h = harness(World::new(), 1300.0, State::default());
        h.run_steps(3);
        h.get_by_label("Aucune tâche ouverte dans tes projets.");
        assert_eq!(click(&mut h, "Voir les projets"), Some(Asked::Projects));
    }
}
