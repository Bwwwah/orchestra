//! The « Tâches » tab of a project's page. « Par tâche » shows a card per task with its
//! sub-tasks (task_cards.rs). « Par équipe », a card per team, a line of the team's colour along
//! its top, « 4 sur 7 » and its steps as boxes to tick (those finished in grey); the steps
//! waiting for the merge in a « Fusion » card, those of no team in a « Sans équipe » card.
//! « Liste détaillée » shows the full Tasks card (filters, details, several ticked at once,
//! kanban), and so does a click on a step's title, with its details.

use super::*;
use crate::app::nav_column::{NavTeam, default_teams};
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::project::Step;

/// From this width the cards go two by two.
const SIDE_BY_SIDE: f32 = 640.0;
/// Between two cards.
const GAP: f32 = 16.0;
/// A card shows this many finished steps at most before they fold under a link.
const DONE_SHOWN: usize = 5;
/// The team's line along the top of its card.
const EDGE: f32 = 3.0;
/// A step's box.
const BOX: f32 = 16.0;

/// How the tab shows the steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    /// A card per task, with its sub-tasks.
    #[default]
    Tasks,
    /// A card per team.
    Teams,
    /// The full Tasks card, with all its tools.
    List,
}

fn mode_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("team-steps-mode", page_id))
}

/// Shows project `page_id`'s steps as `mode` next time its tab is drawn.
pub(super) fn set_mode(ctx: &egui::Context, page_id: &str, mode: Mode) {
    ctx.data_mut(|d| d.insert_temp(mode_id(page_id), mode));
}

/// The steps of one team, or of none.
#[derive(Debug)]
pub(super) struct Group<'a> {
    /// The team's id; None: « Sans équipe ».
    id: Option<String>,
    pub name: String,
    pub color: egui::Color32,
    /// Open first, then finished, each in the project's order.
    pub steps: Vec<&'a Step>,
}

impl Group<'_> {
    fn done(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| s.status == StepStatus::Done)
            .count()
    }
}

/// The cards: one per team that has steps, in the teams' order, then « Sans équipe » for
/// the steps of no team (or of a team gone). `team_of` gives a step's team id.
pub(super) fn groups<'a>(
    steps: &'a [Step],
    teams: &[NavTeam],
    team_of: impl Fn(&Step) -> Option<&str>,
) -> Vec<Group<'a>> {
    let ordered = |of: &dyn Fn(&Step) -> bool| -> Vec<&'a Step> {
        let open = steps
            .iter()
            .filter(|s| of(s) && s.status != StepStatus::Done);
        let done = steps
            .iter()
            .filter(|s| of(s) && s.status == StepStatus::Done);
        open.chain(done).collect()
    };
    let mut out: Vec<Group<'a>> = teams
        .iter()
        .map(|t| Group {
            id: Some(t.id.clone()),
            name: t.name.clone(),
            color: t.color,
            steps: ordered(&|s| team_of(s) == Some(t.id.as_str())),
        })
        .collect();
    let known = |s: &Step| team_of(s).is_some_and(|id| teams.iter().any(|t| t.id == id));
    out.push(Group {
        id: None,
        name: crate::tr!("Sans équipe", "No team").into(),
        color: palette::TEXT_FAINT,
        steps: ordered(&|s| !known(s)),
    });
    out.retain(|g| !g.steps.is_empty());
    out
}

/// The tab's counter: finished steps over all of them, « 4/7 ».
pub(super) fn count(steps: &[Step]) -> String {
    let done = steps
        .iter()
        .filter(|s| s.status == StepStatus::Done)
        .count();
    format!("{done}/{}", steps.len())
}

/// What a click in the cards asks.
#[derive(Debug, PartialEq)]
pub(super) enum Asked {
    /// The step's box: finished, or open again.
    Tick(String),
    /// The step's title: its details, in the list.
    Open(String),
    /// Another team for the step, or none.
    Team(String, Option<String>),
    /// The project's changes, in its « Versions » tab.
    Changes,
}

/// Draws a step's menu in a popup: the step, and its open neighbours in its card.
pub(super) type StepMenu<'a> = dyn FnMut(egui::Popup<'_>, &Step, &[String]) + 'a;

