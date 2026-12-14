//! The side of a project's page: on a window wide enough, a panel as tall as the page says
//! where the project stands and who works on it, while the work (questions, tasks, the
//! person's notes) keeps the left. The same sections, in the page's text, on a narrow one.

use super::*;
use crate::app::chat_history::SavedChat;
use crate::app::parts::{SessionLine, age, session_line};
use crate::app::style::{RED, SMALL};
use crate::model::LiveKind;
use crate::project::{SessionRef, SummaryDigest};

/// Under this width, the page is a single column.
pub(in crate::app) const SIDE_FROM: f32 = 860.0;
/// The panel's blank space left and right of its content.
pub(in crate::app) const SIDE_PAD: f32 = 22.0;

/// The panel's width on a page `avail` wide; None: no room for it.
pub(in crate::app) fn side_width(avail: f32) -> Option<f32> {
    (avail >= SIDE_FROM).then(|| (avail * 0.33).clamp(290.0, 360.0))
}

/// The live blocks of `page` the panel takes, in the page's order.
pub(in crate::app) fn side_kinds(page: &Page) -> Vec<LiveKind> {
    let mut kinds = vec![];
    for k in page.blocks.iter().filter_map(|b| b.live()) {
        if matches!(k, LiveKind::Summary | LiveKind::Activity) && !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    kinds
}

/// The panel's ground, as tall as the window whatever it holds, apart from the page by a
/// line. Drawn before the page.
/// Goes to `edge`, under the page's scroll bar too.
pub(in crate::app) fn side_back(ui: &egui::Ui, side: egui::Rect, edge: f32) {
    let dark = ui.visuals().dark_mode;
    // The same ground as the page bar's panels, a shade off the page's own.
    let fill = rgb(if dark {
        original::dark::SIDEBAR
    } else {
        original::light::SIDEBAR
    });
    let seen = ui.clip_rect();
    let r = egui::Rect::from_x_y_ranges(side.left()..=edge.max(side.right()), seen.y_range());
    // Set, not intersected: the scroll bar's strip is outside what the page may paint.
    let mut painter = ui.painter().clone();
    painter.set_clip_rect(r.expand2(egui::vec2(1.0, 0.0)));
    painter.rect_filled(r, 0.0, fill);
    let line = egui::Stroke::new(1.0, tone(dark).border);
    painter.vline(r.left(), r.y_range(), line);
}

/// The panel's content, in `side`: the sections of `kinds`. Returns where it ends and where
/// each section is, for the comments on its block.
pub(in crate::app) fn side_panel(
    ui: &mut egui::Ui,
    side: egui::Rect,
    cx: &mut Cx,
    kinds: &[LiveKind],
) -> (f32, Vec<(LiveKind, egui::Rect)>) {
    let room = side.shrink2(egui::vec2(SIDE_PAD, 0.0));
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(room)
            .layout(egui::Layout::top_down(egui::Align::Min))
            .id_salt("project-side"),
    );
    let ui = &mut ui;
    ui.set_width(room.width());
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.add_space(8.0);
    let mut drawn = vec![];
    for &kind in kinds {
        let r = ui.scope(|ui| live_card(ui, cx, kind)).response.rect;
        drawn.push((kind, r));
    }
    // The floating ball stands over the panel's end.
    ui.add_space(crate::app::parts::BALL_ROOM);
    (ui.min_rect().bottom(), drawn)
}

/// The same sections under the tasks' kanban, which takes the whole width: side by side,
/// one above the other on a narrow page. Returns where each is, as `side_panel`.
pub(in crate::app) fn under_board(
    ui: &mut egui::Ui,
    cx: &mut Cx,
    kinds: &[LiveKind],
) -> Vec<(LiveKind, egui::Rect)> {
    const GAP: f32 = 40.0;
    let n = kinds.len().max(1) as f32;
    let w = (ui.available_width() - GAP * (n - 1.0)) / n;
    let mut drawn = vec![];
    if w < 280.0 {
        for &kind in kinds {
            let r = ui.scope(|ui| live_card(ui, cx, kind)).response.rect;
            drawn.push((kind, r));
        }
        return drawn;
    }
    ui.add_space(8.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for &kind in kinds {
            let r = ui.allocate_ui_with_layout(
                egui::vec2(w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    ui.set_width(w);
                    live_card(ui, cx, kind);
                },
            );
            drawn.push((kind, r.response.rect));
        }
    });
    drawn
}

