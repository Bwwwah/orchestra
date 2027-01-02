//! « Par équipe », the second view of the « Tâches » tab: a column per team of the space, then
//! « Sans équipe », each with its open tasks as cards, then those finished today. A card dragged to another column changes
//! team; its « … » does the same without dragging. One an AI is at work on stays where it is,
//! and says why. What waits for the merge is in a « Fusion » card of its own, above.

use super::task_cards::{Board, state, task_row};
use super::team_steps::{Asked, BOX, StepMenu, check_box, more_button};
use super::*;
use crate::app::nav_column::{NavTeam, default_teams};
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::project::Step;

/// A column no narrower than this: the board then scrolls sideways.
const COL_MIN: f32 = 180.0;
const COL_GAP: f32 = 12.0;
const COL_PAD: f32 = 10.0;
/// Between two cards.
const GAP: f32 = 8.0;
/// The lines of a title before it is cut.
const TITLE_ROWS: usize = 4;
/// How close to the board's edge a held card makes it scroll, and by how much a frame.
const SCROLL_EDGE: f32 = 36.0;
const SCROLL_STEP: f32 = 10.0;

/// The card being dragged, taken from the column of this team (None: « Sans équipe »).
type Held = tasks::drag::Held<Option<String>>;

/// A column as drawn.
struct Column {
    team: Option<String>,
    ground: egui::layers::ShapeIdx,
    rect: egui::Rect,
}

/// Where a task is shown.
#[derive(Debug, PartialEq)]
enum Place {
    /// In the column of this team (None: of no team, or of a team gone).
    Column(Option<String>),
    /// In the « Fusion » card: waiting for the merge, or merged without a known team.
    Merge,
}

fn place(s: &Step, teams: &[NavTeam]) -> Place {
    let known = |id: &Option<String>| id.clone().filter(|id| teams.iter().any(|t| t.id == *id));
    if s.team_id.as_deref() != Some(crate::teams::MERGE) {
        return Place::Column(known(&s.team_id));
    }
    match known(&s.finished_by) {
        Some(team) if s.status == StepStatus::Done => Place::Column(Some(team)),
        _ => Place::Merge,
    }
}

/// The team that « `id` dropped in the column of `to` » asks for; None when it was taken there.
fn dropped(id: &str, from: &Option<String>, to: &Option<String>) -> Option<Asked> {
    (from != to).then(|| Asked::Team(id.to_string(), to.clone()))
}

fn words(text: impl Into<String>, font: egui::FontId, ink: egui::Color32) -> RichText {
    RichText::new(text).font(font).color(ink)
}

/// The board of the project of `b`; returns what a click or a drop asked. `menu`: a task's « … ».
pub(super) fn team_board(ui: &mut egui::Ui, b: &Board, menu: &mut StepMenu<'_>) -> Option<Asked> {
    // A space without teams yet: the four of a new one, which can't be given a task.
    let teams: Vec<NavTeam> = if b.teams.is_empty() {
        default_teams()
    } else {
        b.teams.iter().map(NavTeam::of).collect()
    };
    let away = b.pr.put_away_now();
    let here: Vec<&Step> = b.pr.steps.iter().filter(|s| !away.contains(&s.id)).collect();
    let merge = merge_card(ui, b, &here, &teams, menu);
    let n = (teams.len() + 1) as f32;
    let w = ((ui.available_width() - (n - 1.0) * COL_GAP) / n).max(COL_MIN);
    let mut draw = |ui: &mut egui::Ui| columns(ui, w, b, &here, &teams, menu);
    let moved = if w > COL_MIN {
        draw(ui)
    } else {
        egui::ScrollArea::horizontal()
            .id_salt(("team-board", b.page_id))
            .show(ui, draw)
            .inner
    };
    merge.or(moved)
}

