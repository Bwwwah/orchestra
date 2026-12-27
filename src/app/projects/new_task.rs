//! The top of the « Tâches » tab: the person writes what they want, and the AI finds who does
//! it (`ai_sort`). A team chosen beside the field, or « Je fais tout moi-même », adds the task
//! without any AI. Under the field, what the AI is still sorting, then each feature it split:
//! a row per sub-task, to correct before adding them. A new feature can be debated first; with
//! « L'IA range et découpe », that is all the person is asked, without the rows. A note that
//! asks for several things gives a row per task, always to read over. What the AI couldn't
//! sort stays there, to be sent again.

use super::task_cards::{TEAM_H, TEAM_W, no_team, team_button, team_menu, words};
use super::*;
use crate::app::ai_fill::{self, AiReq};
use crate::app::ai_sort::{self, Added, Proposal, Target, Wish};
use crate::app::icons::Icon;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit::{self, menu};
use crate::app::style::{palette, typo};
use crate::model::Team;
use crate::project::{IMAGES_MAX, NewTasks, StepImages};
use crate::sync::split::TEXT_MAX;

/// Between the field, what waits and the proposals.
const GAP: f32 = 12.0;
/// The button of the new task's team: « L'IA choisit l'équipe » fits.
const CHOICE_W: f32 = 200.0;
/// The card's width from which the buttons are beside the field, and not under it.
const SIDE_BY_SIDE: f32 = 600.0;
/// The lines of the field shown at once.
const ROWS_MAX: f32 = 8.0;
/// The cross of a sub-task.
const CROSS: f32 = 22.0;
/// The most a sub-task's title is quoted in the row of one that waits for it.
const QUOTE_MAX: usize = 24;
/// The most of a request quoted in the row where it waits.
const WAITING_MAX: usize = 100;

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
    let (mut pictures, coming) = task_pictures::joined(ui, page_id, field_id(page_id));
    field(ui, cx, &mut draft, &mut pictures, coming);
    let mut given_up: Option<Wish> = None;
    for (i, w) in cx.ai.sorting_in(page_id).iter().enumerate() {
        let text = &crate::richtext::step_title(&w.text, WAITING_MAX);
        let new = w.of == Target::New;
        let said = match &w.of {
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
        let choice = match &w.failed {
            Some(why) => failed_row(ui, text, &w.images, why),
            None => waiting_row(ui, &said, w.secs, new),
        };
        let Some(choice) = choice else {
            continue;
        };
        let Some(wish) = cx.ai.cancel_sort(page_id, i) else {
            continue;
        };
        match choice {
            // A task to split, or debated, is still there: its text has no place in the field.
            Waited::Stop => given_up = Some(wish).filter(|_| new),
            Waited::Add => {
                let id = ai_sort::add_task(cx.pr, &wish, None, &cx.teams);
                note_added(ui.ctx(), page_id, Added::one(id), ai_sort::added_said(None));
            }
            Waited::Retry => ask_ai(ui, cx, wish),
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
                    given_up = Some(p.wish());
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
                let said = if k > 1 && p.separate() {
                    crate::trf!("{k} tâches ajoutées", "{k} tasks added")
                } else if k > 1 {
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
                let id = ai_sort::add_task(cx.pr, &p.wish(), None, &cx.teams);
                (Added::one(id), ai_sort::added_said(None))
            }
        };
        note_added(ui.ctx(), page_id, added, said);
        false
    });
    if !list.is_empty() {
        cx.ai.splits.insert(page_id.to_string(), list);
    }
    // Given up: the text goes back in the field, to be written otherwise, before what is
    // already there; so do its pictures.
    if let Some(wish) = given_up {
        draft = format!("{}\n{draft}", wish.text).trim_end().to_string();
        pictures.splice(0..0, wish.images.files);
    }
    ui.data_mut(|d| d.insert_temp(draft_key(page_id), draft));
    task_pictures::keep(ui, page_id, pictures);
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

