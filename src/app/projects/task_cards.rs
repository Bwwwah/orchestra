//! « Par tâche », the first view of the « Tâches » tab: a card per task. One split into
//! sub-tasks unfolds: each with its state, its team and its box, and at the right of its title
//! « 1 sur 4 » and a bar per sub-task in its team's colour. An ordinary task is one line. The
//! finished ones are folded in a last card.

use super::task_select::Selection;
use super::team_steps::{Asked, StepMenu, check_box, more_button, sent_back_line};
use super::*;
use crate::app::icons::Icon;
use crate::app::nav_column::NavTeam;
use crate::app::parts::kit::{self, menu};
use crate::app::style::{palette, typo};
use crate::project::{Step, TaskGroup};

/// Between two cards.
const GAP: f32 = 12.0;
/// A task's team, in a button that changes it.
pub(in crate::app) const TEAM_W: f32 = 152.0;
pub(in crate::app) const TEAM_H: f32 = 30.0;
/// The bars of a group: their height, the widest one, and the room they share.
const BAR_H: f32 = 6.0;
const BAR_W: f32 = 28.0;
const BARS_ROOM: f32 = 168.0;
const BAR_GAP: f32 = 4.0;

/// What the cards show, apart from the menus.
pub(super) struct Board<'a> {
    pub page_id: &'a str,
    pub pr: &'a Project,
    /// The space's teams, offered for a task (empty: the team can't be changed).
    pub teams: &'a [crate::model::Team],
    /// The sessions at work on a task.
    pub sessions: &'a [StepSession],
    /// The person's key in the project.
    pub me: &'a str,
    /// The project has its « Versions » tab, where the changes are read.
    pub versions: bool,
    /// Where the debates on its tasks stand.
    pub debates: &'a [GroupDebate],
    /// The debated groups whose sub-tasks are being worked out or proposed, shown above
    /// (new_task.rs).
    pub busy: Vec<String>,
    /// The tasks that can be selected, in the order of the cards; filled by `selecting`.
    pub selectable: Vec<String>,
}

impl Board<'_> {
    /// The person may finish what waits for the merge.
    fn merges(&self) -> bool {
        !self.pr.read_only && self.pr.role_of(self.me).may_merge()
    }

    /// Every team has finished `s` and the rest of its group, if it has one.
    pub fn all_finished(&self, s: &Step) -> bool {
        match self.pr.group_of(s) {
            Some(g) => self.pr.subtasks(&g.id).into_iter().all(finished),
            None => finished(s),
        }
    }

    /// Why `s` can't change team now (`tasks::team_locked`).
    pub fn team_locked(&self, s: &Step) -> Option<String> {
        tasks::team_locked(self.sessions, s)
    }

    /// The colour and the name of the team of `s`; the one that finished it when it waits for
    /// the merge.
    fn team(&self, s: &Step) -> (egui::Color32, String) {
        let id = if s.awaiting_merge() { s.finished_by.as_deref() } else { s.team_id.as_deref() };
        match self.teams.iter().find(|t| Some(t.id.as_str()) == id) {
            Some(t) => (NavTeam::of(t).color, t.name.clone()),
            None if s.awaiting_merge() => (palette::ACCENT, crate::tr!("Fusion", "Merge").into()),
            None => (palette::TEXT_FAINT, no_team().into()),
        }
    }
}

pub(in crate::app) fn no_team() -> &'static str {
    crate::tr!("Sans équipe", "No team")
}

/// What one card holds.
#[derive(Debug)]
enum Entry<'a> {
    Alone(&'a Step),
    /// A group with its sub-tasks, in the order they follow each other.
    Group(&'a TaskGroup, Vec<&'a Step>),
}

impl Entry<'_> {
    /// The first of its open steps in the project's order: what « Monter » moves others before.
    fn anchor(&self, pr: &Project) -> Option<String> {
        match self {
            Entry::Alone(s) => Some(s.id.clone()),
            Entry::Group(_, subs) => pr
                .steps
                .iter()
                .find(|s| s.status != StepStatus::Done && subs.iter().any(|x| x.id == s.id))
                .map(|s| s.id.clone()),
        }
    }
}