/// « Fusion »: what waits for the merge, each with its team and « Relire et fusionner ».
/// Nothing when there is none.
fn merge_card(
    ui: &mut egui::Ui,
    b: &Board,
    steps: &[&Step],
    teams: &[NavTeam],
    menu: &mut StepMenu<'_>,
) -> Option<Asked> {
    let here = |s: &&Step| place(s, teams) == Place::Merge;
    let (done, open): (Vec<&Step>, Vec<&Step>) = steps
        .iter()
        .copied()
        .filter(here)
        .partition(|s| s.status == StepStatus::Done);
    if open.is_empty() && done.is_empty() {
        return None;
    }
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        head(
            ui,
            crate::tr!("Fusion", "Merge"),
            palette::ACCENT,
            open.len(),
        );
        let ids: Vec<String> = open.iter().map(|s| s.id.clone()).collect();
        for s in &open {
            asked = asked
                .take()
                .or(task_row(ui, b, s, &ids, b.all_finished(s), menu, None));
            if let Some(said) = part_of(b, s) {
                ui.horizontal(|ui| {
                    ui.add_space(BOX + 10.0);
                    let said = words(said, typo::text(typo::CAPTION), palette::TEXT_FAINT);
                    ui.add(egui::Label::new(said).truncate());
                });
            }
        }
        if done_link(ui, b.page_id, crate::teams::MERGE, done.len()) {
            for s in &done {
                asked = asked.take().or(task_row(ui, b, s, &[], true, menu, None));
            }
        }
    });
    ui.add_space(COL_GAP);
    asked
}

fn columns(
    ui: &mut egui::Ui,
    w: f32,
    b: &Board,
    steps: &[&Step],
    teams: &[NavTeam],
    menu: &mut StepMenu<'_>,
) -> Option<Asked> {
    let key = egui::Id::unique(("team-card-drag", b.page_id));
    let mut held = Held::load(ui, key, |h| {
        b.pr.steps.iter().any(|s| {
            s.id == h.id
                && s.status != StepStatus::Done
                && place(s, teams) == Place::Column(h.from.clone())
        })
    });
    let mut asked = None;
    let mut cols: Vec<Column> = Vec::new();
    let row = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = COL_GAP;
        for t in teams.iter().map(Some).chain([None]) {
            let team = t.map(|t| t.id.clone());
            let here = Place::Column(team.clone());
            let (done, open): (Vec<&Step>, Vec<&Step>) =
                steps
                    .iter()
                    .copied()
                    .filter(|s| place(s, teams) == here)
                    .partition(|s| s.status == StepStatus::Done);
            let ground = ui.painter().add(egui::Shape::Noop);
            let layout = egui::Layout::top_down(egui::Align::Min);
            let r = ui.allocate_ui_with_layout(egui::vec2(w, 0.0), layout, |ui| {
                egui::Frame::new().inner_margin(COL_PAD).show(ui, |ui| {
                    ui.set_width(w - 2.0 * COL_PAD);
                    ui.spacing_mut().item_spacing.y = GAP;
                    let (name, color) = match t {
                        Some(t) => (t.name.as_str(), t.color),
                        None => (crate::tr!("Sans équipe", "No team"), palette::TEXT_FAINT),
                    };
                    head(ui, name, color, open.len());
                    let ids: Vec<String> = open.iter().map(|s| s.id.clone()).collect();
                    for s in &open {
                        let mine = held.as_ref().is_some_and(|h| h.id == s.id);
                        let (resp, got) = card(ui, b, s, &ids, mine, menu);
                        asked = asked.take().or(got);
                        held = Held::start(ui, &resp, &s.id, team.clone()).or(held.take());
                    }
                    if open.is_empty() {
                        let said = crate::tr!("Aucune tâche ouverte.", "No open task.");
                        let said = words(said, typo::text(13.0), palette::TEXT_FAINT);
                        ui.add(egui::Label::new(said).wrap());
                    }
                    // Ticked until the next day; the sub-tasks finished before, of a request that
                    // goes on, are behind the link.
                    let (today, done): (Vec<&Step>, Vec<&Step>) =
                        done.into_iter().partition(|s| s.finished_today());
                    for s in &today {
                        asked = asked.take().or(card(ui, b, s, &[], false, menu).1);
                    }
                    if done_link(ui, b.page_id, team.as_deref().unwrap_or(""), done.len()) {
                        for s in &done {
                            asked = asked.take().or(card(ui, b, s, &[], false, menu).1);
                        }
                    }
                });
            });
            cols.push(Column {
                team,
                ground,
                rect: r.response.rect,
            });
        }
    });
    // Every column as tall as the tallest: a card is dropped anywhere in it.
    let bottom = row.response.rect.bottom();
    for col in &mut cols {
        col.rect.max.y = bottom;
    }
    let over = held.as_ref().and_then(|h| drag(ui, b, h, &cols));
    for (i, col) in cols.iter().enumerate() {
        let edge = match (over, &held) {
            (Some(o), Some(h)) if o == i && h.from != col.team => (1.5, palette::ACCENT),
            _ => (0.0, egui::Color32::TRANSPARENT),
        };
        let shape = egui::epaint::RectShape::new(
            col.rect,
            kit::CARD_ROUND,
            palette::COLUMN,
            edge,
            egui::StrokeKind::Inside,
        );
        ui.painter().set(col.ground, shape);
    }
    if Held::released(ui)
        && let Some(h) = held.take()
    {
        asked = asked.or(over.and_then(|i| dropped(&h.id, &h.from, &cols[i].team)));
        ui.ctx().request_repaint();
    }
    Held::store(ui, key, held);
    asked
}