/// A section's title, and what it holds at its right end (drawn from the right).
pub(super) fn section_title(
    ui: &mut egui::Ui,
    title: &str,
    t: &Tone,
    end: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.set_min_height(24.0);
        let name = ui.label(RichText::new(title).font(semibold(13.5)).color(t.text));
        crate::app::note_first_line(ui, name.rect.center().y);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), end);
    });
    ui.add_space(4.0);
}

/// The « … » of a section, named `name`; `show` draws its menu.
pub(super) fn section_menu(
    ui: &mut egui::Ui,
    name: &str,
    t: &Tone,
    show: impl FnOnce(&mut egui::Ui),
) {
    let more = icons::button(ui, icons::Icon::More, 24.0, t.secondary, t.hover, name);
    more.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name));
    egui::Popup::menu(&more).show(|ui| {
        ui.set_min_width(200.0);
        show(ui);
    });
}

/// What the « … » of a section of the panel asks of its block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum SideAsk {
    Comment,
    Remove,
}

/// « Commenter » and « Retirer de la page »: in the panel, a section has no block handle to
/// do it with.
pub(super) fn block_items(
    ui: &mut egui::Ui,
    kind: LiveKind,
    ask: &mut Option<(LiveKind, SideAsk)>,
) {
    if ui.button(crate::tr!("Commenter", "Comment")).clicked() {
        *ask = Some((kind, SideAsk::Comment));
        ui.close();
    }
    if ui
        .button(crate::tr!("Retirer de la page", "Remove from the page"))
        .on_hover_text(crate::tr!(
            "Elle revient en tapant « / » dans le texte de la page.",
            "Type « / » in the page's text to bring it back."
        ))
        .clicked()
    {
        *ask = Some((kind, SideAsk::Remove));
        ui.close();
    }
}

/// Text on at most `rows` lines in the room left; true when it was cut.
fn lines(ui: &mut egui::Ui, text: &str, rows: usize, t: &Tone) -> bool {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(FontId::proportional(TEXT), t.text),
    );
    job.wrap = egui::text::TextWrapping {
        max_width: ui.available_width().max(40.0),
        max_rows: rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let cut = g.elided;
    ui.label(g);
    cut
}

/// Under this width, a heading of the state of play goes over its text, not beside it.
const DIGEST_STACKED: f32 = 440.0;

/// The folded state of play: for what is done, in progress and blocking, the first item and
/// how many follow. What is empty isn't said. True when clicked, to read all of it.
pub(super) fn digest_lines(ui: &mut egui::Ui, d: &SummaryDigest, t: &Tone) -> bool {
    let names = [
        (crate::tr!("Fait", "Done"), GREEN),
        (crate::tr!("En cours", "In progress"), BLUE),
        (crate::tr!("Bloquant", "Blocking"), ORANGE),
    ];
    let stacked = ui.available_width() < DIGEST_STACKED;
    let mut cut = false;
    let back = hover_begin(ui);
    let heading = |ui: &mut egui::Ui, name: &str, color: Color32| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 18.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 3.0, color);
        ui.label(RichText::new(name).size(SMALL).color(t.secondary));
    };
    let more = |ui: &mut egui::Ui, n: usize| {
        if n > 0 {
            ui.label(
                RichText::new(format!("+{n}"))
                    .size(SMALL)
                    .color(t.secondary),
            );
        }
    };
    let body = ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        let mut first_row = true;
        for ((name, color), line) in names.into_iter().zip(&d.lines) {
            let Some((first, n)) = line else {
                continue;
            };
            if !std::mem::take(&mut first_row) {
                ui.add_space(if stacked { 10.0 } else { 6.0 });
            }
            if stacked {
                ui.horizontal(|ui| {
                    heading(ui, name, color);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        more(ui, *n)
                    });
                });
                cut |= lines(ui, first, 2, t);
            } else {
                ui.horizontal(|ui| {
                    let from = ui.cursor().left();
                    heading(ui, name, color);
                    ui.add_space((from + 96.0 - ui.cursor().left()).max(0.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        more(ui, *n);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            cut |= lines(ui, first, 1, t);
                        });
                    });
                });
            }
        }
    });
    if !(d.more || cut) {
        return false;
    }
    let rect = body.response.rect;
    let id = ui.scope_id().with("digest");
    let all = ui.interact(rect, id, egui::Sense::click());
    all.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            crate::tr!("Lire tout l'état des lieux", "Read the whole current state"),
        )
    });
    hover_end(ui, back, rect, id.with("hov"), t);
    all.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// A session of the project: read on this computer, or noted by an AI (`link_session`).
