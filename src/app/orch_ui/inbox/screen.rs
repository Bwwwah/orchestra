//! The inbox: the messages in a list on the left, in two parts, « À traiter » (what waits for
//! something the person does, `attention`) and « Activité » (everything else), each message
//! with its kind in colour; on the right, the one chosen. A question shows the
//! responder's analysis, one row per option with the recommended one marked, a field to
//! answer, « Envoyer », « En faire un débat » and « Plus tard »; any other message its key
//! facts and what can be done with it. On a narrow window the list fills the screen and the
//! message chosen takes its place, with a way back.

use super::asks;
use super::security::{PointAsked, points_list};
use super::*;
use crate::activity::Story;
use crate::app::parts::kit;
use crate::app::skills_ui::{NewsAsked, news};
use crate::app::style::{palette, typo};
use crate::attention::{Rule, Why};
use crate::debate::start;
use crate::model::{InboxMsg, RunRecord};

/// Around the screen (less on a narrow window).
const PAD: f32 = 24.0;
/// Between the list and the message.
const GAP: f32 = 16.0;
/// The list's width, within these bounds, as a share of the room.
const LIST_MIN_W: f32 = 300.0;
const LIST_MAX_W: f32 = 380.0;
const LIST_SHARE: f32 = 0.4;
/// Below this width, the list and the message go one at a time.
const TWO_PANES_W: f32 = 720.0;
/// Below this width, the head's buttons go under its title.
const HEAD_ONE_ROW_W: f32 = 560.0;
/// The kind's stripe on the left of a row.
const STRIPE_W: f32 = 3.0;

/// The two lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(in crate::app) enum Shown {
    /// « À traiter »: what waits for something the person does (`attention`).
    #[default]
    Todo,
    /// « Activité »: everything else.
    Activity,
}

impl Shown {
    const ALL: [Shown; 2] = [Shown::Todo, Shown::Activity];

    fn label(self) -> &'static str {
        match self {
            Shown::Todo => crate::tr!("À traiter", "To deal with"),
            Shown::Activity => crate::tr!("Activité", "Activity"),
        }
    }

    /// What the list says when it is empty.
    fn empty(self) -> &'static str {
        match self {
            Shown::Todo => crate::tr!("Rien n'attend ta réponse.", "Nothing waits for your answer."),
            Shown::Activity => crate::tr!("Rien pour l'instant.", "Nothing yet."),
        }
    }
}

/// The messages of the list `tab` (indices in `inbox`), newest first; `waiting`: those « À
/// traiter ». The one `held`, just dealt with, stays there while it is shown: its « Annuler »
/// is on it. The questions still with the responder are not the person's yet.
pub(in crate::app) fn listed(
    inbox: &[InboxMsg],
    waiting: &[(usize, Why)],
    tab: Shown,
    held: Option<&str>,
) -> Vec<usize> {
    let waits = |i: usize| waiting.iter().any(|(k, _)| *k == i);
    let todo = |i: usize| waits(i) || held == Some(inbox[i].id.as_str());
    (0..inbox.len())
        .rev()
        .filter(|&i| !inbox[i].being_sorted() && todo(i) == (tab == Shown::Todo))
        .collect()
}

/// Whether « Vider l'activité » takes `m`: not an answer no AI has received yet.
fn clearable(m: &InboxMsg) -> bool {
    m.kind != "question" || m.project.is_empty() || m.answer_seen()
}

/// The message shown on the right: the one chosen (`id`) while the list holds it, else the
/// list's first.
pub(in crate::app) fn chosen(
    inbox: &[InboxMsg],
    listed: &[usize],
    id: Option<&str>,
) -> Option<usize> {
    id.and_then(|id| listed.iter().copied().find(|&i| inbox[i].id == id))
        .or_else(|| listed.first().copied())
}

/// The message shown after « Plus tard » on `i`: the next question waiting for the person
/// below it in the list, else above it, else the message below it, else above it.
pub(in crate::app) fn after_later(inbox: &[InboxMsg], listed: &[usize], i: usize) -> Option<usize> {
    let pos = listed.iter().position(|&k| k == i)?;
    let waits = |k: &&usize| inbox[**k].waits_for_person();
    listed[pos + 1..]
        .iter()
        .find(waits)
        .or_else(|| listed[..pos].iter().find(waits))
        .or_else(|| listed.get(pos + 1))
        .or_else(|| pos.checked_sub(1).and_then(|p| listed.get(p)))
        .copied()
}

/// The message `step` rows away from `i` in the list (arrows), kept within it.
fn moved(listed: &[usize], i: usize, step: isize) -> Option<usize> {
    let pos = listed.iter().position(|&k| k == i)? as isize;
    let to = (pos + step).clamp(0, listed.len() as isize - 1);
    listed.get(to as usize).copied()
}

/// The message that takes the place of `i` when it leaves the list: below it, else above.
fn beside(listed: &[usize], i: usize) -> Option<usize> {
    let other = |step| moved(listed, i, step).filter(|&k| k != i);
    other(1).or_else(|| other(-1))
}

/// The latest message of each line.
fn heads(lines: &[Vec<usize>]) -> Vec<usize> {
    lines.iter().map(|l| l[0]).collect()
}

/// `beside` among the lines: what is left of the session of `i` first.
fn next_to(lines: &[Vec<usize>], i: usize) -> Option<usize> {
    let line = lines.iter().find(|l| l.contains(&i))?;
    let left = line.iter().copied().find(|&k| k != i);
    left.or_else(|| beside(&heads(lines), i))
}

/// A message's kind: its colour and its name.
pub(in crate::app) fn kind_look(kind: &str) -> (Color32, &'static str) {
    match kind {
        "question" => (palette::ACCENT, crate::tr!("Question", "Question")),
        "fin" => (palette::DONE, crate::tr!("Fin de session", "Session end")),
        "rapport" => (palette::TEAM_DEV, crate::tr!("Rapport", "Report")),
        "erreur" => (palette::SENT_BACK, crate::tr!("Erreur", "Error")),
        crate::mentions::KIND => (palette::BLOCKED, "Mention"),
        crate::assignments::KIND => (palette::TEAM_DEV, crate::tr!("Tâche", "Task")),
        crate::teams::SENT_BACK_KIND => (palette::SENT_BACK, crate::tr!("Renvoi", "Sent back")),
        crate::teams::RELAY_KIND => (palette::ACCENT_LIGHT, crate::tr!("Relais", "Relay")),
        crate::skills::monthly::KIND => (palette::BLOCKED, "Skills"),
        crate::preflight::known::KIND => (palette::BLOCKED, crate::tr!("Sécurité", "Security")),
        crate::start_asks::MOCKUPS_KIND => (palette::BLOCKED, crate::tr!("Maquette", "Mockup")),
        crate::debate::TASK_KIND => (palette::ACCENT_LIGHT, crate::tr!("Débat", "Debate")),
        crate::debate::DECIDE_KIND => (palette::BLOCKED, crate::tr!("Débat", "Debate")),
        _ => (palette::TEXT_FAINT, crate::tr!("Info", "Info")),
    }
}

/// Where a question stands, in colour and words (None for another kind).
pub(in crate::app) fn question_state(m: &InboxMsg) -> Option<(Color32, &'static str)> {
    if m.kind != "question" {
        return None;
    }
    Some(
        if m.waits_for_person() && m.triage == crate::model::TRIAGE_ACTION {
            (palette::BLOCKED, crate::tr!("À faire", "To do"))
        } else if m.waits_for_person() {
            (palette::BLOCKED, crate::tr!("À répondre", "To answer"))
        } else if m.triage == crate::model::TRIAGE_ANSWERED {
            (
                palette::DONE,
                crate::tr!("Répondue par l'IA", "Answered by the AI"),
            )
        } else {
            (palette::DONE, crate::tr!("Répondue", "Answered"))
        },
    )
}

/// « 12 min », « 1 h 05 », « moins d'une minute ».
pub(super) fn span(ms: u64) -> String {
    let min = ms / 60_000;
    match min {
        0 => crate::tr!("moins d'une minute", "under a minute").into(),
        1..=59 => format!("{min} min"),
        _ => format!("{} h {:02}", min / 60, min % 60),
    }
}