/// The tab of the project of `cx`.
pub(super) fn steps_tab(ui: &mut egui::Ui, cx: &mut Cx) {
    let page_id = cx.page_id;
    let mode: Mode = ui
        .ctx()
        .data(|d| d.get_temp(mode_id(page_id)))
        .unwrap_or_default();
    let ro = cx.pr.read_only;
    // The field of a new step, open with « + Ajouter une tâche » or from elsewhere
    // (`open_new_step`), brought into view then. The list has its own.
    if mode != Mode::List
        && ui
            .ctx()
            .data_mut(|d| d.remove_temp::<bool>(steps_scroll_key(page_id)))
            .is_some()
    {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    }
    views(ui, page_id, mode, ro);
    ui.add_space(GAP);
    if mode == Mode::List {
        steps_section(ui, cx);
        return;
    }
    if !ro {
        tasks::add_row(ui, page_id, cx.pr, cx.new_step, StepStatus::Todo, cx.t);
    }
    let mut picked = tasks::Picked::default();
    let asked = {
        let cx = &*cx;
        let mut menu = |popup: egui::Popup<'_>, s: &Step, ids: &[String]| {
            tasks::step_menu(popup, cx, s, ids, &mut picked);
        };
        if mode == Mode::Tasks {
            let board = task_cards::Board {
                page_id,
                pr: cx.pr,
                teams: &cx.teams,
                sessions: &cx.step_sessions,
                me: &cx.team.me,
                versions: project_tabs(false, &cx.pr.modules()).contains(&ProjectTab::Versions),
            };
            task_cards::task_cards(ui, &board, &mut menu)
        } else {
            let teams = cards(&cx.teams);
            let merges = cx.pr.role_of(&cx.team.me).may_merge();
            team_cards(ui, page_id, &cx.pr.steps, &teams, |s| s.team_id.as_deref(), ro, merges, &mut menu)
        }
    };
    let asked = asked.or(picked.open.take().map(Asked::Open));
    tasks::apply_picked(cx, picked);
    moved_message(ui, page_id, cx.pr);
    match asked {
        Some(Asked::Tick(id)) => {
            let done = cx
                .pr
                .steps
                .iter()
                .any(|s| s.id == id && s.status == StepStatus::Done);
            let to = if done {
                StepStatus::Todo
            } else {
                StepStatus::Done
            };
            tasks::set_status(cx.pr, &id, to, &cx.team.me);
        }
        Some(Asked::Open(id)) => {
            select_task(ui.ctx(), page_id, &id);
            set_mode(ui.ctx(), page_id, Mode::List);
        }
        Some(Asked::Team(id, team)) => change_team(ui, page_id, cx.pr, &cx.teams, &id, team),
        Some(Asked::Changes) => {
            let key = egui::Id::unique(("project-tab", page_id));
            ui.data_mut(|d| d.insert_temp(key, ProjectTab::Versions));
            ui.ctx().request_repaint();
        }
        None => {}
    }
}

/// The two views, and at the right the full list and « + Ajouter une tâche », which the list
/// has too.
fn views(ui: &mut egui::Ui, page_id: &str, mode: Mode, ro: bool) {
    // As high as its buttons from the start: the views, lower, are centred on them.
    let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut shown = mode;
        let choices = [
            (Mode::Tasks, crate::tr!("Par tâche", "By task")),
            (Mode::Teams, crate::tr!("Par équipe", "By team")),
        ];
        // From the list, neither is chosen: a click on one goes back to it.
        if kit::segmented(ui, &mut shown, &choices).changed() {
            set_mode(ui.ctx(), page_id, shown);
        }
        if mode == Mode::List {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !ro && kit::button(ui, crate::tr!("+ Ajouter une tâche", "+ Add a task"), false).clicked() {
                open_new_step(ui.ctx(), page_id);
            }
            let list = kit::button(ui, crate::tr!("Liste détaillée", "Detailed list"), false);
            let help = crate::tr!(
                "Filtrer, cocher plusieurs tâches à la fois, changer l'ordre",
                "Filter, tick several tasks at once, change the order"
            );
            if list.on_hover_text(help).clicked() {
                set_mode(ui.ctx(), page_id, Mode::List);
            }
        });
    });
}

