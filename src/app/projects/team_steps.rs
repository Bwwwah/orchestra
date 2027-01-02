//! The « Tâches » tab of a project's page. At its top, the field of a new task and what the AI
//! proposes for it (new_task.rs). « Par tâche » shows a card per task with its sub-tasks
//! (task_cards.rs). « Par équipe », a column per team, whose cards are dragged from
//! one to another (team_board.rs). Over both, the tasks being debated, and
//! under both, those given up (task_debate.rs).
//! « Terminées » has every finished task, by week, with a search (finished_tasks.rs).
//! « Liste détaillée » shows the full Tasks card (filters, details, several ticked at once,
//! kanban), and so does a click on a step's title, with its details.

use super::*;
use crate::app::ai_sort::{Added, Proposal};
use crate::app::nav_column::{NavTeam, default_teams};
use crate::app::parts::kit;
use crate::app::style::{palette, typo};
use crate::project::Step;

/// Between the views and what they show.
const GAP: f32 = 16.0;
/// A step's box.
pub(super) const BOX: f32 = 16.0;

/// How the tab shows the steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    /// A card per task, with its sub-tasks.
    #[default]
    Tasks,
    /// A column per team.
    Teams,
    /// The finished tasks, by week.
    Finished,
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

/// Brings the top of project `page_id`'s cards into view, where the AI's proposals are: out
/// of the detailed list and of the finished tasks, which don't show them.
pub(in crate::app) fn show_new_task(ctx: &egui::Context, page_id: &str) {
    ctx.data_mut(|d| {
        if matches!(d.get_temp(mode_id(page_id)), Some(Mode::List | Mode::Finished)) {
            d.insert_temp(mode_id(page_id), Mode::Tasks);
        }
        d.insert_temp(steps_scroll_key(page_id), true);
    });
    ctx.request_repaint();
}

/// The steps of one team, or of none.
#[derive(Debug)]
pub(super) struct Group<'a> {
    pub name: String,
    pub color: egui::Color32,
    /// Open first, then finished, each in the project's order.
    pub steps: Vec<&'a Step>,
}