/// The facts said beside a message other than a question, name and value: when it came, the
/// project, and for a session's end or its failed merge, the session's.
pub(in crate::app) fn key_facts(
    m: &InboxMsg,
    project: Option<&str>,
    run: Option<&RunRecord>,
) -> Vec<(&'static str, String)> {
    let mut v = vec![(
        crate::tr!("Reçu", "Received"),
        format!("{} · {}", auto::local_day(m.at), auto::hm(m.at)),
    )];
    if let Some(p) = project {
        v.push((crate::tr!("Projet", "Project"), p.to_string()));
    }
    let Some(r) = run else {
        return v;
    };
    v.push((crate::tr!("Session", "Session"), r.title.clone()));
    if !r.tool.is_empty() {
        v.push((crate::tr!("IA", "AI"), r.tool.clone()));
    }
    if r.ended > r.started {
        v.push((crate::tr!("Durée", "Length"), span(r.ended - r.started)));
    }
    if r.turns > 0 {
        v.push((crate::tr!("Tours", "Turns"), r.turns.to_string()));
    }
    v.push((
        crate::tr!("Étapes finies", "Steps done"),
        r.steps_done.len().to_string(),
    ));
    if !r.outcome.is_empty() {
        v.push((crate::tr!("Arrêt", "Stopped"), r.outcome.clone()));
    }
    if !r.branch.is_empty() {
        v.push((crate::tr!("Branche", "Branch"), r.branch.clone()));
    }
    v
}

/// The list's width beside the message, in a room `room` wide.
fn list_width(room: f32) -> f32 {
    (room * LIST_SHARE).clamp(LIST_MIN_W, LIST_MAX_W)
}

fn selected_key() -> egui::Id {
    egui::Id::unique("inbox-selected")
}

fn tab_key() -> egui::Id {
    egui::Id::unique("inbox-tab")
}

/// On a narrow window: the message is shown in place of the list.
fn narrow_key() -> egui::Id {
    egui::Id::unique("inbox-narrow-detail")
}

/// The message just dealt with in « À traiter », kept there while it is shown.
fn held_key() -> egui::Id {
    egui::Id::unique("inbox-held")
}

/// Set to open the list that holds the message chosen.
fn find_key() -> egui::Id {
    egui::Id::unique("inbox-find")
}

/// The message of a session shown whole, in place of the session's card.
fn whole_key() -> egui::Id {
    egui::Id::unique("inbox-whole")
}

/// Opens message `id` in the inbox, in the list that holds it (the ⌘K palette).
pub(in crate::app) fn show_message(ctx: &egui::Context, id: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(selected_key(), id.to_string());
        d.insert_temp(whole_key(), id.to_string());
        d.insert_temp(find_key(), true);
        d.insert_temp(narrow_key(), true);
    });
}

/// What a click on the screen asks for, done once it is drawn.
enum Do {
    /// A row clicked, or an arrow key.
    Select(usize),
    /// A message of a session, whole.
    Whole(usize),
    /// Back to the session's card.
    Session(usize),
    /// A message in the other list.
    Find(usize),
    /// Every message of a session in the activity, by one of them.
    RemoveSession(usize),
    /// Narrow window: back to the list.
    Back,
    Answer(usize, String),
    Later(usize),
    /// « En faire un débat », « Voir le débat ».
    Debate(usize),
    /// Its page, or its project's.
    Open(usize),
    OpenProject(String),
    /// « C'est réglé » (true), or « Remettre à traiter ».
    Settle(usize, bool),
    Remove(usize),
    Unblock(Unblock),
    Run(String, &'static str),
    /// « Ajouter » or « Annuler » on a message about skills.
    Skills(usize, NewsAsked),
    /// A button of a point of a message about security.
    Security(usize, PointAsked),
    /// A button of a message about what a session's start asks.
    Ask(usize, asks::Asked),
    /// A button of a message about mockups: its project, their step.
    Mockups(String, String, crate::app::mockup_choice::Asked),
    /// « Vider l'activité ».
    ClearActivity,
}

impl NotesApp {
    pub(in crate::app) fn inbox_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        // Dark only, whatever the theme.
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, palette::BG);
        let t = tone(true);
        let ctx = ui.ctx().clone();
        let waiting = self.inbox_waiting();
        // Sent here to answer (« Répondre » elsewhere): on the latest question.
        if ctx.data(|d| d.get_temp::<u8>(inbox_filter_id())) == Some(1) {
            ctx.data_mut(|d| d.insert_temp(inbox_filter_id(), 0u8));
            self.to_question(&ctx, &waiting);
        }
        if ctx.data_mut(|d| d.remove_temp::<bool>(find_key())).is_some() {
            let id: Option<String> = ctx.data(|d| d.get_temp(selected_key()));
            let todo = waiting.iter().any(|(i, _)| Some(&self.ws.inbox[*i].id) == id.as_ref());
            let tab = if todo { Shown::Todo } else { Shown::Activity };
            ctx.data_mut(|d| d.insert_temp(tab_key(), tab));
        }
        let margin = if full.width() < 600.0 { 16.0 } else { PAD };
        let inner = egui::Rect::from_min_max(
            full.min + egui::vec2(margin, 20.0),
            full.max - egui::vec2(margin, margin),
        );
        let mut todo: Option<Do> = None;
        let mut head = pane(ui, inner);
        let mut tab: Shown = ctx.data(|d| d.get_temp(tab_key())).unwrap_or_default();
        let before = tab;
        self.inbox_head(&mut head, &t, actions, &mut tab, waiting.len(), &mut todo);
        ctx.data_mut(|d| {
            d.insert_temp(tab_key(), tab);
            if tab != before {
                d.remove_temp::<String>(held_key());
            }
        });
        let body = egui::Rect::from_min_max(
            egui::pos2(inner.left(), head.min_rect().bottom() + 12.0),
            inner.max,
        );
        if body.height() < 40.0 {
            return;
        }
        let picked: Option<String> = ctx.data(|d| d.get_temp(selected_key()));
        let held: Option<String> = ctx.data(|d| d.get_temp(held_key()));
        let all = listed(&self.ws.inbox, &waiting, tab, held.as_deref());
        let lines = match tab {
            // What waits is dealt with one by one, whatever session it comes from.
            Shown::Todo => all.iter().map(|&i| vec![i]).collect(),
            Shown::Activity => crate::activity::lines(&self.ws.inbox, &all),
        };
        let list = heads(&lines);
        // A session is chosen by any of its messages.
        let current = chosen(&self.ws.inbox, &all, picked.as_deref());
        let line = current.and_then(|i| lines.iter().find(|l| l.contains(&i)));
        let current = line.map(|l| l[0]);
        // On the right: one message, or the session (None).
        let whole: Option<String> = ctx.data(|d| d.get_temp(whole_key()));
        let message = line.and_then(|l| match l.as_slice() {
            [one] => Some(*one),
            l => l.iter().copied().find(|&i| Some(&self.ws.inbox[i].id) == whole.as_ref()),
        });
        let wide = body.width() >= TWO_PANES_W;
        let alone =
            !wide && current.is_some() && ctx.data(|d| d.get_temp(narrow_key())).unwrap_or(false);
        let (list_rect, detail_rect) = if wide {
            let lw = list_width(body.width());
            let split = body.left() + lw;
            (
                Some(egui::Rect::from_min_max(
                    body.min,
                    egui::pos2(split, body.bottom()),
                )),
                Some(egui::Rect::from_min_max(
                    egui::pos2(split + GAP, body.top()),
                    body.max,
                )),
            )
        } else if alone {
            (None, Some(body))
        } else {
            (Some(body), None)
        };
        if let Some(r) = list_rect {
            let mut p = pane(ui, r);
            if let Some(d) = self.inbox_list(&mut p, &lines, current, tab) {
                todo = Some(d);
            }
        }
        if let (Some(r), Some(i)) = (detail_rect, message) {
            self.look_at_security(&ctx, i);
            self.look_at_asks(&ctx, i);
            let mut p = pane(ui, r);
            let why = waiting.iter().find(|(k, _)| *k == i).map(|(_, w)| *w);
            let of_session = line.is_some_and(|l| l.len() > 1);
            if let Some(d) = self.inbox_detail(&mut p, i, why, !wide, of_session, &t) {
                todo = Some(d);
            }
        } else if let (Some(r), Some(l)) = (detail_rect, line) {
            let mut p = pane(ui, r);
            if let Some(d) = self.session_detail(&mut p, l, &waiting, !wide, &t) {
                todo = Some(d);
            }
        } else if let Some(r) = detail_rect {
            let mut p = pane(ui, r);
            card_fill(&p, r);
            p.add_space(24.0);
            p.vertical_centered(|ui| {
                ui.label(
                    RichText::new(crate::tr!(
                        "Choisis un message dans la liste.",
                        "Pick a message in the list."
                    ))
                    .font(typo::text(typo::TEXT))
                    .color(palette::TEXT_FAINT),
                );
            });
        }
        // The arrows move in the list while nothing is being typed.
        if todo.is_none()
            && let Some(i) = current
            && ctx.memory(|m| m.focused().is_none())
        {
            let step = ctx.input(|inp| {
                if inp.key_pressed(egui::Key::ArrowDown) {
                    1
                } else if inp.key_pressed(egui::Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            });
            if step != 0
                && let Some(k) = moved(&list, i, step)
                && k != i
            {
                todo = Some(Do::Select(k));
            }
        }
        if let Some(d) = todo {
            self.inbox_do(ui, d, &lines, actions);
        }
    }

