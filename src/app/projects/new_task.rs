//! The top of the « Tâches » tab: the person writes what they want, and the AI finds who does
//! it (`ai_sort`). A team chosen beside the field, or « Je fais tout moi-même », adds the task
//! without any AI. Under the field, what the AI is still sorting, then each feature it split:
//! a row per sub-task, to correct before adding them. A new feature can be debated first; with
//! « L'IA range et découpe », that is all the person is asked, without the rows.

use super::task_cards::{TEAM_H, TEAM_W, no_team, team_button, team_menu, words};
use super::*;
use crate::app::ai_fill::{self, AiReq};
use crate::app::ai_sort::{self, Added, Proposal, Target};
use crate::app::icons::Icon;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit::{self, menu};
use crate::app::style::{palette, typo};
use crate::model::Team;
use crate::project::NewTasks;

/// Between the field, what waits and the proposals.
const GAP: f32 = 12.0;
/// The button of the new task's team: « L'IA choisit l'équipe » fits.
const CHOICE_W: f32 = 200.0;
/// The cross of a sub-task.
const CROSS: f32 = 22.0;
/// The most a sub-task's title is quoted in the row of one that waits for it.
const QUOTE_MAX: usize = 24;

/// What the person is writing, kept per project while Orchestra runs.
fn draft_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("new-task-draft", page_id))
}

/// The team chosen beside the field (empty: none).
fn team_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("new-task-team", page_id))
}

fn field_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("new-task-field", page_id))
}

/// The title of sub-task `i` of the `n`th proposal.
fn title_id(page_id: &str, n: usize, i: usize) -> egui::Id {
    egui::Id::unique(("proposal-title", page_id, n, i))
}

/// The field, what the AI is sorting, and its proposals.
pub(super) fn new_task(ui: &mut egui::Ui, cx: &mut Cx) {
    ui.spacing_mut().item_spacing.y = GAP;
    let page_id = cx.page_id;
    let mut draft: String = ui.data(|d| d.get_temp(draft_key(page_id))).unwrap_or_default();
    field(ui, cx, &mut draft);
    let mut given_up = None;
    for (i, (text, of)) in cx.ai.sorting_in(page_id).iter().enumerate() {
        let said = match of {
            Target::Group(id) => {
                let group = cx.pr.debated().find(|g| g.id == *id);
                crate::trf!(
                    "L'IA prépare les sous-tâches de « {} » d'après le débat",
                    "The AI is preparing the sub-tasks of « {} » from the debate",
                    group.map_or(text, |g| &g.title)
                )
            }
            Target::Step(id) => {
                let task = cx.pr.steps.iter().find(|s| s.id == *id);
                crate::trf!(
                    "L'IA cherche comment découper « {} »",
                    "The AI is finding how to split « {} »",
                    task.map_or(text, |s| &s.title)
                )
            }
            Target::New => crate::trf!(
                "L'IA cherche les équipes pour « {text} »",
                "The AI is finding the teams for « {text} »"
            ),
        };
        if waiting_row(ui, &said) {
            // A task to split, or debated, is still there: its text has no place in the field.
            given_up = cx.ai.cancel_sort(page_id, i).filter(|_| *of == Target::New);
        }
    }
    let mut list = cx.ai.splits.remove(page_id).unwrap_or_default();
    let mut n = 0;
    list.retain_mut(|p| {
        let task = p.step.as_ref().map(|id| {
            let s = cx.pr.steps.iter().find(|s| s.id == *id)?;
            let free = s.can_split() && tasks::team_locked(&cx.step_sessions, s).is_none();
            Some(Task { title: s.title.clone(), free })
        });
        // Deleted since: nothing left to split. Nor when a debated task went to its teams from
        // another copy.
        let debated = |g: &String| cx.pr.debated().any(|x| x.id == *g);
        if matches!(task, Some(None)) || !p.group.as_ref().is_none_or(debated) {
            return false;
        }
        let task = task.flatten();
        let short = p.debatable() && cx.pr.new_tasks == NewTasks::Auto;
        let choice = proposal_card(ui, page_id, n, p, task.as_ref(), short, &cx.teams);
        n += 1;
        let (added, said) = match choice {
            None => return true,
            Some(Choice::Cancel) => {
                // A task to split, or debated, is still there.
                if task.is_none() && p.group.is_none() {
                    given_up = Some(std::mem::take(&mut p.text));
                }
                return false;
            }
            Some(Choice::Debate) => {
                let ask = Action::DebateTask(page_id.to_string(), Box::new(p.clone()));
                cx.actions.push(ask);
                return false;
            }
            Some(Choice::Split) if task.is_some() => {
                let Some(added) = p.replace(cx.pr, &cx.teams) else {
                    return true;
                };
                let title = task.map(|t| t.title).unwrap_or_default();
                let k = added.steps.len();
                let said = crate::trf!(
                    "« {title} » découpée en {k} sous-tâches",
                    "« {title} » split into {k} sub-tasks"
                );
                (added, said)
            }
            Some(Choice::Split) => {
                let k = p.subtasks.len();
                let said = if k > 1 {
                    crate::trf!("{k} sous-tâches ajoutées", "{k} sub-tasks added")
                } else {
                    let team = p.subtasks.first().and_then(|s| s.team.as_deref());
                    ai_sort::added_said(find(&cx.teams, team))
                };
                let added = if p.group.is_some() {
                    let Some(added) = p.add_to_group(cx.pr, &cx.teams) else {
                        return false;
                    };
                    added
                } else {
                    p.add_to(cx.pr, &cx.teams)
                };
                (added, said)
            }
            Some(Choice::Single) => {
                let id = ai_sort::add_task(cx.pr, &p.text, None, &cx.teams);
                (Added::one(id), ai_sort::added_said(None))
            }
        };
        note_added(ui.ctx(), page_id, added, said);
        false
    });
    if !list.is_empty() {
        cx.ai.splits.insert(page_id.to_string(), list);
    }
    // Given up: the text goes back in the field, to be written otherwise.
    if let Some(text) = given_up.filter(|_| draft.trim().is_empty()) {
        draft = text;
    }
    ui.data_mut(|d| d.insert_temp(draft_key(page_id), draft));
}

