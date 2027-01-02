//! « Terminées », the third view of the « Tâches » tab: every finished task of the project, by
//! week, the latest first, with its team, its day and who did it. Searched by words, and opened
//! again with « Rouvrir ». The other views only keep a finished task until the next day
//! (`Project::put_away`). Only the rows in sight are laid out: there may be thousands.

use super::task_cards::{Board, TEAM_H, TEAM_W, no_team, team_button, words};
use super::team_steps::{Asked, BOX, StepMenu, check_box, more_button};
use super::*;
use crate::app::icons::Icon;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit::{self, menu};
use crate::app::settings::fold;
use crate::app::style::{palette, typo};
use crate::project::{FinishedTask, SOURCE_PERSON, Step};

const SEARCH_H: f32 = 36.0;
const GAP: f32 = 16.0;
/// A week's title, over the card of its tasks.
const WEEK_H: f32 = 34.0;
const ROW_H: f32 = 46.0;
/// The columns, and the page widths under which the last two are left to the tooltip.
const DAY_W: f32 = 84.0;
const WHO_W: f32 = 110.0;
const TEAM_FROM: f32 = 640.0;
const WHO_FROM: f32 = 780.0;

/// The search field of project `page_id`'s finished tasks.
pub(super) fn search_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("finished-search", page_id))
}

/// Who did `s`, in a word, for the person `me`; None: not known.
fn who(pr: &Project, s: &Step, me: &str) -> Option<String> {
    let by = s.done_by.as_str();
    if by == SOURCE_PERSON || (!by.is_empty() && by == me) {
        return Some(crate::tr!("Toi", "You").into());
    }
    let ai = crate::auto::Agent::ALL.into_iter().find(|a| !by.is_empty() && a.holder() == by);
    let member = || pr.members.iter().find(|m| m.ai.is_empty() && m.id == by);
    ai.map(|a| a.label().to_string())
        .or_else(|| member().filter(|_| !by.is_empty()).map(|m| m.name.clone()))
}

/// The team that did `s`: its colour and its name.
fn team(b: &Board, s: &Step) -> (egui::Color32, String) {
    let merged = s.team_id.as_deref() == Some(crate::teams::MERGE);
    let id = if merged { s.finished_by.as_deref() } else { s.team_id.as_deref() };
    match b.teams.iter().find(|t| Some(t.id.as_str()) == id) {
        Some(t) => (NavTeam::of(t).color, t.name.clone()),
        None => (palette::TEXT_FAINT, no_team().into()),
    }
}

/// The first day of the week of `day`, a Monday.
fn monday(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// The name of the week that starts on `week`, seen on day `today`. None: of no known date.
fn week_name(week: Option<i64>, today: i64) -> String {
    let Some(week) = week else {
        return crate::tr!("Date inconnue", "Unknown date").into();
    };
    match (monday(today) - week) / 7 {
        ..=0 => crate::tr!("Cette semaine", "This week").into(),
        1 => crate::tr!("La semaine dernière", "Last week").into(),
        _ => {
            let day = crate::app::ai_ui::date_label(week);
            crate::trf!("Semaine du {day}", "Week of {day}")
        }
    }
}

/// « aujourd'hui », « hier », else « 15/06 ».
fn day_said(at: u64, now: u64, offset: i64) -> String {
    let day = crate::dates::day_of(at, offset);
    match crate::dates::day_of(now, offset) - day {
        _ if at == 0 => String::new(),
        ..=0 => crate::tr!("aujourd'hui", "today").into(),
        1 => crate::tr!("hier", "yesterday").into(),
        _ => {
            let (y, m, d) = crate::dates::civil(day);
            tasks::day_short(&format!("{y:04}-{m:02}-{d:02}"))
        }
    }
}

/// The search: every word is somewhere in what it looks at, whatever the case and the accents.
struct Query(Vec<String>);

impl Query {
    fn new(typed: &str) -> Query {
        Query(fold(typed).split_whitespace().map(str::to_string).collect())
    }

    fn finds(&self, hay: &str) -> bool {
        self.0.is_empty() || {
            let hay = fold(hay);
            self.0.iter().all(|w| hay.contains(w.as_str()))
        }
    }
}

/// What the search looks at in `s`.
fn hay(b: &Board, s: &Step) -> String {
    let who = who(b.pr, s, b.me).unwrap_or_default();
    format!("{} {} {} {} {who}", s.title, s.description, s.branch, team(b, s).1)
}

/// A line of the view.
enum Line<'a> {
    Task(&'a FinishedTask<'a>),
    /// A sub-task of the unfolded request above.
    Sub(&'a Step),
}

/// A week: its Monday (None: unknown), how many tasks it holds and its lines.
struct Week<'a> {
    start: Option<i64>,
    tasks: usize,
    lines: Vec<Line<'a>>,
}