/// The groups of « Prochaines étapes »: one per team that has steps, in the teams' order, then
/// « Sans équipe » for the steps of no team (or of a team gone). `team_of` gives a step's team
/// id.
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
            name: t.name.clone(),
            color: t.color,
            steps: ordered(&|s| team_of(s) == Some(t.id.as_str())),
        })
        .collect();
    let known = |s: &Step| team_of(s).is_some_and(|id| teams.iter().any(|t| t.id == id));
    out.push(Group {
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
    /// A finished step to do again, said with « Annuler ».
    ReopenStep(String),
    /// The step's title: its details, in the list.
    Open(String),
    /// Another team for the step, or none.
    Team(String, Option<String>),
    /// The project's changes, in its « Versions » tab.
    Changes,
    /// The screen made beside the mockup of this Design step.
    Compare(String),
    /// The debate on a task (its id).
    OpenDebate(String),
    /// Another debate on a task whose own is gone (its group).
    Debate(String),
    /// A debated task goes to the teams: the AI's proposal is shown again (its group), after it
    /// took into account what was decided.
    ToTeams(String),
    /// A task given up after its debate is open again (its group).
    Reopen(String),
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
    // The field of a new task, brought into view when asked for from elsewhere
    // (`open_new_step`). The list has its own.
    if mode != Mode::List
        && ui
            .ctx()
            .data_mut(|d| d.remove_temp::<bool>(steps_scroll_key(page_id)))
            .is_some()
    {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    }
    if matches!(mode, Mode::Tasks | Mode::Teams) && !ro {
        new_task::new_task(ui, cx);
        ui.add_space(GAP);
    }
    queue_strip::queue_strip(ui, cx);
    let open = cx.pr.steps.iter().any(|s| s.status != StepStatus::Done);
    views(ui, page_id, mode, !ro && open);
    ui.add_space(GAP);
    if mode == Mode::List {
        steps_section(ui, cx);
        return;
    }
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| d.insert_temp(shown_key(page_id), pass));
    let mut picked = tasks::Picked::default();
    let asked = {
        let cx = &*cx;
        let mut menu = |popup: egui::Popup<'_>, s: &Step, ids: &[String]| {
            tasks::step_menu(popup, cx, s, ids, &mut picked);
        };
        let mut board = task_cards::Board {
            page_id,
            pr: cx.pr,
            teams: &cx.teams,
            sessions: &cx.step_sessions,
            me: &cx.team.me,
            versions: project_tabs(false, &cx.pr.modules()).contains(&ProjectTab::Versions),
            debates: cx.debates,
            busy: if ro { vec![] } else { cx.ai.preparing(page_id) },
            selectable: vec![],
        };
        if mode == Mode::Finished {
            finished_tasks::finished_tasks(ui, &board, &mut menu)
        } else {
            let debated = task_debate::debated_cards(ui, &board);
            let asked = if mode == Mode::Tasks {
                task_cards::selecting(ui, &mut board, &mut menu)
            } else {
                team_board::team_board(ui, &board, &mut menu)
            };
            let dropped = task_debate::dropped_card(ui, &board);
            debated.or(asked).or(dropped)
        }
    };
    let asked = asked.or(picked.open.take().map(Asked::Open));
    // A team changed from the « … » is said, and undone, like a card dropped.
    let asked = asked.or(picked.take_team(cx.pr).map(|(id, team)| Asked::Team(id, team)));
    tasks::apply_picked(cx, picked);
    let over = if mode == Mode::Tasks { tasks::select_bar(ui, cx) } else { 0.0 };
    let undone = said_message(ui, page_id, cx.pr, &cx.step_sessions, over);
    cx.actions.extend(undone);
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
        Some(Asked::ReopenStep(id)) => {
            if let Some(was) = cx.pr.reopen_step(&id) {
                let said = crate::trf!("« {} » est de nouveau à faire.", "« {} » is to do again.", was.title);
                say(ui.ctx(), page_id, Act::Reopened(Box::new(was)), said);
            }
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
        Some(Asked::Compare(design)) => {
            cx.actions.push(Action::ShowMockups(page_id.to_string(), design));
        }
        Some(Asked::OpenDebate(id)) => cx.actions.push(Action::OpenDebate(id)),
        Some(Asked::Debate(group)) => {
            if let Some(p) = kept_proposal(cx.pr, &group) {
                cx.actions.push(Action::DebateTask(page_id.to_string(), Box::new(p)));
            }
        }
        Some(Asked::Reopen(group)) => {
            cx.pr.set_group_closed(&group, false);
        }
        Some(Asked::ToTeams(group)) if decision_awaited(cx.pr, cx.debates, &group) => {
            cx.actions.push(Action::PrepareTask(page_id.to_string(), group));
            show_new_task(ui.ctx(), page_id);
        }
        Some(Asked::ToTeams(group)) => {
            let list = cx.ai.splits.entry(page_id.to_string()).or_default();
            if !list.iter().any(|p| p.group.as_ref() == Some(&group)) {
                list.extend(kept_proposal(cx.pr, &group));
            }
            show_new_task(ui.ctx(), page_id);
        }
        None => {}
    }
}

/// The debate on `group` is accepted, but the sub-tasks proposed don't follow it yet.
fn decision_awaited(pr: &Project, debates: &[GroupDebate], group: &str) -> bool {
    let Some(g) = pr.debated().find(|g| g.id == group) else {
        return false;
    };
    let accepted = |(id, s): &GroupDebate| {
        Some(id) == g.debate.as_ref() && *s == crate::debate::Status::Accepted
    };
    g.plan.as_ref().is_some_and(|p| p.decided.is_empty()) && debates.iter().any(accepted)
}

/// What the AI proposed for the debated `group`.
fn kept_proposal(pr: &Project, group: &str) -> Option<Proposal> {
    Proposal::of_group(pr.debated().find(|g| g.id == group)?)
}