/// The open cards, then the finished ones, each in the order of the project's steps: a group
/// is at its first open sub-task, and is finished when all of them are.
fn entries(pr: &Project) -> (Vec<Entry<'_>>, Vec<Entry<'_>>) {
    let mut seen: Vec<&str> = Vec::new();
    let mut of = |finished: bool| -> Vec<Entry<'_>> {
        let mut out = Vec::new();
        for s in pr.steps.iter().filter(|s| (s.status == StepStatus::Done) == finished) {
            match pr.group_of(s) {
                None => out.push(Entry::Alone(s)),
                Some(g) if !seen.contains(&g.id.as_str()) => {
                    seen.push(&g.id);
                    out.push(Entry::Group(g, pr.subtasks(&g.id)));
                }
                Some(_) => {}
            }
        }
        out
    };
    let open = of(false);
    let done = of(true);
    (open, done)
}

/// Its team has finished it: done, or waiting for the merge.
fn finished(s: &Step) -> bool {
    s.status == StepStatus::Done || s.awaiting_merge()
}

/// Where `s` stands, in a few words and their colour.
pub(super) fn state(b: &Board, s: &Step) -> (egui::Color32, String) {
    let works = |ai: &str| crate::trf!("{ai} y travaille", "{ai} is on it");
    if s.status == StepStatus::Done {
        return (palette::DONE, crate::tr!("fini", "done").into());
    }
    if let Some(x) = b.sessions.iter().find(|x| x.step == s.id) {
        return if x.waiting {
            (palette::BLOCKED, crate::trf!("{} est en pause", "{} is paused", x.ai))
        } else {
            (palette::ACCENT_LIGHT, works(&x.ai))
        };
    }
    if s.status == StepStatus::Doing {
        let ai = s.agent.filter(|_| !s.ai_reserved_from(b.me));
        let said = ai.map_or(crate::tr!("en cours", "in progress").into(), |a| works(a.label()));
        return (palette::ACCENT_LIGHT, said);
    }
    if s.sent_back.is_some() {
        return (palette::SENT_BACK, crate::tr!("renvoyée", "sent back").into());
    }
    if s.awaiting_merge() {
        let said = crate::tr!("attend la fusion", "waits for the merge");
        return (palette::TEXT_SECOND, said.into());
    }
    if s.awaiting_choice() {
        let said = if b.pr.may_choose(s, b.me) {
            crate::tr!("attend ton choix", "waits for your choice")
        } else {
            crate::tr!("attend le choix d'une maquette", "waits for a mockup to be chosen")
        };
        return (palette::BLOCKED, said.into());
    }
    if !s.blocked.is_empty() {
        return (palette::BLOCKED, crate::tr!("bloquée", "blocked").into());
    }
    if let Some(teams) = crate::teams::waits_for(b.pr, s, b.teams) {
        return (palette::TEXT_FAINT, crate::trf!("attend {teams}", "waits for {teams}"));
    }
    (palette::TEXT_SECOND, crate::tr!("à faire", "to do").into())
}

/// `task_cards`, with the boxes and the quick buttons to select several tasks when that mode is
/// on (task_select.rs). Escape ends it.
pub(super) fn selecting(
    ui: &mut egui::Ui,
    b: &mut Board,
    menu: &mut StepMenu<'_>,
) -> Option<Asked> {
    let on = task_select::load(ui.ctx(), b.page_id).filter(|_| !b.pr.read_only);
    let mut selection = on.filter(|_| !task_select::escaped(ui.ctx()));
    if let Some(selection) = &mut selection {
        selection.keep(b.pr);
        let shown = entries(b.pr).0.into_iter().flat_map(|e| match e {
            Entry::Alone(s) => vec![s],
            Entry::Group(_, subs) => subs,
        });
        let free = shown.filter(|s| task_select::locked(b, s).is_none());
        b.selectable = free.map(|s| s.id.clone()).collect();
        task_select::quick_picks(ui, b, selection);
        ui.add_space(GAP);
    }
    let asked = task_cards(ui, b, menu, &mut selection);
    task_select::store(ui.ctx(), b.page_id, selection);
    asked
}