fn open_key(page_id: &str, group: &str) -> egui::Id {
    egui::Id::unique(("finished-open", page_id, group))
}

/// The weeks of the tasks `all` that `query` finds. A request is unfolded by hand (`unfolded`),
/// or by a search that finds one of its sub-tasks and not its title.
fn weeks<'a>(
    b: &Board<'a>,
    all: &'a [FinishedTask<'a>],
    query: &Query,
    offset: i64,
    unfolded: impl Fn(&str) -> bool,
) -> Vec<Week<'a>> {
    let mut out: Vec<Week<'a>> = vec![];
    for task in all {
        let title = task.group.map_or("", |g| g.title.as_str());
        if !query.0.is_empty() {
            let parts: Vec<String> = task.steps.iter().map(|s| hay(b, s)).collect();
            if !query.finds(&format!("{title} {}", parts.join(" "))) {
                continue;
            }
        }
        let start = (task.at > 0).then(|| monday(crate::dates::day_of(task.at, offset)));
        if out.last().is_none_or(|w| w.start != start) {
            out.push(Week { start, tasks: 0, lines: vec![] });
        }
        let Some(week) = out.last_mut() else { continue };
        week.tasks += 1;
        week.lines.push(Line::Task(task));
        let Some(g) = task.group else { continue };
        let inside = || !query.0.is_empty() && !query.finds(title);
        if unfolded(&g.id) || inside() {
            week.lines.extend(b.pr.subtasks(&g.id).into_iter().map(Line::Sub));
        }
    }
    out
}

/// The view of the project of `b`; returns what a click asked. `menu`: a task's « … ».
pub(super) fn finished_tasks(
    ui: &mut egui::Ui,
    b: &Board,
    menu: &mut StepMenu<'_>,
) -> Option<Asked> {
    let all = b.pr.finished_tasks();
    if all.is_empty() {
        let said = crate::tr!("Aucune tâche terminée pour l'instant.", "No finished task yet.");
        kit::card(ui, |ui| {
            ui.label(words(said, typo::text(typo::TEXT), palette::TEXT_FAINT));
        });
        return None;
    }
    let typed = search(ui, b.page_id);
    ui.add_space(GAP);
    let (now, offset) = (crate::model::now_ms(), crate::dates::local_offset_ms());
    let weeks = {
        let ctx = ui.ctx().clone();
        let unfolded = |g: &str| ctx.data(|d| d.get_temp(open_key(b.page_id, g))).unwrap_or(false);
        weeks(b, &all, &Query::new(&typed), offset, unfolded)
    };
    if weeks.is_empty() {
        let said = crate::trf!(
            "Aucune tâche terminée ne correspond à « {} ».",
            "No finished task matches « {} ».",
            typed.trim()
        );
        kit::card(ui, |ui| {
            ui.label(words(said, typo::text(typo::TEXT), palette::TEXT_FAINT));
        });
        return None;
    }
    let tall = |w: &Week| WEEK_H + w.lines.len() as f32 * ROW_H;
    let height = weeks.iter().map(tall).sum::<f32>() + (weeks.len() - 1) as f32 * GAP;
    let size = egui::vec2(ui.available_width(), height);
    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let seen = ui.clip_rect();
    let today = crate::dates::day_of(now, offset);
    let mut asked = None;
    let mut y = area.top();
    for week in &weeks {
        let strip = |y: f32, h: f32| {
            egui::Rect::from_min_size(egui::pos2(area.left(), y), egui::vec2(area.width(), h))
        };
        let whole = strip(y, tall(week));
        y = whole.bottom() + GAP;
        if !seen.intersects(whole) {
            continue;
        }
        let n = week.tasks;
        let title = format!("{} · {n}", week_name(week.start, today));
        let layout = egui::Layout::left_to_right(egui::Align::Min);
        let head = egui::UiBuilder::new().max_rect(strip(whole.top(), WEEK_H)).layout(layout);
        ui.new_child(head)
            .label(words(title, typo::semibold(typo::TEXT), palette::TEXT_SECOND));
        let card = whole.with_min_y(whole.top() + WEEK_H);
        ui.painter().rect(
            card,
            kit::CARD_ROUND,
            palette::CARD,
            (1.0, palette::BORDER),
            egui::StrokeKind::Inside,
        );
        for (i, line) in week.lines.iter().enumerate() {
            let row = strip(card.top() + i as f32 * ROW_H, ROW_H);
            if !seen.intersects(row) {
                continue;
            }
            if i > 0 {
                let x = row.x_range().shrink(1.0);
                ui.painter().hline(x, row.top(), egui::Stroke::new(1.0, palette::BORDER));
            }
            let inner = row.shrink2(egui::vec2(f32::from(kit::CARD_PAD), 0.0));
            let id = match line {
                Line::Task(FinishedTask { group: Some(g), .. }) => &g.id,
                Line::Task(t) => &t.steps[0].id,
                Line::Sub(s) => &s.id,
            };
            let builder = egui::UiBuilder::new()
                .id_salt(("finished-row", id))
                .max_rect(inner)
                .layout(egui::Layout::left_to_right(egui::Align::Center));
            let mut ui = ui.new_child(builder);
            let day = |at| day_said(at, now, offset);
            let got = match line {
                Line::Task(t) => match t.group {
                    Some(g) => group_row(&mut ui, b, g, t, day(t.at)),
                    None => step_row(&mut ui, b, t.steps[0], false, day(t.at), menu),
                },
                Line::Sub(s) => {
                    step_row(&mut ui, b, s, true, day(s.finished_at().unwrap_or(0)), menu)
                }
            };
            asked = asked.or(got);
        }
    }
    asked
}