/// How long « … passe à l'équipe Tests » stays, with its « Annuler ».
const MOVED_SECS: f64 = 10.0;

/// The last step given to another team, to be undone.
#[derive(Clone)]
struct Moved {
    step: String,
    from: Option<String>,
    to: Option<String>,
    said: String,
    until: f64,
}

fn moved_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("task-moved", page_id))
}

/// Gives step `id` to `team`, and says so with « Annuler ».
fn change_team(
    ui: &egui::Ui,
    page_id: &str,
    pr: &mut Project,
    teams: &[crate::model::Team],
    id: &str,
    team: Option<String>,
) {
    let Some(s) = pr.steps.iter().find(|s| s.id == id) else {
        return;
    };
    let said = match teams.iter().find(|t| team.as_deref() == Some(t.id.as_str())) {
        Some(t) => crate::trf!("« {} » passe à l'équipe {}.", "« {} » goes to the {} team.", s.title, t.name),
        None => crate::trf!("« {} » n'a plus d'équipe.", "« {} » no longer has a team.", s.title),
    };
    let moved = Moved {
        step: id.to_string(),
        from: s.team_id.clone(),
        to: team.clone(),
        said,
        until: ui.input(|i| i.time) + MOVED_SECS,
    };
    pr.set_step_team(id, team.as_deref());
    ui.data_mut(|d| d.insert_temp(moved_key(page_id), moved));
}

/// What `change_team` did, over the bottom of the page wherever it is scrolled, until its time
/// is up or the step changes team again.
fn moved_message(ui: &egui::Ui, page_id: &str, pr: &mut Project) {
    let key = moved_key(page_id);
    let Some(m) = ui.data(|d| d.get_temp::<Moved>(key)) else {
        return;
    };
    let left = m.until - ui.input(|i| i.time);
    let same = pr.steps.iter().any(|s| s.id == m.step && s.team_id == m.to);
    if left <= 0.0 || !same {
        ui.data_mut(|d| d.remove::<Moved>(key));
        return;
    }
    let seen = ui.clip_rect();
    let undo = egui::Area::new(key.with("message"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(seen.center_bottom() - egui::vec2(0.0, 20.0))
        .show(ui.ctx(), |ui| {
            ui.set_width((seen.width() - 40.0).clamp(200.0, 520.0));
            kit::done_message(ui, &m.said)
        })
        .inner;
    if undo {
        pr.set_step_team(&m.step, m.from.as_deref());
        ui.data_mut(|d| d.remove::<Moved>(key));
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(left));
}

/// The cards the tab can show: the space's `teams` (the four of a new space while it has
/// none), then « Fusion » for the steps waiting for the merge.
pub(super) fn cards(teams: &[crate::model::Team]) -> Vec<NavTeam> {
    let mut out: Vec<NavTeam> = if teams.is_empty() {
        default_teams()
    } else {
        teams.iter().map(NavTeam::of).collect()
    };
    out.push(NavTeam {
        id: crate::teams::MERGE.into(),
        name: crate::tr!("Fusion", "Merge").into(),
        color: palette::ACCENT,
        who: Vec::new(),
    });
    out
}

/// The cards of `steps`, two by two on a wide page; returns what a click asked. `ro`: the
/// project is read-only. `merges`: the person may finish the steps of the « Fusion » card,
/// whose boxes are locked otherwise. `menu`: the menu of a step, on every card of a project
/// that isn't read-only.
#[allow(clippy::too_many_arguments)]
fn team_cards(
    ui: &mut egui::Ui,
    page_id: &str,
    steps: &[Step],
    teams: &[NavTeam],
    team_of: impl Fn(&Step) -> Option<&str>,
    ro: bool,
    merges: bool,
    menu: &mut StepMenu<'_>,
) -> Option<Asked> {
    let locked = |g: &Group| !merges && g.id.as_deref() == Some(crate::teams::MERGE);
    let groups = groups(steps, teams, team_of);
    let mut asked = None;
    if groups.is_empty() {
        kit::card(ui, |ui| {
            ui.label(
                egui::RichText::new(crate::tr!("Aucune tâche pour l'instant.", "No tasks yet."))
                    .font(typo::text(typo::TEXT))
                    .color(palette::TEXT_FAINT),
            );
        });
    }
    let w = ui.available_width();
    if w >= SIDE_BY_SIDE && groups.len() > 1 {
        let cw = (w - GAP) / 2.0;
        for pair in groups.chunks(2) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for g in pair {
                    ui.vertical(|ui| {
                        ui.set_width(cw);
                        let card = team_card(ui, page_id, g, ro || locked(g), (!ro).then_some(&mut *menu));
                        asked = asked.take().or(card);
                    });
                }
            });
            ui.add_space(GAP);
        }
    } else {
        for g in &groups {
            let card = team_card(ui, page_id, g, ro || locked(g), (!ro).then_some(&mut *menu));
            asked = asked.take().or(card);
            ui.add_space(GAP);
        }
    }
    asked
}