enum Row<'a> {
    Read(&'a SessionInfo),
    Noted(&'a SessionRef),
}

impl Row<'_> {
    /// The running ones first, then the latest.
    fn rank(&self, now: u64) -> (bool, u64) {
        match self {
            Row::Read(s) => (s.is_live(now), s.last_activity),
            Row::Noted(s) => (false, s.last_activity),
        }
    }
}

/// The sessions shown before « Voir les … sessions ».
const SESSIONS_SHOWN: usize = 3;

/// The project's sessions, the latest first, each opening its details. `block`: in the
/// Activity block, whose « … » also starts a session and writes to the team.
pub(super) fn sessions_section(ui: &mut egui::Ui, cx: &mut Cx, block: bool) {
    let (page_id, t, live) = (cx.page_id, cx.t, cx.live);
    let pr = &*cx.pr;
    let modules = pr.modules();
    let mut rows: Vec<Row> = live.iter().map(Row::Read).collect();
    rows.extend(
        pr.sessions
            .iter()
            .filter(|x| !live.iter().any(|l| l.id == x.id))
            .map(Row::Noted),
    );
    let at = now();
    rows.sort_by_key(|r| std::cmp::Reverse(r.rank(at)));
    let n = rows.len();
    let new_key = ("new-session-open", page_id);
    let clear_key = ("clear-sessions", page_id);
    let folder = pr.folder.trim();
    let offer_new = block && !folder.is_empty() && pr.has_module(Module::Terminal);
    let chats = kept_chats(cx);
    let offer_clear = (n > 0 || !chats.is_empty()) && !pr.read_only;
    section_title(ui, crate::tr!("Sessions", "Sessions"), t, |ui| {
        if !block && !offer_clear {
            return;
        }
        let name = crate::tr!("Actions des sessions", "Session actions");
        section_menu(ui, name, t, |ui| {
            if offer_new
                && ui
                    .button(crate::tr!("Nouvelle session", "New session"))
                    .on_hover_text(crate::tr!(
                        "Ouvrir une IA ou un terminal dans le dossier du projet, dans le terminal intégré",
                        "Open an AI or a terminal in the project's folder, in the built-in terminal"
                    ))
                    .clicked()
            {
                toggle_flag(ui, new_key);
                ui.close();
            }
            if block
                && ui
                    .button(crate::tr!("Écrire à l'équipe…", "Write to the team…"))
                    .clicked()
            {
                cx.actions.push(Action::OpenDiscussion);
                ui.close();
            }
            if offer_clear
                && ui
                    .button(crate::tr!("Effacer l'historique…", "Clear the history…"))
                    .on_hover_text(crate::tr!(
                        "Retire les sessions passées de ce projet, sans supprimer leurs fichiers",
                        "Removes the past sessions from this project, without deleting their files"
                    ))
                    .clicked()
            {
                toggle_flag(ui, clear_key);
                ui.close();
            }
            if cx.side {
                ui.separator();
                block_items(ui, LiveKind::Activity, &mut cx.side_ask);
            }
        });
    });
    if offer_new && flag(ui, new_key) {
        new_session_line(ui, page_id, folder, &cx.launchers, t);
        ui.add_space(8.0);
    }
    let mut clear = false;
    if offer_clear && flag(ui, clear_key) {
        clear = confirm_clear(ui, clear_key, t);
        ui.add_space(8.0);
    }
    if n == 0 {
        let none = crate::tr!("Aucune session", "No session");
        ui.label(RichText::new(none).size(TEXT).color(t.secondary));
    }
    let all_key = ("all-sessions", page_id);
    let all = flag(ui, all_key);
    let mut msg = None;
    for row in rows.iter().take(if all { n } else { SESSIONS_SHOWN }) {
        match row {
            Row::Read(s) => {
                if let Some(m) = session_row(ui, page_id, s, &modules, t) {
                    msg = Some(m);
                }
            }
            Row::Noted(s) => noted_row(ui, s, t),
        }
        ui.add_space(8.0);
    }
    if n > SESSIONS_SHOWN {
        let label = if all {
            crate::tr!("Voir moins", "Show less").to_string()
        } else {
            crate::trf!("Voir les {n} sessions", "Show the {n} sessions")
        };
        if link(ui, &label) {
            toggle_flag(ui, all_key);
        }
    }
    chats_list(ui, page_id, &chats, modules.contains(&Module::Terminal), t);
    if msg.is_some() {
        cx.msg = msg;
    }
    if clear {
        cx.pr.clear_sessions();
    }
}