/// The search field; what is typed in it, kept while the app runs.
fn search(ui: &mut egui::Ui, page_id: &str) -> String {
    let id = search_id(page_id);
    let key = id.with("typed");
    let mut typed: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), SEARCH_H), egui::Sense::hover());
    let edge = if ui.memory(|m| m.has_focus(id)) { palette::ACCENT } else { palette::BORDER };
    ui.painter().rect(rect, 8.0, palette::CARD, (1.0, edge), egui::StrokeKind::Inside);
    let at = egui::pos2(rect.left() + 18.0, rect.center().y);
    let icon = egui::Rect::from_center_size(at, egui::Vec2::splat(16.0));
    icons::paint(ui.painter(), icon, Icon::Search, palette::TEXT_FAINT);
    let inner = egui::Rect::from_min_max(
        rect.min + egui::vec2(36.0, 1.0),
        rect.max - egui::vec2(12.0, 1.0),
    );
    let font = typo::text(typo::TEXT);
    let hint = crate::tr!("Chercher une tâche terminée", "Search a finished task");
    let edit = egui::TextEdit::singleline(&mut typed)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(font.clone())
        .text_color(palette::TEXT)
        .hint_text(words(hint, font, palette::TEXT_FAINT))
        .min_size(inner.size())
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(inner.width());
    if ui.put(inner, edit).changed() {
        ui.data_mut(|d| d.insert_temp(key, typed.clone()));
    }
    typed
}

/// `text` in a column `w` wide, cut when longer.
fn column(ui: &mut egui::Ui, w: f32, text: &str) {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(w, ROW_H), layout, |ui| {
        ui.set_width(w);
        let said = words(text, typo::medium(13.0), palette::TEXT_FAINT);
        ui.add(egui::Label::new(said).truncate());
    });
}

/// Finished step `s`, done on `day`: its box, its title, its team, its day, who did it,
/// « Rouvrir » and its « … ». `sub`: under its request.
fn step_row(
    ui: &mut egui::Ui,
    b: &Board,
    s: &Step,
    sub: bool,
    day: String,
    menu: &mut StepMenu<'_>,
) -> Option<Asked> {
    let free = !b.pr.read_only;
    let w = ui.available_width();
    let hot = ui.rect_contains_pointer(ui.max_rect());
    let mut asked = None;
    ui.spacing_mut().item_spacing.x = 12.0;
    if sub {
        ui.add_space(BOX);
    }
    if check_box(ui, true, free, &s.title).clicked() {
        asked = Some(Asked::ReopenStep(s.id.clone()));
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if free {
            menu(egui::Popup::menu(&more_button(ui, hot, &s.title)), s, &[]);
            let again = kit::button(ui, crate::tr!("Rouvrir", "Reopen"), false);
            let said = crate::trf!("Rouvrir : {}", "Reopen: {}", s.title);
            again.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
            if again.clicked() {
                asked = Some(Asked::ReopenStep(s.id.clone()));
            }
        }
        let by = who(b.pr, s, b.me);
        if w >= WHO_FROM {
            column(ui, WHO_W, by.as_deref().unwrap_or(""));
        }
        column(ui, DAY_W, &day);
        let (color, name) = team(b, s);
        if w >= TEAM_FROM {
            let said = crate::trf!("Équipe de « {} » : {name}", "Team of « {} »: {name}", s.title);
            let size = egui::vec2(TEAM_W, TEAM_H);
            team_button(ui, size, (color, &name, palette::TEXT_FAINT), false, &said);
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let title = words(&s.title, typo::text(typo::TEXT), palette::TEXT_SECOND);
            let title = egui::Label::new(title).truncate().sense(egui::Sense::click());
            let title = ui.add(title).on_hover_cursor(egui::CursorIcon::PointingHand);
            if free {
                menu(egui::Popup::context_menu(&title), s, &[]);
            }
            if title.clicked() {
                asked = Some(Asked::Open(s.id.clone()));
            }
            title.on_hover_ui(|ui| {
                ui.set_max_width(420.0);
                ui.add(egui::Label::new(&s.title).wrap());
                let end = s.finished_at().filter(|at| *at > 0).map(|at| {
                    let days = crate::dates::day_of(at, crate::dates::local_offset_ms());
                    let (day, time) = (crate::app::ai_ui::date_label(days), crate::dates::hm(at));
                    crate::trf!("Terminée le {day} à {time}", "Finished on {day} at {time}")
                });
                let about: Vec<String> = [Some(name.clone()), by.clone(), end]
                    .into_iter()
                    .flatten()
                    .collect();
                ui.label(about.join(" · "));
            });
        });
    });
    asked
}