    /// The title, « Vider l'activité » on that list, the copies left without a message, the
    /// reports to condense, and the two lists; `waiting`: how many messages wait.
    fn inbox_head(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        actions: &mut Vec<Action>,
        tab: &mut Shown,
        waiting: usize,
        todo: &mut Option<Do>,
    ) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let title = RichText::new(crate::tr!("Boîte de réception", "Inbox"))
            .font(typo::title(typo::SCREEN_TITLE))
            .color(palette::TEXT);
        let waits = self.inbox_waiting();
        let activity = listed(&self.ws.inbox, &waits, Shown::Activity, None);
        let clear = *tab == Shown::Activity && activity.iter().any(|i| clearable(&self.ws.inbox[*i]));
        let buttons = |ui: &mut egui::Ui, todo: &mut Option<Do>| {
            // « Vider l'activité »: a second click confirms, nothing goes on one slip.
            let confirm_id = egui::Id::unique("inbox-clear-confirm");
            let confirming = ui.data(|d| d.get_temp::<bool>(confirm_id)).unwrap_or(false);
            if clear {
                if confirming {
                    if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                        ui.data_mut(|d| d.insert_temp(confirm_id, false));
                    }
                    let sure = crate::tr!("Confirmer : vider l'activité", "Confirm: clear the activity");
                    let r = ui.add(
                        egui::Button::new(
                            RichText::new(sure)
                                .font(typo::semibold(13.0))
                                .color(palette::SENT_BACK),
                        )
                        .fill(palette::SENT_BACK.gamma_multiply(0.12))
                        .stroke(egui::Stroke::new(
                            1.0,
                            palette::SENT_BACK.gamma_multiply(0.5),
                        ))
                        .corner_radius(8.0)
                        .min_size(egui::vec2(0.0, kit::BUTTON_H)),
                    );
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *todo = Some(Do::ClearActivity);
                        ui.data_mut(|d| d.insert_temp(confirm_id, false));
                    }
                } else if kit::button(ui, crate::tr!("Vider l'activité", "Clear the activity"), false)
                    .clicked()
                {
                    ui.data_mut(|d| d.insert_temp(confirm_id, true));
                }
            }
        };
        if ui.available_width() >= HEAD_ONE_ROW_W {
            ui.horizontal(|ui| {
                ui.label(title);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    buttons(ui, todo)
                });
            });
        } else {
            ui.add(egui::Label::new(title).wrap());
            ui.horizontal(|ui| buttons(ui, todo));
        }
        ui.add_space(4.0);
        // Work left in copies whose end message was deleted: nowhere else to deal with it.
        self.orphans_card(ui, t, actions);
        // Too many days of reports: said here, where they arrive.
        self.old_reports_notice(ui, t, actions);
        // Only what waits is counted.
        let n = waiting.to_string();
        let items = Shown::ALL.map(|value| kit::Tab {
            value,
            label: value.label(),
            count: (value == Shown::Todo && waiting > 0).then_some(n.as_str()),
        });
        let r = egui::ScrollArea::horizontal()
            .id_salt("inbox-tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| kit::tabs(ui, tab, &items))
            .inner;
        super::super::tutorial::mark(ui, "inbox:filters", r.rect);
    }

    /// The card of a session, `messages` being those of its line in the activity.
    fn session_detail(
        &self,
        ui: &mut egui::Ui,
        messages: &[usize],
        waiting: &[(usize, Why)],
        back: bool,
        t: &Tone,
    ) -> Option<Do> {
        let rect = ui.max_rect();
        card_fill(ui, rect);
        let session = &self.ws.inbox[messages[0]].session;
        let mut theirs = waiting.iter().filter(|(i, _)| self.ws.inbox[*i].session == *session);
        let waits = theirs.next().map(|(i, _)| (*i, 1 + theirs.count()));
        let mut todo = None;
        egui::ScrollArea::vertical()
            .id_salt(("inbox-session", session))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 20));
                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 10.0;
                    if back && back_link(ui, t) {
                        todo = Some(Do::Back);
                    }
                    let asked = story::card(ui, &self.ws, messages, waits, t);
                    todo = asked.map(|a| match a {
                        story::Asked::Message(i) => Do::Whole(i),
                        story::Asked::Page(p) => Do::OpenProject(p),
                        story::Asked::Waiting(i) => Do::Find(i),
                        story::Asked::Remove => Do::RemoveSession(messages[0]),
                    }).or(todo.take());
                });
            });
        todo
    }

    /// The lines of the list `tab`, newest first under their day; `current` is the one shown,
    /// by its latest message.
    fn inbox_list(
        &self,
        ui: &mut egui::Ui,
        list: &[Vec<usize>],
        current: Option<usize>,
        tab: Shown,
    ) -> Option<Do> {
        let rect = ui.max_rect();
        card_fill(ui, rect);
        let (now, offset) = (crate::model::now_ms(), auto::local_offset_ms());
        let mut todo = None;
        egui::ScrollArea::vertical()
            .id_salt("inbox-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if list.is_empty() {
                            ui.add_space(12.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(tab.empty())
                                        .font(typo::text(13.0))
                                        .color(palette::TEXT_FAINT),
                                );
                            });
                            return;
                        }
                        let mut group = "";
                        for (k, line) in list.iter().enumerate() {
                            let i = line[0];
                            let m = &self.ws.inbox[i];
                            let g = day_group(m.at, now, offset);
                            if g != group {
                                group = g;
                                ui.add_space(if k == 0 { 2.0 } else { 10.0 });
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(g)
                                            .font(typo::semibold(11.5))
                                            .color(palette::TEXT_FAINT),
                                    );
                                });
                                ui.add_space(4.0);
                            }
                            // No dot in the activity: nothing there waits to be read.
                            let fresh = tab == Shown::Todo && !m.read;
                            let on = current == Some(i);
                            let r = if tab == Shown::Activity && !m.session.is_empty() {
                                let s = Story::of(&self.ws, &m.session);
                                let said = story::Said::of(&self.ws, s.as_ref(), m);
                                list_row(ui, &Row::of_session(m, &said, line.len()), on, fresh)
                            } else {
                                let project = self.project_name(m).unwrap_or_default();
                                list_row(ui, &Row::of_message(m, project), on, fresh)
                            };
                            if k == 0 {
                                super::super::tutorial::mark(ui, "inbox:message", r.rect);
                            }
                            if r.clicked() {
                                todo = Some(Do::Select(i));
                            }
                        }
                    });
            });
        todo
    }

    /// The project a message is about, by its title.
    fn project_name(&self, m: &InboxMsg) -> Option<String> {
        (!m.project.is_empty())
            .then(|| self.ws.page(&m.project).map(|p| p.display_title()))
            .flatten()
    }

    /// Message `i`, whole, in its card. `why`: what it waits for. `back`: a narrow window, with
    /// a way back to the list; `of_session`: opened from its session's card, with a way back.
    fn inbox_detail(
        &self,
        ui: &mut egui::Ui,
        i: usize,
        why: Option<Why>,
        back: bool,
        of_session: bool,
        t: &Tone,
    ) -> Option<Do> {
        let rect = ui.max_rect();
        card_fill(ui, rect);
        let m = &self.ws.inbox[i];
        let project = self.project_name(m);
        let busy = |id: &str| {
            self.orch.runs.iter().any(|l| l.id == id) || self.orch.to_main.iter().any(|x| x == id)
        };
        let run = run_of_message(m, &self.ws.runs, busy);
        let failed = (m.kind == "erreur")
            .then(|| merge_failure_run(m, &self.ws.runs))
            .flatten();
        let paused: Vec<(String, String, Wait)> = self
            .orch
            .runs
            .iter()
            .filter_map(|r| Some((r.id.clone(), r.title.clone(), r.asks()?)))
            .collect();
        // « Résoudre avec l'IA » goes under the title; the other ones stay with the buttons
        // at the end.
        let (fix, unblock) = match inbox_unblock(m, &self.ws.inbox, &self.ws.runs, run, &paused) {
            Some(a @ Unblock::Fix { .. }) => (Some(a), None),
            a => (None, a),
        };
        let asking = run.and_then(|r| {
            self.copy_states()
                .into_iter()
                .find(|(id, _)| *id == r.id)
                .map(|(_, a)| a)
        });
        // « C'est réglé », for what nothing else tells; « Remettre à traiter » after it.
        let settle = match why {
            Some(w) => m.settled_by_hand(w).then_some(true),
            None if m.settled_at > 0 => {
                let open = InboxMsg { settled_at: 0, ..m.clone() };
                let again = Rule::new(&self.ws, &self.inbox_live()).why(&open);
                again.is_some_and(|w| m.settled_by_hand(w)).then_some(false)
            }
            None => None,
        };
        let mut todo = None;
        egui::ScrollArea::vertical()
            .id_salt(("inbox-detail", &m.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(24, 20))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 10.0;
                        if back && back_link(ui, t) {
                            todo = Some(Do::Back);
                        }
                        let session = crate::tr!("← Toute la session", "← The whole session");
                        if of_session && super::super::projects::quiet_link(ui, session, t).clicked() {
                            todo = Some(Do::Session(i));
                        }
                        // Deleted, it would be told again: deciding is the way out.
                        let kept = why == Some(Why::Debate);
                        if let Some(d) = detail_head(ui, m, project.as_deref(), kept, t) {
                            todo = Some(d.into_do(i));
                        }
                        let fixable = fix.is_some();
                        if title_and_text(ui, m, fix.as_ref().map(Unblock::label), t) {
                            todo = fix.map(Do::Unblock);
                        }
                        if let Some(said) = story::settled_alone(m) {
                            pill(ui, &said, palette::DONE);
                        }
                        if let Some(n) = &m.skills {
                            ui.add_space(4.0);
                            if let Some(asked) = news(ui, n, self.skills_adding()) {
                                todo = Some(Do::Skills(i, asked));
                            }
                            ui.add_space(4.0);
                        }
                        if let (Some(p), Some(look)) = (&m.security, &self.security_look)
                            && let Some(asked) = points_list(ui, p, look)
                        {
                            todo = Some(Do::Security(i, asked));
                        }
                        if let Some(asked) = self.asks_shown(ui, m) {
                            todo = Some(Do::Ask(i, asked));
                        }
                        if let Some(crate::start_asks::Ask::Mockups(k)) = &m.asks
                            && let Some(asked) = self.mockups_in_inbox(ui, &m.project, &k.step)
                        {
                            todo = Some(Do::Mockups(m.project.clone(), k.step.clone(), asked));
                        }
                        let (_, analysis) = split_analysis(&m.text);
                        if m.kind == "question" {
                            if let Some(a) = analysis.filter(|a| !a.is_empty()) {
                                analysis_card(ui, a, t);
                            }
                            let debated = start::of_question(&self.ws, &m.id).is_some();
                            if let Some(d) = question_answer(ui, m, debated, t) {
                                todo = Some(match d {
                                    Reply::Send(text) => Do::Answer(i, text),
                                    Reply::Later => Do::Later(i),
                                    Reply::Debate => Do::Debate(i),
                                });
                            }
                        } else {
                            facts_card(ui, &key_facts(m, project.as_deref(), run.or(failed)));
                            if let Some(r) = run.or(failed) {
                                let steps: Vec<&str> = r.steps_done.iter().map(String::as_str).collect();
                                let checks: Vec<&str> = r.checks.iter().map(String::as_str).collect();
                                run_lists(ui, &steps, &checks, t);
                            }
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                                let has_page = m.page.as_ref().is_some_and(|p| !p.is_empty());
                                let open = match (has_page, m.kind.as_str()) {
                                    (true, "fin" | "rapport") => Some(see_report()),
                                    (true, _) => {
                                        Some(crate::tr!("Ouvrir la page", "Open the page"))
                                    }
                                    (false, crate::skills::monthly::KIND) => {
                                        Some(crate::tr!("Ouvrir les skills", "Open the skills"))
                                    }
                                    (false, crate::debate::DECIDE_KIND) => {
                                        Some(crate::tr!("Voir le débat", "See the debate"))
                                    }
                                    (false, _) if !m.project.is_empty() => {
                                        Some(crate::tr!("Ouvrir le projet", "Open the project"))
                                    }
                                    _ => None,
                                };
                                // The main button: the unblocking one when an AI waits, else opening.
                                let buttons = m.skills.is_some() || m.security.is_some() || m.asks.is_some();
                                let mut main = !fixable && !buttons;
                                if let Some(a) = unblock {
                                    let label = a.label();
                                    if kit::button(ui, label, true).clicked() {
                                        todo = Some(Do::Unblock(a));
                                    }
                                    main = false;
                                }
                                if let Some(o) = open
                                    && kit::button(ui, o, main).clicked()
                                {
                                    todo = Some(Do::Open(i));
                                }
                                if let Some(done) = settle {
                                    let said = if done {
                                        crate::tr!("C'est réglé", "It's settled")
                                    } else {
                                        crate::tr!("Remettre à traiter", "Put back to deal with")
                                    };
                                    if kit::button(ui, said, false).clicked() {
                                        todo = Some(Do::Settle(i, done));
                                    }
                                }
                            });
                            // Before « Fusionner »: the screen made, beside its mockup.
                            let pr = self.ws.page(&m.project).and_then(|p| p.project.as_ref());
                            if let (Some(r), Some(pr)) = (run.filter(|r| r.closed.is_empty()), pr)
                                && let Some(s) = pr.steps.iter().find(|s| s.id == r.step)
                                && let Some(design) = crate::app::mockup_choice::before_merge(ui, pr, s)
                            {
                                let open = crate::app::mockup_choice::Asked::Open;
                                todo = Some(Do::Mockups(m.project.clone(), design, open));
                            }
                            if let Some(r) = run
                                && let Some(a) = run_actions(ui, r, asking, t)
                            {
                                todo = Some(Do::Run(r.id.clone(), a));
                            }
                        }
                    });
            });
        todo
    }

    /// Shows the latest question that waits, in « À traiter ».
    fn to_question(&self, ctx: &egui::Context, waiting: &[(usize, Why)]) {
        let last = waiting.iter().rev().find(|(_, w)| *w == Why::Question);
        ctx.data_mut(|d| {
            d.insert_temp(tab_key(), Shown::Todo);
            if let Some((i, _)) = last {
                d.insert_temp(selected_key(), self.ws.inbox[*i].id.clone());
            }
        });
    }

    /// Does what the screen asked for.
    fn inbox_do(
        &mut self,
        ui: &mut egui::Ui,
        d: Do,
        lines: &[Vec<usize>],
        actions: &mut Vec<Action>,
    ) {
        let list = &heads(lines);
        let ctx = ui.ctx().clone();
        let select = |ctx: &egui::Context, id: &str| {
            ctx.data_mut(|d| d.insert_temp(selected_key(), id.to_string()))
        };
        // Dealt with, the message stays in the list while it is shown.
        let held = match &d {
            Do::Security(i, _) | Do::Ask(i, _) => Some(*i),
            Do::Mockups(..) | Do::Run(..) => {
                let id: Option<String> = ctx.data(|d| d.get_temp(selected_key()));
                chosen(&self.ws.inbox, list, id.as_deref())
            }
            _ => None,
        };
        let in_todo = ctx.data(|d| d.get_temp::<Shown>(tab_key())).unwrap_or_default() == Shown::Todo;
        if let Some(i) = held.filter(|_| in_todo) {
            let id = self.ws.inbox[i].id.clone();
            select(&ctx, &id);
            ctx.data_mut(|d| d.insert_temp(held_key(), id));
        }
        match d {
            Do::Select(i) => {
                select(&ctx, &self.ws.inbox[i].id);
                ctx.data_mut(|d| {
                    d.insert_temp(narrow_key(), true);
                    d.remove_temp::<String>(held_key());
                    d.remove_temp::<String>(whole_key());
                });
                for &k in lines.iter().find(|l| l.contains(&i)).into_iter().flatten() {
                    let m = &mut self.ws.inbox[k];
                    if !m.read {
                        m.read = true;
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                }
            }
            Do::Whole(i) => {
                let id = self.ws.inbox[i].id.clone();
                select(&ctx, &id);
                ctx.data_mut(|d| d.insert_temp(whole_key(), id));
            }
            Do::Session(i) => {
                select(&ctx, &self.ws.inbox[i].id);
                ctx.data_mut(|d| d.remove_temp::<String>(whole_key()));
            }
            Do::Find(i) => {
                show_message(&ctx, &self.ws.inbox[i].id);
                ctx.request_repaint();
            }
            Do::RemoveSession(i) => {
                if let Some(k) = beside(list, i) {
                    select(&ctx, &self.ws.inbox[k].id);
                }
                let line = lines.iter().find(|l| l.contains(&i));
                // Newest first: those left to remove keep their place.
                for &k in line.into_iter().flatten() {
                    if clearable(&self.ws.inbox[k]) {
                        self.inbox_removed.insert(self.ws.inbox.remove(k).id);
                    }
                }
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            Do::Back => {
                ctx.data_mut(|d| d.insert_temp(narrow_key(), false));
            }
            Do::Answer(i, text) => self.save_answer(i, text),
            Do::Later(i) => {
                self.ws.inbox[i].read = true;
                self.dirty_since.get_or_insert_with(Instant::now);
                if let Some(k) = after_later(&self.ws.inbox, list, i) {
                    select(&ctx, &self.ws.inbox[k].id);
                }
            }
            Do::Debate(i) => {
                let m = &mut self.ws.inbox[i];
                m.read = true;
                let id = m.id.clone();
                let made = start::from_question(&mut self.ws, &id);
                self.show_started(made);
            }
            Do::Open(i) => {
                let m = &mut self.ws.inbox[i];
                m.read = true;
                if m.kind == crate::assignments::KIND {
                    super::super::projects::show_steps(&ctx, &m.project);
                } else if m.kind == crate::debate::TASK_KIND {
                    // Where the sub-tasks are proposed.
                    super::super::projects::show_steps(&ctx, &m.project);
                    super::super::projects::show_new_task(&ctx, &m.project);
                }
                let project = m.project.clone();
                if let Some(debate) = crate::debate::to_decide_told(m).map(str::to_string) {
                    self.show_debate(debate);
                } else if let Some(p) = m.page.clone().filter(|p| !p.is_empty()) {
                    actions.push(Action::Open(p));
                } else if m.kind == crate::skills::monthly::KIND && !project.is_empty() {
                    self.show_skills_of(&project);
                } else if !m.project.is_empty() {
                    actions.push(Action::Open(m.project.clone()));
                } else if m.kind == crate::skills::monthly::KIND {
                    self.show_skills();
                }
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            Do::OpenProject(p) => actions.push(Action::Open(p)),
            Do::Settle(i, done) => {
                // It goes to the other list: the one below takes its place.
                if let Some(k) = next_to(lines, i) {
                    select(&ctx, &self.ws.inbox[k].id);
                }
                let m = &mut self.ws.inbox[i];
                if done {
                    m.settle(crate::model::now_ms());
                } else {
                    m.unsettle();
                }
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            Do::Remove(i) => {
                // The rest of its session, else the one below, takes its place.
                if let Some(k) = next_to(lines, i) {
                    select(&ctx, &self.ws.inbox[k].id);
                }
                let m = self.ws.inbox.remove(i);
                self.inbox_removed.insert(m.id);
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            Do::Unblock(Unblock::Answer) => {
                let waiting = self.inbox_waiting();
                self.to_question(&ctx, &waiting);
            }
            Do::Unblock(Unblock::Terminal(id)) => {
                self.orch.watching = Some(id);
                self.view = View::Orchestra;
            }
            Do::Unblock(Unblock::Steps(project)) => {
                super::super::projects::focus_steps(&ctx, &project);
                actions.push(Action::Open(project));
            }
            Do::Unblock(Unblock::Fix { run, error }) => self.fix_merge(&ctx, &run, &error),
            Do::Run(id, a) => self.run_action(&ctx, &id, a),
            Do::Skills(i, asked) => {
                let id = self.ws.inbox[i].id.clone();
                self.skills_news_asked(&ctx, &id, asked);
            }
            Do::Security(i, asked) => self.security_point_asked(&ctx, i, asked),
            Do::Ask(i, asked) => self.ask_answered(i, asked),
            Do::Mockups(project, step, asked) => {
                self.mockup_asked(&ctx, &project, &step, asked, actions);
            }
            Do::ClearActivity => {
                let waiting = self.inbox_waiting();
                let mut gone = listed(&self.ws.inbox, &waiting, Shown::Activity, None);
                gone.retain(|i| clearable(&self.ws.inbox[*i]));
                let n = gone.len();
                // Newest first: those left to remove keep their place.
                for i in gone {
                    self.inbox_removed.insert(self.ws.inbox.remove(i).id);
                }
                self.dirty_since.get_or_insert_with(Instant::now);
                self.ack(crate::trf!(
                    "{n} messages supprimés.",
                    "{n} messages deleted."
                ));
            }
        }
    }
}

/// The message's title and text, with `button` between them when there is one: the text of a
/// failed merge can be long, and the button would be off the screen after it. True when it is
/// clicked.
fn title_and_text(ui: &mut egui::Ui, m: &InboxMsg, button: Option<&str>, t: &Tone) -> bool {
    ui.add(
        egui::Label::new(
            RichText::new(&m.title)
                .font(typo::title(20.0))
                .color(palette::TEXT),
        )
        .wrap()
        .selectable(true),
    );
    let clicked = button.is_some_and(|b| kit::button(ui, b, true).clicked());
    let (text, _) = split_analysis(&m.text);
    let text = text.trim();
    // Its points are drawn one by one, with their buttons.
    if m.security.is_none() && !text.is_empty() && text != m.title.trim() {
        crate::app::rich::markdown(ui, text, 14.0, t);
    }
    clicked
}

/// A child of `ui` drawn in `rect` only.
fn pane(ui: &mut egui::Ui, rect: egui::Rect) -> egui::Ui {
    let mut c = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    c.set_clip_rect(rect.intersect(ui.clip_rect()));
    c
}

/// A card's fill and border over the whole of `rect`.
fn card_fill(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().rect(
        rect,
        kit::CARD_ROUND,
        palette::CARD,
        (1.0, palette::BORDER),
        egui::StrokeKind::Inside,
    );
}

/// A word in a tinted pill: a kind, a state.
pub(super) fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), typo::semibold(11.0), color);
    let (rect, resp) =
        ui.allocate_exact_size(g.size() + egui::vec2(14.0, 6.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 6.0, color.gamma_multiply(0.16));
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, color);
    resp
}

/// A label that leaves the clicks to the row under it.
pub(super) fn still(ui: &mut egui::Ui, text: RichText) -> egui::Response {
    ui.add(egui::Label::new(text).selectable(false).truncate())
}

/// The button that opens a session's report.
pub(super) fn see_report() -> &'static str {
    crate::tr!("Voir le rapport", "See the report")
}