/// While `h` is dragged: its card under the pointer, or why it can't change team. Returns the
/// column it would land in.
fn drag(ui: &egui::Ui, b: &Board, h: &Held, cols: &[Column]) -> Option<usize> {
    let pos = ui.ctx().pointer_latest_pos()?;
    let s = b.pr.steps.iter().find(|s| s.id == h.id)?;
    let frame = |edge| {
        egui::Frame::new()
            .fill(palette::CARD_HOVER)
            .stroke(egui::Stroke::new(1.0, edge))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(12, 10))
    };
    // An AI may also have taken it since it was picked up.
    let why = b.team_locked(s);
    let refused = why.is_some();
    let (edge, said, ink) = match why {
        Some(why) => (palette::BLOCKED, why, palette::BLOCKED),
        None => (palette::ACCENT, s.title.clone(), palette::TEXT),
    };
    h.show(ui, frame(edge), |ui| {
        ui.set_width(h.width - 24.0);
        ui.add(egui::Label::new(words(said, typo::text(typo::TEXT), ink)).wrap());
    });
    if refused {
        ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
        return None;
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    // Towards the columns out of sight, on a narrow window.
    let seen = ui.clip_rect();
    if pos.x < seen.left() + SCROLL_EDGE {
        ui.scroll_with_delta(egui::vec2(SCROLL_STEP, 0.0));
    } else if pos.x > seen.right() - SCROLL_EDGE {
        ui.scroll_with_delta(egui::vec2(-SCROLL_STEP, 0.0));
    }
    let around = egui::vec2(COL_GAP / 2.0, 40.0);
    cols.iter()
        .position(|c| c.rect.expand2(around).contains(pos))
}

/// A column's dot, its name and how many open tasks it holds.
fn head(ui: &mut egui::Ui, name: &str, color: egui::Color32, open: usize) {
    let size = egui::vec2(ui.available_width(), 24.0);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let count = words(
                open.to_string(),
                typo::medium(typo::CAPTION),
                palette::TEXT_FAINT,
            );
            let said = match open {
                1 => crate::trf!("{name} : 1 tâche ouverte", "{name}: 1 open task"),
                n => crate::trf!("{name} : {n} tâches ouvertes", "{name}: {n} open tasks"),
            };
            let r = ui.label(count);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (r, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(kit::DOT), egui::Sense::hover());
                ui.painter()
                    .circle_filled(r.center(), kit::DOT / 2.0, color);
                let name = words(name, typo::semibold(typo::TEXT), palette::TEXT);
                ui.add(egui::Label::new(name).truncate());
            });
        },
    );
}