/// A code project's kept conversations with the AI, the latest first, less those gone with
/// « Effacer l'historique ». Elsewhere the panel's conversation lists them.
fn kept_chats(cx: &Cx) -> Vec<SavedChat> {
    let Some(chats) = cx.ai.chats.as_ref().filter(|_| cx.pr.is_code()) else {
        return vec![];
    };
    let mut kept = chats.of(cx.page_id);
    kept.retain(|c| cx.pr.session_shown(c.at));
    kept.into_iter().cloned().collect()
}

/// The conversations held in Orchestra, folded to a line under the sessions: a click on one
/// takes it up again (`conversation::reopen`).
fn chats_list(ui: &mut egui::Ui, page_id: &str, chats: &[SavedChat], terminal: bool, t: &Tone) {
    if chats.is_empty() {
        return;
    }
    let key = ("chats-open", page_id);
    let open = flag(ui, key);
    let label = format!(
        "{} ({}) {}",
        crate::tr!("Conversations", "Conversations"),
        chats.len(),
        if open { "▴" } else { "▾" }
    );
    ui.add_space(4.0);
    if link(ui, &label) {
        toggle_flag(ui, key);
    }
    if !open {
        return;
    }
    ui.add_space(6.0);
    for c in chats {
        let title = crate::richtext::one_line(c.title(), 200);
        let does = if terminal && c.resume.is_some() {
            crate::tr!(
                "Reprendre dans le terminal intégré, ou afficher dans le volet de droite si l'IA n'a plus cette session",
                "Resume in the built-in terminal, or show in the right-hand panel if the AI no longer has this session"
            )
        } else {
            crate::tr!(
                "Afficher dans le volet de droite",
                "Show in the right-hand panel"
            )
        };
        let line = SessionLine {
            ai: &tool_label(&c.tool),
            title: &title,
            at: c.at,
            live: false,
            opens: true,
            more: &format!("{title}\n{does}"),
        };
        let id = egui::Id::unique(("chat-row", &c.id));
        if session_line(ui, id, &line, t).clicked() {
            crate::app::conversation::reopen(ui.ctx(), page_id, &c.id);
        }
        ui.add_space(8.0);
    }
}

/// « Effacer l'historique… » asks for a second click. True: confirmed.
fn confirm_clear(ui: &mut egui::Ui, key: (&str, &str), t: &Tone) -> bool {
    let mut sure = false;
    ui.horizontal_wrapped(|ui| {
        let label = crate::tr!(
            "Confirmer : effacer l'historique",
            "Confirm: clear the history"
        );
        let r = chip(ui, label, RED, egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        sure = r
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::tr!(
                "Les sessions disparaissent de ce projet ; leurs fichiers restent sur le disque et une session reprise réapparaît.",
                "The sessions leave this project; their files stay on disk and a resumed session shows up again."
            ))
            .clicked();
        if quiet_link(ui, crate::tr!("Annuler", "Cancel"), t).clicked() || sure {
            toggle_flag(ui, key);
        }
    });
    sure
}

/// A session an AI noted itself, not among those read on this computer: nothing to open.
fn noted_row(ui: &mut egui::Ui, s: &SessionRef, t: &Tone) {
    let title = if s.title.is_empty() { &s.id } else { &s.title };
    let place = if s.location.is_empty() {
        &s.id
    } else {
        &s.location
    };
    let more = crate::trf!(
        "{title}\nNotée par l'IA, pas lue sur cet ordinateur : {place}",
        "{title}\nNoted by the AI, not read on this computer: {place}"
    );
    let line = SessionLine {
        ai: &tool_label(&s.tool),
        title,
        at: s.last_activity,
        live: false,
        opens: false,
        more: &more,
    };
    session_line(ui, egui::Id::unique(("session-noted", &s.id)), &line, t);
}

/// The sessions in a card of their own (the overview of a page in « Lecture seule »).
pub(super) fn sessions_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let t = cx.t;
    card(ui, t, extra, |ui| sessions_section(ui, cx, false))
}