/// The narrow window's way back to the list; true when it is clicked.
fn back_link(ui: &mut egui::Ui, t: &Tone) -> bool {
    let all = crate::tr!("← Tous les messages", "← All messages");
    super::super::projects::quiet_link(ui, all, t).clicked()
}

/// What a line of the list says.
struct Row<'a> {
    id: &'a str,
    at: u64,
    kind: (Color32, &'static str),
    /// A question's, or « Réglé tout seul ».
    state: Option<(Color32, &'static str)>,
    title: &'a str,
    /// Under the title: the project, with the AI and the number of messages for a session.
    under: String,
}

impl<'a> Row<'a> {
    fn of_message(m: &'a InboxMsg, project: String) -> Row<'a> {
        let alone = crate::tr!("Réglé tout seul", "Settled by itself");
        let alone = m.settled_alone.then_some((palette::DONE, alone));
        Row {
            id: &m.id,
            at: m.at,
            kind: kind_look(&m.kind),
            state: question_state(m).or(alone),
            title: &m.title,
            under: project,
        }
    }

    /// `latest`: the session's latest message in the list, of `messages`.
    fn of_session(latest: &'a InboxMsg, said: &'a story::Said, messages: usize) -> Row<'a> {
        Row {
            id: &latest.session,
            at: latest.at,
            kind: (palette::DONE, crate::tr!("Session", "Session")),
            state: None,
            title: &said.title,
            under: said.line(messages),
        }
    }
}

/// One line of the list: its kind in colour (and its state), its age, a dot while unread, its
/// title on one line and what is under it. The whole row is one button.
fn list_row(ui: &mut egui::Ui, m: &Row, on: bool, unread: bool) -> egui::Response {
    let (color, kind) = m.kind;
    let r = ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("inbox-row", m.id))
            .sense(egui::Sense::click()),
        |ui| {
            let hovered = ui.response().contains_pointer();
            let fill = if on {
                palette::RAISED
            } else if hovered {
                palette::CARD_HOVER
            } else {
                Color32::TRANSPARENT
            };
            let frame = egui::Frame::new()
                .fill(fill)
                .corner_radius(10.0)
                .inner_margin(egui::Margin {
                    left: 14,
                    right: 10,
                    top: 9,
                    bottom: 9,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
                    ui.horizontal(|ui| {
                        still(
                            ui,
                            RichText::new(kind).font(typo::semibold(11.5)).color(color),
                        );
                        if let Some((c, s)) = m.state {
                            still(
                                ui,
                                RichText::new("·")
                                    .font(typo::text(11.5))
                                    .color(palette::TEXT_FAINT),
                            );
                            still(ui, RichText::new(s).font(typo::medium(11.5)).color(c));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if unread {
                                kit::status_dot(
                                    ui,
                                    palette::ACCENT,
                                    crate::tr!("Non lu", "Unread"),
                                );
                            }
                            still(
                                ui,
                                RichText::new(super::super::chrome::relative_time(m.at))
                                    .font(typo::text(11.5))
                                    .color(palette::TEXT_FAINT),
                            );
                        });
                    });
                    let font = if unread {
                        typo::semibold(13.5)
                    } else {
                        typo::medium(13.5)
                    };
                    still(
                        ui,
                        RichText::new(m.title).font(font).color(if on || unread {
                            palette::TEXT
                        } else {
                            palette::TEXT_SECOND
                        }),
                    );
                    if !m.under.is_empty() {
                        still(
                            ui,
                            RichText::new(&m.under)
                                .font(typo::text(typo::CAPTION))
                                .color(palette::TEXT_FAINT),
                        );
                    }
                });
            // The kind's stripe on the left: full while unread or chosen.
            let rect = frame.response.rect;
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    rect.left_top() + egui::vec2(0.0, 8.0),
                    egui::pos2(rect.left() + STRIPE_W, rect.bottom() - 8.0),
                ),
                1.5,
                color.gamma_multiply(if unread || on { 1.0 } else { 0.4 }),
            );
        },
    );
    r.response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, m.title));
    r.response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the head of a message asks for.