fn find<'a>(teams: &'a [Team], id: Option<&str>) -> Option<&'a Team> {
    teams.iter().find(|t| Some(t.id.as_str()) == id)
}

/// The colour and the name of team `id`.
fn look(teams: &[Team], id: Option<&str>) -> (egui::Color32, String) {
    match find(teams, id) {
        Some(t) => (NavTeam::of(t).color, t.name.clone()),
        None => (palette::TEXT_FAINT, no_team().into()),
    }
}

/// What the person wants, who does it, and « Ajouter » (Enter too).
fn field(ui: &mut egui::Ui, cx: &mut Cx, draft: &mut String) {
    let page_id = cx.page_id;
    let id = field_id(page_id);
    // Asked for from elsewhere (`open_new_step`, `focus_steps`): ready to type in.
    let arrived = steps_focus_age(ui.ctx(), page_id).filter(|a| *a < STEPS_HINT_SECS);
    let asked = ui.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(("adding-step", page_id))));
    if asked == Some(true) || arrived.is_some_and(|a| a < 0.6) {
        ui.memory_mut(|m| m.request_focus(id));
    }
    let team: String = ui.data(|d| d.get_temp(team_key(page_id))).unwrap_or_default();
    // One removed since is no longer chosen.
    let team = find(&cx.teams, Some(&team)).cloned();
    let ai = cx.pr.new_tasks != NewTasks::Manual && !cx.teams.is_empty();
    let mut send = false;
    kit::card(ui, |ui| {
        let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
        ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let ready = !draft.trim().is_empty();
            let add = |ui: &mut egui::Ui| kit::button(ui, crate::tr!("Ajouter", "Add"), true);
            send = ui.add_enabled_ui(ready, add).inner.clicked();
            if !cx.teams.is_empty()
                && let Some(picked) = team_choice(ui, &cx.teams, team.as_ref(), ai)
            {
                ui.data_mut(|d| d.insert_temp(team_key(page_id), picked.unwrap_or_default()));
            }
            let hint = if ai && team.is_none() {
                crate::tr!(
                    "Décris ce que tu veux, l'IA trouve les équipes",
                    "Say what you want, the AI finds the teams"
                )
            } else {
                crate::tr!("Décris la tâche à ajouter", "Describe the task to add")
            };
            let font = typo::text(16.0);
            let edit = ui.add(
                egui::TextEdit::singleline(draft)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .font(font.clone())
                    .text_color(palette::TEXT)
                    .hint_text(words(hint, font, palette::TEXT_FAINT))
                    .min_size(egui::vec2(0.0, kit::BUTTON_H))
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(ui.available_width()),
            );
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                send |= ready;
                // The next one can be typed at once.
                edit.request_focus();
            }
        });
        if arrived.is_some() {
            let said = crate::tr!(
                "L'IA en cours prendra tes tâches au tour suivant, sans s'arrêter.",
                "The running AI takes your tasks on its next turn, without stopping."
            );
            ui.label(words(said, typo::text(typo::CAPTION), palette::DONE));
        }
    });
    if !send {
        return;
    }
    let text = std::mem::take(draft);
    if ai && team.is_none() {
        let prefer = cx.live.first().map(|s| s.tool);
        let page_id = page_id.to_string();
        ai_fill::request(ui.ctx(), AiReq::Sort { page_id, text, prefer });
        ui.ctx().request_repaint();
        return;
    }
    let step = ai_sort::add_task(cx.pr, &text, team.as_ref().map(|t| t.id.as_str()), &cx.teams);
    let said = ai_sort::added_said(team.as_ref());
    note_added(ui.ctx(), page_id, Added::one(step), said);
}