/// The cards of the project of `b`; returns what a click asked. `menu`: a task's « ⋯ ».
/// `selection`: the tasks selected, while several are.
fn task_cards(
    ui: &mut egui::Ui,
    b: &Board,
    menu: &mut StepMenu<'_>,
    selection: &mut Option<Selection>,
) -> Option<Asked> {
    let (open, done) = entries(b.pr);
    let mut asked = None;
    ui.spacing_mut().item_spacing.y = GAP;
    // A task being debated is over the cards (task_debate.rs): there is something to do.
    if open.is_empty() && b.pr.debated().next().is_none() {
        let said = if done.is_empty() {
            crate::tr!("Aucune tâche pour l'instant.", "No tasks yet.")
        } else {
            crate::tr!("Toutes les tâches sont finies.", "Every task is finished.")
        };
        kit::card(ui, |ui| {
            ui.label(words(said, typo::text(typo::TEXT), palette::TEXT_FAINT));
        });
    }
    let ids: Vec<String> = open.iter().filter_map(|e| e.anchor(b.pr)).collect();
    for e in &open {
        let got = match e {
            Entry::Alone(s) => {
                kit::card(ui, |ui| task_row(ui, b, s, &ids, true, menu, selection.as_mut())).inner
            }
            Entry::Group(g, subs) => group_card(ui, b, g, subs, menu, selection.as_mut()),
        };
        asked = asked.or(got);
    }
    if !done.is_empty() {
        asked = asked.or(done_card(ui, b, &done, menu, selection.as_mut()));
    }
    asked
}

pub(super) fn words(
    text: impl Into<String>,
    font: egui::FontId,
    ink: egui::Color32,
) -> RichText {
    RichText::new(text).font(font).color(ink)
}

/// Whether the card `key` is unfolded (`default` until the person chose), and its arrow before
/// `title`, a click on either turning it.
pub(super) fn fold(ui: &mut egui::Ui, open: &mut bool, title: &str, head: egui::Label) {
    let (r, arrow) = ui.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::click());
    let icon = if *open { Icon::ChevronDown } else { Icon::ChevronRight };
    let ink = if arrow.hovered() || arrow.has_focus() { palette::TEXT } else { palette::TEXT_SECOND };
    icons::paint(ui.painter(), r, icon, ink);
    let said = if *open {
        crate::trf!("Replier : {title}", "Fold: {title}")
    } else {
        crate::trf!("Déplier : {title}", "Unfold: {title}")
    };
    arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    let name = ui.add(head.truncate().sense(egui::Sense::click()));
    let hand = egui::CursorIcon::PointingHand;
    if arrow.on_hover_cursor(hand).clicked() | name.on_hover_cursor(hand).clicked() {
        *open = !*open;
    }
}