/// The finished request `g`: its arrow and its title, how many sub-tasks it has, its day, and
/// « Rouvrir », which asks for the sub-task to do again.
fn group_row(
    ui: &mut egui::Ui,
    b: &Board,
    g: &crate::project::TaskGroup,
    task: &FinishedTask,
    day: String,
) -> Option<Asked> {
    let key = open_key(b.page_id, &g.id);
    let w = ui.available_width();
    let mut open: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
    let mut asked = None;
    ui.spacing_mut().item_spacing.x = 12.0;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if !b.pr.read_only {
            // Where the « … » of a task is.
            ui.add_space(22.0 + 12.0);
            let again = kit::button(ui, crate::tr!("Rouvrir", "Reopen"), false);
            let said = crate::trf!("Rouvrir : {}", "Reopen: {}", g.title);
            again.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
            asked = menu::show(&again, |m| {
                m.note(crate::tr!("Quelle sous-tâche est à refaire ?", "Which sub-task is to do again?"));
                let mut picked = None;
                for s in b.pr.subtasks(&g.id) {
                    if m.item(menu::Item::new(&s.title).dot(team(b, s).0)) {
                        picked = Some(Asked::ReopenStep(s.id.clone()));
                    }
                }
                picked
            })
            .and_then(|r| r.inner);
        }
        if w >= WHO_FROM {
            column(ui, WHO_W, "");
        }
        column(ui, DAY_W, &day);
        if w >= TEAM_FROM {
            let n = task.steps.len();
            let s = crate::i18n::plural(n);
            // Lined up with the dots of the teams.
            column(ui, TEAM_W - 10.0 - 12.0, &crate::trf!("{n} sous-tâche{s}", "{n} sub-task{s}"));
            ui.add_space(10.0);
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let title = words(&g.title, typo::text(typo::TEXT), palette::TEXT_SECOND);
            task_cards::fold(ui, &mut open, &g.title, egui::Label::new(title));
        });
    });
    ui.data_mut(|d| d.insert_temp(key, open));
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_starts_on_monday_and_is_named_from_today() {
        // 2026-06-15 is a Monday.
        let day = |d: &str| crate::dates::day_index(d).unwrap();
        let mon = day("2026-06-15");
        assert_eq!(monday(mon), mon);
        assert_eq!(monday(day("2026-06-21")), mon);
        assert_eq!(monday(day("2026-06-22")), mon + 7);
        let today = day("2026-06-24");
        let name = |d: &str| week_name(Some(monday(day(d))), today);
        assert_eq!(name("2026-06-22"), "Cette semaine");
        assert_eq!(name("2026-06-21"), "La semaine dernière");
        assert_eq!(name("2026-06-14"), "Semaine du 8 juin 2026");
        // A clock ahead.
        assert_eq!(name("2026-07-01"), "Cette semaine");
        assert_eq!(week_name(None, today), "Date inconnue");
    }

    #[test]
    fn a_day_is_said_from_today_in_the_local_time_zone() {
        const HOUR: u64 = 3_600_000;
        // 2026-06-15 at 22:30 UTC.
        let at = 1_781_562_600_000;
        assert_eq!(day_said(at, at + HOUR, 0), "aujourd'hui");
        assert_eq!(day_said(at, at + 2 * HOUR, 0), "hier");
        // In Paris, both are on the 16th.
        assert_eq!(day_said(at, at + 2 * HOUR, 2 * HOUR as i64), "aujourd'hui");
        assert!(day_said(at, at + 72 * HOUR, 0).starts_with("15/06"));
        assert!(day_said(at, at + 72 * HOUR, 2 * HOUR as i64).starts_with("16/06"));
    }
}
