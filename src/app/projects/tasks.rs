//! The tasks of a project (`Project::steps`), as a kanban (board.rs) or as a list, filtered
//! and searched. The list is grouped by theme; the task picked shows its details in a panel
//! beside it (under its row when the window is narrow); several ticked at once change together.

use super::*;
use crate::app::style::RED;
use crate::project::{Step, StepPriority};
use std::collections::BTreeSet;

mod board;
pub(super) mod drag;
mod menu;
mod select_bar;
pub(in crate::app) use board::as_board;
pub(super) use menu::{Picked, apply_picked, step_menu};
pub(super) use select_bar::{Batch, select_bar};
pub(in crate::app) use menu::ai_choices;
pub(in crate::app) use select_bar::{bar_frame, chosen_count, launch_label};

/// The AI at work on task `s`, in one of the `sessions` here or from another computer.
pub(super) fn at_work(sessions: &[StepSession], s: &Step) -> Option<String> {
    let ai = match sessions.iter().find(|x| x.step == s.id) {
        Some(x) => x.ai.clone(),
        // Whoever holds it, this computer's AIs included.
        None if s.held_elsewhere("", crate::model::now_ms()) => {
            let holder = s.held_by.split_once('#').map_or("", |(_, ai)| ai);
            crate::auto::Agent::ALL
                .into_iter()
                .find(|a| !holder.is_empty() && a.holder() == holder)
                .map(|a| a.label().to_string())
                .unwrap_or_default()
        }
        None => return None,
    };
    Some(if ai.is_empty() { crate::tr!("Une IA", "An AI").to_string() } else { ai })
}

/// Why task `s` can't change team now: an AI is `at_work` on it. None: it can.
pub(super) fn team_locked(sessions: &[StepSession], s: &Step) -> Option<String> {
    let ai = at_work(sessions, s)?;
    Some(crate::trf!(
        "{ai} s'occupe de cette tâche : elle changera d'équipe quand l'IA aura fini.",
        "{ai} is at work on this task: it can change team once the AI is done."
    ))
}

/// Below this width the details open under the task's row rather than beside the list.
const SIDE_PANEL_MIN: f32 = 760.0;
/// The details panel beside the list, frame included.
const PANEL_W: f32 = 360.0;

/// Which tasks the list shows.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Filter {
    #[default]
    Open,
    Doing,
    Blocked,
    Mine,
    Done,
    All,
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Filter::Open => crate::tr!("Ouvertes", "Open"),
            Filter::Doing => crate::tr!("En cours", "In progress"),
            Filter::Blocked => crate::tr!("Bloquées", "Blocked"),
            Filter::Mine => crate::tr!("À moi", "Mine"),
            Filter::Done => crate::tr!("Terminées", "Done"),
            Filter::All => crate::tr!("Toutes", "All"),
        }
    }

    fn keeps(self, s: &Step, me: &str) -> bool {
        let open = s.status != StepStatus::Done;
        match self {
            Filter::Open => open,
            Filter::Doing => s.status == StepStatus::Doing,
            Filter::Blocked => open && !s.blocked.is_empty(),
            Filter::Mine => open && !me.is_empty() && s.assignee == me,
            Filter::Done => !open,
            Filter::All => true,
        }
    }
}

/// The words typed in the search field are all in the task (title, details or branch),
/// whatever their case.
fn matches_search(s: &Step, query: &str) -> bool {
    let hay = format!("{} {} {}", s.title, s.description, s.branch).to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|w| hay.contains(w))
}

/// What the tab remembers for a project while the app runs.
#[derive(Clone, Default)]
struct View {
    filter: Filter,
    query: String,
    /// The task whose details are shown.
    selected: Option<String>,
    /// The tasks ticked for a change of several at once.
    checked: BTreeSet<String>,
}

/// The search field of project `page_id`'s tasks.
pub(super) fn search_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("tasks-search", page_id))
}

/// The field of task `step`'s description.
#[cfg(test)]
pub(super) fn description_id(step: &str) -> egui::Id {
    egui::Id::unique(("task-description", step)).with("field")
}

/// The field of the reason task `step` is sent back with (`veto_field`).
pub(super) fn veto_why_id(step: &str) -> egui::Id {
    egui::Id::unique(("task-veto-why", step))
}

fn view_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("tasks-view", page_id))
}

/// Show `step` in the details panel of project `page_id` (« Mes tâches », a search…).
pub(in crate::app) fn select_task(ctx: &egui::Context, page_id: &str, step: &str) {
    let id = view_id(page_id);
    ctx.data_mut(|d| {
        let mut v: View = d.get_temp(id).unwrap_or_default();
        v.selected = Some(step.to_string());
        d.insert_temp(id, v);
    });
}

/// Tick `ids` in project `page_id`'s list, as clicks on their boxes would.
#[cfg(test)]
pub(super) fn tick(ctx: &egui::Context, page_id: &str, ids: &[String]) {
    let id = view_id(page_id);
    ctx.data_mut(|d| {
        let mut v: View = d.get_temp(id).unwrap_or_default();
        v.checked.extend(ids.iter().cloned());
        d.insert_temp(id, v);
    });
}

/// A change asked by the tab, made once the list is drawn.
enum Change {
    Cycle(String),
    Status(Vec<String>, StepStatus),
    Remove(Vec<String>),
    Assign(Vec<String>, Option<crate::auto::Agent>, String),
    Assignee(String, String),
    Title(String, String),
    Description(String, String),
    Branch(Vec<String>, String),
    Priority(Vec<String>, StepPriority),
    Due(String, String),
    Team(String, Option<String>),
    /// The Security team's veto, with why (`teams::send_back`).
    SendBack(String, String),
    Reorder(Vec<String>),
    MoveTheme(Vec<String>, Option<String>),
    /// A card dropped in a column: its state, and the task it comes before (None: the end).
    Place(String, StepStatus, Option<String>),
}

/// Step `id` set to `st`, finished as `teams::finish` says. One waiting for the merge is
/// finished by a manager only (`me`: the person's key): nothing changes for the others.
pub(super) fn set_status(pr: &mut Project, id: &str, st: StepStatus, me: &str) {
    if st == StepStatus::Done {
        let merge = pr.steps.iter().any(|s| s.id == id && s.awaiting_merge());
        if merge && !pr.role_of(me).may_merge() {
            return;
        }
        crate::teams::finish(pr, id);
    } else {
        pr.set_step_status(id, st);
    }
}

/// Entrusts step `id` to `ai` (None: any), unless it is another member's than `me` to choose.
pub(in crate::app) fn set_ai(pr: &mut Project, id: &str, ai: Option<crate::auto::Agent>, me: &str) {
    apply(pr, Change::Assign(vec![id.to_string()], ai, String::new()), me, &[]);
}

fn apply(pr: &mut Project, change: Change, me: &str, teams: &[crate::model::Team]) {
    match change {
        Change::Cycle(id) => {
            let cur = pr
                .steps
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.status)
                .unwrap_or_default();
            let next = match cur {
                StepStatus::Todo => StepStatus::Doing,
                StepStatus::Doing => StepStatus::Done,
                StepStatus::Done => StepStatus::Todo,
            };
            set_status(pr, &id, next, me);
        }
        Change::Status(ids, st) => {
            for id in ids {
                set_status(pr, &id, st, me);
            }
        }
        Change::Remove(ids) => {
            for id in ids {
                pr.remove_step(&id);
            }
        }
        Change::Assign(ids, agent, model) => {
            for id in ids {
                // Someone else's task: its AI is theirs to choose.
                if pr
                    .steps
                    .iter()
                    .any(|s| s.id == id && s.ai_reserved_from(me))
                {
                    continue;
                }
                pr.set_step_agent(&id, agent);
                pr.set_step_model(&id, &model);
            }
        }
        Change::Assignee(id, who) => {
            pr.set_step_assignee(&id, &who);
            pr.drop_reserved_ai(&id, me);
        }
        Change::Title(id, title) => {
            pr.set_step_title(&id, &title);
        }
        Change::Description(id, text) => {
            pr.set_step_description(&id, &text);
        }
        Change::Branch(ids, branch) => {
            for id in ids {
                pr.set_step_branch(&id, &branch);
            }
        }
        Change::Priority(ids, p) => {
            for id in ids {
                pr.set_step_priority(&id, p);
            }
        }
        Change::Due(id, day) => {
            pr.set_step_due(&id, &day);
        }
        // Taken out of every team, a step waiting for the merge would skip it.
        Change::Team(id, None)
            if pr.steps.iter().any(|s| s.id == id && s.awaiting_merge())
                && !pr.role_of(me).may_merge() => {}
        Change::Team(id, team) => {
            pr.set_step_team(&id, team.as_deref());
        }
        Change::SendBack(_, _) if !pr.role_of(me).may_veto() => {}
        Change::SendBack(id, why) => {
            // Signed with the person's name in the project, when they have one.
            let by = pr
                .members
                .iter()
                .find(|m| !me.is_empty() && m.id == me && m.ai.is_empty())
                .map(|m| m.name.clone())
                .unwrap_or_default();
            let _ = crate::teams::send_back(pr, &id, teams, &why, &by);
        }
        Change::Reorder(order) => {
            pr.reorder_steps(&order);
        }
        Change::MoveTheme(ids, before) => {
            for id in ids {
                pr.move_step(&id, before.as_deref());
            }
        }
        Change::Place(id, st, before) => {
            set_status(pr, &id, st, me);
            if st != StepStatus::Done {
                pr.move_step(&id, before.as_deref());
            }
        }
    }
}

/// Makes the `changes` asked on project `page_id`.
fn commit(
    pr: &mut Project,
    page_id: &str,
    changes: Vec<Change>,
    me: &str,
    teams: &[crate::model::Team],
    actions: &mut Vec<Action>,
) {
    for ch in changes {
        match ch {
            // To the trash, where they can be brought back from for 30 days.
            Change::Remove(ids) => actions.push(Action::TrashSteps(page_id.to_string(), ids)),
            ch => apply(pr, ch, me, teams),
        }
    }
}

/// What the rows and the panel need to know, apart from the project itself.
struct Ctx<'a> {
    page_id: &'a str,
    t: &'a Tone,
    ro: bool,
    me: &'a str,
    running: bool,
    can_launch: bool,
    autonomous: bool,
    sessions: &'a [StepSession],
    runs: &'a [StepRun],
    /// The space's teams, offered in a task's details (empty: no choice shown).
    teams: &'a [crate::model::Team],
    /// The AI planned for each task whose team chooses by itself.
    planned: &'a [(String, crate::team_ai::pick::Pick)],
    own_ais: &'a [crate::own_ai::OwnAi],
    /// The sub-tasks no session can start yet, and why (`waiting`).
    waiting: Vec<(String, String)>,
    /// The tasks the AI is splitting or has proposed to, and why it can't (`AiJobs`).
    splitting: Vec<String>,
    no_split: Option<String>,
}