/// « Voir les 8 tâches finies », which unfolds them under the open ones of `column`; whether
/// they are unfolded. Nothing without any.
fn done_link(ui: &mut egui::Ui, page_id: &str, column: &str, n: usize) -> bool {
    if n == 0 {
        return false;
    }
    let key = egui::Id::unique(("team-steps-done", page_id, column));
    let unfolded: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
    let said = match n {
        1 if unfolded => crate::tr!("Masquer la tâche finie", "Hide the finished task").to_string(),
        1 => crate::tr!("Voir la tâche finie", "Show the finished task").to_string(),
        _ if unfolded => crate::tr!("Masquer les tâches finies", "Hide finished tasks").to_string(),
        _ => crate::trf!("Voir les {n} tâches finies", "Show the {n} finished tasks"),
    };
    let link = words(said, typo::medium(typo::CAPTION), palette::ACCENT_LIGHT);
    let r = ui.add(egui::Label::new(link).wrap().sense(egui::Sense::click()));
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        ui.data_mut(|d| d.insert_temp(key, !unfolded));
    }
    unfolded
}

/// A task's card: its box, its title, the task it comes from, where it stands and its « … »
/// (also a right click). The whole of it is dragged, and a click opens its details. `ids`: the
/// open tasks of its column. `held`: it is the one being dragged.
fn card(
    ui: &mut egui::Ui,
    b: &Board,
    s: &Step,
    ids: &[String],
    held: bool,
    menu: &mut StepMenu<'_>,
) -> (egui::Response, Option<Asked>) {
    let ro = b.pr.read_only;
    let done = s.status == StepStatus::Done;
    let drags = !ro && !done && !b.teams.is_empty();
    let sense = if drags {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::click()
    };
    let mut asked = None;
    let mut cut = false;
    let builder = egui::UiBuilder::new()
        .id_salt(("team-card", &s.id))
        .sense(sense);
    let drawn = ui.scope_builder(builder, |ui| {
        if held {
            ui.multiply_opacity(0.35);
        }
        let resp = ui.response();
        let hot = resp.contains_pointer() && !held;
        let mut frame = egui::Frame::new()
            .fill(if hot {
                palette::CARD_HOVER
            } else {
                palette::CARD
            })
            .stroke(egui::Stroke::new(1.0, palette::BORDER))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::same(10));
        if resp.has_focus() {
            frame.stroke.color = palette::ACCENT;
        }
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            ui.horizontal_top(|ui| {
                if check_box(ui, done, !ro, &s.title).clicked() {
                    asked = Some(Asked::Tick(s.id.clone()));
                }
                // Room for the « … », as wide as `more_button` draws it.
                let room = ui.available_width() - if ro { 0.0 } else { 22.0 + 8.0 };
                ui.vertical(|ui| {
                    ui.set_width(room);
                    let ink = if done {
                        palette::TEXT_FAINT
                    } else {
                        palette::TEXT
                    };
                    cut = lines(ui, &s.title, typo::text(typo::TEXT), ink, TITLE_ROWS);
                });
                if !ro {
                    let more = more_button(ui, hot, &s.title);
                    menu(egui::Popup::menu(&more), s, ids);
                }
            });
            card_state(ui, b, s);
        });
    });
    let resp = drawn.response;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &s.title));
    if resp.clicked() {
        asked = asked.or(Some(Asked::Open(s.id.clone())));
    }
    if !ro {
        menu(egui::Popup::context_menu(&resp), s, ids);
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = match b.team_locked(s) {
        Some(why) if drags && !held => resp.on_hover_text(why),
        _ if cut && !held => resp.on_hover_text(&s.title),
        _ => resp,
    };
    (resp, asked)
}

/// The task that `s` is a sub-task of; None for an ordinary one.
fn part_of(b: &Board, s: &Step) -> Option<String> {
    let g = b.pr.group_of(s)?;
    Some(crate::trf!("Partie de « {} »", "Part of « {} »", g.title))
}