/// The three views, « Sélectionner » beside « Par tâche » when there is something to select
/// (`selectable`), and at the right the full list.
fn views(ui: &mut egui::Ui, page_id: &str, mode: Mode, selectable: bool) {
    // As high as its buttons from the start: the views, lower, are centred on them.
    let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut shown = mode;
        let choices = [
            (Mode::Tasks, crate::tr!("Par tâche", "By task")),
            (Mode::Teams, crate::tr!("Par équipe", "By team")),
            (Mode::Finished, crate::tr!("Terminées", "Finished")),
        ];
        // From the list, neither is chosen: a click on one goes back to it.
        if kit::segmented(ui, &mut shown, &choices).changed() {
            set_mode(ui.ctx(), page_id, shown);
        }
        let selecting = task_select::load(ui.ctx(), page_id).is_some();
        if mode == Mode::Tasks && selectable {
            let r = if selecting {
                let close = crate::tr!("Fermer la sélection", "Close the selection");
                kit::accent_button(ui, close)
            } else {
                kit::button(ui, crate::tr!("Sélectionner", "Select"), false)
            };
            let help = crate::tr!(
                "Choisir plusieurs tâches à la fois (Maj+clic pour une suite, Échap pour fermer)",
                "Pick several tasks at once (Shift+click for a run, Escape to close)"
            );
            if r.on_hover_text(help).clicked() {
                task_select::toggle(ui.ctx(), page_id);
            }
        } else if selecting {
            // Nothing shows the selection elsewhere.
            task_select::store(ui.ctx(), page_id, None);
        }
        if mode == Mode::List {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let list = kit::button(ui, crate::tr!("Liste détaillée", "Detailed list"), false);
            let help = crate::tr!(
                "Filtrer, sélectionner plusieurs tâches à la fois, changer l'ordre",
                "Filter, select several tasks at once, change the order"
            );
            if list.on_hover_text(help).clicked() {
                set_mode(ui.ctx(), page_id, Mode::List);
            }
        });
    });
}

/// How long « … passe à l'équipe Tests » stays, with its « Annuler ».
const SAID_SECS: f64 = 10.0;

/// What the last action on the tasks was, to be undone.
#[derive(Clone)]
enum Act {
    /// A step given to another team, or to none.
    Team {
        step: String,
        from: Option<String>,
        to: Option<String>,
    },
    /// A finished step open again: as it was.
    Reopened(Box<Step>),
    /// A request added, whole or as sub-tasks.
    Added(Added),
    /// The tasks selected, changed together.
    Batch(tasks::Batch),
    /// The tasks selected, gone to the trash together.
    Trashed(crate::trash::TrashedSteps),
    /// None of the tasks selected could change: nothing to undo.
    Nothing,
}

/// That action, said with « Annuler ».
#[derive(Clone)]
struct Said {
    act: Act,
    said: String,
    /// When it goes; None: not shown yet (the AI answered while another screen was open).
    until: Option<f64>,
}

fn said_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("task-said", page_id))
}

fn say(ctx: &egui::Context, page_id: &str, act: Act, said: String) {
    let said = Said {
        act,
        said,
        until: None,
    };
    ctx.data_mut(|d| d.insert_temp(said_key(page_id), said));
    ctx.request_repaint();
}

/// `added` has just joined the steps of project `page_id`: says so with « Annuler », as soon
/// as its cards are on screen.
pub(in crate::app) fn note_added(ctx: &egui::Context, page_id: &str, added: Added, said: String) {
    say(ctx, page_id, Act::Added(added), said);
}

/// The tasks selected in project `page_id` have just gone to the trash.
pub(in crate::app) fn note_trashed(
    ctx: &egui::Context,
    page_id: &str,
    gone: crate::trash::TrashedSteps,
    said: String,
) {
    say(ctx, page_id, Act::Trashed(gone), said);
}

/// The tasks selected in project `page_id` have just changed; None: none of them could.
pub(super) fn note_batch(
    ctx: &egui::Context,
    page_id: &str,
    batch: Option<tasks::Batch>,
    said: String,
) {
    say(ctx, page_id, batch.map_or(Act::Nothing, Act::Batch), said);
}

fn shown_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("tasks-shown", page_id))
}