/// Said of a task with skills whose AI the person opens by hand (Antigravity…): such a
/// conversation doesn't get `use_skill`, thus not the skills chosen. None: they are given.
fn skills_not_given(s: &Step, teams: &[crate::model::Team]) -> Option<String> {
    let list = &s.skills.as_ref().filter(|k| !k.list.is_empty())?.list;
    let (agent, _) = crate::team_ai::by_hand(s, teams)?;
    let names: Vec<String> = list.iter().map(|c| crate::richtext::one_line(&c.name, 80)).collect();
    let (names, ai) = (names.join(", "), agent.label());
    Some(crate::trf!(
        "Skills choisis pour cette tâche : {names}. Orchestra ne peut pas les transmettre à {ai}.",
        "Skills chosen for this task: {names}. Orchestra can't hand them over to {ai}."
    ))
}

/// « Cette tâche attend Design. », for the teams `teams::waits_for` gives.
fn waits_line(teams: &str) -> String {
    crate::trf!("Cette tâche attend {teams}.", "This task waits for {teams}.")
}

/// The sub-tasks of `pr` that wait for others: their id, and `waits_line`.
fn waiting(pr: &Project, teams: &[crate::model::Team]) -> Vec<(String, String)> {
    pr.steps
        .iter()
        .filter(|s| s.status != StepStatus::Done)
        .filter_map(|s| {
            let waits = crate::teams::waits_for(pr, s, teams)?;
            Some((s.id.clone(), waits_line(&waits)))
        })
        .collect()
}

impl<'a> Ctx<'a> {
    fn of(cx: &'a Cx) -> Ctx<'a> {
        Ctx {
            page_id: cx.page_id,
            t: cx.t,
            ro: cx.pr.read_only,
            me: &cx.team.me,
            running: cx.running,
            can_launch: cx.can_launch,
            autonomous: cx.pr.has_module(Module::Autonomous),
            sessions: cx.step_sessions.as_slice(),
            runs: cx.step_runs.as_slice(),
            teams: cx.teams.as_slice(),
            planned: cx.planned.as_slice(),
            own_ais: cx.own_ais.as_slice(),
            waiting: waiting(cx.pr, &cx.teams),
            splitting: cx.ai.splitting(cx.page_id),
            no_split: cx.ai.no_split.clone(),
        }
    }

    /// « IA prévue : Codex (…) », for a task whose team chooses by itself.
    fn planned_line(&self, s: &Step) -> Option<String> {
        let (_, pick) = self.planned.iter().find(|(id, _)| *id == s.id)?;
        let said = pick.said();
        Some(crate::trf!("IA prévue : {said}.", "Planned AI: {said}."))
    }

    /// Why `s` can't start before other sub-tasks (None: its turn has come).
    fn waits(&self, s: &Step) -> Option<String> {
        let found = self.waiting.iter().find(|(id, _)| *id == s.id);
        found.map(|(_, why)| why.clone())
    }

    /// « Lancer » on this task: on an open task with an AI, one of the person's own, or one
    /// done on a branch of its own (which only a session sent on it alone takes); not on
    /// the task a session already works on. Some(true): « Lancer avec mon IA ».
    fn launch(&self, s: &Step) -> Option<bool> {
        let mine = !self.me.is_empty() && s.assignee == self.me;
        let agent = s.agent.filter(|_| !s.ai_reserved_from(self.me));
        let offer = !self.ro
            && self.autonomous
            && (mine || agent.is_some() || (s.on_own_branch() && !s.ai_reserved_from(self.me)))
            && s.status != StepStatus::Done
            && !(self.running && s.status == StepStatus::Doing)
            && !self.sessions.iter().any(|x| x.step == s.id);
        offer.then_some(mine)
    }
}

/// The Tasks card: the toolbar, the AI's tools, the list and the details of the task picked.
pub(super) fn steps_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let (page_id, t, ro) = (cx.page_id, cx.t, cx.pr.read_only);
    let asked = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<bool>(steps_scroll_key(page_id)));
    if take_steps_scroll(ui.ctx(), page_id) || asked.is_some() {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
    }
    let prefer = cx.live.first().map(|s| s.tool);
    let me = cx.team.me.clone();
    let folder = cx.pr.folder.trim().to_string();
    let c = Ctx {
        page_id,
        t,
        ro,
        me: &me,
        running: cx.running,
        can_launch: cx.can_launch,
        autonomous: cx.pr.has_module(Module::Autonomous),
        sessions: cx.step_sessions.as_slice(),
        runs: cx.step_runs.as_slice(),
        teams: cx.teams.as_slice(),
        planned: cx.planned.as_slice(),
        own_ais: cx.own_ais.as_slice(),
        waiting: waiting(cx.pr, &cx.teams),
        splitting: cx.ai.splitting(page_id),
        no_split: cx.ai.no_split.clone(),
    };
    let pr = &mut *cx.pr;
    let new_step = &mut *cx.new_step;
    let ai = &mut *cx.ai;
    let vers = &mut *cx.vers;
    let actions = &mut *cx.actions;
    let mut v: View = ui
        .ctx()
        .data(|d| d.get_temp(view_id(page_id)))
        .unwrap_or_default();
    // A task gone (deleted here or by a shared copy) is no longer picked nor ticked.
    if v.selected
        .as_ref()
        .is_some_and(|id| !pr.steps.iter().any(|s| s.id == *id))
    {
        v.selected = None;
    }
    v.checked.retain(|id| pr.steps.iter().any(|s| s.id == *id));
    let board = as_board(ui.ctx(), page_id);
    if board {
        v.filter = board::board_filter(v.filter);
    }
    let (start, width) = (ui.cursor().min, ui.available_width());
    let mut changes: Vec<Change> = vec![];
    let h = card(ui, t, extra, |ui| {
        // The title and, at its right end, « + », the filter and the other ways to add
        // tasks. How many are done is said by the bars at the top of the page.
        ui.horizontal(|ui| {
            ui.set_min_height(26.0);
            let name = ui.label(
                RichText::new(crate::tr!("Tâches", "Tasks"))
                    .font(semibold(crate::app::style::HEADING))
                    .color(t.text),
            );
            crate::app::note_first_line(ui, name.rect.center().y);
            ui.add_space(6.0);
            if let Some(to_board) = board::view_switch(ui, board, t) {
                folded::set(ui.ctx(), folded::Kept::TaskList, page_id, !to_board);
                // Ticked in the list: nothing shows it on the cards.
                v.checked.clear();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if !ro {
                    if !pr.steps.is_empty() {
                        more_tasks_menu(ui, page_id, pr, ai, prefer, t);
                    }
                    add_button(ui, page_id, t);
                }
                if !pr.steps.is_empty() {
                    toolbar(ui, page_id, &mut v, pr, &me, board, t);
                }
            });
        });
        ui.add_space(6.0);
        if !ro {
            if !board {
                add_row(ui, page_id, pr, new_step, StepStatus::Todo, t);
            }
            ai_steps(ui, page_id, pr, ai, prefer, t);
        }
        if board {
            board::task_board(ui, &c, &mut v, pr, new_step, &folder, actions, &mut changes);
            if let Some(id) = v.selected.clone() {
                let close = board::peek(ui, t, |ui| {
                    task_panel(ui, &c, &mut v, pr, &id, &folder, vers, actions, &mut changes);
                });
                if close {
                    v.selected = None;
                }
            }
            return;
        }
        if !v.checked.is_empty() && !ro {
            bulk_bar(ui, &c, &mut v, pr, &folder, vers, &mut changes);
            ui.add_space(6.0);
        }
        let side = ui.available_width() >= SIDE_PANEL_MIN && v.selected.is_some();
        if side {
            let gap = 18.0;
            let list_w = ui.available_width() - PANEL_W - gap;
            ui.horizontal_top(|ui| {
                // The gap is `gap` alone, not the layout's spacing on top of it; each side
                // gets the usual spacing back.
                let spacing = ui.spacing().item_spacing.x;
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(list_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        ui.set_width(list_w);
                        task_list(
                            ui,
                            &c,
                            &mut v,
                            pr,
                            &folder,
                            vers,
                            actions,
                            &mut changes,
                            false,
                        );
                    },
                );
                ui.add_space(gap);
                ui.allocate_ui_with_layout(
                    egui::vec2(PANEL_W, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        ui.set_width(PANEL_W);
                        if let Some(id) = v.selected.clone() {
                            panel_frame(ui, t, |ui| {
                                task_panel(
                                    ui,
                                    &c,
                                    &mut v,
                                    pr,
                                    &id,
                                    &folder,
                                    vers,
                                    actions,
                                    &mut changes,
                                );
                            });
                        }
                    },
                );
            });
        } else {
            task_list(
                ui,
                &c,
                &mut v,
                pr,
                &folder,
                vers,
                actions,
                &mut changes,
                true,
            );
        }
        if v.filter == Filter::Done || v.filter == Filter::All {
            clear_done(ui, page_id, pr, ro, t);
        }
    });
    commit(pr, page_id, changes, c.me, c.teams, actions);
    ui.ctx().data_mut(|d| d.insert_temp(view_id(page_id), v));
    // Arriving from « Ajouter des tâches »: the card glows green, then fades.
    if let Some(glow) = steps_focus_age(ui.ctx(), page_id)
        .map(steps_glow)
        .filter(|g| *g > 0.0)
    {
        let rect = egui::Rect::from_min_size(start, egui::vec2(width, h + extra.max(0.0)));
        let p = ui.painter();
        p.rect_filled(rect, 12.0, GREEN.gamma_multiply(0.07 * glow));
        p.rect_stroke(
            rect,
            12.0,
            egui::Stroke::new(2.0, GREEN.gamma_multiply(glow)),
            egui::StrokeKind::Inside,
        );
        p.rect_stroke(
            rect.expand(3.0),
            15.0,
            egui::Stroke::new(3.0, GREEN.gamma_multiply(0.25 * glow)),
            egui::StrokeKind::Inside,
        );
        ui.ctx().request_repaint();
    }
    h
}

/// What the « Filtrer » button says beside its name: nothing for the default view (open
/// tasks, no search), else the filter chosen and the words searched.
fn filter_summary(filter: Filter, query: &str) -> String {
    let mut parts = vec![];
    if filter != Filter::default() {
        parts.push(filter.label().to_string());
    }
    let q = query.trim();
    if !q.is_empty() {
        parts.push(format!("« {q} »"));
    }
    parts.join(" · ")
}