/// One team's card; `ro`: its boxes are locked. `menu`: its steps have one.
fn team_card(
    ui: &mut egui::Ui,
    page_id: &str,
    g: &Group,
    ro: bool,
    mut menu: Option<&mut StepMenu<'_>>,
) -> Option<Asked> {
    let open: Vec<String> = g
        .steps
        .iter()
        .filter(|s| s.status != StepStatus::Done)
        .map(|s| s.id.clone())
        .collect();
    let fold_key = egui::Id::unique(("team-steps-done", page_id, g.id.as_deref().unwrap_or("")));
    let mut unfolded: bool = ui.ctx().data(|d| d.get_temp(fold_key)).unwrap_or(false);
    let mut asked = None;
    let r = kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&g.name)
                    .font(typo::semibold(typo::CARD_TITLE))
                    .color(palette::TEXT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(crate::trf!(
                        "{} sur {}",
                        "{} of {}",
                        g.done(),
                        g.steps.len()
                    ))
                    .font(typo::medium(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
                );
            });
        });
        ui.add_space(2.0);
        let done = g.done();
        let folded = done > DONE_SHOWN && !unfolded;
        for s in &g.steps {
            if folded && s.status == StepStatus::Done {
                break;
            }
            if let Some(a) = step_row(ui, s, ro, &open, menu.as_deref_mut()) {
                asked = Some(a);
            }
        }
        if done > DONE_SHOWN {
            let link = if unfolded {
                crate::tr!("Masquer les tâches finies", "Hide finished tasks").to_string()
            } else {
                crate::trf!(
                    "Voir les {} tâches finies",
                    "Show the {} finished tasks",
                    done
                )
            };
            let r = ui
                .add(
                    egui::Label::new(
                        egui::RichText::new(link)
                            .font(typo::medium(typo::CAPTION))
                            .color(palette::ACCENT_LIGHT),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.clicked() {
                unfolded = !unfolded;
            }
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(fold_key, unfolded));
    // The team's colour along the top, following the card's corners.
    let rect = r.response.rect;
    let band = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + EDGE));
    ui.painter()
        .with_clip_rect(band)
        .rect_filled(rect, kit::CARD_ROUND, g.color);
    asked
}

/// A step: its box, a violet dot when it is in progress, its title on one line (all of it
/// on hover). Finished, it is grey and its box ticked. Its `menu` opens from the « … » at the
/// row's end, seen under the pointer, or with a right click on the title; `ids`: its card's
/// open steps.
fn step_row(
    ui: &mut egui::Ui,
    s: &Step,
    ro: bool,
    ids: &[String],
    menu: Option<&mut StepMenu<'_>>,
) -> Option<Asked> {
    let done = s.status == StepStatus::Done;
    let mut asked = None;
    let top = ui.cursor().min;
    let line = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    let hot = ui.rect_contains_pointer(egui::Rect::from_min_size(top, line));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if check_box(ui, done, !ro, &s.title).clicked() {
            asked = Some(Asked::Tick(s.id.clone()));
        }
        if s.status == StepStatus::Doing {
            kit::status_dot(ui, palette::ACCENT, crate::tr!("En cours", "In progress"));
        }
        let ink = if done {
            palette::TEXT_FAINT
        } else {
            palette::TEXT
        };
        let words = egui::Label::new(
            egui::RichText::new(&s.title)
                .font(typo::text(typo::TEXT))
                .color(ink),
        )
        .truncate()
        .sense(egui::Sense::click());
        let title = match menu {
            None => ui.add(words),
            Some(menu) => {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more = more_button(ui, hot, &s.title);
                    menu(egui::Popup::menu(&more), s, ids);
                    let left = egui::Layout::left_to_right(egui::Align::Center);
                    let title = ui.with_layout(left, |ui| ui.add(words)).inner;
                    menu(egui::Popup::context_menu(&title), s, ids);
                    title
                })
                .inner
            }
        };
        if title.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            asked = Some(Asked::Open(s.id.clone()));
        }
    });
    sent_back_line(ui, s);
    asked
}