enum Head {
    Project(String),
    Remove,
}

impl Head {
    fn into_do(self, i: usize) -> Do {
        match self {
            Head::Project(p) => Do::OpenProject(p),
            Head::Remove => Do::Remove(i),
        }
    }
}

/// Above a message: its kind, a question's state, its project (a link), when it came, and
/// the ✕ to delete it (a question twice: an AI may be waiting for its answer), unless `kept`.
fn detail_head(
    ui: &mut egui::Ui,
    m: &InboxMsg,
    project: Option<&str>,
    kept: bool,
    t: &Tone,
) -> Option<Head> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (color, kind) = kind_look(&m.kind);
        pill(ui, kind, color);
        if let Some((c, s)) = question_state(m) {
            pill(ui, s, c);
        }
        if let Some(p) = project
            && super::super::projects::quiet_link(ui, p, t)
                .on_hover_text(crate::tr!("Ouvrir le projet", "Open the project"))
                .clicked()
        {
            out = Some(Head::Project(m.project.clone()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if m.kind == "question" {
                if delete_question_button(ui, &m.id, t) {
                    out = Some(Head::Remove);
                }
            } else if !kept && super::super::icons::delete_cross(
                ui,
                22.0,
                t.tertiary,
                t.text,
                t.selected,
                crate::tr!("Supprimer", "Delete"),
            )
            .clicked()
            {
                out = Some(Head::Remove);
            }
            ui.label(
                RichText::new(super::super::chrome::relative_time(m.at))
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
            );
        });
    });
    out
}