/// The one « Filtrer » button, laid out right to left in the title's row: a click opens
/// the search field and the filters, each with how many tasks it holds. Away from the
/// default view, the button names what is shown and « Effacer » sits beside it.
fn toolbar(
    ui: &mut egui::Ui,
    page_id: &str,
    v: &mut View,
    pr: &Project,
    me: &str,
    board: bool,
    t: &Tone,
) {
    let summary = filter_summary(v.filter, &v.query);
    let btn = filter_button(ui, &summary, t);
    if !summary.is_empty() && quiet_link(ui, crate::tr!("Effacer", "Clear"), t).clicked() {
        v.filter = Filter::default();
        v.query.clear();
    }
    let team = pr.members.iter().any(|m| m.ai.is_empty());
    // On the kanban, the columns say the state: everything, or what is blocked or mine.
    let offered: &[Filter] = if board {
        &[Filter::All, Filter::Blocked, Filter::Mine]
    } else {
        &[
            Filter::Open,
            Filter::Doing,
            Filter::Blocked,
            Filter::Mine,
            Filter::Done,
            Filter::All,
        ]
    };
    let filters: Vec<(Filter, usize)> = offered
    .iter()
    .map(|&f| (f, pr.steps.iter().filter(|s| f.keeps(s, me)).count()))
    // « À moi » only in a team; « Bloquées » only when some are.
    .filter(|&(f, n)| {
        !((f == Filter::Mine && (!team || me.is_empty())) || (f == Filter::Blocked && n == 0))
    })
    .collect();
    // A click in the field must not close it: only a click outside, Escape or a filter.
    egui::Popup::menu(&btn)
        .id(btn.id.with("filters"))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            const W: f32 = 210.0;
            ui.set_width(W);
            let edit = ui.add(
                egui::TextEdit::singleline(&mut v.query)
                    .id(search_id(page_id))
                    .hint_text(faces::hint(ui, crate::tr!("Rechercher", "Search")))
                    .desired_width(W)
                    .margin(egui::vec2(6.0, 4.0))
                    .vertical_align(egui::Align::Center)
                    .font(faces::Faces::OURS.text(13.0)),
            );
            // Opened to type: the field takes the keys at once; Enter shows the list.
            if btn.clicked() {
                edit.request_focus();
            }
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                ui.close();
            }
            ui.add_space(4.0);
            for (f, n) in filters {
                let on = v.filter == f || board && f == Filter::All && v.filter == Filter::default();
                if filter_row(ui, f.label(), n, on, W, t).clicked() {
                    v.filter = f;
                    ui.close();
                }
            }
        });
}

/// « Filtrer »: a funnel alone, with a background under the pointer; away from the default
/// view, followed by `summary` in the text's colour on a light background.
fn filter_button(ui: &mut egui::Ui, summary: &str, t: &Tone) -> egui::Response {
    let name = crate::tr!("Filtrer", "Filter");
    let font = FontId::proportional(crate::app::style::SMALL);
    let s = (!summary.is_empty())
        .then(|| ui.painter().layout_no_wrap(summary.to_string(), font, t.text));
    let text_w = s.as_ref().map_or(0.0, |s| s.size().x + 8.0);
    let size = egui::vec2(24.0 + text_w, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.15);
    let p = ui.painter();
    if s.is_some() {
        p.rect_filled(rect, 7.0, t.hover.gamma_multiply(0.6 + 0.4 * a));
    } else if a > 0.0 {
        p.rect_filled(rect, 7.0, t.hover.gamma_multiply(a));
    }
    // The funnel: three lines, shorter downwards.
    let x = rect.left() + 12.0;
    let y = rect.center().y;
    let stroke = egui::Stroke::new(1.4, t.secondary);
    for (dy, half) in [(-3.5, 5.5), (0.0, 3.5), (3.5, 1.5)] {
        p.line_segment(
            [egui::pos2(x - half, y + dy), egui::pos2(x + half, y + dy)],
            stroke,
        );
    }
    if let Some(s) = s {
        let at = egui::pos2(rect.left() + 24.0, y - s.size().y / 2.0);
        p.galley(at, s, t.text);
    }
    let enabled = ui.is_enabled();
    let value = summary.to_string();
    resp.widget_info(|| {
        let mut w = egui::WidgetInfo::labeled(egui::Role::Button, enabled, name);
        if !value.is_empty() {
            w.current_text_value = Some(value.clone());
        }
        w
    });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(crate::tr!(
            "Chercher et filtrer les tâches",
            "Search and filter the tasks"
        ))
}

/// « + » in the title's row: opens the field of a new task (left empty, it closes).
fn add_button(ui: &mut egui::Ui, page_id: &str, t: &Tone) {
    let name = crate::tr!("Nouvelle tâche", "New task");
    let r = icons::button(ui, icons::Icon::Plus, 24.0, t.text, t.hover, name);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if r.clicked() && !flag(ui, ("adding-step", page_id)) {
        toggle_flag(ui, ("adding-step", page_id));
    }
}

/// One filter in the menu: a check for the one chosen, its name and, on the right, how
/// many tasks it holds.
fn filter_row(ui: &mut egui::Ui, label: &str, n: usize, on: bool, w: f32, t: &Tone) -> egui::Response {
    let font = FontId::proportional(13.0);
    let color = if on { t.text } else { t.secondary };
    let g = ui.painter().layout_no_wrap(label.to_string(), font.clone(), color);
    let c = ui.painter().layout_no_wrap(n.to_string(), font, t.tertiary);
    let name = format!("{label} {n}");
    crate::app::conversation::menu_line(ui, g, c, 8.0, &name, on, w, t)
}

/// The field of a new task, open with « + » (`add_button`): Enter adds it as `status` and
/// keeps it open.
pub(super) fn add_row(
    ui: &mut egui::Ui,
    page_id: &str,
    pr: &mut Project,
    new_step: &mut String,
    status: StepStatus,
    t: &Tone,
) {
    let adding_key = ("adding-step", page_id);
    // Arriving from « Ajouter des tâches »: the field is open, with a word on what to do.
    let arrived = steps_focus_age(ui.ctx(), page_id).filter(|a| *a < STEPS_HINT_SECS);
    if arrived.is_some_and(|a| a < 0.6) && !flag(ui, adding_key) {
        toggle_flag(ui, adding_key);
    }
    let adding = flag(ui, adding_key);
    if arrived.is_some() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("✎").size(14.0).color(GREEN));
            ui.label(
                RichText::new(crate::tr!(
                    "Tapez vos tâches ici, une à la fois puis Entrée. L'IA en cours les prendra au tour suivant, sans s'arrêter.",
                    "Type your tasks here, one at a time then Enter. The running AI takes them on its next turn, without stopping."
                ))
                .size(12.5)
                .color(GREEN),
            );
        });
        ui.add_space(2.0);
    }
    if !adding {
        return;
    }
    // A row exactly as tall as the « + »: the text typed is centred on it.
    inline_row(ui, |ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, INLINE_H), egui::Sense::hover());
        icons::paint(
            ui.painter(),
            egui::Rect::from_center_size(r.center(), egui::vec2(16.0, 16.0)),
            icons::Icon::Plus,
            t.secondary,
        );
        // A fixed id: an automatic one follows the widgets drawn above, so a task added
        // (by Enter, or by an AI) or the arrival hint fading would give the field a new
        // id and take its focus away while typing.
        let edit = ui.add(
            inline_edit(egui::TextEdit::singleline(new_step))
                .id(new_step_edit_id(page_id))
                // In a kanban's column, only the start fits.
                .hint_text(faces::hint(ui, if ui.available_width() < 400.0 {
                    crate::tr!("Thème : action, puis Entrée", "Theme: action, then Enter")
                } else {
                    crate::tr!(
                        "Nouvelle tâche, puis Entrée (« Thème : action » pour la ranger)",
                        "New task, then Enter (« Theme: action » to file it)"
                    )
                }))
                .desired_width(f32::INFINITY),
        );
        if !edit.has_focus()
            && !edit.lost_focus()
            && new_step.is_empty()
            && !ui.ctx().memory(|m| m.has_focus(edit.id))
        {
            edit.request_focus();
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let esc = ui.input(|i| i.key_pressed(Key::Escape));
        if edit.lost_focus() && enter && !new_step.trim().is_empty() {
            let id = pr.add_step(new_step, crate::project::SOURCE_PERSON);
            pr.set_step_status(&id, status);
            new_step.clear();
            edit.request_focus();
        } else if esc || (edit.lost_focus() && new_step.trim().is_empty()) {
            new_step.clear();
            toggle_flag(ui, adding_key);
        }
    });
    ui.add_space(6.0);
}

/// Room for a task's box, then its handle, in the gutter left of the list.
const BOX_W: f32 = 20.0;
const ROW_GUTTER: f32 = BOX_W + 14.0;
/// What a task's title keeps of its row at least before its theme is written at the end.
const THEME_END_ROOM: f32 = 180.0;

/// The gutter left of the row starting at the cursor, `height` tall: the page keeps that
/// space free for its blocks' handles (`BLOCK_GUTTER`).
fn row_gutter(ui: &mut egui::Ui, height: f32) -> egui::Ui {
    let at = ui.cursor().min;
    let mut side = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                at - egui::vec2(ROW_GUTTER, 0.0),
                at + egui::vec2(0.0, height),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    side.spacing_mut().item_spacing.x = 0.0;
    side
}

/// Where the pointer is over the row starting at the cursor, its gutter included.
fn row_zone(ui: &egui::Ui, height: f32) -> egui::Rect {
    let at = ui.cursor().min;
    egui::Rect::from_min_max(
        at - egui::vec2(ROW_GUTTER, 0.0),
        at + egui::vec2(ui.available_width(), height),
    )
}