/// The Activity live block: the sessions, then the latest reports, the team's last messages
/// and the questions already answered, each only when there are some.
pub(super) fn activity_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let t = cx.t;
    card(ui, t, extra, |ui| {
        // The tour presents the sessions here when they are in this block.
        let top = ui.cursor().min;
        sessions_section(ui, cx, true);
        let w = ui.available_width();
        crate::app::tutorial::mark(
            ui,
            "card:sessions",
            egui::Rect::from_min_max(top, egui::pos2(top.x + w, ui.cursor().min.y)),
        );
        reports_section(ui, cx);
        discussion_section(ui, cx);
        answers_section(ui, cx);
    })
}

/// The project's latest reports (« Rapports des IA › <project> »), each opening its page.
fn reports_section(ui: &mut egui::Ui, cx: &mut Cx) {
    let t = cx.t;
    let Some((shelf, reports)) = cx.reports.as_ref().filter(|r| !r.1.is_empty()) else {
        return;
    };
    ui.add_space(10.0);
    section_title(ui, crate::tr!("Rapports", "Reports"), t, |ui| {
        if link(ui, crate::tr!("Tous", "All")) {
            cx.actions.push(Action::Open(shelf.clone()));
        }
    });
    for (id, title, day) in reports.iter().take(2) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(tasks::day_short(day))
                        .size(SMALL)
                        .color(t.secondary),
                );
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let job = egui::text::LayoutJob::single_section(
                        title.clone(),
                        egui::TextFormat::simple(FontId::proportional(TEXT), t.text),
                    );
                    let w = ui.available_width();
                    if step_line(ui, job, w).clicked() {
                        cx.actions.push(Action::Open(id.clone()));
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
}

/// The team's latest messages on the project, and the way to the side panel to write.
fn discussion_section(ui: &mut egui::Ui, cx: &mut Cx) {
    let t = cx.t;
    let n = cx.chat.len();
    if n == 0 {
        return;
    }
    ui.add_space(10.0);
    section_title(ui, crate::tr!("Discussion", "Discussion"), t, |ui| {
        if link(ui, crate::tr!("Ouvrir", "Open")) {
            cx.actions.push(Action::OpenDiscussion);
        }
    });
    for m in cx.chat.iter().skip(n.saturating_sub(2)) {
        ui.horizontal(|ui| {
            let name = m.author_name(&cx.pr.members);
            ui.label(RichText::new(name).font(semibold(SMALL)).color(t.text));
            age(ui, m.at, t);
        });
        let first = m.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        let first = RichText::new(first).size(TEXT).color(t.secondary);
        ui.add(egui::Label::new(first).truncate());
        ui.add_space(4.0);
    }
}

/// The questions already answered, folded to a line (those waiting are at the page's top).
fn answers_section(ui: &mut egui::Ui, cx: &mut Cx) {
    let msgs: Vec<&crate::model::InboxMsg> = answered_questions(cx.questions).collect();
    if msgs.is_empty() {
        return;
    }
    let key = ("answers-open", cx.page_id);
    let open = flag(ui, key);
    let label = format!(
        "{} ({}) {}",
        crate::tr!("Réponses", "Answers"),
        msgs.len(),
        if open { "▴" } else { "▾" }
    );
    ui.add_space(6.0);
    if link(ui, &label) {
        toggle_flag(ui, key);
    }
    if open {
        ui.add_space(4.0);
        let sent = crate::app::orch_ui::question_list(ui, &msgs, |_| None, cx.t);
        if sent.is_some() {
            *cx.answered = sent;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Block;

    /// The default window has the panel, a narrow one doesn't; the panel never takes more
    /// than a third of a wide page.
    #[test]
    fn the_panel_comes_with_room_for_it() {
        assert_eq!(side_width(582.0), None);
        assert_eq!(side_width(SIDE_FROM - 1.0), None);
        assert!(side_width(930.0).is_some_and(|w| (300.0..320.0).contains(&w)));
        assert_eq!(side_width(1800.0), Some(360.0));
    }

    /// Only the state of play and the activity go there, in the page's own order; one the
    /// person removed stays out.
    #[test]
    fn the_panel_takes_the_state_of_play_and_the_activity() {
        let mut page = Page::new("Projet", None);
        page.blocks = [LiveKind::Activity, LiveKind::Steps, LiveKind::Summary]
            .map(Block::new_live)
            .to_vec();
        assert_eq!(side_kinds(&page), [LiveKind::Activity, LiveKind::Summary]);
        page.blocks.remove(0);
        assert_eq!(side_kinds(&page), [LiveKind::Summary]);
        page.blocks.pop();
        assert!(side_kinds(&page).is_empty());
    }
}