/// `text` on `rows` lines at most; true when it is cut. No click of its own: the card takes
/// them all.
fn lines(
    ui: &mut egui::Ui,
    text: &str,
    font: egui::FontId,
    ink: egui::Color32,
    rows: usize,
) -> bool {
    let mut job = egui::text::LayoutJob::simple(text.into(), font, ink, ui.available_width());
    job.wrap.max_rows = rows;
    let g = ui.painter().layout_job(job);
    let cut = g.elided;
    ui.add(egui::Label::new(g).selectable(false));
    cut
}

/// Under the title of `s`: the task it is a part of, then where it stands, or why it was sent
/// back or is blocked (all of it on hover).
fn card_state(ui: &mut egui::Ui, b: &Board, s: &Step) {
    let small = typo::text(typo::CAPTION);
    if let Some(said) = part_of(b, s) {
        lines(ui, &said, small.clone(), palette::TEXT_FAINT, 2);
    }
    let (ink, mut said) = state(b, s);
    if s.status == StepStatus::Todo {
        if let Some(back) = &s.sent_back {
            said = crate::trf!("Renvoyée : {}", "Sent back: {}", back.reason);
        } else if !s.blocked.is_empty() {
            said = crate::trf!("Bloquée : {}", "Blocked: {}", s.blocked);
        }
    }
    let r = ui.scope(|ui| lines(ui, &said, small, ink, 2));
    if r.inner {
        r.response.on_hover_text(said);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Tested {
        pr: Project,
        teams: Vec<crate::model::Team>,
        sessions: Vec<StepSession>,
        asked: Option<Asked>,
    }

    /// « Coder » (Development), « Essayer » (Tests, after « Coder »), both of « Export », and
    /// « Relire » of no team.
    fn project() -> Project {
        let mut pr = Project::default();
        let g = pr.add_group("Export", None);
        let code = pr.add_step("Coder", "moi");
        let tests = pr.add_step("Essayer", "moi");
        pr.add_step("Relire", "moi");
        pr.set_step_team(&code, Some("dev"));
        pr.set_step_team(&tests, Some("tests"));
        assert!(pr.set_step_group(&code, Some(&g), &[]));
        assert!(pr.set_step_group(&tests, Some(&g), std::slice::from_ref(&code)));
        pr
    }

    fn sized(pr: Project, w: f32) -> Harness<'static, Tested> {
        let state = Tested {
            pr,
            teams: crate::teams::defaults(),
            sessions: vec![],
            asked: None,
        };
        let mut h = Harness::builder().with_size([w, 700.0]).build_ui_state(
            |ui, s: &mut Tested| {
                if !crate::app::fonts_ready(ui) {
                    return;
                }
                let board = Board {
                    page_id: "p",
                    pr: &s.pr,
                    teams: &s.teams,
                    sessions: &s.sessions,
                    me: "",
                    versions: true,
                    debates: &[],
                    busy: vec![],
                    selectable: vec![],
                };
                let got = team_board(ui, &board, &mut |_, _, _| {});
                if got.is_some() {
                    s.asked = got;
                }
            },
            state,
        );
        h.run_steps(4);
        h
    }

    fn harness(pr: Project) -> Harness<'static, Tested> {
        sized(pr, 1200.0)
    }

    fn id(h: &Harness<'static, Tested>, title: &str) -> String {
        h.state()
            .pr
            .steps
            .iter()
            .find(|s| s.title == title)
            .unwrap()
            .id
            .clone()
    }

    fn card_at(h: &Harness<'static, Tested>, title: &str) -> egui::Pos2 {
        // Its lower right corner, away from the box, the title and the « … ».
        h.get_by_role_and_label(egui::Role::Button, title)
            .rect()
            .right_bottom()
            - egui::vec2(16.0, 6.0)
    }

    fn column_at(h: &Harness<'static, Tested>, count: &str) -> egui::Pos2 {
        h.get_by_label(count).rect().center() + egui::vec2(-20.0, 30.0)
    }

    fn pointer(h: &mut Harness<'static, Tested>, at: egui::Pos2, pressed: Option<bool>) {
        h.event(egui::Event::PointerMoved(at));
        if let Some(pressed) = pressed {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        h.run_steps(2);
    }

    /// Takes the card `title` to `to`, without letting it go.
    fn hold(h: &mut Harness<'static, Tested>, title: &str, to: egui::Pos2) {
        let from = card_at(h, title);
        pointer(h, from, None);
        pointer(h, from, Some(true));
        pointer(h, from + (to - from) * 0.5, None);
        pointer(h, to, None);
    }

    #[test]
    fn a_column_per_team_counts_its_open_tasks() {
        let mut pr = project();
        let done = pr.add_step("Livrer", "moi");
        pr.set_step_team(&done, Some("dev"));
        pr.set_step_status(&done, StepStatus::Done);
        let gone = pr.add_step("Trier", "moi");
        pr.set_step_team(&gone, Some("disparue"));
        let mut h = harness(pr);
        let xs: Vec<f32> = [
            "Design : 0 tâches ouvertes",
            "Développement : 1 tâche ouverte",
            "Tests : 1 tâche ouverte",
            "Sécurité : 0 tâches ouvertes",
            "Sans équipe : 2 tâches ouvertes",
        ]
        .iter()
        .map(|l| h.get_by_label(l).rect().left())
        .collect();
        assert!(xs.is_sorted_by(|a, b| a < b), "{xs:?}");
        // A sub-task says which task it comes from, and what it waits for.
        assert_eq!(h.query_all_by_label("Partie de « Export »").count(), 2);
        h.get_by_label("attend Développement");
        // Nothing waits for the merge; the one finished today stays ticked, under the open ones.
        assert!(h.query_by_label_contains("Fusion").is_none());
        h.get_by_role_and_label(egui::Role::Button, "Livrer");
        // The day after, it is only in « Terminées ».
        for s in h.state_mut().pr.steps.iter_mut().filter(|s| s.done_at > 0) {
            s.done_at -= 2 * 86_400_000;
        }
        h.run_steps(4);
        assert!(h.query_by_role_and_label(egui::Role::Button, "Livrer").is_none());
        assert!(h.query_by_label_contains("finie").is_none());
    }

    #[test]
    fn a_card_sent_back_says_why_once() {
        let mut pr = project();
        let relire = pr.steps[2].id.clone();
        pr.set_step_sent_back(
            &relire,
            Some(crate::project::SentBack {
                reason: "Bouton mort".into(),
                ..Default::default()
            }),
        );
        let h = harness(pr);
        h.get_by_label("Renvoyée : Bouton mort");
        assert!(h.query_by_label("renvoyée").is_none());
    }

    #[test]
    fn a_card_is_ticked_and_opened() {
        let mut h = harness(project());
        let relire = id(&h, "Relire");
        h.get_by_role_and_label(egui::Role::CheckBox, "Relire")
            .click();
        h.run_steps(24);
        assert_eq!(h.state().asked, Some(Asked::Tick(relire.clone())));
        h.get_by_role_and_label(egui::Role::Button, "Relire")
            .click();
        h.run_steps(24);
        assert_eq!(h.state().asked, Some(Asked::Open(relire)));
    }

    #[test]
    fn a_card_dropped_in_another_column_changes_team() {
        let mut h = harness(project());
        let coder = id(&h, "Coder");
        let to = column_at(&h, "Sécurité : 0 tâches ouvertes");
        hold(&mut h, "Coder", to);
        assert_eq!(h.state().asked, None, "not before it is let go");
        pointer(&mut h, to, Some(false));
        assert_eq!(
            h.state().asked,
            Some(Asked::Team(coder.clone(), Some("security".into())))
        );
        // Out of every team.
        h.state_mut().asked = None;
        let to = column_at(&h, "Sans équipe : 1 tâche ouverte");
        hold(&mut h, "Coder", to);
        pointer(&mut h, to, Some(false));
        assert_eq!(h.state().asked, Some(Asked::Team(coder, None)));
    }

    #[test]
    fn a_card_dropped_in_its_column_or_let_go_with_escape_changes_nothing() {
        let mut h = harness(project());
        let to = column_at(&h, "Développement : 1 tâche ouverte");
        hold(&mut h, "Coder", to);
        pointer(&mut h, to, Some(false));
        assert_eq!(h.state().asked, None);
        let to = column_at(&h, "Tests : 1 tâche ouverte");
        hold(&mut h, "Coder", to);
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        pointer(&mut h, to, Some(false));
        assert_eq!(h.state().asked, None);
    }

    #[test]
    fn a_card_an_ai_is_at_work_on_stays_and_says_why() {
        let why = "Codex s'occupe de cette tâche : elle changera d'équipe quand l'IA aura fini.";
        // Its session here, or its reservation from another computer.
        for here in [true, false] {
            let mut h = harness(project());
            let coder = id(&h, "Coder");
            if here {
                h.state_mut().sessions = vec![StepSession {
                    step: coder,
                    ai: "Codex".into(),
                    ..Default::default()
                }];
            } else {
                assert!(h.state_mut().pr.start_step(&coder, "ailleurs#codex"));
            }
            h.run_steps(2);
            let to = column_at(&h, "Tests : 1 tâche ouverte");
            hold(&mut h, "Coder", to);
            h.get_by_label(why);
            pointer(&mut h, to, Some(false));
            assert_eq!(h.state().asked, None);
        }
    }

    #[test]
    fn what_waits_for_the_merge_is_apart_and_stays() {
        let mut pr = project();
        for title in ["Coder", "Essayer"] {
            let id = pr
                .steps
                .iter()
                .find(|s| s.title == title)
                .unwrap()
                .id
                .clone();
            crate::teams::finish(&mut pr, &id);
        }
        let mut h = harness(pr);
        h.get_by_label("Fusion : 1 tâche ouverte");
        h.get_by_label("Tests : 0 tâches ouvertes");
        h.get_by_label("Relire et fusionner");
        // A line, not a card: dragging it does nothing.
        assert!(
            h.query_by_role_and_label(egui::Role::Button, "Essayer")
                .is_none()
        );
        let from = h
            .get_by_role_and_label(egui::Role::Label, "Essayer")
            .rect()
            .center();
        let to = column_at(&h, "Design : 0 tâches ouvertes");
        pointer(&mut h, from, Some(true));
        pointer(&mut h, to, None);
        pointer(&mut h, to, Some(false));
        assert_eq!(h.state().asked, None);
        // Merged, it goes back to the column of the team that finished it.
        let essayer = id(&h, "Essayer");
        crate::teams::finish(&mut h.state_mut().pr, &essayer);
        h.run_steps(4);
        assert!(h.query_by_label_contains("Fusion").is_none());
        for title in ["Coder", "Essayer"] {
            h.get_by_role_and_label(egui::Role::Button, title);
        }
    }

    #[test]
    fn a_read_only_project_changes_nothing() {
        let mut pr = project();
        pr.read_only = true;
        let mut h = harness(pr);
        h.get_by_role_and_label(egui::Role::CheckBox, "Relire")
            .click();
        h.run_steps(24);
        let to = column_at(&h, "Tests : 1 tâche ouverte");
        hold(&mut h, "Coder", to);
        pointer(&mut h, to, Some(false));
        assert!(!matches!(
            h.state().asked,
            Some(Asked::Tick(_) | Asked::Team(..))
        ));
    }

    #[test]
    fn a_narrow_board_keeps_every_column() {
        let h = sized(project(), 500.0);
        h.get_by_label("Design : 0 tâches ouvertes");
        let last = h.get_by_label("Sans équipe : 1 tâche ouverte").rect();
        assert!(last.left() > 500.0, "scrolled to: {last:?}");
    }
}