/// The list: each theme's tasks under its heading (at the end of the row when it has a
/// single one), those of the filter and the search only. `inline`: the details of the task picked open under its row.
#[allow(clippy::too_many_arguments)]
fn task_list(
    ui: &mut egui::Ui,
    c: &Ctx,
    v: &mut View,
    pr: &Project,
    folder: &str,
    vers: &mut super::super::versions::Versions,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
    inline: bool,
) {
    let (page_id, t, ro) = (c.page_id, c.t, c.ro);
    let query = v.query.trim().to_string();
    let shown =
        |s: &Step| v.filter.keeps(s, c.me) && (query.is_empty() || matches_search(s, &query));
    let groups = step_groups(&pr.steps);
    let rows: Vec<(usize, usize)> = groups
        .iter()
        .enumerate()
        .flat_map(|(g, group)| group.open.iter().chain(&group.done).map(move |&i| (g, i)))
        .filter(|&(_, i)| shown(&pr.steps[i]))
        .collect();
    if pr.steps.is_empty() {
        ui.label(
            RichText::new(crate::tr!(
                "Aucune tâche. Ajoutez-en une, demandez des suggestions à l'IA, ou collez un texte à transformer en tâches.",
                "No task. Add one, ask the AI for suggestions, or paste a text to turn into tasks."
            ))
            .color(t.tertiary)
            .italics(),
        );
        return;
    }
    if rows.is_empty() {
        ui.label(
            RichText::new(crate::tr!(
                "Aucune tâche ici : changez de filtre ou de recherche.",
                "No task here: change the filter or the search."
            ))
            .color(t.tertiary)
            .italics(),
        );
        return;
    }
    // Put in order by dragging, only when the whole list of open tasks is shown.
    let movable_view = !ro && matches!(v.filter, Filter::Open | Filter::All) && query.is_empty();
    // A single group without a theme is a plain list: no heading.
    let headed = groups.iter().any(|g| g.theme.is_some());
    let open_groups = groups.iter().filter(|g| !g.open.is_empty()).count();
    let drag_key = egui::Id::unique(("step-drag", page_id));
    // (true, theme key) for a theme, (false, step id) for a step.
    let mut dragging: Option<(bool, String)> = ui.ctx().data(|d| d.get_temp(drag_key));
    let mut open_rows: Vec<(usize, String, egui::Rect)> = vec![];
    let mut blocks: Vec<(usize, egui::Rect)> = vec![];
    // The group of the last row, and whether it has a heading.
    let mut last_group: Option<(usize, bool)> = None;
    let ticking = !v.checked.is_empty();
    for (k, &(g, i)) in rows.iter().enumerate() {
        let group = &groups[g];
        let whole_held = dragging
            .as_ref()
            .is_some_and(|(whole, k)| *whole && *k == group.key());
        let theme_movable = movable_view && !group.open.is_empty() && open_groups > 1;
        // A theme with a single task here needs no heading: its name ends the task's row.
        let first = headed && last_group.map(|l| l.0) != Some(g);
        let alone = headed && first && rows.get(k + 1).is_none_or(|next| next.0 != g);
        if first && alone {
            // Apart from the theme above, whose tasks it doesn't belong to.
            if last_group.is_some_and(|l| l.1) {
                ui.add_space(2.0);
                card_rule(ui, t);
            }
        } else if first {
            if last_group.is_some() {
                ui.add_space(8.0);
            }
            let hot = ui.rect_contains_pointer(row_zone(ui, 20.0));
            let heading = ui.horizontal(|ui| {
                if !ro {
                    let mut side = row_gutter(ui, 18.0);
                    side.add_space(BOX_W);
                    let shown = theme_movable && (hot || whole_held);
                    let h = drag_handle(&mut side, 18.0, shown, whole_held, t);
                    if theme_movable {
                        if h.drag_started() {
                            dragging = Some((true, group.key()));
                        }
                        h.on_hover_text(crate::tr!(
                            "Glisser pour déplacer tout le thème",
                            "Drag to move the whole theme"
                        ));
                    }
                }
                ui.label(
                    RichText::new(
                        group
                            .theme
                            .as_deref()
                            .unwrap_or(crate::tr!("Sans thème", "No theme")),
                    )
                    .size(crate::app::style::SMALL)
                    .color(t.secondary),
                );
            });
            if !group.open.is_empty() {
                blocks.push((g, heading.response.rect));
            }
            ui.add_space(4.0);
        }
        if first {
            last_group = Some((g, !alone));
        }
        let end_theme = group.theme.as_deref().filter(|_| alone);
        let s = &pr.steps[i];
        let picked = v.selected.as_deref() == Some(s.id.as_str());
        let held = dragging
            .as_ref()
            .is_some_and(|(whole, id)| !*whole && *id == s.id);
        let bg = hover_begin(ui);
        // The pointer over this row: its handle shows only then (or while it is dragged).
        let hot = ui.rect_contains_pointer(row_zone(ui, 22.0));
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if !ro {
                // In the gutter left of the text, so that the tasks line up with the titles.
                // Ticked for a change of several at once: shown on hover, or once one is.
                let mut side = row_gutter(ui, 20.0);
                let mut on = v.checked.contains(&s.id);
                let (r, _) = side.allocate_exact_size(egui::vec2(BOX_W, 20.0), egui::Sense::hover());
                if ticking || hot || on {
                    let mut child = side.new_child(egui::UiBuilder::new().max_rect(r));
                    if child
                        .checkbox(&mut on, "")
                        .on_hover_text(crate::tr!(
                            "Sélectionner pour changer plusieurs tâches à la fois",
                            "Select to change several tasks at once"
                        ))
                        .changed()
                    {
                        if on {
                            v.checked.insert(s.id.clone());
                        } else {
                            v.checked.remove(&s.id);
                        }
                    }
                }
                // Alone in its theme, a task moves with it, between the other themes.
                let whole = group.open.len() == 1;
                let movable = s.status != StepStatus::Done
                    && if whole { theme_movable } else { movable_view };
                let held = if whole { whole_held } else { held };
                let h = drag_handle(&mut side, 20.0, movable && (hot || held), held, t);
                if movable {
                    if h.drag_started() {
                        dragging = Some(if whole {
                            (true, group.key())
                        } else {
                            (false, s.id.clone())
                        });
                    }
                    h.on_hover_text(crate::tr!(
                        "Glisser pour changer l'ordre",
                        "Drag to change the order"
                    ));
                }
            }
            if step_icon(ui, &s.id, s.status, t)
                .on_hover_text(crate::trf!(
                    "{} — cliquer pour passer à l'état suivant",
                    "{} — click for the next state",
                    s.status.label()
                ))
                .clicked()
                && !ro
            {
                changes.push(Change::Cycle(s.id.clone()));
            }
            // The tags and the button, measured first so the title takes what is left.
            let launch = c.launch(s);
            let tags_w = row_tags_width(ui, s, c);
            let launch_w = match launch {
                Some(true) => MY_STEP_LAUNCH_W,
                Some(false) => STEP_LAUNCH_W,
                None => 0.0,
            };
            let theme = end_theme.map(|name| {
                ui.painter().layout_no_wrap(
                    name.to_string(),
                    FontId::proportional(crate::app::style::SMALL),
                    t.secondary,
                )
            });
            // Only where the title keeps enough room to be read.
            let theme = theme.filter(|g| {
                ui.available_width() - tags_w - launch_w - g.size().x > THEME_END_ROOM
            });
            let theme_w = theme.as_ref().map_or(0.0, |g| g.size().x + 8.0);
            let room = (ui.available_width() - tags_w - launch_w - theme_w - 8.0).max(60.0);
            let color = if s.status == StepStatus::Done {
                t.tertiary
            } else {
                t.text
            };
            let text = split_theme(&s.title).1;
            let mut job = super::super::rich::inline_job(text, TEXT, color, picked, faces::Faces::OURS);
            if s.status == StepStatus::Done {
                for sec in job.sections.iter_mut() {
                    sec.format.strikethrough = egui::Stroke::new(1.0, color);
                }
            }
            let title = step_line(ui, job, room);
            if title.clicked() {
                v.selected = if picked { None } else { Some(s.id.clone()) };
            }
            if !ro {
                let near: Vec<String> = group.open.iter().map(|&i| pr.steps[i].id.clone()).collect();
                let popup = egui::Popup::context_menu(&title);
                let asked = crate::app::parts::kit::menu::show_in(popup, |m| {
                    menu::rows(m, c, s, &near, folder, actions, changes)
                });
                if asked.is_some_and(|r| r.inner) {
                    v.selected = Some(s.id.clone());
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(g) = theme {
                    ui.label(g);
                }
                if let Some(mine) = launch {
                    launch_button(ui, c, s, mine, folder, actions);
                }
                row_tags(ui, s, pr, c);
            });
            title
        });
        // The sessions at work on this task, right under it: part of its row.
        let mut row_rect = row.response.rect;
        for live in c.sessions.iter().filter(|x| x.step == s.id) {
            let indent = 20.0;
            let line = ui.scope(|ui| step_session_line(ui, live, indent, t));
            row_rect = row_rect.union(line.response.rect);
            if line.inner {
                actions.push(Action::WatchRun(live.run.clone()));
            }
        }
        if picked {
            ui.painter().rect_filled(
                row_rect.expand2(egui::vec2(6.0, 2.0)),
                7.0,
                BLUE.gamma_multiply(0.07),
            );
        }
        hover_end(ui, bg, row_rect, egui::Id::unique(("step-row", &s.id)), t);
        let moving = dragging.as_ref().is_some_and(|(whole, k)| {
            if *whole {
                *k == group.key()
            } else {
                *k == s.id
            }
        });
        if moving {
            ui.painter().rect_filled(
                row_rect.expand2(egui::vec2(6.0, 2.0)),
                6.0,
                BLUE.gamma_multiply(0.08),
            );
        }
        if s.status != StepStatus::Done {
            open_rows.push((g, s.id.clone(), row_rect));
            match blocks.last_mut().filter(|b| b.0 == g) {
                Some((_, block)) => *block = block.union(row_rect),
                // Without a heading, the row stands for its theme.
                None => blocks.push((g, row_rect)),
            }
        }
        ui.add_space(6.0);
        if inline && picked {
            let id = s.id.clone();
            ui.add_space(2.0);
            panel_frame(ui, t, |ui| {
                task_panel(ui, c, v, pr, &id, folder, vers, actions, changes);
            });
            ui.add_space(6.0);
        }
    }
    // While dragging: a line where the task would land; it moves there on release. A task
    // stays among its theme's rows; a theme goes between the other themes.
    if let Some((whole, d)) = dragging.clone() {
        let released = ui.input(|i| i.pointer.any_released() || !i.pointer.primary_down());
        let own = open_rows.iter().find(|r| r.1 == d).map(|r| r.0);
        let places: Vec<(usize, &str, egui::Rect)> = if whole {
            blocks.iter().map(|&(g, r)| (g, "", r)).collect()
        } else {
            open_rows
                .iter()
                .filter(|r| Some(r.0) == own)
                .map(|(g, id, r)| (*g, id.as_str(), *r))
                .collect()
        };
        if let (Some(pos), Some(last)) = (ui.ctx().pointer_latest_pos(), places.last()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let target = places.iter().find(|p| pos.y < p.2.center().y);
            let y = target.map_or(last.2.bottom() + 1.0, |p| p.2.top() - 1.0);
            let x = ui.max_rect().x_range();
            ui.painter().hline(x, y, egui::Stroke::new(2.0, BLUE));
            if released && whole {
                let ids = |g: usize| -> Vec<String> {
                    groups[g]
                        .open
                        .iter()
                        .map(|&i| pr.steps[i].id.clone())
                        .collect()
                };
                let from = blocks.iter().find(|b| groups[b.0].key() == d).map(|b| b.0);
                if let Some(from) = from.filter(|&f| target.is_none_or(|p| p.0 != f)) {
                    // Before the target theme's first open task, as stored.
                    let before = target.map(|p| ids(p.0).swap_remove(0));
                    changes.push(Change::MoveTheme(ids(from), before));
                }
            } else if let Some(own) = own.filter(|_| released) {
                let ids: Vec<String> = groups[own]
                    .open
                    .iter()
                    .map(|&i| pr.steps[i].id.clone())
                    .collect();
                changes.push(Change::Reorder(order_with(&ids, &d, target.map(|p| p.1))));
            }
        }
        if released {
            dragging = None;
        }
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|data| match &dragging {
        Some(d) => {
            data.insert_temp(drag_key, d.clone());
        }
        None => data.remove::<(bool, String)>(drag_key),
    });
}