/// Who does the new task: `team`, or none (the `ai` chooses, when it may). Some(the new choice).
fn team_choice(
    ui: &mut egui::Ui,
    teams: &[Team],
    team: Option<&Team>,
    ai: bool,
) -> Option<Option<String>> {
    let nobody = if ai {
        crate::tr!("L'IA choisit l'équipe", "The AI chooses the team")
    } else {
        no_team()
    };
    let ink = if ai { palette::ACCENT_LIGHT } else { palette::TEXT_FAINT };
    let (color, name) = team.map_or((ink, nobody), |t| (NavTeam::of(t).color, t.name.as_str()));
    let said = crate::trf!("Équipe de la nouvelle tâche : {name}", "Team of the new task: {name}");
    let size = egui::vec2(CHOICE_W, kit::BUTTON_H);
    let button = team_button(ui, size, (color, name, palette::TEXT), true, &said);
    menu::show(&button, |m| {
        let mut picked = None;
        if m.choice(menu::Item::new(nobody).dot(ink), team.is_none()) {
            picked = Some(None);
        }
        m.separator();
        for t in teams {
            let row = menu::Item::new(&t.name).dot(NavTeam::of(t).color);
            if m.choice(row, team.is_some_and(|x| x.id == t.id)) {
                picked = Some(Some(t.id.clone()));
            }
        }
        picked
    })
    .and_then(|r| r.inner)
}

/// The frame of what the AI says here.
fn ai_frame() -> egui::Frame {
    kit::card_frame()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::AI_BORDER))
}

/// What the AI is sorting, as `said`; whether the person gives it up.
fn waiting_row(ui: &mut egui::Ui, said: &str) -> bool {
    let row = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let stop = kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked();
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Spinner::new().size(16.0).color(palette::ACCENT_LIGHT));
            let said = words(said, typo::text(typo::TEXT), palette::TEXT_SECOND);
            ui.add(egui::Label::new(said).truncate());
        });
        stop
    };
    ai_frame()
        .show(ui, |ui| {
            let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(size, layout, row).inner
        })
        .inner
}

/// The task a proposal splits.
struct Task {
    title: String,
    /// Nobody has started it since.
    free: bool,
}

/// What the person does with a proposal.
enum Choice {
    /// Add its sub-tasks, as they are now, in the place of the task it splits if any.
    Split,
    /// Add what they wrote as one task.
    Single,
    /// Debate it before any team starts.
    Debate,
    Cancel,
}

/// « C'est une nouvelle fonctionnalité. En débattre d'abord ? »; whether the person does.
fn debate_line(ui: &mut egui::Ui) -> bool {
    let row = |ui: &mut egui::Ui| {
        let start = crate::tr!("Lancer un débat", "Start a debate");
        let help = crate::tr!(
            "Deux IA en discutent, puis tu tranches. Aucune équipe ne commence avant.",
            "Two AIs discuss it, then you decide. No team starts before that."
        );
        let start = kit::accent_button(ui, start).on_hover_text(help).clicked();
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let said = crate::tr!(
                "C'est une nouvelle fonctionnalité. En débattre d'abord ?",
                "This is a new feature. Debate it first?"
            );
            let said = words(said, typo::text(typo::TEXT), palette::TEXT);
            ui.add(egui::Label::new(said).truncate());
        });
        start
    };
    egui::Frame::new()
        .fill(palette::AI_ROW)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(size, layout, row).inner
        })
        .inner
}