/// A task split into sub-tasks: its title and how far it is, over them when unfolded.
fn group_card(
    ui: &mut egui::Ui,
    b: &Board,
    g: &TaskGroup,
    subs: &[&Step],
    menu: &mut StepMenu<'_>,
    mut selection: Option<&mut Selection>,
) -> Option<Asked> {
    let key = egui::Id::unique(("task-group-open", b.page_id, &g.id));
    let live = subs.iter().any(|s| s.status != StepStatus::Done);
    let mut open: bool = ui.data(|d| d.get_temp(key)).unwrap_or(live);
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let size = egui::vec2(ui.available_width(), kit::BUTTON_H);
        ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            // Every team has finished: the last sub-task waits for the merge of them all.
            let merge = subs.iter().find(|s| s.awaiting_merge());
            if let Some(s) = merge.filter(|_| subs.iter().all(|s| finished(s))) {
                asked = review_button(ui, b, s);
            }
            let n = subs.iter().filter(|s| finished(s)).count();
            let count = crate::trf!("{n} sur {}", "{n} of {}", subs.len());
            ui.label(words(count, typo::medium(typo::CAPTION), palette::TEXT_FAINT));
            bars(ui, b, subs);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some(selection) = selection.as_deref_mut() {
                    task_select::group_box(ui, b, &g.title, subs, selection);
                }
                let title = words(&g.title, typo::semibold(typo::CARD_TITLE), palette::TEXT);
                fold(ui, &mut open, &g.title, egui::Label::new(title));
            });
        });
        if open {
            let ids: Vec<String> = subs
                .iter()
                .filter(|s| s.status != StepStatus::Done)
                .map(|s| s.id.clone())
                .collect();
            for s in subs {
                let got = task_row(ui, b, s, &ids, false, menu, selection.as_deref_mut());
                asked = asked.take().or(got);
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(key, open));
    asked
}

/// One bar per sub-task, in their order: its team's colour, faint until that team finishes.
fn bars(ui: &mut egui::Ui, b: &Board, subs: &[&Step]) {
    let n = subs.len().max(1) as f32;
    let w = ((BARS_ROOM - (n - 1.0) * BAR_GAP) / n).clamp(3.0, BAR_W);
    let total = n * w + (n - 1.0) * BAR_GAP;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total, BAR_H), egui::Sense::hover());
    for (i, s) in subs.iter().enumerate() {
        let at = rect.min + egui::vec2(i as f32 * (w + BAR_GAP), 0.0);
        let bar = egui::Rect::from_min_size(at, egui::vec2(w, BAR_H));
        let (color, team) = b.team(s);
        let fill = if finished(s) { color } else { palette::CARD.lerp_to_gamma(color, 0.28) };
        ui.painter().rect_filled(bar, BAR_H / 2.0, fill);
        let id = egui::Id::unique(("task-bar", b.page_id, &s.id));
        let said = format!("{team} : {}", state(b, s).1);
        ui.interact(bar.expand2(egui::vec2(0.0, 6.0)), id, egui::Sense::hover())
            .on_hover_text(said);
    }
}

/// « Relire et fusionner », for `s` that waits for the merge: where its changes are read, its
/// details (where it can be sent back), and saying that the merge is made. Nothing for those
/// who can't merge, or while a refusal holds it.
fn review_button(ui: &mut egui::Ui, b: &Board, s: &Step) -> Option<Asked> {
    if !b.merges() || s.sent_back.is_some() {
        return None;
    }
    let button = kit::button(ui, crate::tr!("Relire et fusionner", "Review and merge"), true);
    menu::show(&button, |m| {
        let mut asked = None;
        if b.versions
            && m.item(menu::Item::new(crate::tr!("Voir les changements", "See the changes")).icon(Icon::Code))
        {
            asked = Some(Asked::Changes);
        }
        for c in b.pr.checked_for(s) {
            let (said, _) = mockup_choice::verdict(c.verdict());
            if m.item(menu::Item::new(mockup_choice::compare_label()).icon(Icon::Board)) {
                asked = Some(Asked::Compare(c.design.id.clone()));
            }
            // Whole, under the row: it says whether the merge can be made with eyes closed.
            m.note(&said);
        }
        if m.item(menu::Item::new(crate::tr!("Ouvrir le détail", "Open the details")).icon(Icon::Page)) {
            asked = Some(Asked::Open(s.id.clone()));
        }
        m.separator();
        if m.item(menu::Item::new(crate::tr!("La fusion est faite", "The merge is done")).icon(Icon::TodoList)) {
            asked = Some(Asked::Tick(s.id.clone()));
        }
        asked
    })
    .and_then(|r| r.inner)
}