/// What can end a task's row, in the order drawn from the right.
#[derive(Debug, Clone, Copy, PartialEq)]
enum RowTag {
    /// The person responsible: their avatar.
    Face,
    /// The AI it is entrusted to: a dot of its colour and its name.
    Ai(crate::auto::Agent),
    /// The last session sent on it stopped blocked.
    Blocked,
    /// The Security team sent it back (`teams::send_back`).
    SentBack,
    /// Its due day; `true` once it is past.
    Due(bool),
    /// High (`true`) or low priority.
    Priority(bool),
    /// The branch it is done on.
    Branch,
}

/// The tags of task `s`'s row, from the right: the person responsible's avatar, the AI's
/// pill, then (in quiet grey text) blocked, due day, priority and branch.
fn row_tag_list(s: &Step, c: &Ctx) -> Vec<RowTag> {
    let open = s.status != StepStatus::Done;
    let mut tags = vec![];
    if !s.assignee.is_empty() {
        tags.push(RowTag::Face);
    }
    // Someone else's task: its AI is their choice, nothing of ours shows on it.
    if let Some(ag) = s.agent.filter(|_| open && !s.ai_reserved_from(c.me)) {
        tags.push(RowTag::Ai(ag));
    }
    if open && !s.blocked.is_empty() {
        tags.push(RowTag::Blocked);
    }
    if open && s.sent_back.is_some() {
        tags.push(RowTag::SentBack);
    }
    if open && !s.due.is_empty() {
        let late = s.due.as_str() < crate::auto::local_day(crate::model::now_ms()).as_str();
        tags.push(RowTag::Due(late));
    }
    // Only the high priority shows: a lone ↓ at the end of a row said little.
    if open && s.priority == StepPriority::High {
        tags.push(RowTag::Priority(true));
    }
    if !s.branch.is_empty() {
        tags.push(RowTag::Branch);
    }
    tags
}

/// The text of a tag (none for the avatar).
fn row_tag_text(tag: RowTag, s: &Step) -> String {
    match tag {
        RowTag::Face => String::new(),
        RowTag::Ai(ag) => ag.short_name().to_string(),
        RowTag::Blocked => crate::tr!("Bloquée", "Blocked").to_string(),
        RowTag::SentBack => crate::tr!("Renvoyée", "Sent back").to_string(),
        RowTag::Due(_) => day_short(&s.due),
        RowTag::Priority(high) => if high { "↑" } else { "↓" }.to_string(),
        RowTag::Branch => format!("⎇ {}", short_branch(&s.branch)),
    }
}

/// Room around a tag's text: the avatar's whole width, the AI pill's dot and padding, the
/// plain text's padding.
fn row_tag_pad(tag: RowTag) -> f32 {
    match tag {
        RowTag::Face => 18.0,
        RowTag::Ai(_) => 20.0,
        _ => 8.0,
    }
}

/// The tags at the end of a task's row (`row_tag_list`), in a right-to-left layout.
fn row_tags(ui: &mut egui::Ui, s: &Step, pr: &Project, c: &Ctx) {
    for tag in row_tag_list(s, c) {
        row_tag(ui, tag, s, pr, c);
    }
}

/// One tag of a task, on its row or its card.
fn row_tag(ui: &mut egui::Ui, tag: RowTag, s: &Step, pr: &Project, c: &Ctx) {
    let t = c.t;
    let text = row_tag_text(tag, s);
    match tag {
        RowTag::Face => assignee_face(ui, &pr.members, &s.assignee, c.me, t),
        RowTag::Ai(ag) => {
            let (r, g, b) = ag.ai().accent();
            let said = crate::trf!("Confiée à {}", "Entrusted to {}", ag.label());
            ai_pill(ui, &text, Color32::from_rgb(r, g, b), &said, t);
        }
        // Why, on hover.
        RowTag::Blocked => {
            quiet_tag(ui, &text, ORANGE, t).on_hover_text(&s.blocked);
        }
        RowTag::SentBack => {
            let why = s.sent_back.as_ref().map_or("", |b| b.reason.as_str());
            quiet_tag(ui, &text, crate::app::style::palette::SENT_BACK, t).on_hover_text(why);
        }
        RowTag::Due(late) => {
            let color = if late { RED } else { t.secondary };
            quiet_tag(ui, &text, color, t).on_hover_text(if late {
                crate::trf!("En retard : prévue pour le {}", "Late: due {}", s.due)
            } else {
                crate::trf!("Prévue pour le {}", "Due {}", s.due)
            });
        }
        // In ink: red means an error or something that can't be undone. The word on
        // hover and for a screen reader.
        RowTag::Priority(high) => {
            let color = if high { t.text } else { t.tertiary };
            let said = crate::trf!(
                "Priorité {}",
                "Priority {}",
                s.priority.label().to_lowercase()
            );
            quiet_tag_said(ui, &text, &said, color, t).on_hover_text(&said);
        }
        RowTag::Branch => {
            quiet_tag(ui, &text, t.tertiary, t).on_hover_text(crate::trf!(
                "Faite sur la branche « {} » : lancée seule, fusionnée dans cette branche",
                "Done on the branch « {} »: started alone, merged into that branch",
                s.branch
            ));
        }
    }
}

/// A tag of a task's row as plain small text in `color`, a light background on hover.
fn quiet_tag(ui: &mut egui::Ui, text: &str, color: Color32, t: &Tone) -> egui::Response {
    quiet_tag_said(ui, text, text, color, t)
}

/// `quiet_tag`, named `said` for a screen reader (when `text` is only a sign).
fn quiet_tag_said(
    ui: &mut egui::Ui,
    text: &str,
    said: &str,
    color: Color32,
    t: &Tone,
) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(12.0), color);
    let (rect, resp) =
        ui.allocate_exact_size(g.size() + egui::vec2(8.0, 6.0), egui::Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.hover);
    }
    ui.painter()
        .galley(rect.min + egui::vec2(4.0, 3.0), g, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, said));
    resp
}

/// The AI a task is entrusted to: a dot of its colour and its short name in grey, as the
/// project's status pill; `said` (« Confiée à … ») on hover and for screen readers.
fn ai_pill(ui: &mut egui::Ui, name: &str, accent: Color32, said: &str, t: &Tone) {
    let g = ui
        .painter()
        .layout_no_wrap(name.to_string(), FontId::proportional(12.0), t.secondary);
    let (rect, resp) =
        ui.allocate_exact_size(g.size() + egui::vec2(20.0, 6.0), egui::Sense::hover());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 6.0, t.hover);
    }
    p.circle_filled(egui::pos2(rect.left() + 8.0, rect.center().y), 3.5, accent);
    p.galley(
        egui::pos2(rect.left() + 15.0, rect.center().y - g.size().y / 2.0),
        g,
        t.secondary,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, said));
    resp.on_hover_text(said);
}

/// The room `row_tags` takes, measured the same way, so the title stops before them.
fn row_tags_width(ui: &egui::Ui, s: &Step, c: &Ctx) -> f32 {
    row_tag_list(s, c)
        .into_iter()
        .map(|tag| {
            let text = row_tag_text(tag, s);
            let w = if text.is_empty() {
                0.0
            } else {
                ui.painter()
                    .layout_no_wrap(text, FontId::proportional(12.0), Color32::WHITE)
                    .size()
                    .x
            };
            // The tags' spacing in the row, 4 points.
            w + row_tag_pad(tag) + 4.0
        })
        .sum()
}

/// A branch's name cut to fit a tag: « feature/une-très-longue… ».
fn short_branch(b: &str) -> String {
    crate::richtext::one_line(b, 22)
}

/// « 2026-12-24 » as « 24/12 » (with the year when it isn't this one).
pub(super) fn day_short(day: &str) -> String {
    let this_year = crate::auto::local_day(crate::model::now_ms());
    match (day.get(0..4), day.get(5..7), day.get(8..10)) {
        (Some(y), Some(m), Some(d)) if this_year.starts_with(y) => format!("{d}/{m}"),
        (Some(y), Some(m), Some(d)) => format!("{d}/{m}/{y}"),
        _ => day.to_string(),
    }
}

/// « Lancer » (or « Lancer avec mon IA ») for task `s`, greyed with why when it can't.
fn launch_button(
    ui: &mut egui::Ui,
    c: &Ctx,
    s: &Step,
    mine: bool,
    folder: &str,
    actions: &mut Vec<Action>,
) {
    let held = s.held_by_other_computer(&crate::store::computer_id(), crate::model::now_ms());
    let waits = c.waits(s);
    let why = waits
        .as_deref()
        .or_else(|| step_launch_block(c.can_launch, !folder.is_empty(), held));
    let label = if mine {
        crate::tr!("Lancer avec mon IA", "Start with my AI")
    } else {
        crate::tr!("Lancer", "Start")
    };
    let agent = s.agent.filter(|_| !s.ai_reserved_from(c.me));
    let mut how = match agent {
        Some(ag) => crate::trf!(
            "Lancer {} sur cette tâche seule, avec les réglages de ce projet.",
            "Start {} on this task alone, with this project's settings.",
            ag.label()
        ),
        None => crate::tr!(
            "Lancer sur cette tâche seule l'IA choisie dans les réglages de lancement de ce projet, sur cet ordinateur.",
            "Start the AI chosen in this project's launch settings, on this computer, on this task alone."
        )
        .to_string(),
    };
    if !s.branch.is_empty() {
        how.push_str(&crate::trf!(
            " Elle part de la branche « {} » et son travail y sera fusionné.",
            " It starts from the branch « {} » and its work will be merged into it.",
            s.branch
        ));
    }
    let r = ui
        .add_enabled(
            why.is_none(),
            egui::Button::new(RichText::new(label).size(12.0)).small(),
        )
        .on_disabled_hover_text(why.unwrap_or_default())
        .on_hover_text(how);
    if r.clicked() {
        actions.push(Action::LaunchStep(c.page_id.to_string(), s.id.clone()));
    }
}