/// What the person wants, its `pictures`, who does it, and « Ajouter » (Enter too). On a narrow
/// card, the buttons go under the field. While a picture is `coming`, nothing is sent: it
/// would be left behind.
fn field(
    ui: &mut egui::Ui,
    cx: &mut Cx,
    draft: &mut String,
    pictures: &mut Vec<String>,
    coming: bool,
) {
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
    // Longer, its end would be lost: it isn't sent.
    let length = draft.trim().chars().count();
    let too_long = length > TEXT_MAX;
    let ready = length > 0 && !too_long && !coming && pictures.len() <= IMAGES_MAX;
    // A picture alone doesn't say what to do.
    let wordless = length == 0 && !pictures.is_empty();
    let hint = if ai && team.is_none() {
        crate::tr!(
            "Décris ce que tu veux, l'IA trouve les équipes",
            "Say what you want, the AI finds the teams"
        )
    } else {
        crate::tr!("Décris la tâche à ajouter", "Describe the task to add")
    };
    // « Ajouter », then on its left the team and the pictures; whether it is clicked.
    let controls = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let add = |ui: &mut egui::Ui| kit::button(ui, crate::tr!("Ajouter", "Add"), true);
        let mut add = ui.add_enabled_ui(ready, add).inner;
        if wordless {
            add = add.on_disabled_hover_text(crate::tr!(
                "Dis en quelques mots quoi faire avec ces images",
                "Say in a few words what to do with these pictures"
            ));
        }
        let clicked = add.clicked();
        if !cx.teams.is_empty()
            && let Some(picked) = team_choice(ui, &cx.teams, team.as_ref(), ai)
        {
            ui.data_mut(|d| d.insert_temp(team_key(page_id), picked.unwrap_or_default()));
        }
        task_pictures::button(ui, page_id, kit::BUTTON_H);
        clicked
    };
    kit::card(ui, |ui| {
        let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
        // The buttons stay at the top while the text grows.
        let row = egui::Layout::right_to_left(egui::Align::Min);
        let entered = if size.x < SIDE_BY_SIDE {
            let entered = text_area(ui, id, draft, hint);
            send = ui.allocate_ui_with_layout(size, row, controls).inner;
            entered
        } else {
            let both = |ui: &mut egui::Ui| {
                send = controls(ui);
                text_area(ui, id, draft, hint)
            };
            ui.allocate_ui_with_layout(size, row, both).inner
        };
        send |= entered && ready;
        task_pictures::strip(ui, page_id, pictures, coming);
        if too_long {
            let said = crate::trf!(
                "Texte trop long : {length} caractères, {TEXT_MAX} au plus. Ajoute-le en plusieurs fois.",
                "Text too long: {length} characters, {TEXT_MAX} at most. Add it in several parts."
            );
            ui.label(words(said, typo::text(typo::CAPTION), palette::DANGER));
        }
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
    let images = StepImages::of(std::mem::take(pictures));
    let wish = Wish { text: std::mem::take(draft), images };
    if ai && team.is_none() {
        return ask_ai(ui, cx, wish);
    }
    let step = ai_sort::add_task(cx.pr, &wish, team.as_ref().map(|t| t.id.as_str()), &cx.teams);
    let said = ai_sort::added_said(team.as_ref());
    note_added(ui.ctx(), page_id, Added::one(step), said);
}

/// Where the task is written: one line that grows with the text up to `ROWS_MAX`, then scrolls.
/// Shift+Enter starts a new line; true when Enter sends the text.
fn text_area(ui: &mut egui::Ui, id: egui::Id, draft: &mut String, hint: &str) -> bool {
    let font = typo::text(16.0);
    let line = ui.fonts_mut(|f| f.row_height(&font));
    // One line is centred on the buttons.
    let margin = egui::Margin::symmetric(0, ((kit::BUTTON_H - line) / 2.0) as i8);
    let most = ROWS_MAX * line + margin.sum().y;
    // Filled at once while empty (a pasted text), the field still has the size of its hint and
    // egui doesn't follow the cursor: done on the next frame.
    let filled = id.with("filled");
    let was_empty = draft.is_empty();
    let edit = egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(most)
        // The row it is in is only as high as a button.
        .min_scrolled_height(most)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let out = egui::TextEdit::multiline(draft)
                .id(id)
                .frame(egui::Frame::NONE.inner_margin(margin))
                .font(font.clone())
                .text_color(palette::TEXT)
                .hint_text(words(hint, font, palette::TEXT_FAINT))
                .desired_rows(1)
                .return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter))
                .desired_width(ui.available_width())
                .show(ui);
            if ui.data_mut(|d| d.remove_temp::<bool>(filled)).is_some()
                && let Some(at) = out.cursor_range
            {
                let cursor = out.galley.pos_from_cursor(at.primary);
                ui.scroll_to_rect(cursor.translate(out.galley_pos.to_vec2()), None);
            }
            let edit = out.response.response;
            if was_empty && edit.changed() {
                ui.data_mut(|d| d.insert_temp(filled, true));
                ui.ctx().request_repaint();
            }
            edit
        })
        .inner;
    // It keeps the focus: the next one can be typed at once.
    let sends = |e: &egui::Event| {
        matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if !modifiers.shift)
    };
    edit.has_focus() && ui.input(|i| i.events.iter().any(sends))
}