/// A task on one line: its box, its title, where it stands, its team and its « ⋯ » (also a
/// right click on the title); why it was sent back, under it. `ids`: its open neighbours.
/// `alone`: no title above says that it can be merged, so the row does. `selection`: while
/// several tasks are selected, a click on the box or the title only selects this one.
pub(super) fn task_row(
    ui: &mut egui::Ui,
    b: &Board,
    s: &Step,
    ids: &[String],
    alone: bool,
    menu: &mut StepMenu<'_>,
    mut selection: Option<&mut Selection>,
) -> Option<Asked> {
    let ro = b.pr.read_only;
    let done = s.status == StepStatus::Done;
    let mut asked = None;
    ui.push_id(&s.id, |ui| {
        let size = egui::vec2(ui.available_width(), TEAM_H);
        let hot = ui.rect_contains_pointer(egui::Rect::from_min_size(ui.cursor().min, size));
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let free = !ro && (!s.awaiting_merge() || b.merges());
            if let Some(selection) = selection.as_deref_mut() {
                task_select::task_box(ui, b, s, selection);
            } else if check_box(ui, done, free, &s.title).clicked() {
                asked = Some(Asked::Tick(s.id.clone()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !ro {
                    let more = more_button(ui, hot, &s.title);
                    menu(egui::Popup::menu(&more), s, ids);
                }
                if let Some(team) = team_pick(ui, b, s) {
                    asked = Some(Asked::Team(s.id.clone(), team));
                }
                let review = if s.awaiting_merge() && alone {
                    review_button(ui, b, s)
                } else {
                    None
                };
                asked = asked.take().or(review);
                let (ink, said) = state(b, s);
                let said = ui.add(
                    egui::Label::new(words(said, typo::medium(13.0), ink)).truncate(),
                );
                if !s.blocked.is_empty() && !done {
                    said.on_hover_text(&s.blocked);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let ink = if done { palette::TEXT_FAINT } else { palette::TEXT };
                    let title = egui::Label::new(words(&s.title, typo::text(typo::TEXT), ink));
                    let title = ui.add(title.truncate().sense(egui::Sense::click()));
                    if !ro {
                        menu(egui::Popup::context_menu(&title), s, ids);
                    }
                    if title.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        match selection {
                            Some(selection) => task_select::click(ui, b, s, selection),
                            None => asked = Some(Asked::Open(s.id.clone())),
                        }
                    }
                });
            });
        });
        sent_back_line(ui, s);
    });
    asked
}

/// The team of `s` in a button, whose menu gives it another one or none: Some(the new one).
/// Only words once `s` is finished, waits for the merge, or can't be changed (why, on hover,
/// while an AI is at work on it).
fn team_pick(ui: &mut egui::Ui, b: &Board, s: &Step) -> Option<Option<String>> {
    let (color, name) = b.team(s);
    let open = !b.pr.read_only && !finished(s) && !b.teams.is_empty();
    let locked = b.team_locked(s).filter(|_| open);
    let free = open && locked.is_none();
    let ink = if finished(s) { palette::TEXT_FAINT } else { palette::TEXT };
    let said = crate::trf!("Équipe de « {} » : {name}", "Team of « {} »: {name}", s.title);
    let r = team_button(ui, egui::vec2(TEAM_W, TEAM_H), (color, &name, ink), free, &said);
    if !free {
        if let Some(why) = locked {
            r.on_hover_text(why);
        }
        return None;
    }
    team_menu(&r, b.teams, s.team_id.as_deref())
}