/// The frame of the details panel.
fn panel_frame(ui: &mut egui::Ui, t: &Tone, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(t.hover.gamma_multiply(0.5))
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// The details of task `id`: its title and description to edit, its state, AI, person,
/// branch, priority and day, why it is blocked, its sessions, and the way to start or
/// delete it.
#[allow(clippy::too_many_arguments)]
fn task_panel(
    ui: &mut egui::Ui,
    c: &Ctx,
    v: &mut View,
    pr: &Project,
    id: &str,
    folder: &str,
    vers: &mut super::super::versions::Versions,
    actions: &mut Vec<Action>,
    changes: &mut Vec<Change>,
) {
    let (t, ro) = (c.t, c.ro);
    let Some(s) = pr.steps.iter().find(|s| s.id == id) else {
        return;
    };
    let open = s.status != StepStatus::Done;
    // The title, and a cross to close.
    ui.horizontal_top(|ui| {
        let room = ui.available_width() - 26.0;
        ui.allocate_ui_with_layout(
            egui::vec2(room, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(room);
                if ro {
                    ui.add(
                        egui::Label::new(RichText::new(&s.title).size(15.0).strong().color(t.text))
                            .wrap(),
                    );
                } else if let Some(text) = edit_text(
                    ui,
                    ("task-title", id),
                    &s.title,
                    false,
                    crate::tr!("Titre de la tâche", "Task title"),
                    15.0,
                ) && !text.trim().is_empty()
                {
                    changes.push(Change::Title(id.to_string(), text));
                }
            },
        );
        if icons::delete_cross(
            ui,
            20.0,
            t.tertiary,
            t.text,
            t.selected,
            crate::tr!("Fermer le détail", "Close the details"),
        )
        .clicked()
        {
            v.selected = None;
        }
    });
    ui.add_space(6.0);
    // The state, as three choices.
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("État", "State"), t);
        ui.add_enabled_ui(!ro, |ui| {
            for st in StepStatus::ALL {
                if ui
                    .selectable_label(s.status == st, RichText::new(st.label()).size(12.5))
                    .clicked()
                    && s.status != st
                {
                    changes.push(Change::Status(vec![id.to_string()], st));
                }
            }
        });
    });
    if !ro && open {
        // The AI: the responsible person's choice when it isn't us.
        if s.ai_reserved_from(c.me) {
            let line = match assignee_name(&pr.members, &s.assignee, c.me) {
                Some(name) => crate::trf!(
                    "IA au choix de {name}, responsable de la tâche",
                    "AI chosen by {name}, responsible for the task"
                ),
                None => crate::tr!(
                    "IA au choix de la personne responsable de la tâche",
                    "AI chosen by the person responsible for the task"
                )
                .to_string(),
            };
            ui.label(RichText::new(line).size(12.0).color(t.tertiary));
        } else {
            let (mut a, mut m) = (s.agent, s.model.clone());
            step_assign_pick(ui, id, &mut a, &mut m, t);
            if a != s.agent || m != s.model {
                changes.push(Change::Assign(vec![id.to_string()], a, m));
            }
            if let Some(line) = c.planned_line(s) {
                ui.add(egui::Label::new(RichText::new(line).size(12.0).color(t.tertiary)).wrap());
            }
            if let Some(line) = skills_not_given(s, c.teams) {
                ui.add(egui::Label::new(RichText::new(line).size(12.0).color(ORANGE)).wrap());
            }
        }
        // The person responsible: only where there is someone to name, or a name to take off.
        let people = pr.members.iter().any(|m| m.ai.is_empty());
        if people || !s.assignee.is_empty() {
            let mut who = s.assignee.clone();
            step_assignee_pick(ui, id, &pr.members, c.me, &mut who, t);
            if who != s.assignee {
                changes.push(Change::Assignee(id.to_string(), who));
            }
        }
        // The team: only where the space has some.
        if !c.teams.is_empty() {
            let mut team = s.team_id.clone();
            team_pick(ui, ("task-team", id), c.teams, &mut team, t);
            if team != s.team_id {
                changes.push(Change::Team(id.to_string(), team));
            }
            let role = pr.role_of(c.me);
            waiting_line(ui, pr, c.teams, s, role, t);
            if crate::teams::can_send_back(pr, s)
                && role.may_veto()
                && let Some(why) = veto_field(ui, pr, c.teams, s, t)
            {
                changes.push(Change::SendBack(id.to_string(), why));
            }
        }
    }
    if !ro && open {
        // The branch: only for a project in a repository.
        if let Some(names) = (!folder.is_empty())
            .then(|| vers.branch_names(folder, ui.ctx()))
            .flatten()
        {
            let mut b = s.branch.clone();
            branch_pick(ui, ("task-branch", id), &names, &mut b, t);
            if b != s.branch {
                changes.push(Change::Branch(vec![id.to_string()], b));
            }
        }
        let mut p = s.priority;
        priority_pick(ui, ("task-priority", id), &mut p, t);
        if p != s.priority {
            changes.push(Change::Priority(vec![id.to_string()], p));
        }
        if let Some(day) = due_field(ui, id, &s.due, t) {
            changes.push(Change::Due(id.to_string(), day));
        }
    } else if !s.branch.is_empty() {
        ui.label(
            RichText::new(crate::trf!("Branche : {}", "Branch: {}", s.branch))
                .size(12.5)
                .color(t.secondary),
        );
    }
    if open && !s.blocked.is_empty() {
        ui.add_space(4.0);
        let why = crate::trf!("Bloquée : {}", "Blocked: {}", s.blocked);
        ui.add(egui::Label::new(RichText::new(why).size(12.5).color(ORANGE)).wrap());
    }
    if let Some(b) = s.sent_back.as_ref().filter(|_| open) {
        ui.add_space(4.0);
        let by = if b.by.is_empty() {
            String::new()
        } else {
            format!(" ({})", b.by)
        };
        let why = crate::trf!(
            "Renvoyée par {}{by} : {}",
            "Sent back by {}{by}: {}",
            b.sender_name(),
            b.reason
        );
        let red = crate::app::style::palette::SENT_BACK;
        ui.add(egui::Label::new(RichText::new(why).size(12.5).color(red)).wrap());
    }
    // The details.
    ui.add_space(8.0);
    ui.label(
        RichText::new(crate::tr!("Description", "Description"))
            .size(12.5)
            .color(t.tertiary),
    );
    if ro {
        let text = if s.description.is_empty() {
            crate::tr!("Aucune", "None")
        } else {
            s.description.as_str()
        };
        ui.add(egui::Label::new(RichText::new(text).size(13.0).color(t.secondary)).wrap());
    } else if let Some(text) = edit_text(
        ui,
        ("task-description", id),
        &s.description,
        true,
        crate::tr!(
            "Le détail : où, quoi, le résultat attendu… L'IA le lit avec le titre.",
            "The details: where, what, the expected result… The AI reads it with the title."
        ),
        13.0,
    ) {
        changes.push(Change::Description(id.to_string(), text));
    }
    if !s.images.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new(crate::tr!("Images", "Pictures")).size(12.5).color(t.tertiary));
        task_pictures::details(ui, &s.images);
    }
    // The mockup its team follows.
    if !pr.mockups_for(s).is_empty() {
        ui.add_space(8.0);
        ui.label(
            RichText::new(crate::tr!("Maquette choisie", "Mockup chosen"))
                .size(12.5)
                .color(t.tertiary),
        );
        let mut seen = crate::app::mockup_choice::followed(ui, c.page_id, pr, s);
        if s.awaiting_merge() || !s.compared.is_empty() {
            ui.add_space(6.0);
            seen = crate::app::mockup_choice::before_merge(ui, pr, s).or(seen);
        }
        if let Some(step) = seen {
            actions.push(Action::ShowMockups(c.page_id.to_string(), step));
        }
    }
    // Where it comes from.
    let held = s.held_by_other_computer(&crate::store::computer_id(), crate::model::now_ms());
    let by = if s.source.is_empty() {
        String::new()
    } else {
        crate::trf!(
            "ajoutée par {} · {}",
            "added by {} · {}",
            s.source,
            relative_time(s.created)
        )
    };
    let from = if s.received {
        crate::tr!(
            "reçue d'un autre membre du projet",
            "received from another member of the project"
        )
    } else {
        ""
    };
    let hold = if held {
        crate::tr!(
            "en cours par une IA d'un autre ordinateur",
            "in progress by an AI on another computer"
        )
    } else {
        ""
    };
    let line = [by.as_str(), from, hold]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if !line.is_empty() {
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(line).size(12.0).color(t.tertiary)).wrap());
    }
    // Its sessions: at work now, then those that ran on it.
    let past: Vec<&StepRun> = c.runs.iter().filter(|r| r.concerns(s)).take(8).collect();
    let live: Vec<&StepSession> = c.sessions.iter().filter(|x| x.step == s.id).collect();
    if !past.is_empty() || !live.is_empty() {
        ui.add_space(8.0);
        ui.label(
            RichText::new(crate::tr!("Sessions", "Sessions"))
                .size(12.5)
                .color(t.tertiary),
        );
        for x in live {
            let line = ui.scope(|ui| step_session_line(ui, x, 0.0, t));
            if line.inner {
                actions.push(Action::WatchRun(x.run.clone()));
            }
        }
        for r in past {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let when = format!(
                    "{} {}",
                    crate::auto::local_day(r.started),
                    crate::auto::hm(r.started)
                );
                ui.label(RichText::new(when).size(12.0).color(t.tertiary));
                ui.label(
                    RichText::new(format!("{} · {}", r.tool, r.outcome))
                        .size(12.0)
                        .color(t.secondary),
                );
                if let Some(rep) = &r.report
                    && quiet_link(ui, crate::tr!("Rapport", "Report"), t).clicked()
                {
                    actions.push(Action::Open(rep.clone()));
                }
            });
        }
    }
    // Delete it (« Lancer » is on its row, beside).
    if !ro {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let confirm_key = ("task-delete", id);
            if flag(ui, confirm_key) {
                if ui
                    .add(
                        egui::Label::new(
                            RichText::new(crate::tr!(
                                "Confirmer la suppression",
                                "Confirm deletion"
                            ))
                            .size(12.5)
                            .color(RED),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    toggle_flag(ui, confirm_key);
                    changes.push(Change::Remove(vec![id.to_string()]));
                }
                if quiet_link(ui, crate::tr!("Annuler", "Cancel"), t).clicked() {
                    toggle_flag(ui, confirm_key);
                }
            } else if quiet_link(ui, crate::tr!("Supprimer la tâche", "Delete the task"), t)
                .clicked()
            {
                toggle_flag(ui, confirm_key);
            }
        });
    }
}