/// Have the AI sort `wish`, the one at work on the project first.
fn ask_ai(ui: &egui::Ui, cx: &Cx, wish: Wish) {
    let prefer = cx.live.first().map(|s| s.tool);
    let page_id = cx.page_id.to_string();
    ai_fill::request(ui.ctx(), AiReq::Sort { page_id, wish, prefer });
    ui.ctx().request_repaint();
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

/// What the person does with a request that waits.
enum Waited {
    /// Give it up.
    Stop,
    /// Add it as it was written.
    Add,
    /// Ask the AI again.
    Retry,
}

/// What the AI has been sorting for `secs` seconds, as `said`. A `new` task can be added
/// without waiting.
fn waiting_row(ui: &mut egui::Ui, said: &str, secs: u64, new: bool) -> Option<Waited> {
    let row = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let mut choice = None;
        if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
            choice = Some(Waited::Stop);
        }
        let now = crate::tr!("Ajouter sans attendre", "Add without waiting");
        if new && kit::button(ui, now, false).clicked() {
            choice = Some(Waited::Add);
        }
        let time = words(format!("{secs} s"), typo::text(typo::CAPTION), palette::TEXT_FAINT);
        ui.label(time);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Spinner::new().size(16.0).color(palette::ACCENT_LIGHT));
            let said = words(said, typo::text(typo::TEXT), palette::TEXT_SECOND);
            ui.add(egui::Label::new(said).truncate());
        });
        choice
    };
    ai_frame()
        .show(ui, |ui| {
            let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(size, layout, row).inner
        })
        .inner
}

/// The request `text` the AI didn't sort, its pictures, and `why`: kept until the person
/// chooses.
fn failed_row(ui: &mut egui::Ui, text: &str, images: &StepImages, why: &str) -> Option<Waited> {
    let mut choice = None;
    ai_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        let said = crate::trf!(
            "L'IA n'a pas rangé cette demande : {why}. Ton texte est gardé.",
            "The AI didn't sort this request: {why}. Your text is kept."
        );
        ui.label(words(said, typo::text(typo::TEXT), palette::TEXT));
        let quoted = words(format!("« {text} »"), typo::text(13.0), palette::TEXT_SECOND);
        ui.add(egui::Label::new(quoted).truncate());
        if let Some(n) = task_pictures::count(images) {
            ui.label(words(n, typo::text(13.0), palette::TEXT_FAINT));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if kit::button(ui, crate::tr!("Réessayer", "Try again"), true).clicked() {
                choice = Some(Waited::Retry);
            }
            let whole = crate::tr!("Ajouter telle quelle", "Add as it is");
            if kit::button(ui, whole, false).clicked() {
                choice = Some(Waited::Add);
            }
            if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                choice = Some(Waited::Stop);
            }
        });
    });
    choice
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
        let head = if p.separate() {
            crate::tr!(
                "Ta note contient plusieurs demandes : une tâche pour chacune",
                "Your note asks for several things: one task for each"
            )
        } else if p.decided.is_empty() {
            crate::tr!("L'IA propose de découper", "The AI proposes to split")
        } else {
            crate::tr!("Découpage proposé après le débat", "Split proposed after the debate")
        };
        ui.label(words(head, typo::medium(typo::CAPTION), palette::ACCENT_LIGHT));
        let title = task.map_or(&p.title, |t| &t.title);
        let title = words(title, typo::semibold(typo::CARD_TITLE), palette::TEXT);
        ui.add(egui::Label::new(title).truncate()).on_hover_text(p.details());
        if let Some(n) = task_pictures::count(&p.images) {
            let said = if p.subtasks.len() > 1 {
                crate::trf!("{n}, données à chaque tâche", "{n}, given to each task")
            } else {
                n
            };
            ui.label(words(said, typo::text(13.0), palette::TEXT_FAINT));
        }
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
            } else if k > 1 && p.separate() {
                crate::trf!("Ajouter les {k} tâches", "Add the {k} tasks")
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
    // Separate tasks wait for nothing: no need to say it.
    let when = if p.separate() { String::new() } else { starts(p, i, teams) };
    let part = p.parts.get(i);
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
        let title = ui.add(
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
        // What the person wrote about it, which goes in its details.
        if let Some(part) = part {
            title.on_hover_text(part);
        }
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