/// The responder's analysis, whole, on the AI's violet.
fn analysis_card(ui: &mut egui::Ui, analysis: &str, t: &Tone) {
    egui::Frame::new()
        .fill(palette::AI_CARD)
        .stroke(egui::Stroke::new(1.0, palette::ACCENT.gamma_multiply(0.35)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(crate::tr!("Analyse du répondeur", "Responder's analysis"))
                    .font(typo::semibold(typo::CAPTION))
                    .color(palette::ACCENT_LIGHT),
            );
            ui.add_space(4.0);
            crate::app::rich::markdown(ui, analysis, 13.5, t);
        });
}

/// What the answer part of a question asks for.
enum Reply {
    Send(String),
    Later,
    Debate,
}

/// Under a question: the answer given (with « Modifier »), or the options a row each, the
/// field, « Envoyer », « En faire un débat » and « Plus tard ». The drafts are those of the
/// old inbox and of the project's page, so a started answer follows the question.
/// `debated`: the question has its debate already.
fn question_answer(ui: &mut egui::Ui, m: &InboxMsg, debated: bool, t: &Tone) -> Option<Reply> {
    let draft_id = answer_draft(&m.id);
    let edit_id = egui::Id::unique(("inbox-edit", &m.id));
    let pick_id = egui::Id::unique(("inbox-pick", &m.id));
    let editing = ui.data(|d| d.get_temp::<bool>(edit_id)).unwrap_or(false);
    if !m.answer.trim().is_empty() && !editing {
        if given_answer(ui, m, t) {
            ui.data_mut(|d| {
                d.insert_temp(draft_id, m.answer.clone());
                d.insert_temp(edit_id, true);
            });
        }
        return None;
    }
    let mut out = None;
    let mut draft: String = ui.data(|d| d.get_temp(draft_id)).unwrap_or_default();
    let mut pick = ui
        .data(|d| d.get_temp::<Option<usize>>(pick_id))
        .flatten()
        .filter(|i| *i < m.options.len());
    if !m.options.is_empty() {
        ui.label(
            RichText::new(crate::tr!("Options", "Options"))
                .font(typo::semibold(typo::CAPTION))
                .color(palette::TEXT_FAINT),
        );
        for (k, o) in m.options.iter().enumerate() {
            if option_row(ui, &m.id, k, o, pick == Some(k)).clicked() {
                pick = if pick == Some(k) { None } else { Some(k) };
            }
        }
    }
    let hint = match (m.options.is_empty(), pick.is_some()) {
        (true, _) => crate::tr!("Répondre à l'IA…", "Answer the AI…"),
        (false, true) => crate::tr!(
            "Ajouter une précision (facultatif)…",
            "Add a detail (optional)…"
        ),
        (false, false) => crate::tr!("Ou répondre autrement…", "Or answer otherwise…"),
    };
    let te = ui.add(
        egui::TextEdit::multiline(&mut draft)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .font(typo::text(typo::TEXT))
            .hint_text(crate::app::faces::hint(ui, hint)),
    );
    let send_key =
        te.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
    let ok = pick.is_some() || !draft.trim().is_empty();
    let mut send = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        send = ui
            .add_enabled_ui(ok, |ui| {
                kit::button(ui, crate::tr!("Envoyer", "Send"), true)
            })
            .inner
            .clicked()
            || (ok && send_key);
        let debate = if debated {
            crate::tr!("Voir le débat", "See the debate")
        } else {
            crate::tr!("En faire un débat", "Make it a debate")
        };
        if kit::button(ui, debate, false)
            .on_hover_text(crate::tr!(
                "Deux IA en débattent avant que tu tranches ; la question reste en attente",
                "Two AIs debate it before you decide; the question keeps waiting"
            ))
            .clicked()
        {
            out = Some(Reply::Debate);
        }
        if editing {
            if kit::button(ui, crate::tr!("Annuler", "Cancel"), false).clicked() {
                ui.data_mut(|d| d.insert_temp(edit_id, false));
            }
        } else if kit::button(ui, crate::tr!("Plus tard", "Later"), false)
            .on_hover_text(crate::tr!(
                "Garde la question en attente, avec ce que tu as écrit, et passe à la suivante",
                "Keeps the question waiting, with what you wrote, and goes to the next one"
            ))
            .clicked()
        {
            out = Some(Reply::Later);
        }
    });
    let hint = if cfg!(target_os = "macos") {
        crate::tr!("⌘ Entrée pour envoyer", "⌘ Enter to send")
    } else {
        crate::tr!("Ctrl+Entrée pour envoyer", "Ctrl+Enter to send")
    };
    ui.label(
        RichText::new(hint)
            .font(typo::text(11.5))
            .color(palette::TEXT_FAINT),
    );
    if send {
        let text = picked_answer(pick.and_then(|i| m.options.get(i)), &draft);
        out = Some(Reply::Send(crate::richtext::clean(&text, 4000)));
        draft.clear();
        pick = None;
        ui.data_mut(|d| d.insert_temp(edit_id, false));
    }
    ui.data_mut(|d| {
        d.insert_temp(draft_id, draft);
        d.insert_temp(pick_id, pick);
    });
    out
}