/// A text kept while it is typed, given back once the field is left with a change (Enter
/// too, for a one-line one; Escape gives the text back as it was).
fn edit_text(
    ui: &mut egui::Ui,
    key: (&str, &str),
    current: &str,
    multiline: bool,
    hint: &str,
    size: f32,
) -> Option<String> {
    let id = egui::Id::unique(key);
    let mut draft: String = ui
        .ctx()
        .data(|d| d.get_temp(id))
        .unwrap_or_else(|| current.to_string());
    let edit = if multiline {
        egui::TextEdit::multiline(&mut draft).desired_rows(3)
    } else {
        // The title wraps too: a long one is read whole.
        egui::TextEdit::multiline(&mut draft).desired_rows(1)
    };
    let r = ui.add(
        edit.id(id.with("field"))
            .hint_text(faces::hint(ui, hint))
            .font(faces::Faces::OURS.text(size))
            .desired_width(f32::INFINITY),
    );
    let esc = ui.input(|i| i.key_pressed(Key::Escape));
    // Enter ends a title (the line break it typed is dropped).
    let enter = !multiline && r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if !multiline {
        draft = draft.replace(['\n', '\r'], " ");
    }
    if r.has_focus() && esc {
        ui.ctx().data_mut(|d| d.remove::<String>(id));
        r.surrender_focus();
        return None;
    }
    if enter {
        r.surrender_focus();
    }
    if r.lost_focus() || enter {
        ui.ctx().data_mut(|d| d.remove::<String>(id));
        let text = draft.trim().to_string();
        return (text != current.trim()).then_some(text);
    }
    if r.has_focus() {
        ui.ctx().data_mut(|d| d.insert_temp(id, draft));
    } else {
        ui.ctx().data_mut(|d| d.remove::<String>(id));
    }
    None
}

/// « Branche »: the folder's own (the default), or one of the repository's, here or on the
/// remote. `names`: (the one checked out, local ones, remote-only ones).
fn branch_pick(
    ui: &mut egui::Ui,
    key: (&str, &str),
    names: &(String, Vec<String>, Vec<String>),
    branch: &mut String,
    t: &Tone,
) {
    let (current, local, remote) = names;
    let folders = crate::trf!("Celle du dossier ({current})", "The folder's ({current})");
    let shown = if branch.is_empty() {
        folders.clone()
    } else {
        branch.clone()
    };
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Branche", "Branch"), t);
        egui::ComboBox::from_id_salt(key)
            .selected_text(RichText::new(shown).size(12.0))
            .width(FIELD_W)
            .show_ui(ui, |ui| {
                ui.set_min_width(220.0);
                if ui
                    .add(egui::Button::selectable(branch.is_empty(), folders.as_str()))
                    .on_hover_text(crate::tr!(
                        "La tâche suit la branche ouverte dans le dossier du projet, comme les autres.",
                        "The task follows the branch checked out in the project's folder, like the others."
                    ))
                    .clicked()
                {
                    branch.clear();
                }
                ui.separator();
                for b in local.iter().chain(remote) {
                    let label = if remote.contains(b) {
                        crate::trf!("{b} (distante)", "{b} (remote)")
                    } else {
                        b.clone()
                    };
                    if ui
                        .add(egui::Button::selectable(*branch == *b, label))
                        .clicked()
                    {
                        *branch = b.clone();
                    }
                }
                // Kept even when it no longer exists, so it can be seen and changed.
                if !branch.is_empty() && !local.contains(branch) && !remote.contains(branch) {
                    let _ = ui.add(egui::Button::selectable(
                        true,
                        crate::trf!("{} (introuvable)", "{} (not found)", branch),
                    ));
                }
            })
            .response
            .on_hover_text(crate::tr!(
                "La branche où se fait la tâche : la session part de cette branche et son travail y est fusionné. Une tâche sur sa propre branche se lance seule, jamais avec la session de tout le projet.",
                "The branch the task is done on: the session starts from that branch and its work is merged into it. A task on its own branch is started alone, never with the session on the whole project."
            ));
    });
}

/// « Priorité »: high, normal or low.
fn priority_pick(ui: &mut egui::Ui, key: (&str, &str), p: &mut StepPriority, t: &Tone) {
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Priorité", "Priority"), t);
        egui::ComboBox::from_id_salt(key)
            .selected_text(RichText::new(p.label()).size(12.0))
            .width(FIELD_W)
            .show_ui(ui, |ui| {
                for x in StepPriority::ALL {
                    ui.selectable_value(p, x, x.label());
                }
            })
            .response
            .on_hover_text(crate::tr!(
                "Une tâche de priorité haute est signalée sur sa ligne et à l'IA.",
                "A high-priority task is flagged on its row and to the AI."
            ));
    });
}

/// « Équipe »: one of the space's `teams`, or none. A team the space no longer has reads
/// as none.
fn team_pick(
    ui: &mut egui::Ui,
    key: (&str, &str),
    teams: &[crate::model::Team],
    team: &mut Option<String>,
    t: &Tone,
) {
    let none = crate::tr!("Aucune", "None");
    let shown = match team.as_deref() {
        // Its teams have finished (`teams::finish`); choosing a team gives it back to one.
        Some(crate::teams::MERGE) => crate::tr!("Fusion", "Merge"),
        _ => teams
            .iter()
            .find(|x| team.as_deref() == Some(x.id.as_str()))
            .map_or(none, |x| x.name.as_str()),
    };
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Équipe", "Team"), t);
        egui::ComboBox::from_id_salt(key)
            .selected_text(RichText::new(shown).size(12.0))
            .width(FIELD_W)
            .show_ui(ui, |ui| {
                ui.selectable_value(team, None, none);
                for x in teams {
                    ui.selectable_value(team, Some(x.id.clone()), x.name.as_str());
                }
            })
            .response
            .on_hover_text(crate::tr!(
                "L'équipe de l'espace qui s'occupe de cette tâche.",
                "The team of the space that takes care of this task."
            ));
    });
}

/// What step `s` waits for: the sub-tasks before it, or the merge, which is the manager's.
/// Nothing for another step.
fn waiting_line(
    ui: &mut egui::Ui,
    pr: &Project,
    teams: &[crate::model::Team],
    s: &Step,
    role: crate::team::Role,
    t: &Tone,
) {
    if let Some(waits) = crate::teams::waits_for(pr, s, teams) {
        ui.label(RichText::new(waits_line(&waits)).size(12.0).color(t.secondary));
    }
    if s.awaiting_merge() && s.sent_back.is_some() {
        ui.label(
            RichText::new(crate::tr!(
                "Renvoyée par la Sécurité : pas de fusion tant que l'équipe à qui elle a été renvoyée ne l'a pas reprise et finie.",
                "Sent back by Security: no merge until the team it went back to has taken it up and finished it."
            ))
            .size(12.0)
            .color(RED),
        );
    } else if s.awaiting_merge() {
        ui.label(
            RichText::new(if role.may_merge() {
                crate::tr!(
                    "Les équipes ont fini : elle attend la fusion sur main, que seul le manager fait (« Terminé » quand c'est fait).",
                    "The teams have finished: it waits for the merge on main, which only the manager does (« Done » once it is)."
                )
            } else {
                crate::tr!(
                    "Les équipes ont fini : elle attend la fusion sur main. Seul un manager de l'espace la termine.",
                    "The teams have finished: it waits for the merge on main. Only a manager of the space finishes it."
                )
            })
            .size(12.0)
            .color(t.secondary),
        );
    }
}

/// The Security team's veto (`teams::send_back`), for a task at its stage or waiting for
/// the merge, or for a sub-task at Tests' too: « Renvoyer à <équipe>… » opens a field for
/// why; Some: the reason, sent.
fn veto_field(
    ui: &mut egui::Ui,
    pr: &Project,
    teams: &[crate::model::Team],
    s: &Step,
    t: &Tone,
) -> Option<String> {
    let id = s.id.as_str();
    let team = crate::teams::goes_back_to(pr, s, teams)?;
    let key = ("task-veto", id);
    if !flag(ui, key) {
        let label = crate::trf!("Renvoyer à {team}…", "Send back to {team}…");
        let says = if pr.group_of(s).is_some() {
            crate::tr!(
                "Le travail est refusé, avec le motif : il est à refaire, puis les sous-tâches qui le suivent, dans l'ordre. Pas de fusion avant.",
                "The work is refused, with the reason: it is to do again, then the sub-tasks that follow it, in order. No merge before that."
            )
        } else {
            crate::tr!(
                "Le droit de veto de l'équipe Sécurité : la tâche revient à faire, avec le motif, et ne peut pas être fusionnée avant d'être reprise.",
                "The Security team's veto: the task goes back to do, with the reason, and can't be merged before it is taken up again."
            )
        };
        ui.horizontal(|ui| {
            if quiet_link(ui, &label, t)
                .on_hover_text(says)
                .clicked()
            {
                toggle_flag(ui, key);
            }
        });
        return None;
    }
    let draft_id = veto_why_id(id);
    let mut draft: String = ui.ctx().data(|d| d.get_temp(draft_id)).unwrap_or_default();
    let mut sent = None;
    ui.add_space(4.0);
    ui.add(
        egui::TextEdit::multiline(&mut draft)
            .id(draft_id.with("field"))
            .desired_rows(2)
            .hint_text(faces::hint(ui, crate::tr!(
                "Le motif : ce qui ne va pas, ce qu'il faut corriger…",
                "The reason: what is wrong, what to fix…"
            )))
            .font(faces::Faces::OURS.text(12.5))
            .desired_width(f32::INFINITY),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let ok = !draft.trim().is_empty();
        let send = crate::trf!("Renvoyer à {team}", "Send back to {team}");
        let word = RichText::new(send).size(12.5).color(if ok { RED } else { t.tertiary });
        let r = ui.add_enabled(ok, egui::Label::new(word).sense(egui::Sense::click()));
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            sent = Some(draft.trim().to_string());
        }
        if quiet_link(ui, crate::tr!("Annuler", "Cancel"), t).clicked() || sent.is_some() {
            toggle_flag(ui, key);
            draft.clear();
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
    sent
}

/// « Échéance »: a day typed « AAAA-MM-JJ », or today, or none. Some: the day to keep
/// (empty: none).
fn due_field(ui: &mut egui::Ui, id: &str, due: &str, t: &Tone) -> Option<String> {
    let mut out = None;
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Échéance", "Due"), t);
        let key = egui::Id::unique(("task-due", id));
        let mut draft: String = ui
            .ctx()
            .data(|d| d.get_temp(key))
            .unwrap_or_else(|| due.to_string());
        let ok = draft.trim().is_empty() || crate::project::is_day(draft.trim());
        let r = ui.add(
            egui::TextEdit::singleline(&mut draft)
                .id(key.with("field"))
                .hint_text(faces::hint(ui, crate::tr!("AAAA-MM-JJ", "YYYY-MM-DD")))
                .desired_width(100.0)
                .text_color_opt((!ok).then_some(RED))
                .font(faces::Faces::OURS.text(12.5)),
        );
        if r.lost_focus() {
            if ok && draft.trim() != due {
                out = Some(draft.trim().to_string());
            }
            ui.ctx().data_mut(|d| d.remove::<String>(key));
        } else if r.has_focus() {
            ui.ctx().data_mut(|d| d.insert_temp(key, draft));
        }
        if due.is_empty() {
            if quiet_link(ui, crate::tr!("Aujourd'hui", "Today"), t).clicked() {
                out = Some(crate::auto::local_day(crate::model::now_ms()));
            }
        } else if quiet_link(ui, crate::tr!("Retirer", "Remove"), t).clicked() {
            out = Some(String::new());
        }
    });
    out
}