/// The cards of project `page_id` were on screen at the last pass: what is said there is seen.
pub(in crate::app) fn tasks_shown(ctx: &egui::Context, page_id: &str) -> bool {
    let last: Option<u64> = ctx.data(|d| d.get_temp(shown_key(page_id)));
    last.is_some_and(|n| n + 1 >= ctx.cumulative_pass_nr())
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
    let act = Act::Team {
        step: id.to_string(),
        from: s.team_id.clone(),
        to: team.clone(),
    };
    pr.set_step_team(id, team.as_deref());
    say(ui.ctx(), page_id, act, said);
}

/// The last action, over the bottom of the page wherever it is scrolled, until its time is up,
/// what it did is changed again or an AI starts on it. `over`: the room the bar of the tasks
/// selected takes there. Returns the part of « Annuler » that is the app's to do.
fn said_message(
    ui: &egui::Ui,
    page_id: &str,
    pr: &mut Project,
    sessions: &[StepSession],
    over: f32,
) -> Option<Action> {
    let key = said_key(page_id);
    let mut m = ui.data(|d| d.get_temp::<Said>(key))?;
    let now = ui.input(|i| i.time);
    let until = *m.until.get_or_insert(now + SAID_SECS);
    ui.data_mut(|d| d.insert_temp(key, m.clone()));
    let left = until - now;
    let still = |id: &str, as_left: &dyn Fn(&Step) -> bool| {
        let s = pr.steps.iter().find(|s| s.id == id);
        s.is_some_and(|s| as_left(s) && tasks::team_locked(sessions, s).is_none())
    };
    let same = match &m.act {
        Act::Team { step, to, .. } => still(step, &|s| s.team_id == *to),
        Act::Reopened(was) => pr.can_undo_reopen(was),
        Act::Added(a) => a
            .steps
            .iter()
            .all(|id| still(id, &|s| s.status == StepStatus::Todo)),
        // Those that can still be undone are, and the others are said below.
        Act::Batch(b) => b.changed_since(pr, sessions) < b.len(),
        Act::Trashed(gone) => !pr.steps.iter().any(|s| gone.steps.contains(&s.id)),
        Act::Nothing => true,
    };
    if left <= 0.0 || !same {
        ui.data_mut(|d| d.remove::<Said>(key));
        return None;
    }
    if let Act::Batch(b) = &m.act {
        match b.changed_since(pr, sessions) {
            0 => {}
            1 => m.said.push_str(crate::tr!(
                " 1 a changé depuis : « Annuler » n'y touchera pas.",
                " 1 has changed since: « Undo » will leave it."
            )),
            n => m.said.push_str(&crate::trf!(
                " {n} ont changé depuis : « Annuler » n'y touchera pas.",
                " {n} have changed since: « Undo » will leave them."
            )),
        }
    }
    let seen = ui.clip_rect();
    let undo = egui::Area::new(key.with("message"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(seen.center_bottom() - egui::vec2(0.0, 20.0 + over))
        .show(ui.ctx(), |ui| {
            ui.set_width((seen.width() - 40.0).clamp(200.0, 520.0));
            if matches!(m.act, Act::Nothing) {
                kit::plain_message(ui, &m.said);
                return false;
            }
            kit::done_message(ui, &m.said)
        })
        .inner;
    let mut asked = None;
    if undo {
        match &m.act {
            Act::Team { step, from, .. } => {
                pr.set_step_team(step, from.as_deref());
            }
            Act::Reopened(was) => {
                pr.undo_reopen(was);
            }
            Act::Added(a) => a.undo(pr),
            Act::Batch(b) => b.undo(pr, sessions),
            // The trash isn't the project's.
            Act::Trashed(gone) => {
                asked = Some(Action::PutBackSteps(page_id.to_string(), gone.clone()));
            }
            Act::Nothing => {}
        }
        ui.data_mut(|d| d.remove::<Said>(key));
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(left));
    asked
}

/// The teams of `groups`: the space's `teams` (the four of a new space while it has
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
        prepare: false,
    });
    out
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
        let mut h = Harness::builder().build_ui(move |ui| {
            if crate::app::fonts_ready(ui) {
                sent_back_line(ui, &back);
                sent_back_line(ui, &done);
            }
        });
        h.run();
        // Once: a finished one no longer says it.
        h.get_by_label("Renvoyée : Bouton mort");
    }
}