/// A team in a button: its dot, its name in `ink`, and an arrow when a click opens a menu
/// (`free`), else only words. `said`: what it is, for screen readers.
pub(in crate::app) fn team_button(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    (color, name, ink): (egui::Color32, &str, egui::Color32),
    free: bool,
    said: &str,
) -> egui::Response {
    let sense = if free { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    let p = ui.painter();
    if free {
        let fill = if r.hovered() { palette::RAISED } else { palette::BUTTON };
        let edge = if r.has_focus() { palette::ACCENT } else { palette::BUTTON_BORDER };
        p.rect(rect, 8.0, fill, (1.0, edge), egui::StrokeKind::Inside);
        let at = egui::pos2(rect.right() - 15.0, rect.center().y);
        let arrow = egui::Rect::from_center_size(at, egui::Vec2::splat(12.0));
        icons::paint(p, arrow, Icon::ChevronDown, palette::TEXT_FAINT);
    }
    p.circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), kit::DOT / 2.0, color);
    let mut job = egui::text::LayoutJob::simple_singleline(name.into(), typo::medium(13.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(size.x - 24.0 - 26.0);
    let g = p.layout_job(job);
    p.galley(egui::pos2(rect.left() + 24.0, rect.center().y - g.size().y / 2.0), g, ink);
    let role = if free { egui::Role::Button } else { egui::Role::Label };
    r.widget_info(|| egui::WidgetInfo::labeled(role, true, said));
    if free { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r }
}

/// The menu of `button`: the `teams`, then none; the one it has `now` is ticked. Some(the new
/// one).
pub(in crate::app) fn team_menu(
    button: &egui::Response,
    teams: &[crate::model::Team],
    now: Option<&str>,
) -> Option<Option<String>> {
    menu::show(button, |m| {
        let known = |t: &crate::model::Team| now == Some(t.id.as_str());
        let mut picked = None;
        for t in teams {
            let row = menu::Item::new(&t.name).dot(NavTeam::of(t).color);
            if m.choice(row, known(t)) && !known(t) {
                picked = Some(Some(t.id.clone()));
            }
        }
        m.separator();
        let none = !teams.iter().any(known);
        if m.choice(menu::Item::new(no_team()).dot(palette::TEXT_FAINT), none) && !none {
            picked = Some(None);
        }
        picked
    })
    .and_then(|r| r.inner)
}

/// The finished tasks, folded under how many they are.
fn done_card(
    ui: &mut egui::Ui,
    b: &Board,
    done: &[Entry],
    menu: &mut StepMenu<'_>,
    mut selection: Option<&mut Selection>,
) -> Option<Asked> {
    let key = egui::Id::unique(("tasks-done-open", b.page_id));
    let mut open: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
    let mut asked = None;
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let title = match done.len() {
                1 => crate::tr!("1 tâche finie", "1 finished task").to_string(),
                n => crate::trf!("{n} tâches finies", "{n} finished tasks"),
            };
            let head = words(&title, typo::medium(typo::TEXT), palette::TEXT_SECOND);
            fold(ui, &mut open, &title, egui::Label::new(head));
        });
        if open {
            for e in done {
                if let Entry::Alone(s) = e {
                    let got = task_row(ui, b, s, &[], true, menu, selection.as_deref_mut());
                    asked = asked.take().or(got);
                }
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(key, open));
    if open {
        for e in done {
            if let Entry::Group(g, subs) = e {
                let got = group_card(ui, b, g, subs, menu, selection.as_deref_mut());
                asked = asked.take().or(got);
            }
        }
    }
    asked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teams::finish;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    const TEAMS: [(&str, &str); 4] =
        [("Maquette", "design"), ("Code", "dev"), ("Essais", "tests"), ("Revue", "security")];

    /// « Relire », then « Export » split into a sub-task per team, each after the one before it.
    fn project() -> (Project, Vec<String>) {
        let mut pr = Project::default();
        pr.add_step("Relire", "moi");
        let g = pr.add_group("Export", None);
        let mut ids: Vec<String> = Vec::new();
        for (title, team) in TEAMS {
            let id = pr.add_step(title, "moi");
            pr.set_step_team(&id, Some(team));
            assert!(pr.set_step_group(&id, Some(&g), ids.last().map_or(&[], std::slice::from_ref)));
            ids.push(id);
        }
        (pr, ids)
    }

    struct Tested {
        pr: Project,
        sessions: Vec<StepSession>,
        me: String,
        asked: Option<Asked>,
        /// The neighbours given to the menu of « Relire ».
        near: Vec<String>,
    }

    fn harness(pr: Project) -> Harness<'static, Tested> {
        let teams = crate::teams::defaults();
        let state = Tested { pr, sessions: vec![], me: String::new(), asked: None, near: vec![] };
        let mut h = Harness::builder().with_size([1000.0, 900.0]).build_ui_state(
            move |ui, s: &mut Tested| {
                if !crate::app::fonts_ready(ui) {
                    return;
                }
                let mut board = Board {
                    page_id: "p",
                    pr: &s.pr,
                    teams: &teams,
                    sessions: &s.sessions,
                    me: &s.me,
                    versions: true,
                    debates: &[],
                    busy: vec![],
                    selectable: vec![],
                };
                let near = &mut s.near;
                let got = selecting(ui, &mut board, &mut |_, step, ids| {
                    if step.title == "Relire" {
                        *near = ids.to_vec();
                    }
                });
                if got.is_some() {
                    s.asked = got;
                }
            },
            state,
        );
        h.run();
        h
    }

    fn click(h: &mut Harness<'static, Tested>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(24);
    }

    fn seen(h: &Harness<'static, Tested>, label: &str) -> bool {
        h.query_all_by_label(label).next().is_some()
    }

    #[test]
    fn a_group_is_one_card_at_its_first_open_sub_task() {
        let (mut pr, ids) = project();
        let last = pr.add_step("Publier", "moi");
        let names = |pr: &Project| {
            let (open, done) = entries(pr);
            let name = |e: &Entry| match e {
                Entry::Alone(s) => s.title.clone(),
                Entry::Group(g, subs) => format!("{} {}", g.title, subs.len()),
            };
            let list = |l: &[Entry]| l.iter().map(name).collect::<Vec<_>>().join(", ");
            (list(&open), list(&done))
        };
        assert_eq!(names(&pr), ("Relire, Export 4, Publier".into(), String::new()));
        // « Publier » before what is left of the group.
        finish(&mut pr, &ids[0]);
        pr.move_step(&last, Some(&ids[1]));
        assert_eq!(names(&pr).0, "Relire, Publier, Export 4");
        // Finished once all of its sub-tasks are, the merge included.
        for id in &ids[1..] {
            finish(&mut pr, id);
        }
        assert_eq!(names(&pr), ("Relire, Publier, Export 4".into(), String::new()));
        finish(&mut pr, &ids[3]);
        assert_eq!(names(&pr), ("Relire, Publier".into(), "Export 4".into()));
    }

    #[test]
    fn each_sub_task_says_where_it_stands() {
        let (mut pr, ids) = project();
        finish(&mut pr, &ids[0]);
        let mut h = harness(pr);
        h.get_by_label("1 sur 4");
        assert!(seen(&h, "fini") && seen(&h, "attend Développement") && seen(&h, "attend Tests"));
        h.state_mut().sessions = vec![StepSession {
            step: ids[1].clone(),
            ai: "Codex".into(),
            ..Default::default()
        }];
        h.run();
        h.get_by_label("Codex y travaille");
        // The whole group is one neighbour of the task before it.
        let near = h.state().near.clone();
        assert_eq!(near, [h.state().pr.steps[0].id.clone(), ids[1].clone()]);
        // Folded, only its title and how far it is are left.
        click(&mut h, "Replier : Export");
        assert!(!seen(&h, "Codex y travaille") && seen(&h, "1 sur 4") && seen(&h, "Export"));
        click(&mut h, "Déplier : Export");
        assert!(seen(&h, "Codex y travaille"));
    }

    #[test]
    fn a_sub_task_refused_says_why() {
        let (mut pr, ids) = project();
        finish(&mut pr, &ids[0]);
        finish(&mut pr, &ids[1]);
        let teams = crate::teams::defaults();
        crate::teams::send_back(&mut pr, &ids[2], &teams, "Bouton mort", "Alex").unwrap();
        let h = harness(pr);
        h.get_by_label("renvoyée");
        h.get_by_label("Renvoyée : Bouton mort");
    }

    #[test]
    fn a_task_is_ticked_opened_and_given_to_a_team() {
        let (pr, ids) = project();
        let relire = pr.steps[0].id.clone();
        let mut h = harness(pr);
        h.get_by_role_and_label(egui::Role::CheckBox, "Relire").click();
        h.run_steps(24);
        assert_eq!(h.state().asked, Some(Asked::Tick(relire.clone())));
        h.get_by_role_and_label(egui::Role::Label, "Relire").click();
        h.run_steps(24);
        assert_eq!(h.state().asked, Some(Asked::Open(relire.clone())));
        click(&mut h, "Équipe de « Relire » : Sans équipe");
        click(&mut h, "Sécurité");
        assert_eq!(h.state().asked, Some(Asked::Team(relire, Some("security".into()))));
        // The team it already has changes nothing.
        h.state_mut().asked = None;
        click(&mut h, "Équipe de « Code » : Développement");
        click(&mut h, "Développement");
        assert_eq!(h.state().asked, None);
        click(&mut h, "Équipe de « Code » : Développement");
        click(&mut h, "Sans équipe");
        assert_eq!(h.state().asked, Some(Asked::Team(ids[1].clone(), None)));
    }

    #[test]
    fn only_the_manager_reviews_and_merges_what_every_team_finished() {
        let (mut pr, ids) = project();
        for id in &ids[..3] {
            finish(&mut pr, id);
        }
        let mut h = harness(pr);
        assert!(!seen(&h, "Relire et fusionner"), "a team is still at work");
        finish(&mut h.state_mut().pr, &ids[3]);
        h.run();
        h.get_by_label("4 sur 4");
        h.get_by_label("attend la fusion");
        click(&mut h, "Relire et fusionner");
        click(&mut h, "Voir les changements");
        assert_eq!(h.state().asked, Some(Asked::Changes));
        click(&mut h, "Relire et fusionner");
        click(&mut h, "La fusion est faite");
        assert_eq!(h.state().asked, Some(Asked::Tick(ids[3].clone())));
        // Someone who isn't a manager.
        h.state_mut().me = "b".into();
        h.state_mut().pr.members = vec![crate::project::ProjectMember {
            id: "b".into(),
            name: "Bo".into(),
            role: crate::team::Role::Member,
            ai: String::new(),
        }];
        h.run();
        assert!(!seen(&h, "Relire et fusionner") && seen(&h, "attend la fusion"));
    }

    #[test]
    fn the_merge_offers_the_screen_beside_its_mockup() {
        use crate::project::compared_tests::{found, project};
        let (mut pr, [design, _, tests]) = project();
        finish(&mut pr, &tests);
        let mut h = harness(pr);
        click(&mut h, "Relire et fusionner");
        h.get_by_label("Écran non comparé à la maquette");
        click(&mut h, "Comparer l'écran à la maquette");
        assert_eq!(h.state().asked, Some(Asked::Compare(design.clone())));
        h.state_mut().pr.keep_comparison(&tests, found(&design, &[("Marge de 14 px", false)]));
        h.run();
        click(&mut h, "Relire et fusionner");
        h.get_by_label("Écarts acceptés : 1");
    }

    #[test]
    fn the_finished_tasks_are_folded() {
        let (mut pr, ids) = project();
        let relire = pr.steps[0].id.clone();
        finish(&mut pr, &relire);
        for id in ids.iter().chain([&ids[3]]) {
            finish(&mut pr, id);
        }
        let mut h = harness(pr);
        h.get_by_label("Toutes les tâches sont finies.");
        assert!(!seen(&h, "Relire") && !seen(&h, "Export"));
        click(&mut h, "Déplier : 2 tâches finies");
        assert!(seen(&h, "Relire") && seen(&h, "Export"));
        // A finished group starts folded.
        assert!(!seen(&h, "Maquette"));
        click(&mut h, "Déplier : Export");
        assert!(seen(&h, "Maquette"));
    }
}