/// The tasks selected: how many, and what can change for all of them at once.
fn bulk_bar(
    ui: &mut egui::Ui,
    c: &Ctx,
    v: &mut View,
    pr: &Project,
    folder: &str,
    vers: &mut super::super::versions::Versions,
    changes: &mut Vec<Change>,
) {
    let (teams, me, t) = (c.teams, c.me, c.t);
    let ids: Vec<String> = v.checked.iter().cloned().collect();
    egui::Frame::new()
        .fill(BLUE.gamma_multiply(0.06))
        .stroke(egui::Stroke::new(1.0, BLUE.gamma_multiply(0.3)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let n = ids.len();
                ui.label(
                    RichText::new(if n == 1 {
                        crate::tr!("1 tâche sélectionnée", "1 task selected").to_string()
                    } else {
                        crate::trf!("{n} tâches sélectionnées", "{n} tasks selected")
                    })
                    .size(12.5)
                    .strong()
                    .color(BLUE),
                );
                let word = RichText::new(crate::tr!("Modifier ▾", "Change ▾")).size(12.5);
                let more = ui.button(word);
                let branches = (!folder.is_empty())
                    .then(|| vers.branch_names(folder, ui.ctx()))
                    .flatten();
                let gone = crate::app::parts::kit::menu::show(&more, |m| {
                    menu::ticked_rows(m, &ids, teams, branches.as_ref(), changes)
                });
                if gone.is_some_and(|r| r.inner) {
                    v.checked.clear();
                }
                tick_links(ui, v, pr, me, t);
            });
        });
}

/// « Tout sélectionner » (every task the list shows, for the person `me`) and « Tout
/// désélectionner ».
fn tick_links(ui: &mut egui::Ui, v: &mut View, pr: &Project, me: &str, t: &Tone) {
    let query = v.query.trim().to_string();
    let all: Vec<String> = pr
        .steps
        .iter()
        .filter(|s| v.filter.keeps(s, me) && (query.is_empty() || matches_search(s, &query)))
        .map(|s| s.id.clone())
        .collect();
    if all.iter().any(|id| !v.checked.contains(id))
        && quiet_link(ui, crate::tr!("Tout sélectionner", "Select all"), t).clicked()
    {
        v.checked.extend(all);
    }
    if quiet_link(ui, crate::tr!("Tout désélectionner", "Deselect all"), t).clicked() {
        v.checked.clear();
    }
}

/// « Supprimer les terminées »: a second click confirms, nothing goes on one slip.
fn clear_done(ui: &mut egui::Ui, page_id: &str, pr: &mut Project, ro: bool, t: &Tone) {
    let done = pr.progress().0;
    if ro || done == 0 {
        return;
    }
    ui.add_space(6.0);
    let confirm_key = ("clear-done", page_id);
    let confirming = flag(ui, confirm_key);
    let mut clear = false;
    ui.horizontal(|ui| {
        if confirming {
            let sure = if done == 1 {
                crate::tr!(
                    "Confirmer : supprimer 1 tâche terminée",
                    "Confirm: delete 1 finished task"
                )
                .to_string()
            } else {
                crate::trf!(
                    "Confirmer : supprimer {done} tâches terminées",
                    "Confirm: delete {done} finished tasks"
                )
            };
            if ui
                .add(
                    egui::Label::new(RichText::new(sure).size(13.0).color(RED))
                        .sense(egui::Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                clear = true;
                toggle_flag(ui, confirm_key);
            }
            if quiet_link(ui, crate::tr!("Annuler", "Cancel"), t).clicked() {
                toggle_flag(ui, confirm_key);
            }
        } else if quiet_link(
            ui,
            crate::tr!("Supprimer les terminées", "Delete finished ones"),
            t,
        )
        .clicked()
        {
            toggle_flag(ui, confirm_key);
        }
    });
    if clear {
        pr.remove_done_steps();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a team space the merge is a manager's, the veto a manager's or « Veto sécurité »'s;
    /// alone on this computer, everything is the person's.
    #[test]
    fn the_role_decides_who_merges_and_who_sends_back() {
        use crate::team::Role;
        let teams = crate::teams::defaults();
        let waiting = |role: Option<Role>| {
            let mut pr = Project::default();
            let id = pr.add_step("Publier", "moi");
            pr.set_step_team(&id, Some(crate::teams::MERGE));
            if let Some(role) = role {
                pr.members.push(crate::project::ProjectMember {
                    id: "k".into(),
                    name: "Ana".into(),
                    role,
                    ai: String::new(),
                });
            }
            (pr, id)
        };
        for (role, merges, vetoes) in [
            (None, true, true),
            (Some(Role::Admin), true, true),
            (Some(Role::Security), false, true),
            (Some(Role::Member), false, false),
            (Some(Role::Reader), false, false),
        ] {
            let (mut pr, id) = waiting(role);
            for change in [
                Change::Status(vec![id.clone()], StepStatus::Done),
                Change::Place(id.clone(), StepStatus::Done, None),
            ] {
                let mut pr = pr.clone();
                apply(&mut pr, change, "k", &teams);
                assert_eq!(pr.steps[0].status == StepStatus::Done, merges, "{role:?}");
            }
            // Nor around the merge, by taking it out of every team.
            let mut out = pr.clone();
            apply(&mut out, Change::Team(id.clone(), None), "k", &teams);
            assert_eq!(out.steps[0].team_id.is_none(), merges, "{role:?}");
            apply(&mut pr, Change::SendBack(id, "faille".into()), "k", &teams);
            assert_eq!(pr.steps[0].sent_back.is_some(), vetoes, "{role:?}");
        }
        // Someone the server doesn't list is a plain member.
        let (mut pr, id) = waiting(Some(Role::Admin));
        apply(&mut pr, Change::Status(vec![id], StepStatus::Done), "autre", &teams);
        assert_ne!(pr.steps[0].status, StepStatus::Done);
    }

    /// Skills an AI can't get are said, never left to be thought of use.
    #[test]
    fn a_task_says_when_its_ai_gets_no_skill() {
        use crate::auto::Agent;
        use crate::skills::assign::{Chosen, TaskSkills};
        let mut pr = Project::default();
        let id = pr.add_step("Export : écrire les tests", "moi");
        pr.set_step_agent(&id, Some(Agent::Antigravity));
        let said = |pr: &Project| skills_not_given(&pr.steps[0], &[]);
        assert_eq!(said(&pr), None, "no skill chosen");
        let tdd = Chosen { name: "tdd".into(), why: String::new() };
        pr.set_step_skills(&id, Some(TaskSkills { list: vec![tdd], ..Default::default() }));
        let line = said(&pr).unwrap();
        assert!(line.contains("tdd") && line.contains("Antigravity"), "{line}");
        pr.set_step_agent(&id, Some(Agent::ClaudeCode));
        assert_eq!(said(&pr), None);
    }

    #[test]
    fn the_filters_keep_their_tasks() {
        let mut pr = Project::default();
        let a = pr.add_step("A", "moi");
        let b = pr.add_step("B", "moi");
        let c = pr.add_step("C", "moi");
        pr.set_step_status(&b, StepStatus::Doing);
        pr.set_step_status(&c, StepStatus::Done);
        pr.steps[0].blocked = "accès".into();
        pr.steps[0].assignee = "moi-id".into();
        let ids = |f: Filter, me: &str| -> Vec<String> {
            pr.steps
                .iter()
                .filter(|s| f.keeps(s, me))
                .map(|s| s.id.clone())
                .collect()
        };
        assert_eq!(ids(Filter::Open, ""), [a.clone(), b.clone()]);
        assert_eq!(ids(Filter::Doing, ""), [b.clone()]);
        assert_eq!(ids(Filter::Blocked, ""), [a.clone()]);
        assert_eq!(ids(Filter::Mine, "moi-id"), [a.clone()]);
        assert!(ids(Filter::Mine, "").is_empty());
        assert_eq!(ids(Filter::Done, ""), [c.clone()]);
        assert_eq!(ids(Filter::All, "").len(), 3);
    }

    #[test]
    fn the_search_looks_in_the_title_the_details_and_the_branch() {
        let mut pr = Project::default();
        let a = pr.add_step("Écran : refaire la liste", "moi");
        pr.set_step_description(&a, "Dans src/app/projects.rs");
        pr.set_step_branch(&a, "feature/liste");
        let s = &pr.steps[0];
        assert!(matches_search(s, "LISTE"));
        assert!(matches_search(s, "projects.rs écran"));
        assert!(matches_search(s, "feature/"));
        assert!(!matches_search(s, "liste absent"));
    }

    #[test]
    fn a_day_is_shown_short() {
        let year = &crate::auto::local_day(crate::model::now_ms())[0..4];
        assert_eq!(day_short(&format!("{year}-12-24")), "24/12");
        assert_eq!(day_short("1999-01-02"), "02/01/1999");
    }
}