/// One option of the responder: a round to pick it, its words whole, « Recommandée » for the
/// first. The whole row is one button.
fn option_row(ui: &mut egui::Ui, id: &str, k: usize, text: &str, on: bool) -> egui::Response {
    let r = ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("inbox-option", id, k))
            .sense(egui::Sense::click()),
        |ui| {
            let hovered = ui.response().contains_pointer();
            let stroke = if on {
                palette::ACCENT
            } else if hovered {
                palette::TEXT_FAINT
            } else {
                palette::BORDER
            };
            egui::Frame::new()
                .fill(if on {
                    palette::ACCENT.gamma_multiply(0.12)
                } else {
                    palette::BG
                })
                .stroke(egui::Stroke::new(1.0, stroke))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        let (dot, _) =
                            ui.allocate_exact_size(egui::vec2(16.0, 18.0), egui::Sense::hover());
                        let c = egui::pos2(dot.center().x, dot.top() + 9.0);
                        ui.painter().circle_stroke(
                            c,
                            6.5,
                            (
                                1.5,
                                if on {
                                    palette::ACCENT
                                } else {
                                    palette::TEXT_FAINT
                                },
                            ),
                        );
                        if on {
                            ui.painter().circle_filled(c, 3.5, palette::ACCENT);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            if k == 0 {
                                pill(
                                    ui,
                                    crate::tr!("Recommandée", "Recommended"),
                                    palette::ACCENT_LIGHT,
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(text.trim())
                                        .font(typo::text(13.5))
                                        .color(palette::TEXT),
                                )
                                .wrap()
                                .selectable(false),
                            );
                        });
                    });
                });
        },
    );
    let label = if k == 0 {
        crate::trf!("Recommandée : {}", "Recommended: {}", text.trim())
    } else {
        text.trim().to_string()
    };
    r.response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
    r.response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The answer the person gave, with when, « Modifier », and whether an AI took it in; true
/// when « Modifier » is clicked.
fn given_answer(ui: &mut egui::Ui, m: &InboxMsg, t: &Tone) -> bool {
    let mut clicked = false;
    egui::Frame::new()
        .fill(palette::ACCENT.gamma_multiply(0.08))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::tr!("Ta réponse", "Your answer"))
                        .font(typo::semibold(typo::CAPTION))
                        .color(palette::ACCENT_LIGHT),
                );
                if m.answered_at > 0 {
                    ui.label(
                        RichText::new(super::super::chrome::relative_time(m.answered_at))
                            .font(typo::text(11.5))
                            .color(palette::TEXT_FAINT),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked =
                        super::super::projects::quiet_link(ui, crate::tr!("Modifier", "Edit"), t)
                            .clicked();
                });
            });
            ui.add(
                egui::Label::new(
                    RichText::new(m.answer.trim())
                        .font(typo::text(13.5))
                        .color(palette::TEXT),
                )
                .wrap()
                .selectable(true),
            );
        });
    let (note, color) = if m.answer_seen() {
        (
            crate::trf!(
                "✓ Prise en compte par l'IA {}",
                "✓ Taken in by the AI {}",
                super::super::chrome::relative_time(m.seen_at)
            ),
            palette::DONE,
        )
    } else {
        (
            answer_note(m.project.is_empty()).to_string(),
            palette::TEXT_FAINT,
        )
    };
    ui.add(egui::Label::new(RichText::new(note).font(typo::text(11.5)).color(color)).wrap());
    clicked
}

/// The key facts in two columns, name on the left in faint text.
pub(super) fn facts_card(ui: &mut egui::Ui, facts: &[(&str, String)]) {
    egui::Frame::new()
        .fill(palette::BG)
        .stroke(egui::Stroke::new(1.0, palette::BORDER))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            // The names' column: as wide as the longest name.
            let name_w = facts
                .iter()
                .map(|(n, _)| {
                    ui.painter()
                        .layout_no_wrap(n.to_string(), typo::text(13.0), palette::TEXT_FAINT)
                        .size()
                        .x
                })
                .fold(0.0, f32::max)
                + FACT_GAP;
            for (name, value) in facts {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        egui::vec2(name_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(name_w);
                            ui.label(
                                RichText::new(*name)
                                    .font(typo::text(13.0))
                                    .color(palette::TEXT_FAINT),
                            );
                        },
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(value)
                                .font(typo::text(13.0))
                                .color(palette::TEXT),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
            }
        });
}

/// Between a fact's name and its value.
const FACT_GAP: f32 = 18.0;