/// « Sinon, 4 équipes se suivent », with their names when the rows don't show them (`named`).
fn otherwise(p: &Proposal, teams: &[Team], named: bool) -> String {
    let mut names: Vec<&str> = Vec::new();
    for t in p.subtasks.iter().filter_map(|s| find(teams, s.team.as_deref())) {
        if !names.contains(&t.name.as_str()) {
            names.push(&t.name);
        }
    }
    let said = match names.len() {
        // One team, or none: nothing to say of teams that follow each other.
        0 | 1 => {
            let k = p.subtasks.len();
            crate::trf!("Sinon, {k} sous-tâches", "Otherwise, {k} sub-tasks")
        }
        k => crate::trf!("Sinon, {k} équipes se suivent", "Otherwise, {k} teams follow each other"),
    };
    if named && !names.is_empty() {
        crate::trf!("{said} : {}", "{said}: {}", names.join(", "))
    } else {
        said
    }
}

/// The `n`th proposal of the project, which the person can correct; `task`: the one it splits.
/// `short`: only whether to debate it is asked, the sub-tasks aren't there to be corrected.
fn proposal_card(
    ui: &mut egui::Ui,
    page_id: &str,
    n: usize,
    p: &mut Proposal,
    task: Option<&Task>,
    short: bool,
    teams: &[Team],
) -> Option<Choice> {
    let mut choice = None;
    ai_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        let head = if p.decided.is_empty() {
            crate::tr!("L'IA propose de découper", "The AI proposes to split")
        } else {
            crate::tr!("Découpage proposé après le débat", "Split proposed after the debate")
        };
        ui.label(words(head, typo::medium(typo::CAPTION), palette::ACCENT_LIGHT));
        let title = task.map_or(&p.title, |t| &t.title);
        let title = words(title, typo::semibold(typo::CARD_TITLE), palette::TEXT);
        ui.add(egui::Label::new(title).truncate()).on_hover_text(p.details());
        if p.debatable() {
            if debate_line(ui) {
                choice = Some(Choice::Debate);
            }
            let said = otherwise(p, teams, short);
            ui.label(words(said, typo::medium(13.0), palette::TEXT_SECOND));
        }
        if !short {
            subtask_rows(ui, page_id, n, p, task.is_some(), teams);
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let k = p.subtasks.len();
            let add = if task.is_some() {
                crate::trf!("Découper en {k} sous-tâches", "Split into {k} sub-tasks")
            } else if p.debatable() {
                crate::trf!(
                    "Sans débat, ajouter les {k} sous-tâches",
                    "Without a debate, add the {k} sub-tasks"
                )
            } else if k > 1 {
                crate::trf!("Ajouter les {k} sous-tâches", "Add the {k} sub-tasks")
            } else {
                crate::tr!("Ajouter cette tâche", "Add this task").into()
            };
            let titled = p.subtasks.iter().all(|s| !s.title.trim().is_empty());
            let free = task.is_none_or(|t| t.free);
            let why = if free {
                crate::tr!("Une sous-tâche n'a pas de titre", "A sub-task has no title")
            } else {
                crate::tr!(
                    "Cette tâche a avancé entre-temps : elle n'est plus à découper",
                    "This task has moved on meanwhile: it is no longer to be split"
                )
            };
            let split = ui
                .add_enabled_ui(titled && free, |ui| kit::button(ui, &add, true))
                .inner
                .on_disabled_hover_text(why);
            if split.clicked() {
                choice = Some(Choice::Split);
            }
            let single = crate::tr!("Garder une seule tâche", "Keep a single task");
            let whole = task.is_none() && p.group.is_none() && !short;
            if whole && kit::button(ui, single, false).clicked() {
                choice = Some(Choice::Single);
            }
            if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                choice = Some(Choice::Cancel);
            }
        });
    });
    choice
}

/// The sub-tasks of the `n`th proposal, then the teams left out: each can be changed, taken out
/// or put back. `splits`: it splits a task, which isn't into a single one.
fn subtask_rows(
    ui: &mut egui::Ui,
    page_id: &str,
    n: usize,
    p: &mut Proposal,
    splits: bool,
    teams: &[Team],
) {
    let mut gone = None;
    let fixed = p.subtasks.len() <= if splits { 2 } else { 1 };
    for i in 0..p.subtasks.len() {
        if subtask_row(ui, title_id(page_id, n, i), p, i, fixed, teams) {
            gone = Some(i);
        }
    }
    if let Some(i) = gone {
        p.remove(i);
    }
    let mut back = None;
    for (team, why) in p.left_out(teams) {
        if left_out_line(ui, &team, &why) {
            back = Some(team);
        }
    }
    if let Some(team) = back {
        // Its title is only a start: ready to be written.
        let i = p.put_back(&team, teams);
        ui.memory_mut(|m| m.request_focus(title_id(page_id, n, i)));
    }
}