/// Under the title of `s`, sent back by Security or Tests (`teams::send_back`) and not finished
/// since: why, in red on one line (all of it on hover).
pub(super) fn sent_back_line(ui: &mut egui::Ui, s: &Step) {
    if let Some(b) = s.sent_back.as_ref().filter(|_| s.status != StepStatus::Done) {
        ui.horizontal(|ui| {
            // Lined up with the title, after the box.
            ui.add_space(BOX + 10.0);
            let says = crate::trf!("Renvoyée : {}", "Sent back: {}", b.reason);
            let words = egui::RichText::new(says)
                .font(typo::text(12.5))
                .color(palette::SENT_BACK);
            ui.add(egui::Label::new(words).truncate());
        });
    }
}

/// The « … » of the step `title`, seen when the pointer is on its row (`hot`), with the
/// keyboard, or while its menu is open.
pub(super) fn more_button(ui: &mut egui::Ui, hot: bool, title: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::Vec2::splat(22.0), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let p = ui.painter();
    if resp.hovered() || open {
        p.rect_filled(r, 6.0, palette::RAISED);
    }
    if resp.has_focus() {
        let ring = egui::Stroke::new(1.5, palette::ACCENT);
        p.rect_stroke(r, 6.0, ring, egui::StrokeKind::Inside);
    }
    if hot || open || resp.has_focus() {
        icons::paint(p, r.shrink(4.0), icons::Icon::More, palette::TEXT_SECOND);
    }
    let said = crate::trf!("Actions : {title}", "Actions: {title}");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A box to tick, `BOX` wide: ticked, grey with a check; open, a grey outline, lighter
/// under the pointer. `name` says what it ticks, to screen readers.
pub(in crate::app) fn check_box(
    ui: &mut egui::Ui,
    on: bool,
    enabled: bool,
    name: &str,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(BOX), sense);
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 4.0, palette::RAISED);
        let c = rect.center();
        let stroke = egui::Stroke::new(1.6, palette::TEXT_SECOND);
        p.line_segment(
            [c + egui::vec2(-4.0, 0.0), c + egui::vec2(-1.0, 3.0)],
            stroke,
        );
        p.line_segment(
            [c + egui::vec2(-1.0, 3.0), c + egui::vec2(4.5, -3.0)],
            stroke,
        );
    } else {
        let ink = if enabled && resp.hovered() {
            palette::TEXT
        } else {
            palette::TEXT_FAINT
        };
        p.rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(1.5, ink),
            egui::StrokeKind::Inside,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, on, name));
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn step(id: &str, status: StepStatus) -> Step {
        let mut pr = Project::default();
        let got = pr.add_step(&format!("Tâche {id}"), crate::project::SOURCE_PERSON);
        pr.set_step_status(&got, status);
        let mut s = pr.steps.remove(0);
        s.id = id.into();
        s
    }

    #[test]
    fn steps_go_in_their_teams_card_and_the_others_without_a_team() {
        let steps = vec![
            step("a", StepStatus::Done),
            step("b", StepStatus::Todo),
            step("c", StepStatus::Doing),
            step("d", StepStatus::Todo),
            step("e", StepStatus::Todo),
        ];
        let teams = default_teams();
        // « e » names a team that is gone.
        fn team_of(s: &Step) -> Option<&str> {
            match s.id.as_str() {
                "a" | "b" => Some("dev"),
                "c" => Some("security"),
                "e" => Some("gone"),
                _ => None,
            }
        }
        let g = groups(&steps, &teams, team_of);
        let names: Vec<(&str, Vec<&str>)> = g
            .iter()
            .map(|g| {
                (
                    g.name.as_str(),
                    g.steps.iter().map(|s| s.id.as_str()).collect(),
                )
            })
            .collect();
        // The empty teams have no card; the open steps come before the finished ones.
        assert_eq!(
            names,
            [
                ("Développement", vec!["b", "a"]),
                ("Sécurité", vec!["c"]),
                ("Sans équipe", vec!["d", "e"]),
            ]
        );
        assert_eq!(g[0].done(), 1);
        assert_eq!(g[2].id, None);
        assert_eq!(count(&steps), "1/5");
        assert!(groups(&[], &teams, |_| None).is_empty());
    }

    #[test]
    fn the_space_s_teams_have_their_cards_and_the_merge_its_own() {
        let mut steps = vec![
            step("a", StepStatus::Todo),
            step("b", StepStatus::Todo),
            step("c", StepStatus::Todo),
        ];
        steps[0].team_id = Some("dev".into());
        steps[1].team_id = Some(crate::teams::MERGE.into());
        let mut teams = crate::teams::defaults();
        teams[1].name = "Code".into();
        let g = groups(&steps, &cards(&teams), |s| s.team_id.as_deref());
        let names: Vec<(&str, Vec<&str>)> = g
            .iter()
            .map(|g| (g.name.as_str(), g.steps.iter().map(|s| s.id.as_str()).collect()))
            .collect();
        assert_eq!(
            names,
            [("Code", vec!["a"]), ("Fusion", vec!["b"]), ("Sans équipe", vec!["c"])]
        );
        // A space without teams: the four of a new space.
        assert_eq!(cards(&[]).len(), 5);
    }

    fn harness(steps: Vec<Step>, ro: bool) -> Harness<'static, Option<Asked>> {
        Harness::builder().with_size([800.0, 900.0]).build_ui_state(
            move |ui, asked: &mut Option<Asked>| {
                crate::app::setup_fonts(ui.ctx());
                let a = team_cards(ui, "p", &steps, &default_teams(), |_| None, ro, true, &mut |_, _, _| {});
                if a.is_some() {
                    *asked = a;
                }
            },
            None,
        )
    }

    #[test]
    fn a_card_counts_its_steps_and_ticks_them() {
        let mut steps: Vec<Step> = (0..8)
            .map(|i| step(&format!("f{i}"), StepStatus::Done))
            .collect();
        steps.push(step("o", StepStatus::Todo));
        let mut h = harness(steps, false);
        h.run();
        h.get_by_label("Sans équipe");
        h.get_by_label("8 sur 9");
        // More than five finished: they fold under a link.
        assert!(h.query_by_label("Tâche f0").is_none());
        h.get_by_label("Voir les 8 tâches finies").click();
        h.run();
        h.get_by_label("Masquer les tâches finies");
        h.query_all_by_label("Tâche f0").next().unwrap();
        // The open step's box ticks it; its title opens it.
        h.get_by_role_and_label(egui::Role::CheckBox, "Tâche o")
            .click();
        h.run();
        assert_eq!(*h.state(), Some(Asked::Tick("o".into())));
        h.get_by_role_and_label(egui::Role::Label, "Tâche o")
            .click();
        h.run();
        assert_eq!(*h.state(), Some(Asked::Open("o".into())));
    }

    #[test]
    fn a_step_sent_back_says_why_under_its_title() {
        let mut back = step("o", StepStatus::Todo);
        back.sent_back = Some(crate::project::SentBack {
            reason: "Bouton mort".into(),
            ..Default::default()
        });
        let mut done = back.clone();
        done.id = "f".into();
        done.status = StepStatus::Done;
        let mut h = harness(vec![back, done], false);
        h.run();
        // Once: a finished one no longer says it.
        h.get_by_label("Renvoyée : Bouton mort");
    }

    #[test]
    fn a_read_only_project_ticks_nothing() {
        let mut h = harness(vec![step("o", StepStatus::Todo)], true);
        h.run();
        h.get_by_role_and_label(egui::Role::CheckBox, "Tâche o")
            .click();
        h.run();
        assert_eq!(*h.state(), None);
    }
}