/// A session's finished steps and its checks, when it has some.
pub(super) fn run_lists(ui: &mut egui::Ui, steps_done: &[&str], checks: &[&str], t: &Tone) {
    let section = |ui: &mut egui::Ui, name: &str| {
        ui.label(
            RichText::new(name)
                .font(typo::semibold(typo::CAPTION))
                .color(palette::TEXT_FAINT),
        );
    };
    if !steps_done.is_empty() {
        section(ui, crate::tr!("Étapes finies", "Steps done"));
        for s in steps_done {
            ui.horizontal(|ui| {
                kit::status_dot(ui, palette::DONE, crate::tr!("Finie", "Done"));
                ui.add(
                    egui::Label::new(RichText::new(*s).font(typo::text(13.0)).color(palette::TEXT))
                        .wrap(),
                );
            });
        }
    }
    if !checks.is_empty() {
        section(ui, crate::tr!("Vérifications", "Checks"));
        for c in checks {
            ui.add(
                egui::Label::new(RichText::new(*c).font(typo::code(12.0)).color(t.secondary))
                    .wrap()
                    .selectable(true),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn msg(id: &str, kind: &str, at: u64) -> InboxMsg {
        InboxMsg {
            id: id.into(),
            kind: kind.into(),
            at,
            title: format!("Titre {id}"),
            ..Default::default()
        }
    }

    fn inbox() -> Vec<InboxMsg> {
        let mut sorting = msg("q-tri", "question", 5);
        sorting.triage = crate::model::TRIAGE_RUNNING.into();
        let mut answered = msg("q2", "question", 3);
        answered.answer = "Oui".into();
        vec![
            msg("q1", "question", 1),
            msg("f1", "fin", 2),
            answered,
            msg("r1", "rapport", 4),
            sorting,
            msg("e1", "erreur", 6),
            msg("m1", crate::mentions::KIND, 7),
        ]
    }

    fn ids(inbox: &[InboxMsg], list: &[usize]) -> Vec<String> {
        list.iter().map(|&i| inbox[i].id.clone()).collect()
    }

    #[test]
    fn what_waits_is_apart_from_the_activity_newest_first() {
        let ib = inbox();
        let w = [(0, Why::Question), (5, Why::Failure)];
        assert_eq!(ids(&ib, &listed(&ib, &w, Shown::Todo, None)), ["e1", "q1"]);
        // A question still with the responder is in neither.
        let activity = listed(&ib, &w, Shown::Activity, None);
        assert_eq!(ids(&ib, &activity), ["m1", "r1", "q2", "f1"]);
        // Just dealt with, and still shown.
        assert_eq!(ids(&ib, &listed(&ib, &w[..1], Shown::Todo, Some("e1"))), ["e1", "q1"]);
        let activity = listed(&ib, &w[..1], Shown::Activity, Some("e1"));
        assert_eq!(ids(&ib, &activity), ["m1", "r1", "q2", "f1"]);
    }

    #[test]
    fn clearing_the_activity_keeps_an_answer_no_ai_has_received() {
        let mut m = msg("q", "question", 1);
        (m.project, m.answer, m.answered_at) = ("p".into(), "Oui".into(), 5);
        assert!(!clearable(&m));
        m.seen_at = 6;
        assert!(clearable(&m));
        assert!(clearable(&msg("f", "fin", 1)));
    }

    #[test]
    fn the_message_shown_is_the_one_chosen_while_listed_else_the_first() {
        let ib = inbox();
        let all: Vec<usize> = (0..ib.len()).rev().filter(|i| !ib[*i].being_sorted()).collect();
        assert_eq!(
            chosen(&ib, &all, Some("f1")).map(|i| ib[i].id.as_str()),
            Some("f1")
        );
        // Not in this list any more: its first.
        let errors = [5];
        assert_eq!(
            chosen(&ib, &errors, Some("f1")).map(|i| ib[i].id.as_str()),
            Some("e1")
        );
        assert_eq!(
            chosen(&ib, &all, None).map(|i| ib[i].id.as_str()),
            Some("m1")
        );
        assert_eq!(chosen(&ib, &[], Some("f1")), None);
    }

    #[test]
    fn later_goes_to_the_next_question_waiting_else_to_the_next_message() {
        let mut ib = inbox();
        ib.push(msg("q3", "question", 8));
        let all: Vec<usize> = (0..ib.len()).rev().filter(|i| !ib[*i].being_sorted()).collect();
        let pos = |id: &str| ib.iter().position(|m| m.id == id).unwrap();
        // From the newest question, down to the other one waiting (q2 is answered).
        assert_eq!(after_later(&ib, &all, pos("q3")), Some(pos("q1")));
        // From the last one, back up to the one waiting above.
        assert_eq!(after_later(&ib, &all, pos("q1")), Some(pos("q3")));
        // Nothing else waits: the message below, else above.
        let qs = &all[1..];
        assert_eq!(after_later(&ib[..7], qs, pos("q1")), Some(pos("f1")));
        assert_eq!(after_later(&ib, &[pos("q1")], pos("q1")), None);
    }

    #[test]
    fn the_list_is_380_wide_on_a_large_window_and_never_under_300() {
        // A 1440 window, less the spaces and the side column (300) and the margins.
        assert_eq!(list_width(1440.0 - 300.0 - 2.0 * PAD), 380.0);
        assert_eq!(list_width(2400.0), 380.0);
        assert_eq!(list_width(TWO_PANES_W), 300.0);
    }

    #[test]
    fn the_arrows_stay_within_the_list() {
        assert_eq!(moved(&[4, 2, 0], 4, -1), Some(4));
        assert_eq!(moved(&[4, 2, 0], 4, 1), Some(2));
        assert_eq!(moved(&[4, 2, 0], 0, 1), Some(0));
        assert_eq!(moved(&[4, 2, 0], 7, 1), None);
        // One that leaves the list gives its place to the one below, else above.
        assert_eq!(beside(&[4, 2, 0], 2), Some(0));
        assert_eq!(beside(&[4, 2, 0], 0), Some(2));
        assert_eq!(beside(&[4], 4), None);
    }

    #[test]
    fn a_message_that_leaves_its_session_gives_its_place_to_the_rest_of_it() {
        let lines = [vec![9], vec![7, 5, 2], vec![4]];
        assert_eq!(heads(&lines), [9, 7, 4]);
        assert_eq!(next_to(&lines, 5), Some(7));
        assert_eq!(next_to(&lines, 7), Some(5));
        // Alone on its line: the one below, else above.
        assert_eq!(next_to(&lines, 9), Some(7));
        assert_eq!(next_to(&lines, 4), Some(7));
        assert_eq!(next_to(&lines, 3), None);
    }

    #[test]
    fn a_session_end_says_its_sessions_facts() {
        let m = msg("f1", "fin", 1_700_000_000_000);
        let r = RunRecord {
            title: "Orchestra".into(),
            tool: "Claude Code".into(),
            started: 1_700_000_000_000,
            ended: 1_700_000_000_000 + 65 * 60_000,
            turns: 4,
            steps_done: vec!["Une".into(), "Deux".into()],
            outcome: "plus d'étape ouverte".into(),
            branch: "orchestra/auto".into(),
            ..Default::default()
        };
        let facts = key_facts(&m, Some("Orchestra"), Some(&r));
        let names: Vec<&str> = facts.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            [
                "Reçu",
                "Projet",
                "Session",
                "IA",
                "Durée",
                "Tours",
                "Étapes finies",
                "Arrêt",
                "Branche"
            ]
        );
        assert_eq!(facts[4].1, "1 h 05");
        assert_eq!(facts[6].1, "2");
        // Without a session: when, and the project if any.
        assert_eq!(key_facts(&m, None, None).len(), 1);
        assert_eq!(span(12 * 60_000), "12 min");
    }

    /// Draws the answer part of `m`; what it asked for, by its kind and text.
    fn answer_harness(m: InboxMsg) -> Harness<'static, (bool, Option<String>)> {
        debated_harness(m, false)
    }

    fn debated_harness(m: InboxMsg, debated: bool) -> Harness<'static, (bool, Option<String>)> {
        let t = tone(true);
        let mut h = Harness::builder().with_size([640.0, 600.0]).build_ui_state(
            move |ui, (ready, out): &mut (bool, Option<String>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    // « ⌘ » comes from the system's fonts, which the tests don't load.
                    ui.ctx()
                        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                    *ready = true;
                    return;
                }
                match question_answer(ui, &m, debated, &t) {
                    Some(Reply::Send(s)) => *out = Some(s),
                    Some(Reply::Later) => *out = Some("<plus tard>".into()),
                    Some(Reply::Debate) => *out = Some("<débat>".into()),
                    None => {}
                }
            },
            (false, None),
        );
        h.run_steps(3);
        h
    }

    #[test]
    fn a_question_is_answered_with_an_option_picked_on_its_row() {
        let mut m = msg("q1", "question", 1);
        m.options = vec!["Garder l'export".into(), "Le retirer".into()];
        let mut h = answer_harness(m);
        h.get_by_label("Recommandée : Garder l'export");
        // Nothing picked or written: « Envoyer » does nothing.
        h.get_by_label("Envoyer").click();
        h.run_steps(2);
        assert_eq!(h.state().1, None);
        h.get_by_label("Le retirer").click();
        h.run_steps(2);
        h.get_by_label("Envoyer").click();
        h.run_steps(2);
        assert_eq!(h.state().1.as_deref(), Some("Le retirer"));
    }

    #[test]
    fn a_question_starts_a_debate_or_opens_its_own() {
        for (debated, label) in [(false, "En faire un débat"), (true, "Voir le débat")] {
            let mut h = debated_harness(msg("q1", "question", 1), debated);
            h.get_by_label(label).click();
            h.run_steps(2);
            assert_eq!(h.state().1.as_deref(), Some("<débat>"));
        }
    }

    #[test]
    fn the_fix_button_stays_in_sight_above_a_long_error() {
        let label = Unblock::Fix {
            run: "r1".into(),
            error: String::new(),
        }
        .label();
        let mut m = msg("e1", "erreur", 1);
        m.text = "Conflit dans un fichier.\n\n".repeat(80);
        let t = tone(true);
        let mut h = Harness::builder().with_size([640.0, 400.0]).build_ui_state(
            move |ui, (ready, clicked): &mut (bool, bool)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    *clicked |= title_and_text(ui, &m, Some(label), &t);
                });
            },
            (false, false),
        );
        h.run_steps(3);
        let button = h.get_by_label(label).rect();
        assert!(button.bottom() < 200.0, "{button:?}");
        h.get_by_label(label).click();
        h.run_steps(2);
        assert!(h.state().1);
    }

    #[test]
    fn the_command_adding_rust_analyzer_is_copied() {
        let missing = crate::rust_analyzer::Missing { rustup: true };
        let mut m = msg("i1", "info", 1);
        m.title = missing.title().into();
        m.text = missing.text();
        let t = tone(true);
        let mut h = Harness::builder().with_size([640.0, 500.0]).build_ui_state(
            move |ui, (ready, copied): &mut (bool, Option<String>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                title_and_text(ui, &m, None, &t);
                ui.ctx().output(|o| {
                    for c in &o.commands {
                        if let egui::OutputCommand::CopyText(text) = c {
                            *copied = Some(text.clone());
                        }
                    }
                });
            },
            (false, None),
        );
        h.run_steps(3);
        h.get_by_label("Copier").click();
        h.run_steps(2);
        let copied = h.state().1.as_deref().map(str::trim);
        assert_eq!(copied, Some("rustup component add rust-analyzer"));
    }

    #[test]
    fn later_keeps_the_question() {
        let mut h = answer_harness(msg("q1", "question", 1));
        h.get_by_label("Plus tard").click();
        h.run_steps(2);
        assert_eq!(h.state().1.as_deref(), Some("<plus tard>"));
    }

    #[test]
    fn an_answered_question_shows_its_answer_and_can_be_edited() {
        let mut m = msg("q1", "question", 1);
        m.answer = "Oui, garde-le".into();
        let mut h = answer_harness(m);
        h.get_by_label("Ta réponse");
        h.get_by_label("Oui, garde-le");
        assert!(h.query_by_label("Plus tard").is_none());
        h.get_by_label("Modifier").click();
        h.run_steps(2);
        // Editing: the field and « Annuler », no « Plus tard ».
        h.get_by_label("Annuler");
        assert!(h.query_by_label("Plus tard").is_none());
    }
}