/// When sub-task `i` starts: right away, or after which teams.
fn starts(p: &Proposal, i: usize, teams: &[Team]) -> String {
    let mut names: Vec<String> = Vec::new();
    for s in p.subtasks[i].after.iter().filter_map(|n| p.subtasks.get(*n)) {
        let name = match find(teams, s.team.as_deref()) {
            Some(t) => t.name.clone(),
            None => format!("« {} »", crate::richtext::one_line(&s.title, QUOTE_MAX)),
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return crate::tr!("commence tout de suite", "starts right away").into();
    }
    crate::trf!("après {}", "after {}", names.join(", "))
}

/// Sub-task `i` of `p`: its team, its title (on several lines when it is long), when it
/// starts, and a cross to take it out (unless `fixed`). True: taken out.
fn subtask_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    p: &mut Proposal,
    i: usize,
    fixed: bool,
    teams: &[Team],
) -> bool {
    let when = starts(p, i, teams);
    let s = &mut p.subtasks[i];
    let mut out = false;
    let row = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (color, name) = look(teams, s.team.as_deref());
        let said = crate::trf!("Équipe de « {} » : {name}", "Team of « {} »: {name}", s.title);
        let size = egui::vec2(TEAM_W, TEAM_H);
        let button = team_button(ui, size, (color, &name, palette::TEXT), true, &said);
        if let Some(team) = team_menu(&button, teams, s.team.as_deref()) {
            s.team = team;
        }
        let when = ui
            .painter()
            .layout_no_wrap(when, typo::medium(13.0), palette::TEXT_FAINT);
        let font = typo::text(typo::TEXT);
        let line = ui.fonts_mut(|f| f.row_height(&font));
        let after = when.size().x + CROSS + 2.0 * ui.spacing().item_spacing.x;
        // Centred on the team's button when it is on one line.
        let margin = egui::Margin::symmetric(0, ((TEAM_H - line) / 2.0) as i8);
        ui.add(
            egui::TextEdit::multiline(&mut s.title)
                .id(id)
                .frame(egui::Frame::NONE.inner_margin(margin))
                .font(font)
                .text_color(palette::TEXT)
                .desired_rows(1)
                // Enter writes nothing: a title is one line of text.
                .return_key(None)
                .desired_width((ui.available_width() - after).max(80.0)),
        );
        let size = egui::vec2(when.size().x, TEAM_H);
        let (r, said) = ui.allocate_exact_size(size, egui::Sense::hover());
        said.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, when.text()));
        let at = egui::pos2(r.left(), r.center().y - when.size().y / 2.0);
        ui.painter().galley(at, when, palette::TEXT_FAINT);
        if !fixed {
            let said = crate::trf!("Retirer : {}", "Remove: {}", s.title);
            let ink = palette::TEXT_SECOND;
            ui.add_space((ui.available_width() - CROSS).max(0.0));
            let middle = egui::Layout::left_to_right(egui::Align::Center);
            let cross = ui
                .allocate_ui_with_layout(egui::vec2(CROSS, TEAM_H), middle, |ui| {
                    ui.set_min_height(TEAM_H);
                    icons::button(ui, Icon::Close, CROSS, ink, palette::RAISED, "")
                })
                .inner;
            cross.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
            out = cross.on_hover_text(crate::tr!("Retirer", "Remove")).clicked();
        }
    };
    egui::Frame::new()
        .fill(palette::AI_ROW)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(row);
        });
    out
}

/// « Sans Design : rien ne change à l'écran »; whether the person puts the team back.
fn left_out_line(ui: &mut egui::Ui, team: &Team, why: &str) -> bool {
    let name = &team.name;
    let said = if why.trim().is_empty() {
        crate::trf!("Sans {name}", "Without {name}")
    } else {
        crate::trf!("Sans {name} : {why}", "Without {name}: {why}")
    };
    let mut job = egui::text::LayoutJob::default();
    let mut add = |text: &str, font, ink| {
        job.append(text, 0.0, egui::TextFormat::simple(font, ink));
    };
    add(&said, typo::text(13.0), palette::TEXT_SECOND);
    let put_back = crate::tr!("Remettre", "Put back");
    add(&format!("   {put_back}"), typo::medium(13.0), palette::ACCENT_LIGHT);
    let line = ui.add(egui::Label::new(job).sense(egui::Sense::click()));
    line.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    line.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
