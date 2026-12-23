//! The AI projects in the window: the "Projets" dashboard (one card per project) and the
//! project panel shown at the top of a project's page (status, folder, state of play,
//! steps, AI sessions). The AIs fill the same data through MCP (see mcp.rs).

use super::chrome::relative_time;
use super::*;
use crate::project::{Module, Project, ProjectMember, ProjectStatus, StepStatus};
use crate::sessions::{SessionInfo, human_tokens};
use crate::templates::Template;
use std::collections::HashMap;
use std::sync::Arc;

mod assign;
mod choice;
mod code_review;
mod dashboard;
mod folded;
mod goal;
mod head;
mod launch;
mod new_session;
mod outside_view;
mod overview;
mod pages;
pub(super) mod panel;
mod project_menu;
mod settings_menu;
mod settings_panel;
mod suggest;
mod summary;
mod sync_ui;
mod tasks;
pub(super) use tasks::set_status;
mod team_steps;
use assign::{
    FIELD_W, assignee_face, assignee_name, field_label, step_assign_pick, step_assignee_pick,
};
pub(super) use choice::forget_invited_project;
use code_review::{code_review_popup, offers_code_review};
pub(super) use dashboard::NewProject;
#[cfg(test)]
use dashboard::template_picker;
#[cfg(test)]
use goal::goal_edit_id;
use goal::{goal_card, lessons_card};
pub(super) use head::crumbs;
use head::{answered_questions, new_project_head, project_head, waiting_band, waiting_questions};
use launch::{
    LaunchBlock, LaunchSplit, MY_STEP_LAUNCH_W, STEP_LAUNCH_W, launch_block, launch_block_line,
    launch_split, launch_split_ui, step_launch_block,
};
#[cfg(test)]
use new_session::new_session_pick;
use new_session::{new_session_card, new_session_line};
pub use outside_view::ReviewJob;
use outside_view::review_card;
pub use pages::PageRow;
use pages::pages_card;
pub(super) use pages::{folder_view, page_tree, source_banner};
use panel::{activity_card, digest_lines, section_title, sessions_card};
pub(super) use settings_menu::project_menu;
pub(super) use settings_panel::SettingsPanel;
use suggest::{ai_steps, more_tasks_menu};
use summary::summary_card;
pub(super) use tasks::{BOARD_MAX, as_board, select_task};
use tasks::steps_card;
pub(super) use team_steps::check_box;

/// The live sessions sorted by project (the deepest project folder holding their `cwd`),
/// recomputed only when the sessions or the projects' folders change.
#[derive(Default)]
pub struct LiveIndex {
    src: Arc<Vec<SessionInfo>>,
    sig: String,
    pub by_project: HashMap<String, Vec<SessionInfo>>,
    /// Sessions in folders no project holds, grouped by folder (most recent first).
    pub unassigned: Vec<(String, Vec<SessionInfo>)>,
}

/// The system's folder picker for a form, run on its own thread so the window keeps
/// drawing; the chosen folder is picked up on the next frame, by the form that asked.
pub(super) mod folder_picker {
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    static BUSY: AtomicBool = AtomicBool::new(false);
    static PICKED: Mutex<Option<(&str, PathBuf)>> = Mutex::new(None);

    pub fn busy() -> bool {
        BUSY.load(Ordering::Relaxed)
    }

    pub fn start(
        ctx: &eframe::egui::Context,
        form: &'static str,
        prompt: &'static str,
        from: Option<PathBuf>,
    ) {
        run(ctx, form, move || {
            crate::opener::pick_folder(prompt, from.as_deref())
        });
    }

    /// The same for a Markdown file, picked up with `take` like a folder.
    pub fn start_markdown_file(
        ctx: &eframe::egui::Context,
        form: &'static str,
        prompt: &'static str,
        from: Option<PathBuf>,
    ) {
        run(ctx, form, move || {
            crate::opener::pick_markdown_file(prompt, from.as_deref())
        });
    }

    fn run(
        ctx: &eframe::egui::Context,
        form: &'static str,
        pick: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    ) {
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let got = pick();
            if let Some(p) = got {
                *PICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((form, p));
            }
            BUSY.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    /// The folder chosen for `form` since the last call, if any.
    pub fn take(form: &str) -> Option<PathBuf> {
        let mut picked = PICKED.lock().unwrap_or_else(|e| e.into_inner());
        picked.take_if(|(f, _)| *f == form).map(|(_, p)| p)
    }
}

/// A folder offered for synchronisation.
pub struct SyncCandidate {
    pub folder: String,
    pub name: String,
    pub tool: crate::sessions::Tool,
    pub last: u64,
    pub is_project: bool,
    pub checked: bool,
}

impl LiveIndex {
    pub fn all(&self) -> Arc<Vec<SessionInfo>> {
        self.src.clone()
    }

    pub fn refresh(&mut self, ws: &Workspace, live: Arc<Vec<SessionInfo>>) {
        let sig: String = ws
            .projects()
            .iter()
            .map(|p| {
                let pr = p.project.as_ref();
                format!(
                    "{}={}@{};",
                    p.id,
                    pr.map(|x| x.folder.as_str()).unwrap_or(""),
                    pr.map(|x| x.sessions_cleared).unwrap_or(0)
                )
            })
            .collect();
        if Arc::ptr_eq(&self.src, &live) && sig == self.sig {
            return;
        }
        self.by_project.clear();
        let mut loose: Vec<(String, Vec<SessionInfo>)> = vec![];
        for s in live.iter().filter(|s| !s.internal) {
            match ws.project_for_path(std::path::Path::new(&s.cwd)) {
                Some(p) => {
                    // Hidden by "Effacer l'historique" until it is used again.
                    if p.project
                        .as_ref()
                        .is_none_or(|pr| pr.session_shown(s.last_activity))
                    {
                        self.by_project
                            .entry(p.id.clone())
                            .or_default()
                            .push(s.clone());
                    }
                }
                None => match loose.iter_mut().find(|(f, _)| *f == s.cwd) {
                    Some((_, v)) => v.push(s.clone()),
                    None => loose.push((s.cwd.clone(), vec![s.clone()])),
                },
            }
        }
        self.unassigned = loose;
        self.src = live;
        self.sig = sig;
    }
}

/// Last activity, session count and tokens of a project, live sessions included.
fn activity(pr: &Project, updated: u64, live: &[SessionInfo]) -> (u64, usize, u64) {
    let last = live
        .iter()
        .map(|s| s.last_activity)
        .max()
        .unwrap_or(0)
        .max(pr.last_activity)
        .max(updated);
    let stored_only = pr
        .sessions
        .iter()
        .filter(|x| !live.iter().any(|l| l.id == x.id))
        .count();
    let tokens = live.iter().map(|s| s.tokens.billed).sum();
    (last, live.len() + stored_only, tokens)
}

fn now() -> u64 {
    crate::model::now_ms()
}

pub(super) const BLUE: Color32 = super::style::BLUE;
pub(super) const GREEN: Color32 = super::style::GREEN;
pub(super) const ORANGE: Color32 = super::style::ORANGE;

/// A status's colour. « En pause » is grey: orange means something waits for the person.
fn status_color(s: ProjectStatus, t: &Tone) -> Color32 {
    match s {
        ProjectStatus::Idea => t.secondary,
        ProjectStatus::Active => BLUE,
        ProjectStatus::Paused => t.tertiary,
        ProjectStatus::Done => GREEN,
    }
}

/// The project's status as a discreet pill next to the branch's: a dot in the status's
/// colour and its name in grey, with a background only under the pointer. Same height as
/// the branch pill, so both sit on one line. A click opens `status_menu`.
fn status_pill(ui: &mut egui::Ui, status: ProjectStatus, t: &Tone) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(status.label().to_string(), FontId::proportional(12.5), t.secondary);
    let size = egui::vec2(g.size().x + 26.0, super::style::PILL_H);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.15);
    let p = ui.painter();
    if a > 0.0 {
        p.rect_filled(rect, 7.0, t.hover.gamma_multiply(a));
    }
    p.circle_filled(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        3.5,
        status_color(status, t),
    );
    p.galley(
        egui::pos2(rect.left() + 18.0, rect.center().y - g.size().y / 2.0),
        g,
        t.secondary,
    );
    // For a screen reader and the tests: what it is, and its value.
    let enabled = ui.is_enabled();
    resp.widget_info(|| {
        let mut w = egui::WidgetInfo::labeled(
            egui::accesskit::Role::ComboBox,
            enabled,
            crate::tr!("Statut", "Status"),
        );
        w.current_text_value = Some(status.label().to_string());
        w
    });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::tr!("Statut du projet", "Project status"))
    } else {
        resp
    }
}

/// Under the status pill `btn`: the four statuses, each with its dot; the current one in
/// the text's colour, the others in grey.
fn status_menu(btn: &egui::Response, status: &mut ProjectStatus, t: &Tone) {
    egui::Popup::menu(btn).show(|ui| {
        // Rows of a fixed width: `available_width` would let the popup grow without end.
        let font = FontId::proportional(13.0);
        let w = ProjectStatus::ALL
            .iter()
            .map(|st| {
                ui.painter()
                    .layout_no_wrap(st.label().to_string(), font.clone(), t.text)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max)
            .max(110.0)
            + 32.0;
        for st in ProjectStatus::ALL {
            let cur = st == *status;
            let color = if cur { t.text } else { t.secondary };
            let g = ui.painter().layout_no_wrap(st.label().to_string(), font.clone(), color);
            let (rect, r) =
                ui.allocate_exact_size(egui::vec2(w, g.size().y + 8.0), egui::Sense::click());
            let p = ui.painter();
            if r.hovered() {
                p.rect_filled(rect, 5.0, t.hover);
            }
            p.circle_filled(
                egui::pos2(rect.left() + 10.0, rect.center().y),
                3.5,
                status_color(st, t),
            );
            p.galley(
                egui::pos2(rect.left() + 20.0, rect.center().y - g.size().y / 2.0),
                g,
                color,
            );
            let label = st.label();
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::MenuItemRadio, true, cur, label)
            });
            if r.clicked() {
                *status = st;
                ui.close();
            }
        }
    });
}

fn step_color(s: StepStatus, t: &Tone) -> Color32 {
    match s {
        StepStatus::Todo => t.secondary,
        StepStatus::Doing => BLUE,
        StepStatus::Done => GREEN,
    }
}

/// A small rounded tag with coloured text.
pub(super) fn chip(
    ui: &mut egui::Ui,
    text: &str,
    color: Color32,
    sense: egui::Sense,
) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(12.0), color);
    let (rect, resp) = ui.allocate_exact_size(g.size() + egui::vec2(14.0, 6.0), sense);
    let fill = color.gamma_multiply(if resp.hovered() { 0.28 } else { 0.16 });
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter()
        .galley(rect.min + egui::vec2(7.0, 3.0), g, color);
    resp
}

/// "claude-code" → "Claude Code": the tool names written by the AIs, as shown elsewhere.
fn tool_label(tool: &str) -> String {
    match tool.trim().to_lowercase().replace(['_', ' '], "-").as_str() {
        "claude-code" | "claude" => "Claude Code".into(),
        "codex" | "codex-cli" => "Codex".into(),
        "claude-web" => "Claude (web)".into(),
        "gemini-cli" | "gemini" => "Gemini".into(),
        "chatgpt" => "ChatGPT".into(),
        _ => tool.to_string(),
    }
}

/// The command that plugs this app into Claude Code as an MCP server.
pub fn mcp_command() -> String {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "orchestra".into());
    format!("claude mcp add --scope user orchestra -- \"{exe}\" mcp")
}

// ---------------------------------------------------------------- project page panel
//
// Two columns on a wide window, one on a narrow one; each part is a section without a frame,
// apart by space alone:
//   left     head (status, branch, « Lancer une IA », « … »), one bar per task, the questions
//            waiting, the tasks, then the page's other blocks and its text
//   right    (panel.rs) the state of play folded to a few lines, the sessions, the question
//            to the AI

const TEXT: f32 = 14.0;

thread_local! {
    /// Set while the project page draws its sections (`as_sections`): `card` then draws
    /// them without a frame, apart from each other by space alone.
    static SECTIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set while a tab of the new interface draws the old cards (`as_kit_cards`): `card`
    /// then takes the kit's frame and `card_title` its typefaces.
    static KIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Draws `f` with every `card` in it as a card of the new interface (`kit::card_frame`,
/// `typo::title`): its tabs keep the old cards' content and actions.
pub(super) fn as_kit_cards<R>(f: impl FnOnce() -> R) -> R {
    let before = KIT.with(|s| s.replace(true));
    let r = f();
    KIT.with(|s| s.set(before));
    r
}

/// Whether the cards drawn now are those of the new interface (`as_kit_cards`).
pub(super) fn kit_look() -> bool {
    KIT.with(|s| s.get())
}

/// Draws `f` with every `card` in it as a bare section of the project page: no fill,
/// border nor shadow. The cards of the other screens keep their frame.
fn as_sections<R>(f: impl FnOnce() -> R) -> R {
    let before = SECTIONS.with(|s| s.replace(true));
    let r = f();
    SECTIONS.with(|s| s.set(before));
    r
}

/// The blank space above and under a section of the project page, which has no frame to
/// part it from its neighbours (a live block of the page's text as in the panel).
const SECTION_PAD: i8 = 12;

/// A card; `extra` adds blank space at its bottom (to line it up with its neighbours).
/// Returns its natural height, without that space.
pub(super) fn card(
    ui: &mut egui::Ui,
    t: &Tone,
    extra: f32,
    add: impl FnOnce(&mut egui::Ui),
) -> f32 {
    if kit_look() {
        let r = super::parts::kit::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
            if extra > 0.5 {
                ui.add_space(extra);
            }
        });
        return r.response.rect.height() - extra.max(0.0);
    }
    if SECTIONS.with(|s| s.get()) {
        // A section of the project page: its content alone, lined up with the page's text.
        let r = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(0, SECTION_PAD))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
                if extra > 0.5 {
                    ui.add_space(extra);
                }
            });
        return r.response.rect.height() - extra.max(0.0);
    }
    // The border lights up softly under the pointer (last frame's rect).
    let id = ui.next_auto_id().with("card-hover");
    let prev: Option<egui::Rect> = ui.ctx().data(|d| d.get_temp(id));
    let hovered = prev.is_some_and(|r| ui.rect_contains_pointer(r));
    let a = ui.ctx().animate_bool_with_time(id, hovered, 0.18);
    let border = t.border.lerp_to_gamma(t.tertiary, 0.6 * a);
    let r = egui::Frame::new()
        .fill(t.card)
        .shadow(egui::epaint::Shadow {
            offset: [0, (2.0 + 4.0 * a) as i8],
            blur: (6.0 + 10.0 * a) as u8,
            spread: 0,
            color: Color32::from_black_alpha((18.0 + 30.0 * a) as u8),
        })
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
            if extra > 0.5 {
                ui.add_space(extra);
            }
        });
    ui.ctx().data_mut(|d| d.insert_temp(id, r.response.rect));
    r.response.rect.height() - extra.max(0.0)
}

/// The rectangles a `card` paints, drawn as a project page's section or not.
#[cfg(test)]
fn card_rects(sections: bool) -> Vec<egui::epaint::RectShape> {
    let t = super::tone(false);
    let ctx = egui::Context::default();
    // Two passes: a new area is hidden on its first.
    let mut out = egui::FullOutput::default();
    for _ in 0..2 {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        });
        egui::Area::new(egui::Id::unique("card-rects"))
            .fixed_pos(egui::Pos2::ZERO)
            .show(&ctx, |ui| {
                ui.set_width(400.0);
                let draw = |ui: &mut egui::Ui| {
                    card(ui, &t, 0.0, |ui| {
                        ui.label("Étapes");
                    })
                };
                if sections {
                    as_sections(|| draw(ui))
                } else {
                    draw(ui)
                };
            });
        out = ctx.end_pass();
        // No screen to send the textures to: drop them on purpose.
        out.textures_delta.clear();
    }
    // A frame with a shadow paints both in one `Shape::Vec`.
    fn rects(s: egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match s {
            egui::Shape::Rect(r) => out.push(r),
            egui::Shape::Vec(v) => v.into_iter().for_each(|s| rects(s, out)),
            _ => {}
        }
    }
    let mut found = vec![];
    for c in out.shapes {
        rects(c.shape, &mut found);
    }
    found
}

/// The project page's sections have no fill, border nor shadow; the cards of the other
/// screens keep theirs, and the flag doesn't outlive the sections.
#[test]
fn the_project_page_sections_have_no_frame() {
    let t = super::tone(false);
    let framed = |rects: &[egui::epaint::RectShape]| {
        rects
            .iter()
            .any(|r| r.fill == t.card || r.stroke.width > 0.0 || r.blur_width > 0.0)
    };
    assert!(!framed(&card_rects(true)));
    assert!(framed(&card_rects(false)));
    assert!(!SECTIONS.with(|s| s.get()));
}

/// A row's background that fades in under the pointer: call `hover_begin` before drawing
/// the row, `hover_end` with its rect after.
pub(super) fn hover_begin(ui: &egui::Ui) -> egui::layers::ShapeIdx {
    ui.painter().add(egui::Shape::Noop)
}

/// A folder as shown on screen: the home directory abbreviated to « ~ », the same way
/// everywhere (`/Users/name/Code/x` and `~/Code/x` read alike).
pub(super) fn tilde(path: &str) -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    tilde_in(path.trim(), &home)
}

/// A folder as shown in lists and headers: its last name only (« ~/Code/site » reads « site »),
/// the full path being left for the tooltip.
pub(super) fn short_folder(path: &str) -> String {
    let p = path.trim().trim_end_matches(['/', '\\']);
    match p.rsplit(['/', '\\']).next() {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => tilde(path),
    }
}

#[test]
fn short_folder_keeps_the_last_name() {
    assert_eq!(short_folder("/Users/a/Code/site/"), "site");
    assert_eq!(short_folder("C:\\Code\\appli"), "appli");
    assert_eq!(short_folder("site"), "site");
}

fn tilde_in(path: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return path.to_string();
    }
    match path.strip_prefix(home) {
        Some("") => "~".to_string(),
        Some(rest) if rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

#[test]
fn tilde_abbreviates_the_home_folder() {
    assert_eq!(tilde_in("/Users/ana/Code/x", "/Users/ana"), "~/Code/x");
    assert_eq!(tilde_in("/Users/ana", "/Users/ana/"), "~");
    assert_eq!(tilde_in("/Users/anabel/x", "/Users/ana"), "/Users/anabel/x");
    assert_eq!(tilde_in("~/Code/x", "/Users/ana"), "~/Code/x");
    assert_eq!(tilde_in("/opt/x", ""), "/opt/x");
}

pub(super) fn hover_end(
    ui: &egui::Ui,
    idx: egui::layers::ShapeIdx,
    rect: egui::Rect,
    id: egui::Id,
    t: &Tone,
) -> f32 {
    let r = rect.expand2(egui::vec2(6.0, 2.0));
    let a = ui
        .ctx()
        .animate_bool_with_time(id, ui.rect_contains_pointer(r), 0.14);
    if a > 0.0 {
        ui.painter().set(
            idx,
            egui::Shape::rect_filled(r, 7.0, t.hover.gamma_multiply(a)),
        );
    }
    a
}

/// A dot that breathes: something is happening right now.
pub(super) fn pulse_dot(ui: &egui::Ui, c: egui::Pos2, color: Color32) {
    let time = ui.input(|i| i.time);
    let ph = (time % 1.6 / 1.6) as f32;
    ui.painter()
        .circle_filled(c, 4.0 + 5.0 * ph, color.gamma_multiply(0.45 * (1.0 - ph)));
    ui.painter().circle_filled(c, 4.0, color);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}

/// Fraction going smoothly to `target` (bars, progress).
pub(super) fn smooth(
    ui: &egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    target: f32,
) -> f32 {
    ui.ctx()
        .animate_value_with_time(egui::Id::unique(id), target, 0.6)
}

/// "ÉTAPES        3 / 10" style header: small caps on the left, extra on the right.
pub(super) fn card_title(ui: &mut egui::Ui, title: &str, extra: &str, t: &Tone) {
    if kit_look() {
        use super::style::{palette, typo};
        ui.horizontal(|ui| {
            let name = ui.label(
                RichText::new(title)
                    .font(typo::title(typo::CARD_TITLE))
                    .color(palette::TEXT),
            );
            super::note_first_line(ui, name.rect.center().y);
            if !extra.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(extra)
                            .font(typo::text(typo::CAPTION))
                            .color(palette::TEXT_FAINT),
                    );
                });
            }
        });
        ui.add_space(10.0);
        return;
    }
    // A plain title: colour is kept for meaning (running, waiting, error), not decoration.
    ui.horizontal(|ui| {
        let name = ui.label(
            RichText::new(title)
                .font(semibold(super::style::SMALL))
                .color(t.secondary),
        );
        super::note_first_line(ui, name.rect.center().y);
        if !extra.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(extra)
                        .size(super::style::SMALL)
                        .color(t.tertiary),
                );
            });
        }
    });
    ui.add_space(8.0);
}

/// A thin line across the card, between a list and its footer actions.
pub(super) fn card_rule(ui: &mut egui::Ui, t: &Tone) {
    ui.add_space(6.0);
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        r.x_range(),
        r.center().y,
        egui::Stroke::new(1.0, t.border.gamma_multiply(0.7)),
    );
    ui.add_space(6.0);
}

/// What an AI proposes, waiting for the person's click: a soft blue frame under its `title`
/// (the tasks to tick, the maestro's plan).
fn proposal_box(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(BLUE.gamma_multiply(0.05))
        .stroke(egui::Stroke::new(1.0, BLUE.gamma_multiply(0.25)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(12.5).color(BLUE));
            add(ui);
        });
}

/// The line shown while an AI prepares a proposal, with « Annuler »; true when clicked.
fn proposal_wait(ui: &mut egui::Ui, text: &str, t: &Tone) -> bool {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(12.0));
        ui.label(RichText::new(text).size(13.0).color(t.secondary));
        let cancel = bare_button(ui, crate::tr!("Annuler", "Cancel"), t.tertiary);
        if cancel {
            ui.ctx().request_repaint();
        }
        cancel
    })
    .inner
}

/// A button without a frame, its text in `color`, beside the main ones; true when clicked.
fn bare_button(ui: &mut egui::Ui, text: &str, color: Color32) -> bool {
    ui.add(egui::Button::new(RichText::new(text).size(13.0).color(color)).frame(false))
        .clicked()
}

/// A secondary action (delete, clear…): grey text that darkens under the pointer, quieter
/// than the blue pills of the main actions.
pub(super) fn quiet_link(ui: &mut egui::Ui, text: &str, t: &Tone) -> egui::Response {
    quiet_link_in(ui, text, t.tertiary, t.secondary, 2.0)
}

/// `quiet_link` whose text starts on the left edge of its box, to line up with the
/// plain text around it (a row of labels), not 2 points in.
pub(super) fn quiet_link_flush(ui: &mut egui::Ui, text: &str, t: &Tone) -> egui::Response {
    quiet_link_in(ui, text, t.tertiary, t.secondary, 0.0)
}

/// `quiet_link` in the ink `rest`, `lit` under the pointer, its text `inset` points in.
fn quiet_link_in(
    ui: &mut egui::Ui,
    text: &str,
    rest: Color32,
    lit: Color32,
    inset: f32,
) -> egui::Response {
    let font = faces::Faces::of(ui.ctx()).text(12.5);
    let g = ui.painter().layout_no_wrap(text.to_string(), font, rest);
    let (rect, resp) =
        ui.allocate_exact_size(g.size() + egui::vec2(4.0, 8.0), egui::Sense::click());
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
    let color = rest.lerp_to_gamma(lit, a);
    let pos = egui::pos2(rect.left() + inset, rect.center().y - g.size().y / 2.0);
    ui.painter()
        .galley_with_override_text_color(pos, g.clone(), color);
    if a > 0.0 {
        let y = pos.y + g.size().y + 0.5;
        ui.painter().hline(
            pos.x..=pos.x + g.size().x,
            y,
            egui::Stroke::new(1.0, color.gamma_multiply(a)),
        );
    }
    // Screen readers (and the tests) find it by its text, like a button.
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn flag(ui: &egui::Ui, key: (&str, &str)) -> bool {
    ui.ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::unique(key)).unwrap_or(false))
}

fn toggle_flag(ui: &egui::Ui, key: (&str, &str)) {
    let v = flag(ui, key);
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(key), !v));
}

/// A secondary action of the project page (see all, open a page, fold, new page…): grey
/// text, like `quiet_link` but in an ink easy to read, so that the blue stays with the
/// actions that move the project.
fn link(ui: &mut egui::Ui, text: &str) -> bool {
    let t = super::tone(ui.visuals().dark_mode);
    quiet_link_in(ui, text, t.secondary, t.text, 2.0).clicked()
}

/// A small action: a soft blue pill that brightens under the pointer, an arrow that slides
/// in, and a press that sinks it a little.
pub(super) fn action_link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    action_link_enabled(ui, text, true)
}

/// `action_link`, faded and deaf to the pointer when `!enabled`. It doesn't go through
/// `add_enabled_ui`: that scope hides the row's width from a `horizontal_wrapped`, which
/// then no longer wraps the link and lets it run past its column.
pub(super) fn action_link_enabled(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let arrow = !text.starts_with('+') && !text.ends_with('▾') && !text.ends_with('▴');
    // The settings of the new interface have its accent and its typeface.
    let (ink, lit, font) = if super::style::skinned(ui) {
        use super::style::{palette, typo};
        (palette::ACCENT_LIGHT, palette::TEXT, typo::medium(12.5))
    } else {
        let lit = Color32::from_rgb(120, 180, 255);
        (BLUE, lit, FontId::proportional(12.5))
    };
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), ink);
    let extra = if arrow { 14.0 } else { 0.0 };
    let size = g.size() + egui::vec2(18.0 + extra, 8.0);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let fade = if enabled { 1.0 } else { 0.45 };
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), enabled && resp.hovered(), 0.16);
    let down = ui.ctx().animate_bool_with_time(
        resp.id.with("down"),
        enabled && resp.is_pointer_button_down_on(),
        0.08,
    );
    let r = rect.shrink(1.2 * down);
    let p = ui.painter();
    p.rect_filled(r, 8.0, ink.gamma_multiply((0.10 + 0.14 * a) * fade));
    if a > 0.0 {
        p.rect_stroke(
            r,
            8.0,
            egui::Stroke::new(1.0, ink.gamma_multiply(0.45 * a)),
            egui::StrokeKind::Inside,
        );
    }
    let color = ink.lerp_to_gamma(lit, a * 0.6);
    let pos = egui::pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0);
    p.galley(pos, g, color.gamma_multiply(fade));
    if arrow {
        let x = r.right() - 13.0 + 3.0 * a;
        p.text(
            egui::pos2(x, r.center().y),
            egui::Align2::CENTER_CENTER,
            "→",
            font,
            color.gamma_multiply((0.35 + 0.65 * a) * fade),
        );
    }
    // Screen readers (and the tests) find it by its text, like a button.
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// One-line text cut at the width, with "…". Returns its response (hover shows all).
fn line(ui: &mut egui::Ui, job: egui::text::LayoutJob, width: f32) -> egui::Response {
    let mut job = job;
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(30.0));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let (r, resp) = ui.allocate_exact_size(
        egui::vec2(width.max(30.0), g.size().y),
        egui::Sense::click(),
    );
    ui.painter().galley(r.min, g, t_text_fallback());
    resp
}

/// Text cut at its job's width with "…", whatever the layout (a Label in a row would
/// stretch to the whole text instead, and push the card).
pub(super) fn cut_label(ui: &mut egui::Ui, job: egui::text::LayoutJob) -> egui::Response {
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let (r, resp) = ui.allocate_exact_size(g.size(), egui::Sense::hover());
    ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
    resp
}

fn t_text_fallback() -> Color32 {
    Color32::PLACEHOLDER
}

/// "Backend : implémenter X" → ("Backend", "implémenter X"): the theme AIs put before a
/// step (see `AI_STEP_FORMAT`); the Steps card groups the steps under it. A colon with
/// nothing after it but more text (« https://… », « 10:30 ») starts no theme.
pub(super) fn split_theme(title: &str) -> (Option<&str>, &str) {
    if let Some((a, rest)) = title.split_once(':') {
        let a = a.trim();
        if !a.is_empty()
            && a.chars().count() <= 40
            && a.split_whitespace().count() <= 4
            && !a.contains(['(', ')', '«', '»', '"', '`'])
            && rest.starts_with(char::is_whitespace)
            && !rest.trim().is_empty()
        {
            return (Some(a), rest.trim());
        }
    }
    (None, title)
}

/// The steps of one theme (indexes into the project's steps).
pub(super) struct StepGroup {
    /// None: the steps without a theme.
    pub theme: Option<String>,
    pub open: Vec<usize>,
    pub done: Vec<usize>,
}

impl StepGroup {
    /// What tells the groups apart: the theme, whatever its case.
    fn key(&self) -> String {
        theme_key(self.theme.as_deref())
    }
}

fn theme_key(theme: Option<&str>) -> String {
    theme.unwrap_or_default().to_lowercase()
}

/// The steps by theme, each theme once. Themes come in the order of their first open
/// step; those with only finished steps come after.
pub(super) fn step_groups(steps: &[crate::project::Step]) -> Vec<StepGroup> {
    let mut groups: Vec<StepGroup> = vec![];
    let mut at = std::collections::HashMap::new();
    for finished in [false, true] {
        for (i, s) in steps.iter().enumerate() {
            if (s.status == StepStatus::Done) != finished {
                continue;
            }
            let theme = split_theme(&s.title).0;
            let g = *at.entry(theme_key(theme)).or_insert_with(|| {
                groups.push(StepGroup {
                    theme: theme.map(str::to_string),
                    open: vec![],
                    done: vec![],
                });
                groups.len() - 1
            });
            if finished {
                groups[g].done.push(i);
            } else {
                groups[g].open.push(i);
            }
        }
    }
    groups
}

/// A theme's open steps (`ids`, as shown) with `moved` put just before `before`, or at
/// their end with None.
fn order_with(ids: &[String], moved: &str, before: Option<&str>) -> Vec<String> {
    if before == Some(moved) {
        return ids.to_vec();
    }
    let mut out: Vec<String> = ids.iter().filter(|x| *x != moved).cloned().collect();
    let to = before
        .and_then(|b| out.iter().position(|x| x == b))
        .unwrap_or(out.len());
    out.insert(to, moved.to_string());
    out
}

/// The six dots of a drag handle, in a space `height` tall. `shown`: false leaves the
/// space empty (nothing to reorder).
fn drag_handle(
    ui: &mut egui::Ui,
    height: f32,
    shown: bool,
    held: bool,
    t: &Tone,
) -> egui::Response {
    let (r, h) = ui.allocate_exact_size(egui::vec2(10.0, height), egui::Sense::drag());
    if !shown {
        return h;
    }
    let col = if h.hovered() || h.dragged() || held {
        t.secondary
    } else {
        t.border
    };
    for dy in [-5.0, 0.0, 5.0] {
        for dx in [-2.0, 2.0] {
            ui.painter()
                .circle_filled(r.center() + egui::vec2(dx, dy), 1.3, col);
        }
    }
    h.on_hover_cursor(egui::CursorIcon::Grab)
}

/// A folded step: its text on one line, cut with "…". When it is cut, hovering shows all
/// of it; a click (the caller's) unfolds it in place.
pub(super) fn step_line(
    ui: &mut egui::Ui,
    job: egui::text::LayoutJob,
    width: f32,
) -> egui::Response {
    let width = width.max(30.0);
    let mut full = job.clone();
    let mut job = job;
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let cut = g.elided;
    let (r, resp) = ui.allocate_exact_size(egui::vec2(width, g.size().y), egui::Sense::click());
    ui.painter().galley(r.min, g, t_text_fallback());
    // Screen readers (and the tests) find it by its whole text.
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &full.text));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !cut {
        return resp;
    }
    // Read in the tooltip: a finished step isn't struck through there.
    for sec in full.sections.iter_mut() {
        sec.format.strikethrough = egui::Stroke::NONE;
    }
    resp.on_hover_ui(|ui| {
        ui.set_max_width(420.0);
        ui.add(egui::Label::new(full).wrap());
    })
}

/// Status of a step as a round icon: ○ to do, ◐ in progress, ● done.
pub(super) fn step_icon(
    ui: &mut egui::Ui,
    step_id: &str,
    st: StepStatus,
    t: &Tone,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::click());
    let c = r.center();
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let color = step_color(st, t).lerp_to_gamma(BLUE, hov);
    // Filling in when it becomes "en cours" or "terminée", with a small pop.
    let doing = ui.ctx().animate_bool_with_time(
        egui::Id::unique(("step-doing", step_id)),
        st == StepStatus::Doing,
        0.25,
    );
    let done = ui.ctx().animate_bool_with_time(
        egui::Id::unique(("step-done", step_id)),
        st == StepStatus::Done,
        0.3,
    );
    let pop = 1.0 + 0.25 * (done * std::f32::consts::PI).sin();
    let p = ui.painter();
    p.circle_stroke(c, 6.5 * pop, egui::Stroke::new(1.5, color));
    if doing > 0.0 {
        p.circle_filled(c, 3.5 * doing, color);
    }
    if done > 0.0 {
        p.circle_filled(c, 7.0 * done * pop, color);
        let k = done;
        p.line_segment(
            [c + egui::vec2(-3.0, 0.2) * k, c + egui::vec2(-0.8, 2.6) * k],
            egui::Stroke::new(1.6, t.card),
        );
        p.line_segment(
            [c + egui::vec2(-0.8, 2.6) * k, c + egui::vec2(3.4, -2.4) * k],
            egui::Stroke::new(1.6, t.card),
        );
    }
    resp.on_hover_text(crate::trf!(
        "{} — cliquer pour changer",
        "{} — click to change",
        st.label()
    ))
}

fn session_row(
    ui: &mut egui::Ui,
    page_id: &str,
    s: &SessionInfo,
    modules: &[Module],
    t: &Tone,
) -> Option<super::notices::Notice> {
    let mut msg = None;
    let open_key = ("session-open", s.id.as_str());
    let open = flag(ui, open_key);
    let w = ui.available_width();
    let title = s.display_title();
    let row = super::parts::SessionLine {
        ai: s.tool.label(),
        title: &title,
        at: s.last_activity,
        live: s.is_live(now()),
        opens: true,
        more: &title,
    };
    let id = egui::Id::unique(("session-row", &s.id));
    if super::parts::session_line(ui, id, &row, t).clicked() {
        toggle_flag(ui, open_key);
    }
    let _ = page_id;
    if open {
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 18,
                right: 0,
                top: 2,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.set_max_width(w - 18.0);
                let n = s.user_messages + s.agent_messages;
                let mut meta = crate::trf!(
                    "{n} message{p}",
                    "{n} message{p}",
                    p = crate::i18n::plural(n as usize)
                );
                if modules.contains(&Module::Budget) {
                    if s.tokens.billed > 0 {
                        meta.push_str(&crate::trf!(
                            " · {} tokens",
                            " · {} tokens",
                            human_tokens(s.tokens.billed)
                        ));
                    }
                    let spent = crate::pricing::dollars(s.tokens.cost_micro);
                    if !spent.is_empty() {
                        meta.push_str(&format!(" · ≈ {spent}"));
                    }
                }
                for x in [&s.git_branch, &s.model] {
                    if !x.is_empty() {
                        meta.push_str(&format!(" · {x}"));
                    }
                }
                ui.label(RichText::new(meta).size(12.5).color(t.tertiary));
                if !s.last_reply.is_empty() {
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(crate::trf!(
                                "Dernière réponse : {}",
                                "Last answer: {}",
                                s.last_reply
                            ))
                            .size(13.0)
                            .color(t.secondary),
                        )
                        .wrap(),
                    );
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let (Some(cmd), Some(resume)) = (s.resume_command(), s.resume_args()) else {
                        ui.label(
                            RichText::new(crate::tr!(
                                "Id de session invalide : reprise impossible",
                                "Invalid session id: can't resume"
                            ))
                            .size(12.5)
                            .color(t.tertiary),
                        );
                        return;
                    };
                    // « Reprendre ici » is the action; the other ways (the macOS Terminal,
                    // the command to copy) wait in a « … » menu beside it. Without the
                    // terminal module, only the command to copy.
                    let (mut mac, mut copy) = (false, false);
                    if modules.contains(&Module::Terminal) {
                        if action_link(ui, crate::tr!("Reprendre ici", "Resume here"))
                            .on_hover_text(crate::tr!(
                                "Rouvre la session dans le terminal intégré",
                                "Reopens the session in the built-in terminal"
                            ))
                            .clicked()
                        {
                            let title = format!(
                                "{} · {}",
                                s.tool.label(),
                                crate::richtext::one_line(&s.display_title(), 24)
                            );
                            super::term_ui::request(ui.ctx(), &title, &s.cwd, Some(resume));
                        }
                        let name = crate::tr!("Autres façons de reprendre", "Other ways to resume");
                        let more = icons::button(ui, icons::Icon::More, 24.0, t.tertiary, t.hover, name);
                        more.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name)
                        });
                        if super::chrome::new_ui(ui.ctx()) {
                            use super::parts::kit::menu::{self, Item};
                            menu::show(&more, |m| {
                                let terminal = Item::new(crate::tr!(
                                    "Reprendre dans le terminal",
                                    "Resume in the terminal"
                                ));
                                mac = m.item(terminal.icon(icons::Icon::Code).help(&cmd));
                                let words = Item::new(crate::tr!("Copier la commande", "Copy the command"));
                                copy = m.item(words.icon(icons::Icon::Link).help(&cmd));
                            });
                        } else {
                            egui::Popup::menu(&more).show(|ui| {
                            if ui
                                .button(crate::tr!("Terminal macOS", "macOS Terminal"))
                                .on_hover_text(&cmd)
                                .clicked()
                            {
                                mac = true;
                                ui.close();
                            }
                            if ui
                                .button(crate::tr!("Copier la commande", "Copy the command"))
                                .on_hover_text(&cmd)
                                .clicked()
                            {
                                copy = true;
                                ui.close();
                            }
                            });
                        }
                    } else {
                        copy = action_link(ui, crate::tr!("Copier la commande", "Copy the command"))
                            .on_hover_text(&cmd)
                            .clicked();
                    }
                    if mac {
                        msg = Some(match crate::sessions::open_in_terminal(&cmd) {
                            Ok(()) => super::notices::Notice::Ack(
                                crate::tr!(
                                    "Session rouverte dans le Terminal.",
                                    "Session reopened in the Terminal."
                                )
                                .to_string(),
                            ),
                            Err(e) => {
                                ui.ctx().copy_text(cmd.clone());
                                super::notices::Notice::Error(crate::trf!(
                                    "Terminal indisponible ({e}) : commande copiée.",
                                    "Terminal unavailable ({e}): command copied."
                                ))
                            }
                        });
                    }
                    if copy {
                        ui.ctx().copy_text(cmd.clone());
                        msg = Some(super::notices::Notice::Ack(
                            crate::tr!("Commande copiée.", "Command copied.").into(),
                        ));
                    }
                });
            });
    }
    ui.add_space(2.0);
    msg
}

/// The panel at the top of a project's page: header, then the three cards, side by
/// side when the window is wide enough (one, two or three columns).
/// Everything the project page's cards need.
pub(super) struct Cx<'a> {
    pub page_id: &'a str,
    pub title: String,
    pub pr: &'a mut Project,
    pub new_step: &'a mut String,
    pub t: &'a Tone,
    pub live: &'a [SessionInfo],
    pub pages: &'a [PageRow],
    pub actions: &'a mut Vec<Action>,
    pub msg: Option<super::notices::Notice>,
    /// A "Regard extérieur" is being written for this project.
    pub reviewing: bool,
    /// An autonomous session runs on this project now.
    pub running: bool,
    /// The steps those sessions are on, with where each stands, for their rows.
    pub step_sessions: Vec<StepSession>,
    /// The autonomous sessions at work on this project now, step or not (new interface's
    /// overview).
    pub run_sessions: Vec<LiveSession>,
    /// The sessions of this project that are over, newest first, for each task's history.
    pub step_runs: Vec<StepRun>,
    /// An AI able to work alone is plugged in (Claude Code): « Lancer une IA » can start.
    pub can_launch: bool,
    /// Who else is in this (shared) project right now, and whether their AI is at work.
    pub peers: Vec<(String, bool)>,
    pub vers: &'a mut super::versions::Versions,
    /// The agent chosen in Settings › IA for small tasks (commit messages, release notes);
    /// None: automatic.
    pub small_tasks: Option<crate::sessions::Tool>,
    /// "Nouvelle session" buttons: the plugged AIs that run in a terminal, then the shell.
    pub launchers: Vec<(&'static str, Option<&'static str>, Color32)>,
    /// The AI filling the cards, proposing steps.
    pub ai: &'a mut super::ai_fill::AiJobs,
    /// The AIs' questions about this project (waiting first, then answered), from the inbox.
    pub questions: &'a [crate::model::InboxMsg],
    /// An answer typed in the Questions card: (inbox message id, text), saved by the caller.
    pub answered: &'a mut Option<(String, String)>,
    /// The team space of a project with members (`Project::members`), for their card.
    pub team: super::members_ui::TeamCx,
    /// The space's teams (`Workspace::teams`), offered for a task in the new interface
    /// only (empty in the old one).
    pub teams: Vec<crate::model::Team>,
    /// The cards the page shows in its live blocks (`live_card`): not drawn in the tabs
    /// above then (no « Tâches » tab for the steps, no state of play in the overview).
    pub in_page: Vec<crate::model::LiveKind>,
    /// The cards are shown in tabs under the header: only on a page in « Lecture seule »,
    /// whose text (and so its live blocks) can't be clicked in. Elsewhere every card is a
    /// live block of the page, and there are no tabs.
    pub tabs: bool,
    /// The state of play and the activity are in the panel beside the page (`panel`): their
    /// « … » offers what a block's handle does.
    pub side: bool,
    /// What was asked in the « … » of a section of that panel, done by the caller.
    pub side_ask: Option<(crate::model::LiveKind, panel::SideAsk)>,
    /// The project's folder in "Rapports des IA" and its latest reports (page id, title,
    /// day), newest first, for the Activity block (`Workspace::project_reports`).
    pub reports: Option<(String, Vec<(String, String, String)>)>,
    /// The team's discussion on the project, oldest first, for the Activity block.
    pub chat: Vec<crate::model::ChatMsg>,
    /// The project's « Leçons » page (None: not made yet) and what it says, one text per
    /// block (`Workspace::lessons`), for the Lessons block.
    pub lessons: (Option<String>, Vec<String>),
    /// The lessons that came back in several sessions (`Workspace::recurring_lessons`).
    pub recurring: Vec<crate::model::RecurringLesson>,
    /// The skills of Orchestra for the « … › Skills » menu, as last read for this project
    /// (None: not read yet; the menu asks with `Action::ReadSkills`).
    pub skills: Option<super::skills_ui::ProjectSkills>,
    /// The new interface is on (`Settings::new_ui`): the page's head is `new_project_head`.
    pub new_ui: bool,
    /// The « … » button of that head, for the caller to put the menu under
    /// (`NotesApp::project_menu`).
    pub menu_button: Option<egui::Response>,
}

/// An autonomous session that is over, as a task's history lists it.
#[derive(Clone, Debug, Default)]
pub(super) struct StepRun {
    /// The step it was sent on alone (empty: the whole project).
    pub step: String,
    /// The titles of the steps it finished.
    pub steps_done: Vec<String>,
    pub started: u64,
    /// The AI (« Claude Code »).
    pub tool: String,
    /// How it ended (« mission terminée », « arrêtée à la main »…).
    pub outcome: String,
    /// Its report page, if any.
    pub report: Option<String>,
}

impl StepRun {
    /// It worked on `s`: sent on it, or finished it.
    pub fn concerns(&self, s: &crate::project::Step) -> bool {
        self.step == s.id || self.steps_done.iter().any(|t| *t == s.title)
    }
}

/// The sessions of `project` that are over, newest first.
pub(super) fn step_runs(runs: &[crate::model::RunRecord], project: &str) -> Vec<StepRun> {
    let mut list: Vec<StepRun> = runs
        .iter()
        .filter(|r| r.project == project && r.ended > 0)
        .map(|r| StepRun {
            step: r.step.clone(),
            steps_done: r.steps_done.clone(),
            started: r.started,
            tool: r.tool.clone(),
            outcome: r.outcome.clone(),
            report: r.report.clone(),
        })
        .collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.started));
    list
}

/// A running autonomous session, as the row of the step it is on says it.
#[derive(Clone, Debug, Default)]
pub(super) struct StepSession {
    pub run: String,
    pub step: String,
    /// The AI at work (« Codex »): with one session per AI, the row says whose it is.
    pub ai: String,
    /// « tour 2 », « démarre »…
    pub state: String,
    /// What it last said or does; paused: why. May be empty.
    pub detail: String,
    /// Paused, waiting for the person.
    pub waiting: bool,
}

/// A session at work on the project now, as the overview of the new interface lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct LiveSession {
    /// The autonomous session (« Regarder » shows its terminal); empty: one opened by hand.
    pub run: String,
    /// The step it is on, else what it is about.
    pub title: String,
    /// Its team's name, empty while steps have no team.
    pub team: String,
    /// Where it stands: « tour 2 », « en pause »; empty for one opened by hand.
    pub state: String,
    /// The AI at work (« Claude Code »).
    pub ai: String,
    /// When it started (ms).
    pub since: u64,
    /// Paused, waiting for the person.
    pub waiting: bool,
}

/// Under a step's row, the session at work on it, live: a breathing dot, where it stands
/// and the way to its terminal. True when that is asked.
fn step_session_line(ui: &mut egui::Ui, live: &StepSession, indent: f32, t: &Tone) -> bool {
    let color = if live.waiting { ORANGE } else { GREEN };
    let text = if live.waiting && !live.detail.is_empty() {
        // The reason says it is paused.
        [live.ai.as_str(), live.detail.as_str()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    } else {
        [live.ai.as_str(), live.state.as_str(), live.detail.as_str()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let mut watch = false;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let (dot, _) = ui.allocate_exact_size(egui::vec2(12.0, 18.0), egui::Sense::hover());
        pulse_dot(ui, dot.center(), color);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            watch = link(ui, crate::tr!("Regarder", "Watch"));
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let color = if live.waiting { ORANGE } else { t.secondary };
                let mut job = egui::text::LayoutJob::single_section(
                    text.clone(),
                    egui::TextFormat::simple(FontId::proportional(12.5), color),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
                let r = cut_label(ui, job).on_hover_text(&text);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
            });
        });
    });
    watch
}

#[derive(Clone, Copy)]
enum CardKind {
    Summary(f32),
    Steps,
    /// Starting a session (once the project has a folder), apart from the sessions' list.
    NewSession,
    Sessions,
    /// The AIs' questions, starting a session, the sessions, the reports and the team's
    /// discussion, in one card (the Activity live block).
    Activity,
    Pages,
    Versions,
    /// Known vulnerabilities of the dependencies (code projects).
    Watch,
    Questions,
    /// The people and AIs of the team space (team projects).
    Members,
}

fn draw(ui: &mut egui::Ui, cx: &mut Cx, k: CardKind, extra: f32) -> f32 {
    // Cards come in one after the other when the page opens.
    let order = match k {
        CardKind::Summary(_) => 0.0,
        CardKind::Steps | CardKind::Questions => 1.0,
        CardKind::NewSession
        | CardKind::Sessions
        | CardKind::Activity
        | CardKind::Pages
        | CardKind::Members => 2.0,
        CardKind::Versions | CardKind::Watch => 3.0,
    };
    let t0: f64 = ui
        .ctx()
        .data(|d| d.get_temp(appear_key()))
        .map(|(_, t): (String, f64)| t)
        .unwrap_or(0.0);
    let p = (((ui.input(|i| i.time) - t0) as f32 - order * 0.07) / 0.35).clamp(0.0, 1.0);
    let e = 1.0 - (1.0 - p).powi(3);
    if e < 1.0 {
        ui.ctx().request_repaint();
    }
    let top = ui.cursor().min;
    ui.scope(|ui| {
        ui.multiply_opacity(e);
        if e < 1.0 {
            ui.add_space(10.0 * (1.0 - e));
        }
        let h = as_sections(|| draw_card(ui, cx, k, extra));
        // Where the card is, for the tutorial to point at.
        let w = ui
            .min_rect()
            .width()
            .max(ui.available_width().min(ui.min_rect().width()));
        super::tutorial::mark(
            ui,
            card_key_name(k),
            egui::Rect::from_min_size(top, egui::vec2(w, h)),
        );
        let key = card_key(cx.page_id, k);
        let prev: Option<f32> = ui.ctx().data(|d| d.get_temp(key));
        // Settle on a height (a little hysteresis, so cards don't hop between columns).
        if prev.is_none_or(|p| (p - h).abs() > 24.0) {
            ui.ctx().data_mut(|d| d.insert_temp(key, h));
        }
        h
    })
    .inner
}

fn appear_key() -> egui::Id {
    egui::Id::unique("project-panel-appear")
}

fn draw_card(ui: &mut egui::Ui, cx: &mut Cx, k: CardKind, extra: f32) -> f32 {
    match k {
        CardKind::Summary(h) => summary_card(ui, cx, h, extra),
        CardKind::Steps => steps_card(ui, cx, extra),
        CardKind::NewSession => new_session_card(ui, cx, extra),
        CardKind::Sessions => sessions_card(ui, cx, extra),
        CardKind::Activity => activity_card(ui, cx, extra),
        CardKind::Pages => pages_card(ui, cx, extra),
        CardKind::Questions => questions_card(ui, cx, extra),
        CardKind::Members => {
            let (h, manage) =
                super::members_ui::members_card(ui, &cx.pr.members, &cx.team, cx.t, extra);
            if manage {
                cx.actions.push(Action::ManageMembers);
            }
            h
        }
        CardKind::Watch => {
            let folder = cx.pr.folder.trim().to_string();
            let autonomous = cx.pr.has_module(Module::Autonomous);
            let auto = &mut cx.pr.cve_watch;
            super::watch::watch_card(ui, cx.page_id, &folder, auto, autonomous, cx.t, extra)
        }
        CardKind::Versions => {
            let folder = cx.pr.folder.trim().to_string();
            let prefer = cx.small_tasks.or(cx.live.first().map(|s| s.tool));
            let title = cx.title.clone();
            cx.vers.manager_only = !cx.pr.role_of(&cx.team.me).may_merge();
            super::versions::versions_card(
                ui, cx.vers, cx.page_id, &folder, &title, prefer, cx.t, extra,
            )
        }
    }
}

fn card_key(page_id: &str, k: CardKind) -> egui::Id {
    let name = match k {
        CardKind::Summary(_) => "summary",
        CardKind::Steps => "steps",
        CardKind::NewSession => "new-session",
        CardKind::Sessions => "sessions",
        CardKind::Activity => "activity",
        CardKind::Pages => "pages",
        CardKind::Versions => "versions",
        CardKind::Watch => "watch",
        CardKind::Questions => "questions",
        CardKind::Members => "members",
    };
    egui::Id::unique(("card-h", page_id, name))
}

/// The name a card goes by in the tutorial (see `tutorial::tour_stops`).
fn card_key_name(k: CardKind) -> &'static str {
    match k {
        CardKind::Summary(_) => "card:summary",
        CardKind::Steps => "card:steps",
        CardKind::NewSession => "card:new-session",
        CardKind::Sessions => "card:sessions",
        CardKind::Activity => "card:activity",
        CardKind::Pages => "card:pages",
        CardKind::Versions => "card:versions",
        CardKind::Watch => "card:watch",
        CardKind::Questions => "card:questions",
        CardKind::Members => "card:members",
    }
}

/// Columns of cards whose bottoms line up: the last card of each column is stretched to
/// the tallest column (measured on the previous frame).
fn columns(ui: &mut egui::Ui, cx: &mut Cx, cols: &[Vec<CardKind>], gap: f32) {
    let key = egui::Id::unique(("col-heights", cx.page_id, cols.len()));
    let prev: Vec<f32> = ui.ctx().data(|d| d.get_temp(key)).unwrap_or_default();
    let target = prev.iter().cloned().fold(0.0, f32::max);
    let w = ui.available_width();
    let cw = (w - gap * (cols.len() as f32 - 1.0)) / cols.len() as f32;
    let mut now = vec![0.0; cols.len()];
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (ci, col) in cols.iter().enumerate() {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_width(cw);
                let mut total = 0.0;
                for (i, k) in col.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(gap);
                        total += gap;
                    }
                    let last = i + 1 == col.len();
                    let extra = if last && cols.len() > 1 {
                        (target - prev.get(ci).copied().unwrap_or(target)).max(0.0)
                    } else {
                        0.0
                    };
                    total += draw(ui, cx, *k, extra);
                }
                now[ci] = total;
            });
        }
    });
    if now
        .iter()
        .zip(prev.iter().chain(std::iter::repeat(&-1.0)))
        .any(|(a, b)| (a - b).abs() > 0.5)
    {
        if std::env::var_os("ORCHESTRA_PROFILE").is_some() {
            eprintln!("colonnes : {prev:?} -> {now:?}");
        }
        ui.ctx().data_mut(|d| d.insert_temp(key, now));
        ui.ctx().request_repaint();
    }
}

/// The panel at the top of a project's page: header, then the cards, side by side when
/// the window is wide enough (one, two or three columns), bottoms lined up.
pub(super) fn project_panel(ui: &mut egui::Ui, cx: &mut Cx) -> Option<super::notices::Notice> {
    ui.spacing_mut().item_spacing.y = 6.0;
    let shown: Option<(String, f64)> = ui.ctx().data(|d| d.get_temp(appear_key()));
    if shown.as_ref().is_none_or(|(id, _)| id != cx.page_id) {
        let now_t = ui.input(|i| i.time);
        ui.ctx()
            .data_mut(|d| d.insert_temp(appear_key(), (cx.page_id.to_string(), now_t)));
    }
    // ---- Head: the status, the folder's branch and the « … » menu of the project's actions.
    let asks = if cx.new_ui {
        new_project_head(ui, cx)
    } else {
        project_head(ui, cx)
    };
    ui.add_space(12.0);
    let add_step_asked = asks.add_step;
    let folder = cx.pr.folder.trim();
    if asks.terminal {
        let title = crate::trf!("Terminal · {}", "Terminal · {}", short_folder(folder));
        super::term_ui::request(ui.ctx(), &title, folder, None);
    }
    if asks.editor {
        let path = crate::project::normalize_folder(folder);
        if let Err(e) = crate::opener::open_in_editor(&path) {
            cx.msg = Some(super::notices::Notice::Error(e));
        }
    }
    if asks.preview {
        cx.actions
            .push(Action::Preview(cx.page_id.to_string(), None));
    }
    if asks.launch {
        cx.actions.push(Action::LaunchAuto(cx.page_id.to_string()));
    }
    if asks.launch_all {
        cx.actions.push(Action::LaunchAll(cx.page_id.to_string()));
    }
    if asks.follow {
        cx.actions.push(Action::ShowOrchestra);
    }
    if asks.settings {
        cx.actions
            .push(Action::LaunchSettings(cx.page_id.to_string()));
    }
    if asks.read_skills {
        cx.actions.push(Action::ReadSkills(cx.page_id.to_string()));
    }
    if let Some((dir, on)) = asks.switch_skill {
        cx.actions
            .push(Action::SwitchSkill(cx.page_id.to_string(), dir, on));
    }
    if asks.show_skills {
        cx.actions.push(Action::ShowSkills);
    }
    if asks.plug_ai {
        cx.actions.push(Action::ShowAiSettings);
    }
    // Where the project stands, one bar per task: a click on an open one shows it. The new
    // interface's head says it with the teams' flow instead, and its overview holds the
    // question waiting.
    if !cx.pr.steps.is_empty() && !cx.new_ui {
        let page = super::parts::ScoreSize::Page;
        if let Some(step) = super::parts::score(ui, &cx.pr.steps, page, cx.t) {
            select_task(ui.ctx(), cx.page_id, &step);
            show_steps(ui.ctx(), cx.page_id);
        }
        ui.add_space(14.0);
    }
    // Then what waits for the person, before everything else.
    if waiting_questions(cx.questions) > 0 && !cx.new_ui {
        waiting_band(ui, cx);
        ui.add_space(2.0);
    }
    // Every card is a live block of the page's text (put there by itself or with « / »):
    // no tabs. « Ajouter une tâche » opens the new step's field of the Steps block. The
    // page's text follows after the app's space and the block's own (`SECTION_PAD`).
    if !cx.tabs {
        if add_step_asked {
            open_new_step(ui.ctx(), cx.page_id);
        }
        return cx.msg.take();
    }
    ui.add_space(12.0);
    // On a page in « Lecture seule », the rest in tabs: the overview (where it stands, what is left, the sessions) is what
    // one comes for; versions, the watch, the pages and the outside view are a click away.
    let mut tabs = project_tabs(!cx.pr.members.is_empty(), &cx.pr.modules());
    // The steps shown in a live block of the page have no tab of their own.
    if cx.in_page.contains(&crate::model::LiveKind::Steps) {
        tabs.retain(|t| *t != ProjectTab::Steps);
    }
    // Nor the versions, the CVE watch or the outside view shown in a live block of the page.
    for (kind, tab) in [
        (crate::model::LiveKind::Versions, ProjectTab::Versions),
        (crate::model::LiveKind::Watch, ProjectTab::Watch),
        (crate::model::LiveKind::Review, ProjectTab::Review),
    ] {
        if cx.in_page.contains(&kind) {
            tabs.retain(|t| *t != tab);
        }
    }
    // The overview's cards all in live blocks of the page: no overview tab. Its place (the
    // tab open by default) then means none open: nothing is drawn under the tabs, and a
    // click on the open one closes it.
    let no_overview = overview_in_page(&cx.in_page);
    if no_overview {
        tabs.retain(|t| *t != ProjectTab::Overview);
    }
    let tab_key = egui::Id::unique(("project-tab", cx.page_id));
    let mut tab: ProjectTab = ui.ctx().data(|d| d.get_temp(tab_key)).unwrap_or_default();
    // A tour pointing at a card shows its tab.
    if let Some(want) = super::tutorial::wanted(ui.ctx())
        && let Some(to) = tab_of_mark(&want)
    {
        tab = to;
    }
    if !tabs.contains(&tab) || add_step_asked {
        tab = ProjectTab::Overview;
    }
    if add_step_asked {
        if tabs.contains(&ProjectTab::Steps) {
            tab = ProjectTab::Steps;
        }
        open_new_step(ui.ctx(), cx.page_id);
    }
    let tabs_top = ui.cursor().min;
    let picked = if cx.new_ui {
        new_tab_bar(ui, &tabs, tab, &team_steps::count(&cx.pr.steps))
    } else {
        tab_bar(ui, &tabs, tab, cx.t)
    };
    if let Some(t2) = picked {
        tab = if no_overview && t2 == tab {
            ProjectTab::Overview
        } else {
            t2
        };
    }
    super::tutorial::mark(
        ui,
        "project:tabs",
        egui::Rect::from_min_max(
            tabs_top,
            egui::pos2(ui.max_rect().right(), ui.cursor().min.y),
        ),
    );
    ui.ctx().data_mut(|d| d.insert_temp(tab_key, tab));
    ui.add_space(if cx.new_ui { 20.0 } else { 14.0 });
    // Sections bring their own space above and under (`SECTION_PAD`).
    let gap = 8.0;
    use CardKind::*;
    // The cards shown in live blocks of the page aren't drawn here too.
    let activity_in_page = cx.in_page.contains(&crate::model::LiveKind::Activity);
    match tab {
        ProjectTab::Overview if no_overview => {}
        ProjectTab::Overview if cx.new_ui => overview::overview(ui, cx),
        ProjectTab::Overview => {
            // The AIs' answered questions (those waiting are at the top of the page).
            if answered_questions(cx.questions).next().is_some() && !activity_in_page {
                columns(ui, cx, &[vec![Questions]], gap);
                ui.add_space(gap);
            }
            if !cx.in_page.contains(&crate::model::LiveKind::Summary) {
                columns(ui, cx, &[vec![Summary(380.0)]], gap);
                ui.add_space(gap);
            }
            // The activity: starting a session, and those that ran here.
            if !activity_in_page {
                let mut act = vec![];
                if !cx.pr.folder.trim().is_empty() && cx.pr.has_module(Module::Terminal) {
                    act.push(NewSession);
                }
                act.push(Sessions);
                columns(ui, cx, &[act], gap);
            }
        }
        ProjectTab::Steps if cx.new_ui => team_steps::steps_tab(ui, cx),
        ProjectTab::Steps => {
            columns(ui, cx, &[vec![Steps]], gap);
        }
        ProjectTab::Versions if cx.new_ui => {
            let folder = cx.pr.folder.trim().to_string();
            let prefer = cx.small_tasks.or(cx.live.first().map(|s| s.tool));
            let title = cx.title.clone();
            as_kit_cards(|| {
                cx.vers.manager_only = !cx.pr.role_of(&cx.team.me).may_merge();
                super::versions::versions_tab(ui, cx.vers, cx.page_id, &folder, &title, prefer, cx.t)
            });
        }
        ProjectTab::Watch if cx.new_ui => {
            as_kit_cards(|| draw_card(ui, cx, Watch, 0.0));
        }
        ProjectTab::Pages if cx.new_ui => pages::pages_grid(ui, cx),
        ProjectTab::Review if cx.new_ui => outside_view::review_tab(ui, cx),
        ProjectTab::Members if cx.new_ui => {
            if super::members_ui::members_tab(ui, &cx.pr.members, &cx.team) {
                cx.actions.push(Action::ManageMembers);
            }
        }
        ProjectTab::Versions => {
            columns(ui, cx, &[vec![Versions]], gap);
        }
        ProjectTab::Watch => {
            columns(ui, cx, &[vec![Watch]], gap);
        }
        ProjectTab::Pages => {
            columns(ui, cx, &[vec![Pages]], gap);
        }
        ProjectTab::Review => as_sections(|| review_card(ui, cx)),
        ProjectTab::Members => {
            columns(ui, cx, &[vec![Members]], gap);
        }
    }
    cx.msg.take()
}

/// The content of a live block of the project's page: the card it stands for. Returns
/// false for a kind that has no card here (the block then shows its name only).
pub(super) fn live_card(ui: &mut egui::Ui, cx: &mut Cx, kind: crate::model::LiveKind) -> bool {
    use crate::model::LiveKind;
    let card = match kind {
        // Folded to the same height as in the overview.
        LiveKind::Summary => CardKind::Summary(380.0),
        LiveKind::Steps => CardKind::Steps,
        LiveKind::Activity => CardKind::Activity,
        // The same card as in the Versions tab, with all its Git actions.
        LiveKind::Versions => CardKind::Versions,
        LiveKind::Watch => CardKind::Watch,
        LiveKind::Pages => CardKind::Pages,
        LiveKind::Members => CardKind::Members,
        LiveKind::Review => {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                as_sections(|| review_card(ui, cx));
            });
            return true;
        }
        LiveKind::Lessons => {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                as_sections(|| lessons_card(ui, cx));
            });
            return true;
        }
        LiveKind::Goal => {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                as_sections(|| goal_card(ui, cx));
            });
            return true;
        }
    };
    ui.vertical(|ui| {
        // As in a column of cards (`columns`).
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
        ui.set_width(ui.available_width());
        draw(ui, cx, card, 0.0);
    });
    true
}

/// Whether the cards of the overview tab are all in live blocks of the page (the state of
/// play and the activity): the tab has nothing left to show then.
fn overview_in_page(in_page: &[crate::model::LiveKind]) -> bool {
    use crate::model::LiveKind;
    in_page.contains(&LiveKind::Summary) && in_page.contains(&LiveKind::Activity)
}

fn steps_scroll_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("steps-scroll-once", page_id))
}

/// For a project about to be opened from one of its steps (« Mes tâches »): its page opens
/// on the tab holding the Steps card, brought into view.
pub(super) fn show_steps(ctx: &egui::Context, page_id: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::unique(("project-tab", page_id)),
            ProjectTab::Steps,
        );
        d.insert_temp(steps_scroll_key(page_id), true);
    });
}

/// For a project about to be opened on step `step` (the new « Mes tâches »): its Steps tab,
/// in its « Détails » list (the team cards have no details), the step chosen there.
pub(super) fn show_step_details(ctx: &egui::Context, page_id: &str, step: &str) {
    show_steps(ctx, page_id);
    select_task(ctx, page_id, step);
    team_steps::set_mode(ctx, page_id, team_steps::Mode::List);
}

/// Opens the « Ajouter une étape » field of this project's Steps card and brings it into view.
fn open_new_step(ctx: &egui::Context, page_id: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique(("adding-step", page_id)), true);
        d.insert_temp(steps_scroll_key(page_id), true);
    });
}

/// The tabs of a project's page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ProjectTab {
    #[default]
    Overview,
    Steps,
    Versions,
    Watch,
    Pages,
    Review,
    Members,
}

impl ProjectTab {
    fn label(self) -> &'static str {
        match self {
            ProjectTab::Overview => crate::tr!("Vue d'ensemble", "Overview"),
            ProjectTab::Steps => crate::tr!("Tâches", "Tasks"),
            ProjectTab::Versions => crate::tr!("Versions", "Versions"),
            ProjectTab::Watch => crate::tr!("Veille CVE", "CVE watch"),
            ProjectTab::Pages => crate::tr!("Pages", "Pages"),
            ProjectTab::Review => crate::tr!("Regard extérieur", "Outside view"),
            ProjectTab::Members => crate::tr!("Membres", "Members"),
        }
    }
}

/// The tabs shown: versions and the vulnerability watch only with the git module
/// (`modules`: those that are on, by default for code projects), versions with theirs too;
/// the members only for a project of a team space.
pub(super) fn project_tabs(team: bool, modules: &[Module]) -> Vec<ProjectTab> {
    let mut v = vec![ProjectTab::Overview, ProjectTab::Steps];
    if modules.contains(&Module::Git) {
        if modules.contains(&Module::Versions) {
            v.push(ProjectTab::Versions);
        }
        v.push(ProjectTab::Watch);
    }
    v.extend([ProjectTab::Pages, ProjectTab::Review]);
    if team {
        v.push(ProjectTab::Members);
    }
    v
}

/// The tab holding a tour's mark (« card:versions »…).
pub(super) fn tab_of_mark(mark: &str) -> Option<ProjectTab> {
    Some(match mark {
        "card:summary" | "card:questions" | "card:sessions" | "card:new-session" => {
            ProjectTab::Overview
        }
        "card:steps" => ProjectTab::Steps,
        "card:versions" => ProjectTab::Versions,
        "card:watch" => ProjectTab::Watch,
        "card:pages" => ProjectTab::Pages,
        "card:members" => ProjectTab::Members,
        _ => return None,
    })
}

/// A row of text tabs, the open one underlined in the accent; returns the one clicked.
fn tab_bar(
    ui: &mut egui::Ui,
    tabs: &[ProjectTab],
    open: ProjectTab,
    t: &Tone,
) -> Option<ProjectTab> {
    let mut picked = None;
    let top = ui.cursor().min.y;
    let r = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 22.0;
        for &k in tabs {
            let on = k == open;
            let text = k.label().to_string();
            let font = if on {
                semibold(super::style::BODY)
            } else {
                FontId::proportional(super::style::BODY)
            };
            let g = ui.painter().layout_no_wrap(text.clone(), font, t.text);
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(g.size().x, 30.0), egui::Sense::click());
            let color = if on {
                t.text
            } else if resp.hovered() {
                t.secondary.lerp_to_gamma(t.text, 0.5)
            } else {
                t.secondary
            };
            ui.painter().galley_with_override_text_color(
                egui::pos2(rect.left(), rect.center().y - g.size().y / 2.0 - 2.0),
                g,
                color,
            );
            if on {
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(rect.left(), rect.bottom() - 2.0),
                        egui::pos2(rect.right(), rect.bottom()),
                    ),
                    1.0,
                    super::style::BLUE,
                );
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, &text));
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                picked = Some(k);
            }
        }
    });
    // A hairline under the whole row, the open tab's line sitting on it.
    let y = r.response.rect.bottom();
    let _ = top;
    ui.painter().hline(
        ui.max_rect().x_range(),
        y - 0.5,
        egui::Stroke::new(1.0, t.border),
    );
    picked
}

/// The new interface's tabs (`kit::tabs`); returns the one clicked. There the steps' tab is
/// « Étapes », with `steps_count` (« 4/7 ») beside it.
fn new_tab_bar(
    ui: &mut egui::Ui,
    tabs: &[ProjectTab],
    open: ProjectTab,
    steps_count: &str,
) -> Option<ProjectTab> {
    use super::parts::kit;
    let items: Vec<kit::Tab<'_, ProjectTab>> = tabs
        .iter()
        .map(|&k| match k {
            ProjectTab::Steps => kit::Tab {
                value: k,
                label: crate::tr!("Étapes", "Steps"),
                count: Some(steps_count),
            },
            _ => kit::Tab {
                value: k,
                label: k.label(),
                count: None,
            },
        })
        .collect();
    let mut shown = open;
    kit::tabs(ui, &mut shown, &items).changed().then_some(shown)
}

/// The questions the AIs asked about this project (ask_human) and the person's answers:
/// those waiting first, answerable right here, as on the Orchestration page.
/// Those waiting are at the top of the page (`waiting_band`): only the answered ones here.
fn questions_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let t = cx.t;
    let msgs: Vec<&crate::model::InboxMsg> = answered_questions(cx.questions).collect();
    let mut sent = None;
    let h = card(ui, t, extra, |ui| {
        card_title(
            ui,
            crate::tr!("Questions des IA", "The AIs' questions"),
            &super::orch_ui::questions_count(&msgs),
            t,
        );
        sent = super::orch_ui::question_list(ui, &msgs, |_| None, t);
    });
    if sent.is_some() {
        *cx.answered = sent;
    }
    h
}

fn steps_focus_key() -> egui::Id {
    egui::Id::unique("steps-focus")
}

/// Arriving from « Ajouter des tâches » (Orchestration page): the project's page opens on
/// its Steps card.
pub(super) fn focus_steps(ctx: &egui::Context, page_id: &str) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(steps_focus_key(), (page_id.to_string(), now)));
}

/// How long the « tapez vos tâches ici » line stays after arriving from « Ajouter des tâches ».
const STEPS_HINT_SECS: f64 = 90.0;

/// Seconds since this page was opened from « Ajouter des tâches », if it was.
fn steps_focus_age(ctx: &egui::Context, page_id: &str) -> Option<f64> {
    let (id, at): (String, f64) = ctx.data(|d| d.get_temp(steps_focus_key()))?;
    (id == page_id).then(|| ctx.input(|i| i.time) - at)
}

/// Whether the Steps card should be brought into view now: during the first moments, while
/// the cards come in and settle (their heights change the layout).
fn take_steps_scroll(ctx: &egui::Context, page_id: &str) -> bool {
    let go = steps_focus_age(ctx, page_id).is_some_and(|a| a < 0.6);
    if go {
        ctx.request_repaint();
    }
    go
}

/// How strongly the Steps card glows `age` seconds after arriving from « Ajouter des
/// tâches »: fully for 2.5 s, then fading out over 1.5 s.
fn steps_glow(age: f64) -> f32 {
    const HOLD: f64 = 2.5;
    const FADE: f64 = 1.5;
    if !(0.0..HOLD + FADE).contains(&age) {
        return 0.0;
    }
    if age < HOLD {
        1.0
    } else {
        (1.0 - (age - HOLD) / FADE) as f32
    }
}

#[cfg(test)]
mod session_pick_tests {
    use super::{Color32, new_session_pick};

    #[test]
    fn the_new_session_line_offers_an_ai_then_its_models() {
        let l = [
            ("Claude Code", Some("claude"), Color32::RED),
            ("Mistral Vibe", Some("vibe"), Color32::BLUE),
            ("Terminal", None, Color32::GRAY),
        ];
        // Nothing chosen yet: the first AI, its default model.
        let p = new_session_pick(&l, "", "");
        assert_eq!(
            (p.label, p.cmd, p.model.as_str()),
            ("Claude Code", Some("claude"), "")
        );
        assert!(p.models.iter().any(|m| m == "opus"));
        // A model it offers is kept; another AI's model goes back to « par défaut ».
        assert_eq!(
            new_session_pick(&l, "Claude Code", "sonnet").model,
            "sonnet"
        );
        assert_eq!(new_session_pick(&l, "Claude Code", "gpt-5").model, "");
        // An AI without a model list (Vibe, the shell): only « par défaut ».
        let p = new_session_pick(&l, "Mistral Vibe", "opus");
        assert!(p.models.is_empty() && p.model.is_empty());
        assert_eq!(new_session_pick(&l, "Terminal", "").cmd, None);
        // An AI unplugged since: the first one again.
        assert_eq!(new_session_pick(&l, "Codex", "gpt-5").label, "Claude Code");
        assert_eq!(new_session_pick(&[], "Codex", "").label, "Terminal");
        // The command: --model for a chosen model, nothing added for « par défaut ».
        assert_eq!(
            new_session_pick(&l, "Claude Code", "").command().as_deref(),
            Some("claude")
        );
        assert_eq!(
            new_session_pick(&l, "Claude Code", "opus")
                .command()
                .as_deref(),
            Some("claude --model opus")
        );
        // A model not offered never reaches the command line.
        assert_eq!(
            new_session_pick(&l, "Claude Code", "x; rm -rf ~")
                .command()
                .as_deref(),
            Some("claude")
        );
        assert_eq!(
            new_session_pick(&l, "Mistral Vibe", "opus")
                .command()
                .as_deref(),
            Some("vibe")
        );
        assert_eq!(new_session_pick(&l, "Terminal", "opus").command(), None);
        // Every AI that opens in a terminal knows its models (possibly none).
        for a in crate::setup::Ai::ALL {
            assert_eq!(crate::setup::Ai::from_label(a.label()), Some(a));
            assert!(a.models().iter().all(|m| !m.is_empty() && !m.contains(' ')));
        }
    }
}

#[cfg(test)]
mod launch_split_tests {
    use super::launch_split;
    use crate::auto::Agent;
    use crate::project::{LaunchPrefs, Project, SessionMode};

    /// « Codex 1 » (Codex), « Libre », « Vibe » (Vibe).
    fn project() -> Project {
        let mut p = Project::default();
        let a = p.add_step("Codex 1", "moi");
        p.add_step("Libre", "moi");
        let c = p.add_step("Vibe", "moi");
        p.set_step_agent(&a, Some(Agent::Codex));
        p.set_step_agent(&c, Some(Agent::Vibe));
        p
    }

    #[test]
    fn the_launch_says_which_ai_starts_and_which_wait() {
        // The first step's AI starts, with the free step; Vibe gets its own session.
        let s = launch_split(&project(), "moi").unwrap();
        assert_eq!((s.starter, s.covered), (Some(Agent::Codex), 2));
        assert_eq!(s.left, vec![(Agent::Vibe, 1)]);
        // A free first step: the project's AI if it is kept, else Orchestra's pick (None).
        let mut p = project();
        p.steps.swap(0, 1);
        assert_eq!(launch_split(&p, "moi").unwrap().starter, None);
        p.launch = Some(LaunchPrefs {
            commits: false,
            endless: false,
            end: Default::default(),
            agent: Some(Agent::Codex),
            model: String::new(),
            saving: Default::default(),
            auto_agent: false,
            mode: SessionMode::Careful,
        });
        let s = launch_split(&p, "moi").unwrap();
        assert_eq!((s.starter, s.covered, s.left.len()), (Some(Agent::Codex), 2, 1));
        // One AI for everything: nothing to ask, the button starts at once.
        p.set_step_agent(&p.steps[2].id.clone(), None);
        assert!(launch_split(&p, "moi").is_none());
    }
}

#[cfg(test)]
mod step_group_tests {
    use super::{StepStatus, order_with, split_theme, step_groups};
    use crate::project::Project;

    #[test]
    fn a_step_s_theme_is_what_comes_before_its_colon() {
        assert_eq!(
            split_theme("Ergonomie : réduire le titre"),
            (Some("Ergonomie"), "réduire le titre")
        );
        assert_eq!(
            split_theme("Écriture simultanée en équipe: tester"),
            (Some("Écriture simultanée en équipe"), "tester")
        );
        for plain in [
            "Corriger le bouton",
            "Voir https://exemple.org/a",
            "Réunion à 10:30",
            "Corriger (voir src/a.rs) : le bouton",
            "Un début de phrase bien trop long : suite",
            "Vide : ",
        ] {
            assert_eq!(split_theme(plain), (None, plain), "{plain}");
        }
    }

    /// Each theme once, in the order of its first open step, whatever its case; its
    /// finished steps with it; the themes all finished come last.
    #[test]
    fn steps_are_grouped_by_theme() {
        let mut p = Project::default();
        let ids: Vec<String> = [
            "Vieux : fini",
            "A : un",
            "sans thème",
            "B : deux",
            "a : trois",
            "B : quatre",
        ]
        .iter()
        .map(|t| p.add_step(t, "moi"))
        .collect();
        p.set_step_status(&ids[0], StepStatus::Done);
        p.set_step_status(&ids[3], StepStatus::Done);
        let groups: Vec<_> = step_groups(&p.steps)
            .into_iter()
            .map(|g| (g.theme, g.open, g.done))
            .collect();
        let name = |s: &str| Some(s.to_string());
        assert_eq!(
            groups,
            [
                (name("A"), vec![1, 4], vec![]),
                (None, vec![2], vec![]),
                (name("B"), vec![5], vec![3]),
                (name("Vieux"), vec![], vec![0]),
            ]
        );
    }

    #[test]
    fn a_dragged_step_lands_among_its_theme_s_steps() {
        let ids: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(order_with(&ids, "c", Some("a")), ["c", "a", "b"]);
        assert_eq!(order_with(&ids, "a", None), ["b", "c", "a"]);
        assert_eq!(order_with(&ids, "b", Some("b")), ids);
    }
}

#[cfg(test)]
mod new_step_field_tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// Drags what is left of the text `from` (its handle, `left` points before it) to the
    /// height of `to`, `dy` points off its middle.
    fn drag_by_handle(h: &mut Harness<S>, from: egui::Rect, left: f32, to: egui::Rect, dy: f32) {
        let start = egui::pos2(from.left() - left, from.center().y);
        let end = egui::pos2(start.x, to.center().y + dy);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for event in [
            egui::Event::PointerMoved(start),
            button(start, true),
            egui::Event::PointerMoved(start.lerp(end, 0.5)),
            egui::Event::PointerMoved(end),
            button(end, false),
        ] {
            h.event(event);
            h.step();
        }
        h.run();
    }

    /// A theme's heading drags all its steps above another theme.
    #[test]
    fn dragging_a_heading_moves_the_whole_theme() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        for title in [
            "Membres : lister",
            "Modules : masquer",
            "Membres : inviter",
            "Modules : activer",
        ] {
            h.state_mut().pr.add_step(title, "moi");
        }
        h.run();
        let (from, to) = (
            h.get_by_label("Modules").rect(),
            h.get_by_label("Membres").rect(),
        );
        drag_by_handle(&mut h, from, 9.0, to, -4.0);
        let titles: Vec<&str> = h
            .state()
            .pr
            .steps
            .iter()
            .map(|s| s.title.as_str())
            .collect();
        assert_eq!(
            titles,
            [
                "Modules : masquer",
                "Modules : activer",
                "Membres : lister",
                "Membres : inviter"
            ]
        );
        assert!(h.get_by_label("Modules").rect().top() < h.get_by_label("Membres").rect().top());
    }

    /// A theme with a single task has no heading: its name ends the row, whose handle moves
    /// the theme.
    #[test]
    fn a_theme_of_one_task_is_moved_by_its_row() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        for title in ["Membres : lister", "Membres : inviter", "Export : écrire"] {
            h.state_mut().pr.add_step(title, "moi");
        }
        h.run();
        let (row, theme) = (h.get_by_label("écrire").rect(), h.get_by_label("Export").rect());
        assert!(theme.left() > row.right() - 1.0, "{row:?} {theme:?}");
        assert!((theme.center().y - row.center().y).abs() < 3.0, "{row:?} {theme:?}");
        let to = h.get_by_label("Membres").rect();
        // Its handle is left of its round icon (18 points, then 6).
        drag_by_handle(&mut h, row, 33.0, to, -4.0);
        let titles: Vec<&str> = h.state().pr.steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Export : écrire", "Membres : lister", "Membres : inviter"]);
    }

    /// The theme is a heading over its steps, said once, not repeated on each row.
    #[test]
    fn the_steps_card_heads_each_theme_once() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        for title in ["Membres : lister", "Modules : masquer", "Membres : inviter"] {
            h.state_mut().pr.add_step(title, "moi");
        }
        h.run();
        // `get_by_label` fails when two widgets carry the same text.
        h.get_by_label("Membres");
        h.get_by_label("Modules");
        // Steps without a theme, beside themed ones, get their own heading; a single one,
        // nothing at all.
        h.state_mut().pr.add_step("Relire", "moi");
        h.run();
        assert!(h.query_by_label("Sans thème").is_none());
        h.state_mut().pr.add_step("Publier", "moi");
        h.run();
        h.get_by_label("Sans thème");
    }

    /// Steps shown in a live block of the page: the card is drawn there, and the panel
    /// above has no « Tâches » tab any more (the steps are drawn once).
    #[test]
    fn steps_in_a_live_block_have_no_tab() {
        use egui::accesskit::Role;
        let mut h = harness(|ui, cx| {
            project_panel(ui, cx);
        });
        // The cards come in and settle: a few frames rather than `run`.
        h.run_steps(5);
        h.get_by_role_and_label(Role::Tab, "Tâches");
        assert!(h.query_by_role_and_label(Role::Label, "Tâches").is_none());
        let mut h = harness(|ui, cx| {
            cx.in_page = vec![crate::model::LiveKind::Steps];
            project_panel(ui, cx);
            assert!(live_card(ui, cx, crate::model::LiveKind::Steps));
        });
        h.state_mut().pr.add_step("Relire", "moi");
        h.run_steps(5);
        assert!(h.query_by_role_and_label(Role::Tab, "Tâches").is_none());
        h.get_by_role_and_label(Role::Label, "Tâches");
        h.get_by_label("Relire");
    }

    /// On hover, the « + » and the handle of every live block are centred on its title, and
    /// the handle is taken where it is drawn.
    #[test]
    fn the_handle_of_a_live_block_lines_up_with_its_title() {
        use crate::model::{Block, LiveKind};
        use egui::accesskit::Role;
        let kind_id = || egui::Id::unique("kind-drawn");
        let mut h = harness(|ui, cx| {
            let kind_id = egui::Id::unique("kind-drawn");
            let Some(kind) = ui.data(|d| d.get_temp::<LiveKind>(kind_id)) else {
                return;
            };
            cx.tabs = false;
            let mut page = crate::model::Page::new("Projet", None);
            page.id = "p1".into();
            let mut block = Block::new_live(kind);
            block.id = format!("{kind:?}");
            page.blocks = vec![block];
            let mut new_col = (String::new(), crate::model::ColumnKind::Text);
            super::super::blocks_view(
                ui,
                &mut page,
                &Default::default(),
                &Default::default(),
                None,
                &mut new_col,
                &mut vec![],
                Some(&mut |ui: &mut egui::Ui, k: LiveKind| live_card(ui, cx, k)),
                &[],
                &[],
            );
        });
        for kind in LiveKind::ALL {
            let title = match kind {
                LiveKind::Goal => "Objectif",
                LiveKind::Summary => "État des lieux",
                LiveKind::Steps => "Tâches",
                LiveKind::Activity => "Sessions",
                LiveKind::Versions => "Versions",
                LiveKind::Watch => "Veille · CVE",
                LiveKind::Pages => "Pages",
                LiveKind::Members => "Membres",
                LiveKind::Review => "Regard extérieur",
                LiveKind::Lessons => "Leçons",
            };
            h.event(egui::Event::PointerGone);
            h.ctx.data_mut(|d| d.insert_temp(kind_id(), kind));
            h.run_steps(4);
            let name = h.get_by_role_and_label(Role::Label, title).rect();
            // The handle: 18 points wide, 2 before the block's text.
            let handle = egui::pos2(name.left() - 2.0 - 9.0, name.center().y);
            let grabs = |h: &mut Harness<S>, dy: f32| {
                h.hover_at(handle + egui::vec2(0.0, dy));
                h.run_steps(3);
                h.output().platform_output.cursor_icon == egui::CursorIcon::Grab
            };
            assert!(grabs(&mut h, 0.0), "{kind:?}");
            let drawn = super::super::handle_middle(h.output()).expect("the handle shows");
            assert!((drawn - handle.y).abs() < 0.5, "{kind:?}: {drawn} for {}", handle.y);
            assert!(grabs(&mut h, 10.0) && grabs(&mut h, -10.0), "{kind:?}");
            // (egui also takes a click a few points beside a control.)
            assert!(!grabs(&mut h, 19.0) && !grabs(&mut h, -19.0), "{kind:?}");
        }
    }

    /// The state of play shown in a live block of the page: drawn there, with its text, and
    /// no longer in the overview above (drawn once).
    #[test]
    fn the_state_of_play_in_a_live_block_leaves_the_overview() {
        let mut h = harness(|ui, cx| {
            project_panel(ui, cx);
        });
        h.run_steps(5);
        h.get_by_label("État des lieux");
        let mut h = harness(|ui, cx| {
            cx.in_page = vec![crate::model::LiveKind::Summary];
            project_panel(ui, cx);
            assert!(live_card(ui, cx, crate::model::LiveKind::Summary));
        });
        h.state_mut().pr.summary = "Tout avance.".into();
        h.run_steps(5);
        assert_eq!(h.query_all_by_label("État des lieux").count(), 1);
        h.get_by_label_contains("Tout avance.");
        // The overview tab is still there, for the sessions.
        h.get_by_label("Vue d'ensemble");
    }

    /// The Activity block holds the sessions, the reports and the discussion; with the
    /// state of play also in the page, the overview tab goes, and its cards aren't drawn twice.
    #[test]
    fn the_activity_block_gathers_sessions_reports_and_discussion() {
        use crate::model::LiveKind;
        let mut h = harness(|ui, cx| {
            cx.in_page = vec![LiveKind::Summary, LiveKind::Activity];
            project_panel(ui, cx);
            assert!(live_card(ui, cx, LiveKind::Activity));
        });
        let s = h.state_mut();
        s.reports = Some((
            "shelf".into(),
            vec![("r1".into(), "Projet · 14:05".into(), "2026-12-03".into())],
        ));
        s.chat = vec![crate::model::ChatMsg {
            id: "m1".into(),
            project: "p1".into(),
            author: "Alice".into(),
            author_id: String::new(),
            text: "On livre vendredi ?\nDétails plus bas.".into(),
            at: crate::model::now_ms(),
        }];
        h.run_steps(5);
        assert_eq!(h.query_all_by_label("Sessions").count(), 1);
        h.get_by_label("Rapports");
        h.get_by_label("Discussion");
        h.get_by_label("On livre vendredi ?");
        assert!(h.query_by_label("Vue d'ensemble").is_none());
        // (run_steps: the panel's header has a list without a name for the check of `run`.)
        h.get_by_label("Projet · 14:05").click();
        h.run_steps(2);
        h.get_by_label("Ouvrir").click();
        h.run_steps(2);
        let acts = &h.state().actions;
        assert!(acts.iter().any(|a| matches!(a, Action::Open(id) if id == "r1")));
        assert!(acts.iter().any(|a| matches!(a, Action::OpenDiscussion)));
        // Empty, the reports and the discussion aren't there; writing to the team is in the
        // « … » of the sessions.
        let s = h.state_mut();
        (s.reports, s.actions) = (None, vec![]);
        s.chat.clear();
        h.run_steps(2);
        assert!(h.query_by_label("Rapports").is_none());
        assert!(h.query_by_label("Discussion").is_none());
        h.get_by_label("Actions des sessions").click();
        h.run_steps(2);
        h.get_by_label("Écrire à l'équipe…").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::OpenDiscussion)));
        // The activity alone in the page: the overview stays, for the state of play, but
        // without the sessions.
        let mut h = harness(|ui, cx| {
            cx.in_page = vec![LiveKind::Activity];
            project_panel(ui, cx);
        });
        h.run_steps(5);
        h.get_by_label("Vue d'ensemble");
        h.get_by_label("État des lieux");
        assert!(h.query_by_label("Sessions").is_none());
    }

    /// A code project's conversations with the AI are folded under its sessions, and a click
    /// takes one up again. « Effacer l'historique » takes them off too; a project without code
    /// has them in the panel only.
    #[test]
    fn a_code_project_keeps_its_conversations_under_the_sessions() {
        use super::super::chat_history::{Chats, SavedChat, SavedExchange};
        let mut h = harness(|ui, cx| {
            activity_card(ui, cx, 0.0);
        });
        let chat = |id: &str, project: &str, at: u64, question: &str| SavedChat {
            id: id.into(),
            project: project.into(),
            at,
            tool: "claude-code".into(),
            exchanges: vec![SavedExchange {
                question: question.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let s = h.state_mut();
        s.pr.code = Some(true);
        s.ai.chats = Some(Chats {
            chats: vec![
                chat("c1", "p1", 1_000, "Faut-il un mode hors ligne ?"),
                chat("c2", "p1", 2_000, "Quelle base choisir ?"),
                chat("c3", "p2", 3_000, "Autre projet"),
            ],
        });
        h.run_steps(5);
        assert!(h.query_by_label_contains("Faut-il un mode hors ligne ?").is_none());
        h.get_by_label_contains("Conversations (2)").click();
        h.run_steps(2);
        assert!(h.query_by_label_contains("Autre projet").is_none());
        let latest = h.get_by_label("Quelle base choisir ? · Claude Code · terminée").rect();
        let first = h.get_by_label("Faut-il un mode hors ligne ? · Claude Code · terminée");
        assert!(latest.bottom() <= first.rect().top());
        first.click();
        h.run_steps(2);
        let asked = h.ctx.data_mut(|d| {
            d.remove_temp::<(String, String)>(egui::Id::unique("conversation-reopen-request"))
        });
        assert_eq!(asked, Some(("p1".into(), "c1".into())));
        h.state_mut().pr.sessions_cleared = 1_500;
        h.run_steps(2);
        h.get_by_label_contains("Conversations (1)");
        h.state_mut().pr.code = Some(false);
        h.run_steps(2);
        assert!(h.query_by_label_contains("Conversations (").is_none());
    }

    /// The Versions block draws the Versions card; the Versions tab goes while it is in the
    /// page, and comes back without it.
    #[test]
    fn the_versions_block_replaces_the_versions_tab() {
        use crate::model::LiveKind;
        use egui::accesskit::Role;
        let mut h = harness(|ui, cx| {
            cx.pr.code = Some(true);
            cx.in_page = vec![LiveKind::Versions];
            project_panel(ui, cx);
            assert!(live_card(ui, cx, LiveKind::Versions));
        });
        h.run_steps(5);
        assert!(h.query_by_role_and_label(Role::Tab, "Versions").is_none());
        h.get_by_role_and_label(Role::Tab, "Veille CVE");
        h.get_by_role_and_label(Role::Label, "Versions");
        h.get_by_label("Indiquez le dossier du projet pour suivre ses versions.");
        let mut h = harness(|ui, cx| {
            cx.pr.code = Some(true);
            project_panel(ui, cx);
        });
        h.run_steps(5);
        h.get_by_role_and_label(Role::Tab, "Versions");
        assert_eq!(LiveKind::from_name("versions"), Some(LiveKind::Versions));
        assert!(!LiveKind::SEEDED.contains(&LiveKind::Versions));
    }

    /// The CVE watch and the outside view in live blocks: each draws its card, and its tab
    /// goes while it is in the page. Both are optional: Orchestra never puts them there.
    #[test]
    fn the_watch_and_review_blocks_replace_their_tabs() {
        use crate::model::LiveKind;
        use egui::accesskit::Role;
        let mut h = harness(|ui, cx| {
            cx.pr.code = Some(true);
            cx.in_page = vec![LiveKind::Watch, LiveKind::Review];
            project_panel(ui, cx);
            assert!(live_card(ui, cx, LiveKind::Watch));
            assert!(live_card(ui, cx, LiveKind::Review));
        });
        h.run_steps(5);
        assert!(h.query_by_role_and_label(Role::Tab, "Veille CVE").is_none());
        assert!(h.query_by_role_and_label(Role::Tab, "Regard extérieur").is_none());
        h.get_by_role_and_label(Role::Tab, "Pages");
        h.get_by_role_and_label(Role::Label, "Veille · CVE");
        h.get_by_role_and_label(Role::Label, "Regard extérieur");
        let mut h = harness(|ui, cx| {
            cx.pr.code = Some(true);
            project_panel(ui, cx);
        });
        h.run_steps(5);
        h.get_by_role_and_label(Role::Tab, "Veille CVE");
        h.get_by_role_and_label(Role::Tab, "Regard extérieur");
        for (name, kind) in [
            ("watch", LiveKind::Watch),
            ("review", LiveKind::Review),
            ("lessons", LiveKind::Lessons),
        ] {
            assert_eq!(LiveKind::from_name(name), Some(kind));
            assert!(!LiveKind::SEEDED.contains(&kind));
        }
    }

    /// A project page that isn't in « Lecture seule » has no tabs: every card is a live block
    /// of its text, the pages' and the members' too.
    #[test]
    fn an_editable_project_page_has_no_tabs() {
        use crate::model::LiveKind;
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.pr.code = Some(true);
            cx.pr.summary = "Tout avance.".into();
            project_panel(ui, cx);
        });
        h.run_steps(5);
        for tab in ["Vue d'ensemble", "Tâches", "Versions", "Veille CVE", "Pages", "Regard extérieur"] {
            assert!(h.query_by_role_and_label(egui::accesskit::Role::Tab, tab).is_none(), "{tab}");
        }
        // Nor any card under the header: they are the page's live blocks.
        assert!(h.query_by_label_contains("Tout avance.").is_none());
        // The pages and the members, the last two tabs' cards, are live blocks too.
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            assert!(live_card(ui, cx, LiveKind::Pages));
            assert!(live_card(ui, cx, LiveKind::Members));
        });
        h.run_steps(5);
        h.get_by_label("Pages");
        h.get_by_label("Membres");
        h.get_by_label("+ Nouvelle page").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::NewPage(Some(id)) if id == "p1")));
    }

    /// The head of a project's page holds its status, its folder's Git branch (a click opens
    /// the branches to work on) and a « … » menu with the project's actions and where it
    /// stands; none of these show on the page itself.
    #[test]
    fn the_head_holds_the_status_the_branch_and_a_menu() {
        let dir = std::env::temp_dir().join(format!("orch-head-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-b", "tronc"]);
        git(&["commit", "--allow-empty", "-m", "x"]);
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.pr.code = Some(true);
            project_panel(ui, cx);
        });
        h.state_mut().pr.folder = dir.to_string_lossy().into_owned();
        // The branch is read in the background (a dozen git commands and `gh`: slow on
        // Windows runners, hence up to 30 s).
        for _ in 0..1500 {
            h.run();
            if h.query_by_label("tronc").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.get_by_label("tronc");
        // The status is a pill right of the branch's, on the same line; a click opens the
        // statuses and picking one changes it.
        let (branch, status) = (h.get_by_label("tronc").rect(), h.get_by_label("Statut").rect());
        assert!(status.min.x > branch.max.x, "{branch:?} {status:?}");
        assert!((status.center().y - branch.center().y).abs() < 1.0, "{branch:?} {status:?}");
        assert!((status.height() - branch.height()).abs() < 1.0, "{branch:?} {status:?}");
        h.get_by_label("Statut").click();
        h.run_steps(2);
        h.get_by_label("En pause").click();
        h.run_steps(2);
        assert_eq!(h.state().pr.status, ProjectStatus::Paused);
        assert!(h.query_by_label("En cours").is_none(), "the menu closes");
        // Its rows are as wide as the longest status, not as the window.
        h.get_by_label("Statut").click();
        h.run_steps(2);
        let row = h.get_by_label("Terminé").rect();
        assert!(row.width() < 200.0, "{row:?}");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        // « Lancer une IA » is the head's button, on the status's line, right of it; greyed
        // out without a task, its reason under it.
        let launch = h.get_by_label("Lancer une IA").rect();
        assert!(launch.min.x > status.max.x, "{status:?} {launch:?}");
        assert!((launch.center().y - status.center().y).abs() < 4.0, "{status:?} {launch:?}");
        h.get_by_label(super::LaunchBlock::NoStep.why());
        for gone in ["Remplir avec l'IA", "Réglages de lancement…"] {
            assert!(h.query_by_label(gone).is_none(), "{gone}");
        }
        assert!(h.query_by_label_contains("tâches faites ·").is_none());
        // (Its menu of branches marks the current one with « ✔ », a glyph the test fonts lack.)
        h.get_by_label("Actions du projet").click();
        h.run_steps(2);
        assert_eq!(h.query_all_by_label("Lancer une IA").count(), 1, "not in the menu too");
        h.get_by_label("Remplir avec l'IA");
        h.get_by_label_contains("0 sur 0 tâches faites ·");
        let name = super::short_folder(&dir.to_string_lossy());
        h.get_by_label(&format!("Dossier : {name}…"));
        h.get_by_label("Réglages de lancement…").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::LaunchSettings(id) if id == "p1")));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The new interface's head: the folder, the branch, the last version and the status on
    /// one line; « Terminal », « Ouvrir dans l'éditeur », « Nouvelle session » (the old
    /// « Lancer une IA ») and « … », under it on a narrow page and right of it on a wide one;
    /// then the teams' flow, up to the merge.
    #[test]
    fn the_new_head_shows_where_the_project_lives_its_actions_and_the_flow() {
        let dir = std::env::temp_dir().join(format!("orch-new-head-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-b", "tronc"]);
        git(&["commit", "--allow-empty", "-m", "x"]);
        git(&["tag", "v1.2.0"]);
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.pr.code = Some(true);
            project_panel(ui, cx);
        });
        {
            let s = h.state_mut();
            s.new_ui = true;
            s.pr.folder = dir.to_string_lossy().into_owned();
            s.pr.set_module(Module::Terminal, Some(true));
            s.pr.set_module(Module::Autonomous, Some(true));
            s.pr.add_step("Relire", "moi");
        }
        for _ in 0..1500 {
            h.run();
            if h.query_by_label("·  v1.2.0").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // The folder's path, cut from its start when long (a temporary folder's is).
        let path = head::path_end(&super::tilde(&dir.to_string_lossy()), 40);
        assert!(path.ends_with(&*dir.file_name().unwrap().to_string_lossy()), "{path}");
        let folder = h.get_by_label(&path).rect();
        let branch = h.get_by_label("tronc").rect();
        let version = h.get_by_label("·  v1.2.0").rect();
        let status = h.get_by_label("Statut").rect();
        assert!(
            folder.max.x < branch.min.x && branch.max.x < version.min.x && version.max.x < status.min.x,
            "{folder:?} {branch:?} {version:?} {status:?}"
        );
        for r in [branch, version, status] {
            assert!((r.center().y - folder.center().y).abs() < 4.0, "{folder:?} {r:?}");
        }
        // The old head's button is gone, its start renamed.
        assert!(h.query_by_label("Lancer une IA").is_none());
        let names = ["Terminal", "Ouvrir dans l'éditeur", "Nouvelle session", "Actions du projet"];
        let rects: Vec<egui::Rect> = names.iter().map(|n| h.get_by_label(n).rect()).collect();
        for w in rects.windows(2) {
            assert!(w[0].max.x < w[1].min.x, "{rects:?}");
            assert!((w[0].center().y - w[1].center().y).abs() < 1.0, "{rects:?}");
        }
        // Narrow (700 px): the actions under the place.
        assert!(rects[0].min.y > status.max.y, "{status:?} {rects:?}");
        // The flow, under both.
        for team in ["Design", "Développement", "Tests", "Sécurité", "Fusion"] {
            let stage = h.get_by_label(&format!("{team} : 0 tâche")).rect();
            assert!(stage.min.y > rects[2].max.y, "{team}");
        }
        // « Nouvelle session » starts the project's session.
        h.get_by_label("Nouvelle session").click();
        h.run();
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::LaunchAuto(id) if id == "p1")));
        // Wide: the actions right of the place, on its line.
        h.set_size(egui::vec2(1200.0, 700.0));
        h.run();
        let status = h.get_by_label("Statut").rect();
        let terminal = h.get_by_label("Terminal").rect();
        assert!(terminal.min.x > status.max.x, "{status:?} {terminal:?}");
        assert!((terminal.center().y - status.center().y).abs() < 4.0, "{status:?} {terminal:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The new head with a long folder and a long branch: at every width, the status and
    /// what comes before it stay clear of « Terminal » and of the flow under them.
    #[test]
    fn the_new_heads_status_never_goes_under_its_buttons() {
        let dir = std::env::temp_dir().join(format!("orch-long-head-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let branch = "orchestra/auto-orchestra-20261222";
        let ok = std::process::Command::new("git")
            .args(["init", "-b", branch])
            .current_dir(&dir)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok);
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.pr.code = Some(true);
            project_panel(ui, cx);
        });
        {
            let s = h.state_mut();
            s.new_ui = true;
            s.pr.folder = dir.to_string_lossy().into_owned();
            s.pr.set_module(Module::Terminal, Some(true));
            s.pr.set_module(Module::Autonomous, Some(true));
            s.pr.add_step("Relire", "moi");
        }
        for _ in 0..1500 {
            h.run();
            if h.query_by_label(branch).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let (mut beside, mut under, mut cut) = (0, 0, 0);
        for width in (700..=1500).step_by(20) {
            h.set_size(egui::vec2(width as f32, 700.0));
            h.run();
            // The folder's path, whole or cut from its start: its end always shows.
            let path = h.get_by_label_contains(&name[name.len() - 10..]);
            cut += (path.rect().width() < 200.0) as usize;
            let place = [path.rect(), h.get_by_label(branch).rect(), h.get_by_label("Statut").rect()];
            let terminal = h.get_by_label("Terminal").rect();
            let flow = h.get_by_label("Design : 0 tâche").rect();
            for r in place {
                assert!(!r.intersects(terminal), "{width}: {place:?} {terminal:?}");
                assert!(r.max.y <= flow.min.y, "{width}: {place:?} {flow:?}");
            }
            if terminal.min.x > place[2].max.x && (terminal.center().y - place[2].center().y).abs() < 4.0 {
                beside += 1;
                // On one line, the whole place is on it.
                assert!((place[0].center().y - place[2].center().y).abs() < 4.0, "{width}: {place:?}");
            } else {
                under += 1;
                assert!(terminal.min.y >= place[2].max.y, "{width}: {place:?} {terminal:?}");
            }
        }
        assert!(beside > 0 && under > 0 && cut > 0, "{beside} {under} {cut}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The flow's stages: the teams in their order, then the merge; a team counts its open
    /// steps only, none while steps carry no team.
    #[test]
    fn the_flow_goes_through_the_teams_to_the_merge() {
        let mut pr = Project::default();
        pr.add_step("Relire", "moi");
        let teams = super::super::nav_column::default_teams();
        let stages = head::flow_stages(&pr.steps, &teams);
        let names: Vec<&str> = stages.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Design", "Développement", "Tests", "Sécurité", "Fusion"]);
        assert!(stages.iter().all(|s| s.tasks == 0 && s.who.is_empty()));
        assert_eq!(stages[0].color, teams[0].color);
        assert_eq!(stages[4].color, super::super::style::palette::ACCENT);
    }

    /// The flow follows the project's route among the space's teams, and counts there the
    /// open steps of each team and those waiting for the merge.
    #[test]
    fn the_flow_follows_the_projects_route() {
        let teams = crate::teams::defaults();
        let mut pr = Project::default();
        let a = pr.add_step("Relire", "moi");
        let b = pr.add_step("Fusionner", "moi");
        pr.set_step_team(&a, Some("dev"));
        pr.set_step_team(&b, Some("security"));
        crate::teams::toggle_in_route(&mut pr, &teams, "design");
        crate::teams::finish(&mut pr, &b, &teams);
        let flow = head::route_teams(&pr, &teams);
        let stages = head::flow_stages(&pr.steps, &flow);
        let got: Vec<(&str, usize)> = stages.iter().map(|s| (s.name.as_str(), s.tasks)).collect();
        assert_eq!(
            got,
            [("Développement", 1), ("Tests", 0), ("Sécurité", 0), ("Fusion", 1)]
        );
        assert_eq!(stages[0].color, egui::Color32::from_rgb(0x60, 0xA5, 0xFA));
    }

    /// A long path in the new head keeps its end, the folder's own name.
    #[test]
    fn a_long_path_keeps_its_end() {
        assert_eq!(head::path_end("~/Code/Orchestra", 40), "~/Code/Orchestra");
        let cut = head::path_end("/Users/moi/Library/Application Support/orchestra/worktrees/x", 20);
        assert_eq!(cut.chars().count(), 20);
        assert_eq!(cut, "…chestra/worktrees/x");
    }

    /// « Projets › nom » above a project's title: « Projets » goes back to the projects.
    #[test]
    fn the_crumbs_go_back_to_the_projects() {
        // Drawn only once the app's fonts are in.
        let mut h = Harness::builder().with_size([500.0, 100.0]).build_ui_state(
            |ui, (draw, back): &mut (bool, bool)| {
                if *draw {
                    ui.horizontal(|ui| *back |= crumbs(ui, "Orchestra"));
                }
            },
            (false, false),
        );
        setup_fonts(&h.ctx);
        h.state_mut().0 = true;
        h.run();
        let projects = h.get_by_label("Projets").rect();
        assert!(projects.max.x < h.get_by_label("Orchestra").rect().min.x);
        assert!(!h.state().1);
        h.get_by_label("Projets").click();
        h.run();
        assert!(h.state().1);
    }

    /// « … › Skills » on a project's page: asks for the skills of Orchestra while open, lists
    /// them ticked when switched on for this project, and a click switches one on or off here.
    #[test]
    fn the_project_menu_switches_a_skill_on_for_this_project() {
        use super::super::skills_ui::{ProjectSkill, ProjectSkills};
        use egui_kittest::kittest::NodeT;
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            project_panel(ui, cx);
        });
        h.state_mut().pr.folder = "/tmp/projet".into();
        h.run();
        h.get_by_label("Actions du projet").click();
        h.run_steps(2);
        h.get_by_label("Skills").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::ReadSkills(id) if id == "p1")));
        let skill = |name: &str, on: bool, global: bool| ProjectSkill {
            dir: format!("/store/{name}").into(),
            name: name.into(),
            on,
            global,
            danger: false,
        };
        h.state_mut().skills = Some(ProjectSkills::List(vec![
            skill("tdd", false, false),
            skill("revue", true, false),
            skill("partout", false, true),
        ]));
        h.run_steps(2);
        h.get_by_label_contains("Coché : activé pour ce projet");
        let ticked = |h: &Harness<S>, name: &str| {
            h.get_by_label(name).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
        };
        assert!(!ticked(&h, "Skill « tdd »"));
        assert!(ticked(&h, "Skill « revue »"));
        h.get_by_label("Skill « partout » · aussi tous les projets");
        h.get_by_label("Skill « tdd »").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(
            a,
            Action::SwitchSkill(id, dir, true) if id == "p1" && dir.ends_with("tdd")
        )));
        // Without the project's folder on this computer, it says so.
        h.state_mut().skills = Some(ProjectSkills::NoFolder);
        h.get_by_label("Actions du projet").click();
        h.run_steps(2);
        h.get_by_label("Skills").click();
        h.run_steps(2);
        h.get_by_label_contains("n'est pas sur cet ordinateur");
        h.get_by_label("Gérer les skills…").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::ShowSkills)));
    }

    /// The Lessons block lists the latest lessons of the « Leçons » page and opens it; without
    /// any, it says where they come from.
    #[test]
    fn the_lessons_block_shows_the_latest_lessons_and_opens_their_page() {
        use crate::model::LiveKind;
        let draw = |ui: &mut egui::Ui, cx: &mut Cx| {
            assert!(live_card(ui, cx, LiveKind::Lessons));
        };
        let mut h = harness(draw);
        h.run_steps(5);
        h.get_by_label("Leçons");
        h.get_by_label_contains("Pas encore de leçon");
        assert!(h.query_by_label("Ouvrir la page Leçons").is_none());
        let mut h = harness(draw);
        h.state_mut().lessons = (
            Some("lp".into()),
            vec!["Formater les seuls fichiers touchés.".into()],
        );
        h.run_steps(5);
        h.get_by_label("Formater les seuls fichiers touchés.");
        h.get_by_label("Ouvrir la page Leçons").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::Open(id) if id == "lp")));
        // Many: the latest only, and a link to them all.
        let mut h = harness(draw);
        h.state_mut().lessons = (
            Some("lp".into()),
            (1..=10).map(|i| format!("Leçon {i}")).collect(),
        );
        h.run_steps(5);
        assert!(h.query_by_label("Leçon 2").is_none());
        h.get_by_label("Leçon 3");
        h.get_by_label("Leçon 10");
        h.get_by_label("Toutes les leçons (10)");
        // A lesson back in several sessions comes first, said once, with how many.
        h.state_mut().recurring = vec![crate::model::RecurringLesson {
            text: "Leçon 9".into(),
            others: vec!["Leçon 4".into()],
            sessions: 3,
            blocks: vec!["b4".into(), "b9".into()],
        }];
        h.run_steps(5);
        assert_eq!(h.query_all_by_label("Leçon 9").count(), 1);
        h.get_by_label("Revient dans 3 sessions");
        let top = |h: &Harness<S>, l: &str| h.get_by_label(l).rect().min.y;
        assert!(top(&h, "Leçon 9") < top(&h, "Leçon 3"));

        // It is offered as a skill of the project: accepted, taken back, refused.
        h.get_by_label_contains("En faire un skill du projet ?");
        h.get_by_label_contains("Créer le skill").click();
        h.run_steps(3);
        assert_eq!(h.state().pr.lesson_skill(&["b9".into()]), Some(true));
        assert_eq!(h.state().pr.lesson_skills.len(), 2, "on each of its blocks");
        h.get_by_label_contains("Skill accepté");
        assert!(h.query_by_label_contains("En faire un skill").is_none());
        h.get_by_label("Annuler").click();
        h.run_steps(3);
        assert_eq!(h.state().pr.lesson_skill(&["b4".into()]), None);
        h.get_by_label("Non merci").click();
        h.run_steps(3);
        assert_eq!(h.state().pr.lesson_skill(&["b4".into()]), Some(false));
        h.get_by_label("Pas de skill pour cette leçon.");
        h.get_by_label("Proposer de nouveau");
        assert!(h.query_by_label_contains("Créer le skill").is_none());
        // Accepted, the skill is written; taken back, removed; a refusal writes nothing.
        let sent: Vec<(&str, &[String], bool)> = h
            .state()
            .actions
            .iter()
            .filter_map(|a| match a {
                Action::LessonSkill(id, r, on) => Some((id.as_str(), r.blocks.as_slice(), *on)),
                _ => None,
            })
            .collect();
        let blocks = ["b4".to_string(), "b9".to_string()];
        assert_eq!(sent, [("p1", &blocks[..], true), ("p1", &blocks[..], false)]);
    }

    /// The Objectif block is a field where the person writes what they want: what is typed
    /// lands in the project's goal, which the AIs read with its state.
    #[test]
    fn the_goal_block_keeps_what_the_person_writes_in_the_project() {
        use crate::model::LiveKind;
        let mut h = harness(|ui, cx| {
            assert!(live_card(ui, cx, LiveKind::Goal));
        });
        h.run_steps(5);
        h.get_by_label("Objectif");
        h.ctx.memory_mut(|m| m.request_focus(goal_edit_id("p1")));
        h.run();
        type_text(&mut h, "Une appli de dépenses");
        assert_eq!(h.state().pr.goal, "Une appli de dépenses");
        // What is already written shows in the field, and the typing goes on after it.
        type_text(&mut h, " simple");
        assert_eq!(h.state().pr.goal, "Une appli de dépenses simple");
    }

    /// The maestro's plan shows under the goal, each step with its AI, model, difficulty and
    /// cost, and the total; « Ajouter aux étapes » puts them in the project, in order, with
    /// their AI and model, and the plan goes.
    #[test]
    fn the_maestro_plan_lists_each_step_with_its_ai_model_and_cost() {
        use crate::catalog::Tier;
        use crate::maestro::PlanStep;
        use crate::model::LiveKind;
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            assert!(live_card(ui, cx, LiveKind::Goal));
        });
        // Without a goal (nor a folder), the plan can't be asked for yet.
        h.run_steps(3);
        h.get_by_label("Proposer un plan");
        let step = |title: &str, tier, model: &str, cost| PlanStep {
            title: title.into(),
            tier,
            agent: Some(crate::auto::Agent::ClaudeCode),
            model: model.into(),
            model_label: model.into(),
            cost,
            reason: String::new(),
        };
        h.state_mut().ai.plans.insert(
            "p1".into(),
            vec![
                step("Données : créer le modèle", Tier::Mid, "claude-sonnet-5-5", 1_200_000),
                step("Export : ajouter le CSV", Tier::Light, "claude-haiku-5-5", 300_000),
            ],
        );
        h.run_steps(3);
        h.get_by_label("1. Données : créer le modèle");
        h.get_by_label("Claude Code · claude-sonnet-5-5 · intermédiaire · ≈ $1,20");
        h.get_by_label("Claude Code · claude-haiku-5-5 · léger · ≈ $0,30");
        h.get_by_label("Coût estimé : ≈ $1,50");
        h.get_by_label("Ajouter aux étapes (2)").click();
        h.run_steps(3);
        let pr = &h.state().pr;
        let added: Vec<(&str, &str)> = pr
            .steps
            .iter()
            .map(|s| (s.title.as_str(), s.model.as_str()))
            .collect();
        assert_eq!(
            added,
            [
                ("Données : créer le modèle", "claude-sonnet-5-5"),
                ("Export : ajouter le CSV", "claude-haiku-5-5")
            ]
        );
        assert!(pr.steps.iter().all(|s| s.agent == Some(crate::auto::Agent::ClaudeCode)));
        assert!(!h.state().ai.plans.contains_key("p1"));
    }

    /// One click on « Valider et lancer » puts the plan's steps in the project, each with its
    /// AI and model, and starts the sessions (one per AI); while an AI is already at work,
    /// the plan can only be added, and says why.
    #[test]
    fn the_maestro_plan_starts_after_one_approval() {
        use crate::catalog::Tier;
        use crate::maestro::PlanStep;
        use crate::model::LiveKind;
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            assert!(live_card(ui, cx, LiveKind::Goal));
        });
        let plan = vec![
            PlanStep {
                title: "Données : créer le modèle".into(),
                tier: Tier::Mid,
                agent: Some(crate::auto::Agent::ClaudeCode),
                model: "claude-sonnet-5-5".into(),
                model_label: "Sonnet 5.5".into(),
                cost: 1_200_000,
                reason: String::new(),
            },
            PlanStep {
                title: "Export : ajouter le CSV".into(),
                tier: Tier::Light,
                agent: None,
                model: String::new(),
                model_label: String::new(),
                cost: 0,
                reason: String::new(),
            },
        ];
        {
            let s = h.state_mut();
            s.pr.folder = env!("CARGO_MANIFEST_DIR").into();
            s.pr.code = Some(true);
            s.pr.goal = "Une appli de dépenses simple".into();
            s.ai.plans.insert("p1".into(), plan);
        }
        h.run_steps(3);
        h.get_by_label("Ajouter sans lancer (2)");
        // What the sessions leave to the person is said before the click.
        h.get_by_label(
            "Ensuite, à vous : la fusion sur main, l'envoi sur GitHub et la publication d'une version.",
        );
        h.get_by_label("Valider et lancer").click();
        h.run_steps(3);
        let s = h.state();
        let added: Vec<(&str, Option<crate::auto::Agent>, &str)> = s
            .pr
            .steps
            .iter()
            .map(|x| (x.title.as_str(), x.agent, x.model.as_str()))
            .collect();
        assert_eq!(
            added,
            [
                (
                    "Données : créer le modèle",
                    Some(crate::auto::Agent::ClaudeCode),
                    "claude-sonnet-5-5"
                ),
                ("Export : ajouter le CSV", None, "")
            ]
        );
        // Each step keeps how hard the maestro judged it, for the calibration.
        let tiers: Vec<Option<Tier>> = s.pr.steps.iter().map(|x| x.tier).collect();
        assert_eq!(tiers, [Some(Tier::Mid), Some(Tier::Light)]);
        // Started as the maestro's: merging into main, pushing and publishing stay the person's.
        assert_eq!(
            s.actions
                .iter()
                .filter(|a| matches!(a, Action::LaunchPlan(id) if id == "p1"))
                .count(),
            1
        );
        assert!(s.actions.iter().all(|a| !matches!(a, Action::LaunchAll(_))));
        assert!(!s.ai.plans.contains_key("p1"));
    }

    /// While an AI already works on the project, the plan isn't started from its box: its
    /// steps are only added, and the box says why.
    #[test]
    fn the_maestro_plan_is_only_added_while_an_ai_is_at_work() {
        use crate::catalog::Tier;
        use crate::maestro::PlanStep;
        use crate::model::LiveKind;
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.running = true;
            assert!(live_card(ui, cx, LiveKind::Goal));
        });
        {
            let s = h.state_mut();
            s.pr.folder = env!("CARGO_MANIFEST_DIR").into();
            s.pr.code = Some(true);
            s.pr.goal = "Une appli de dépenses simple".into();
            s.ai.plans.insert(
                "p1".into(),
                vec![PlanStep {
                    title: "Export : ajouter le CSV".into(),
                    tier: Tier::Light,
                    agent: None,
                    model: String::new(),
                    model_label: String::new(),
                    cost: 0,
                    reason: String::new(),
                }],
            );
        }
        h.run_steps(3);
        assert!(h.query_by_label("Valider et lancer").is_none());
        h.get_by_label(
            "Une IA travaille déjà sur ce projet : ajoutez les étapes, elle prendra les siennes et les étapes libres.",
        );
        h.get_by_label("Ajouter aux étapes (1)").click();
        h.run_steps(3);
        assert_eq!(h.state().pr.steps.len(), 1);
        assert!(
            h.state()
                .actions
                .iter()
                .all(|a| !matches!(a, Action::LaunchAll(_) | Action::LaunchPlan(_)))
        );
    }

    /// The tasks an AI proposes wait for a click: only the ticked ones join the project, and
    /// « Ignorer » drops them all.
    #[test]
    fn only_the_ticked_proposals_become_tasks() {
        use egui::accesskit::Role;
        let mut h = harness(|ui, cx| {
            suggest::ai_steps(ui, cx.page_id, cx.pr, cx.ai, None, cx.t);
        });
        let list = vec![
            ("Export : ajouter le CSV".to_string(), true),
            ("Données : créer le modèle".to_string(), true),
        ];
        h.state_mut().ai.proposals.insert("p1".into(), list.clone());
        h.run_steps(3);
        h.get_by_label("Proposées par l'IA — cochez celles à garder");
        h.get_by_label("Ajouter (2)");
        h.get_all_by_role(Role::CheckBox).next().unwrap().click();
        h.run_steps(3);
        h.get_by_label("Ajouter (1)").click();
        h.run_steps(3);
        let titles: Vec<&str> = h.state().pr.steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Données : créer le modèle"]);
        assert!(!h.state().ai.proposals.contains_key("p1"));

        h.state_mut().ai.proposals.insert("p1".into(), list);
        h.run_steps(3);
        h.get_by_label("Ignorer").click();
        h.run_steps(3);
        assert_eq!(h.state().pr.steps.len(), 1);
        assert!(!h.state().ai.proposals.contains_key("p1"));
    }

    /// While an AI prepares a proposal, the line says so and « Annuler » answers a click.
    #[test]
    fn a_proposal_in_the_making_can_be_cancelled() {
        let mut h = harness(|ui, cx| {
            if proposal_wait(ui, "L'IA prépare des tâches…", cx.t) {
                cx.pr.goal = "annulé".into();
            }
        });
        h.run_steps(3);
        h.get_by_label("L'IA prépare des tâches…");
        assert_eq!(h.state().pr.goal, "");
        h.get_by_label("Annuler").click();
        h.run_steps(3);
        assert_eq!(h.state().pr.goal, "annulé");
    }

    /// The decisions sit folded under the state of play, even when it is not written yet;
    /// unfolded, they read newest first, with date, member and AI.
    #[test]
    fn the_decisions_unfold_under_the_state_of_play_newest_first() {
        let mut h = harness(|ui, cx| {
            summary_card(ui, cx, 120.0, 0.0);
        });
        assert!(h.query_by_label_contains("Décisions").is_none(), "no decision, no section");
        let day = 86_400_000;
        for (id, text, at) in [("a", "Garder SQLite", 10 * day), ("b", "Abandonner Electron", 20 * day)] {
            h.state_mut().pr.decisions.push(crate::project::Decision {
                id: id.into(),
                text: text.into(),
                author: "Damien".into(),
                ai: "Claude Code · opus".into(),
                at,
            });
        }
        h.run();
        assert!(h.query_by_label("Garder SQLite").is_none(), "folded at first");
        h.get_by_label_contains("Décisions (2)").click();
        h.run();
        let old = h.get_by_label("Garder SQLite").rect();
        let new = h.get_by_label("Abandonner Electron").rect();
        assert!(new.top() < old.top(), "newest first: {new:?} {old:?}");
        let meta = format!("{} · Damien · Claude Code · opus", crate::auto::local_day(20 * day));
        h.get_by_label(&meta);
    }

    /// A state of play written in sections reads in three lines, what is empty left out; a
    /// click shows the whole text, and « Réduire » folds it back.
    #[test]
    fn the_state_of_play_reads_in_three_lines_then_see_more() {
        let mut h = harness(|ui, cx| {
            summary_card(ui, cx, 120.0, 0.0);
        });
        h.state_mut().pr.summary = crate::project::summary_from_parts(
            &["Modèle prêt".into(), "Tests écrits".into()],
            &["Calibrage".into()],
            &[],
            "",
        );
        h.run();
        h.get_by_label("Fait");
        h.get_by_label("Modèle prêt");
        h.get_by_label_contains("+1");
        h.get_by_label("Calibrage");
        assert!(h.query_by_label("Bloquant").is_none(), "nothing blocks");
        assert!(
            h.query_by_label("Tests écrits").is_none(),
            "folded: first item only"
        );
        h.get_by_label("Lire tout l'état des lieux").click();
        h.run();
        h.get_by_label("Tests écrits");
        h.get_by_label_contains("Réduire").click();
        h.run();
        assert!(h.query_by_label("Tests écrits").is_none());
        // Everything in the three lines: nothing to unfold.
        h.state_mut().pr.summary =
            "### Fait\n- A\n\n### En cours\n- B\n\n### Bloquants\n- Aucun.".into();
        h.run();
        h.get_by_label("Aucun.");
        assert!(h.query_by_label("Lire tout l'état des lieux").is_none());
    }

    /// A click on the title folds the state of play to its title line, for this project only;
    /// another one brings back the short text, even if it was read whole before.
    #[test]
    fn the_state_of_play_folds_to_its_title() {
        fn check(mut h: Harness<S>, side: bool) {
            h.state_mut().pr.summary = crate::project::summary_from_parts(
                &["Modèle prêt".into(), "Tests écrits".into()],
                &[],
                &[],
                "",
            );
            h.run_steps(5);
            h.get_by_label("Lire tout l'état des lieux").click();
            h.run_steps(3);
            h.get_by_label("Tests écrits");
            let title = h.get_by_label("État des lieux").rect();
            let click = |h: &mut Harness<S>| {
                h.hover_at(title.center());
                h.run_steps(2);
                for pressed in [true, false] {
                    h.event(egui::Event::PointerButton {
                        pos: title.center(),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                h.run_steps(3);
            };
            click(&mut h);
            assert!(h.query_by_label("Modèle prêt").is_none());
            assert_eq!(h.get_by_label("État des lieux").rect(), title);
            h.get_by_label("Déplier l'état des lieux");
            assert_eq!(h.query_by_label("Actions de l'état des lieux").is_some(), side);
            assert!(folded::is_folded(&h.ctx, "p1") && !folded::is_folded(&h.ctx, "p2"));
            click(&mut h);
            h.get_by_label("Modèle prêt");
            assert!(h.query_by_label("Tests écrits").is_none(), "the short text");
            h.get_by_label("Replier l'état des lieux");
        }
        // One column, then the panel of a wide page.
        check(
            harness(|ui, cx| {
                cx.tabs = false;
                live_card(ui, cx, crate::model::LiveKind::Summary);
            }),
            false,
        );
        check(
            harness(|ui, cx| {
                cx.tabs = false;
                cx.side = true;
                let side =
                    egui::Rect::from_min_max(egui::pos2(380.0, 0.0), egui::pos2(690.0, 700.0));
                panel::side_panel(ui, side, cx, &[crate::model::LiveKind::Summary]);
            }),
            true,
        );
    }

    /// With no AI plugged in, the head's button leads to the settings that plug one in,
    /// instead of a greyed-out one and a sentence.
    #[test]
    fn without_an_ai_the_head_offers_to_plug_one_in() {
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.can_launch = false;
            project_panel(ui, cx);
        });
        h.state_mut().pr.add_step("Relire", "moi");
        h.run_steps(3);
        assert!(h.query_by_label("Lancer une IA").is_none());
        assert!(h.query_by_label(super::LaunchBlock::NoAi.why()).is_none());
        h.get_by_label("Brancher une IA").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::ShowAiSettings)));
    }

    /// The panel beside the page holds the state of play, then the sessions; the « … » of its
    /// sections comments or removes their block.
    #[test]
    fn the_side_panel_holds_the_state_of_play_and_the_sessions() {
        use crate::model::LiveKind;
        use panel::SideAsk;
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.side = true;
            let side = egui::Rect::from_min_max(egui::pos2(380.0, 0.0), egui::pos2(690.0, 700.0));
            ui.scope(|ui| {
                ui.set_max_width(300.0);
                project_panel(ui, cx);
            });
            let (end, drawn) =
                panel::side_panel(ui, side, cx, &[LiveKind::Summary, LiveKind::Activity]);
            assert_eq!(drawn.len(), 2);
            assert!(drawn[0].1.bottom() <= drawn[1].1.top() && drawn[1].1.bottom() < end);
        });
        h.state_mut().pr.summary = "### Fait\n- Modèle prêt".into();
        h.run_steps(5);
        // Once on the page, in the panel.
        let sessions = h.get_by_label("Sessions").rect();
        let done = h.get_by_label("Modèle prêt").rect();
        assert!(done.left() > 380.0 && sessions.left() > 380.0);
        assert!(done.bottom() < sessions.top(), "{done:?} {sessions:?}");
        h.get_by_label("Actions des sessions").click();
        h.run_steps(2);
        h.get_by_label("Retirer de la page").click();
        h.run_steps(2);
        assert_eq!(h.state().side_ask, Some((LiveKind::Activity, SideAsk::Remove)));
        h.get_by_label("Actions de l'état des lieux").click();
        h.run_steps(2);
        h.get_by_label("Commenter").click();
        h.run_steps(2);
        assert_eq!(h.state().side_ask, Some((LiveKind::Summary, SideAsk::Comment)));
    }

    /// A task too long for its line: hovering shows all of it, a click opens its details,
    /// where the whole title is there to read and edit.
    #[test]
    fn a_cut_step_is_read_whole_on_hover_or_click() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        let long = "afficher le texte complet d'une étape bien trop longue pour tenir sur la \
                    seule ligne que la carte lui laisse, jusqu'au tout dernier mot";
        h.state_mut().pr.add_step(long, "moi");
        h.state_mut().pr.add_step("courte", "moi");
        h.run();
        // The folded row and, once hovered, its tooltip both carry the text.
        let shown = |h: &Harness<S>| h.query_all_by_label(long).count();
        let folded = h.get_by_label(long).rect();
        h.get_by_label(long).hover();
        h.run();
        assert_eq!(shown(&h), 2, "the tooltip shows the whole step");
        // A line that fits has nothing more to say.
        h.get_by_label("courte").hover();
        h.run();
        h.get_by_label("courte");
        h.get_by_label(long).click();
        h.run();
        h.event(egui::Event::PointerGone);
        h.run();
        // Narrow: the details open under the row, the title whole in its field.
        let field = h.get_by_value(long).rect();
        assert!(field.top() > folded.bottom(), "{folded:?} {field:?}");
        assert!(field.height() > folded.height() * 1.5, "{folded:?} {field:?}");
        assert!(field.right() <= 700.0, "{field:?}");
        // Closed again by its cross.
        h.get_by_label("Fermer le détail").click();
        h.run();
        assert!(h.query_by_value(long).is_none());
    }

    /// The details of a task edit its title and its description, and set its priority and
    /// its day; the row then says them.
    #[test]
    fn a_task_s_details_are_edited_in_its_panel() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        h.state_mut().pr.add_step("Relire", "moi");
        h.run();
        h.get_by_label("Relire").click();
        h.run();
        // The description: typed, kept once the field is left.
        let step = h.state().pr.steps[0].id.clone();
        h.ctx.memory_mut(|m| m.request_focus(tasks::description_id(&step)));
        h.run();
        type_text(&mut h, "Dans src/app.rs");
        // Left: kept.
        h.ctx.memory_mut(|m| m.surrender_focus(tasks::description_id(&step)));
        h.run();
        assert_eq!(h.state().pr.steps[0].description, "Dans src/app.rs");
        // The day: a bad one isn't kept; « Aujourd'hui » is.
        h.get_by_label("Aujourd'hui").click();
        h.run();
        let today = crate::auto::local_day(crate::model::now_ms());
        assert_eq!(h.state().pr.steps[0].due, today);
        h.get_by_label("Retirer").click();
        h.run();
        assert!(h.state().pr.steps[0].due.is_empty());
        // The state, from the panel.
        h.get_by_label("En cours").click();
        h.run();
        assert_eq!(h.state().pr.steps[0].status, StepStatus::Doing);
    }

    /// The filters show some tasks only; ticked, several change at once.
    #[test]
    fn tasks_are_filtered_and_changed_several_at_once() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        let pr = &mut h.state_mut().pr;
        let a = pr.add_step("Écrire", "moi");
        let b = pr.add_step("Tester", "moi");
        let c = pr.add_step("Publier", "moi");
        pr.set_step_status(&c, StepStatus::Done);
        h.run();
        // Open ones by default.
        h.get_by_label("Écrire");
        assert!(h.query_by_label("Publier").is_none());
        // One « Filtrer » button: the filters are in its menu, not on the card.
        assert!(h.query_by_label("Terminées 1").is_none());
        assert!(h.query_by_label("Effacer").is_none());
        h.get_by_label("Filtrer").click();
        h.run();
        h.get_by_label("Terminées 1").click();
        h.run();
        // Chosen, the menu closes and the button names the filter.
        assert!(h.query_by_label("Toutes 3").is_none());
        use egui_kittest::kittest::NodeT;
        assert_eq!(
            h.get_by_label("Filtrer").accesskit_node().value().as_deref(),
            Some("Terminées")
        );
        h.get_by_label("Publier");
        assert!(h.query_by_label("Écrire").is_none());
        h.get_by_label("Filtrer").click();
        h.run();
        h.get_by_label("Toutes 3").click();
        h.run();
        // The search, at the top of the same menu, takes the keys as it opens.
        h.get_by_label("Filtrer").click();
        h.run();
        assert!(h.ctx.memory(|m| m.has_focus(tasks::search_id("p1"))));
        type_text(&mut h, "test");
        h.run();
        assert!(h.query_by_label("Écrire").is_none());
        h.get_by_label("Tester");
        // « Effacer » comes back to the open tasks, without search.
        h.get_by_label("Effacer").click();
        h.run();
        assert!(h.get_by_label("Filtrer").accesskit_node().value().is_none());
        assert!(h.query_by_label("Publier").is_none());
        // Two ticked: a high priority for both.
        let id = |h: &Harness<S>, s: &str| h.state().pr.steps.iter().position(|x| x.id == s).unwrap();
        let (ia, ib) = (id(&h, &a), id(&h, &b));
        // Ticked by hovering their row: the boxes show up there.
        tasks::tick(&h.ctx, "p1", &[a.clone(), b.clone()]);
        h.run();
        h.get_by_label("2 tâches cochées");
        h.get_by_label("Priorité ▾").click();
        h.run();
        h.get_by_label("Haute").click();
        h.run();
        let pr = &h.state().pr;
        assert_eq!(pr.steps[ia].priority, crate::project::StepPriority::High);
        assert_eq!(pr.steps[ib].priority, crate::project::StepPriority::High);
        assert_eq!(pr.steps[id(&h, &c)].priority, crate::project::StepPriority::Normal);
    }

    /// A greyed « Lancer une IA » says why on the page; with no step to take, a link
    /// opens the field to add one.
    #[test]
    fn a_greyed_launch_button_says_why_on_the_page() {
        use super::{LaunchBlock, launch_block};
        let mut pr = Project::default();
        assert_eq!(launch_block(false, false, &pr), Some(LaunchBlock::NoAi));
        assert_eq!(launch_block(true, false, &pr), Some(LaunchBlock::NoFolder));
        assert_eq!(launch_block(true, true, &pr), Some(LaunchBlock::NoStep));
        pr.add_step("Relire", "moi");
        assert_eq!(launch_block(true, true, &pr), None);
        let id = pr.steps[0].id.clone();
        pr.set_step_status(&id, crate::project::StepStatus::Done);
        assert_eq!(launch_block(true, true, &pr), Some(LaunchBlock::AllDone));

        // The line and the card it leads to (the whole panel needs the system's emoji).
        let mut h = harness(|ui, cx| {
            if let Some(why) = launch_block(true, true, cx.pr)
                && super::launch_block_line(ui, why, cx.t)
            {
                super::open_new_step(ui.ctx(), cx.page_id);
            }
            steps_card(ui, cx, 0.0);
        });
        h.run();
        h.get_by_label(LaunchBlock::NoStep.why());
        h.get_by_label("+ Ajouter une tâche").click();
        h.run();
        type_text(&mut h, "Relire");
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().pr.steps.len(), 1);
        // A step to take: the button is ready, the reason is gone.
        assert!(h.query_by_label(LaunchBlock::NoStep.why()).is_none());
    }

    /// A step says who is responsible for it on its row; unfolded, a menu gives it to one
    /// of the project's people (not its AIs) or takes it back.
    #[test]
    fn a_step_shows_its_responsible_person_and_lets_one_be_picked() {
        let mut h = harness(|ui, cx| {
            cx.team.me = "b".into();
            steps_card(ui, cx, 0.0);
        });
        let member = |id: &str, name: &str, ai: &str| crate::project::ProjectMember {
            id: id.into(),
            name: name.into(),
            role: Default::default(),
            ai: ai.into(),
        };
        h.state_mut().pr.members = vec![
            member("a", "Ana", ""),
            member("b", "Bob", ""),
            member("ia:Maison", "Maison", "codex"),
        ];
        h.state_mut().pr.add_step("Relire", "moi");
        h.run();
        assert!(
            h.query_by_label("Responsable").is_none(),
            "not before unfolding"
        );
        h.get_by_label("Relire").click();
        h.run();
        h.get_by_label("Responsable");
        h.get_by_value("Personne").click();
        h.run();
        h.get_by_label("Ana");
        assert!(h.query_by_label("Maison").is_none(), "AIs aren't offered");
        h.get_by_label("Bob (vous)").click();
        h.run();
        assert_eq!(h.state().pr.steps[0].assignee, "b");
        h.get_by_label("Responsable : Bob (vous)");
        // Folded again, the row still says it.
        h.get_by_label("Relire").click();
        h.run();
        h.get_by_label("Responsable : Bob (vous)");
        // Gone from the space: said as unknown, and can still be taken off.
        h.state_mut().pr.members.retain(|m| m.id != "b");
        h.run();
        h.get_by_label("Responsable : Membre inconnu");
        h.get_by_label("Relire").click();
        h.run();
        h.get_by_value("Membre inconnu").click();
        h.run();
        h.get_by_label("Personne").click();
        h.run();
        assert!(h.state().pr.steps[0].assignee.is_empty());
        assert!(h.query_by_label("Responsable : Membre inconnu").is_none());
    }

    /// « Lancer » is on the open steps entrusted to an AI only, and asks for a session on
    /// that step.
    #[test]
    fn a_step_entrusted_to_an_ai_can_be_started_from_its_row() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        let pr = &mut h.state_mut().pr;
        pr.folder = "/tmp/projet".into();
        pr.add_step("Relire", "moi");
        let id = pr.add_step("Tester", "moi");
        h.run();
        assert!(h.query_by_label("Lancer").is_none(), "no AI, no button");
        h.state_mut()
            .pr
            .set_step_agent(&id, Some(crate::auto::Agent::Codex));
        h.run();
        h.get_by_label("Lancer").click();
        h.run();
        assert!(
            h.state()
                .actions
                .iter()
                .any(|a| matches!(a, Action::LaunchStep(p, s) if p == "p1" && *s == id))
        );
        h.state_mut()
            .pr
            .set_step_status(&id, crate::project::StepStatus::Done);
        h.run();
        assert!(h.query_by_label("Lancer").is_none(), "finished");
    }

    /// A task's row ends with its AI's pill, then the avatar of the person responsible at
    /// the far right (before « Lancer »); its other tags are quiet text in between.
    #[test]
    fn a_task_row_ends_with_its_ai_then_its_person() {
        let mut h = harness(|ui, cx| {
            // The person's own task: its AI shows.
            cx.team.me = "b".into();
            steps_card(ui, cx, 0.0);
        });
        let pr = &mut h.state_mut().pr;
        pr.folder = "/tmp/projet".into();
        let id = pr.add_step("Relire", "moi");
        pr.set_step_agent(&id, Some(crate::auto::Agent::Codex));
        pr.steps[0].assignee = "b".into();
        pr.steps[0].priority = crate::project::StepPriority::High;
        h.run();
        let ai = h.get_by_label("Confiée à Codex").rect();
        let face = h.get_by_label_contains("Responsable :").rect();
        let high = h.get_by_label("Priorité haute").rect();
        let title = h.get_by_label("Relire").rect();
        assert!(title.right() <= high.left(), "the title first");
        assert!(high.right() <= ai.left(), "then the quiet tags");
        assert!(ai.right() <= face.left(), "the avatar last");
        assert!(face.right() <= h.get_by_label("Lancer avec mon IA").rect().left());
    }

    /// A step the person is responsible for offers « Lancer avec mon IA », with or without
    /// an AI on it; someone else's doesn't, nor does any step while the person is unknown.
    #[test]
    fn a_step_of_mine_can_be_started_with_my_ai() {
        let mut h = harness(|ui, cx| {
            cx.team.me = "b".into();
            steps_card(ui, cx, 0.0);
        });
        let pr = &mut h.state_mut().pr;
        pr.folder = "/tmp/projet".into();
        let id = pr.add_step("Tester", "moi");
        pr.steps[0].assignee = "a".into();
        h.run();
        assert!(
            h.query_by_label("Lancer avec mon IA").is_none(),
            "someone else's"
        );
        h.state_mut().pr.steps[0].assignee = "b".into();
        h.run();
        assert!(h.query_by_label("Lancer").is_none(), "one button only");
        h.get_by_label("Lancer avec mon IA").click();
        h.run();
        assert!(
            h.state()
                .actions
                .iter()
                .any(|a| matches!(a, Action::LaunchStep(p, s) if p == "p1" && *s == id))
        );
        // An AI chosen on it: still the same button.
        h.state_mut()
            .pr
            .set_step_agent(&id, Some(crate::auto::Agent::Codex));
        h.run();
        h.get_by_label("Lancer avec mon IA");
        h.state_mut()
            .pr
            .set_step_status(&id, crate::project::StepStatus::Done);
        h.run();
        assert!(h.query_by_label("Lancer avec mon IA").is_none(), "finished");
    }

    /// The AI of a step someone else is responsible for is their choice: no menu, chip or
    /// « Lancer » here, and taking the step on gives them back.
    #[test]
    fn the_ai_of_a_step_is_left_to_its_responsible_person() {
        let mut h = harness(|ui, cx| {
            cx.team.me = "b".into();
            steps_card(ui, cx, 0.0);
        });
        let pr = &mut h.state_mut().pr;
        pr.folder = "/tmp/projet".into();
        pr.members = vec![crate::project::ProjectMember {
            id: "a".into(),
            name: "Ana".into(),
            role: Default::default(),
            ai: String::new(),
        }];
        let id = pr.add_step("Tester", "moi");
        pr.set_step_agent(&id, Some(crate::auto::Agent::Codex));
        pr.steps[0].assignee = "a".into();
        h.run();
        assert!(h.query_by_label("Lancer").is_none());
        assert!(h.query_by_label("Codex").is_none(), "no chip");
        h.get_by_label("Tester").click();
        h.run();
        h.get_by_label("IA au choix de Ana, responsable de la tâche");
        assert!(h.query_by_label("Confiée à").is_none());
        h.state_mut().pr.steps[0].assignee = "b".into();
        h.run();
        h.get_by_label("Confiée à");
        h.get_by_label("Lancer avec mon IA");
    }

    /// A session at work on a step shows live under its row, folded or not: where it
    /// stands, its terminal one click away, and no second « Lancer » meanwhile.
    #[test]
    fn a_step_shows_the_session_at_work_on_it() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        let pr = &mut h.state_mut().pr;
        pr.folder = "/tmp/projet".into();
        let id = pr.add_step("Tester", "moi");
        pr.set_step_agent(&id, Some(crate::auto::Agent::Codex));
        h.run();
        h.get_by_label("Lancer");
        assert!(
            h.query_by_label("Regarder").is_none(),
            "no session, no line"
        );
        h.state_mut().sessions = vec![StepSession {
            run: "r1".into(),
            step: id.clone(),
            ai: "Codex".into(),
            state: "tour 2".into(),
            detail: "Lance les tests".into(),
            waiting: false,
        }];
        // The dot breathes: the card never settles, so a few frames rather than `run`.
        h.run_steps(3);
        h.get_by_label("Codex · tour 2 · Lance les tests");
        assert!(h.query_by_label("Lancer").is_none(), "already at work");
        h.get_by_label("Regarder").click();
        h.run_steps(3);
        assert!(
            h.state()
                .actions
                .iter()
                .any(|a| matches!(a, Action::WatchRun(r) if r == "r1"))
        );
        // Paused: the AI and the reason.
        let live = &mut h.state_mut().sessions[0];
        live.waiting = true;
        live.state = "en pause".into();
        live.detail = "En pause : Claude Code demande une autorisation.".into();
        h.run_steps(3);
        h.get_by_label("Codex · En pause : Claude Code demande une autorisation.");
        // On another step, nothing here.
        h.state_mut().sessions[0].step = "ailleurs".into();
        h.run_steps(3);
        assert!(h.query_by_label("Regarder").is_none());
        h.get_by_label("Lancer");
    }

    /// The « Nouveau projet » form offers every template, or none, and the project it
    /// creates is the one of the choice.
    #[test]
    fn the_new_project_form_offers_the_templates() {
        let mut h = Harness::builder().with_size([700.0, 200.0]).build_ui_state(
            |ui, form: &mut NewProject| {
                // The emojis come from the system's fonts, which the tests don't load.
                ui.ctx()
                    .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                let _ = template_picker(ui, &mut form.template, &tone(true));
            },
            NewProject::default(),
        );
        h.run();
        assert_eq!(h.state().template, None);
        for template in Template::ALL {
            h.get_by_label(&format!("{} {}", template.icon(), template.label()))
                .click();
            h.run();
            assert_eq!(h.state().template, Some(template));
            // What the choice gives is said under it.
            h.get_by_label_contains(template.description());
            let last = template.live_blocks().last().unwrap().label();
            h.get_by_label_contains(&format!("{last}. Pages"));
            // Its pack of skills, if it has one.
            let pack = crate::skills::packs::Pack::for_template(template);
            let link = h.query_by_label(crate::tr!("Voir le pack", "See the pack"));
            assert_eq!(link.is_some(), pack.is_some(), "{template:?}");
            if let Some(pack) = pack {
                h.get_by_label_contains(&format!("{} ({} skills)", pack.label(), pack.skills.len()));
            }
        }
        let mut ws = Workspace::default();
        let event = h.state().create_in(&mut ws);
        let pages = ws
            .pages
            .iter()
            .filter(|p| p.parent.as_ref() == Some(&event));
        assert_eq!(pages.count(), Template::Event.pages().len());

        h.get_by_label(crate::tr!("Aucun", "None")).click();
        h.run();
        assert_eq!(h.state().template, None);
        let bare = h.state().create_in(&mut ws);
        assert!(ws.pages.iter().all(|p| p.parent.as_ref() != Some(&bare)));
        assert_eq!(ws.page(&bare).unwrap().project.as_ref().unwrap().code, None);
    }

    /// The project's settings turn modules off and on, several in a row from the « … » menu,
    /// and give them back to their defaults.
    #[test]
    fn the_project_settings_turn_modules_on_and_off() {
        let mut pr = Project::new("");
        pr.code = Some(true);
        let mut h = Harness::builder().with_size([700.0, 700.0]).build_ui_state(
            |ui, pr: &mut Project| {
                let open = ui.button("…");
                egui::Popup::menu(&open).show(|ui| {
                    super::project_menu(ui, pr, &mut None, &mut false);
                });
            },
            pr,
        );
        h.get_by_label("…").click();
        h.run();
        h.get_by_label_contains("Modules").click();
        h.run();
        assert!(h.query_by_label("Revenir à l'automatique").is_none());
        h.get_by_label("Terminal").click();
        h.run();
        assert!(!h.state().has_module(Module::Terminal));
        // The menu stayed open: another box, without opening it again.
        h.get_by_label("Git").click();
        h.run();
        assert!(!h.state().has_module(Module::Git));
        // Versions can't be ticked without Git, and its own choice is left alone.
        h.get_by_label("Versions").click();
        h.run();
        assert!(h.state().has_module(Module::Versions));
        h.get_by_label("Revenir à l'automatique").click();
        h.run();
        // A code project's defaults: every module but Craft.
        let defaults: Vec<Module> = Module::ALL
            .into_iter()
            .filter(|m| *m != Module::Craft)
            .collect();
        assert_eq!(h.state().modules(), defaults);
        assert!(h.state().module_choices.is_empty());
    }

    /// With the autonomous module off, a step entrusted to an AI has no « Lancer ».
    #[test]
    fn a_project_without_the_autonomous_module_offers_no_step_launch() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        let pr = &mut h.state_mut().pr;
        pr.folder = "/tmp/projet".into();
        let id = pr.add_step("Tester", "moi");
        pr.set_step_agent(&id, Some(crate::auto::Agent::Codex));
        pr.set_module(crate::project::Module::Autonomous, Some(false));
        h.run();
        h.get_by_label("Tester");
        assert!(h.query_by_label("Lancer").is_none());
        h.state_mut()
            .pr
            .set_module(crate::project::Module::Autonomous, None);
        h.run();
        h.get_by_label("Lancer");
    }

    /// Without a team there is nobody to name: no « Responsable » menu.
    #[test]
    fn a_project_without_members_offers_no_responsible_person() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        h.state_mut().pr.add_step("Relire", "moi");
        h.run();
        h.get_by_label("Relire").click();
        h.run();
        h.get_by_label("Confiée à");
        assert!(h.query_by_label("Responsable").is_none());
        // No teams given (the old interface): no team to choose.
        assert!(h.query_by_label("Équipe").is_none());
    }

    #[test]
    fn a_task_is_put_in_a_team_of_the_space() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        h.state_mut().teams = crate::teams::defaults();
        let dev = h.state().teams.iter().find(|t| t.id == "dev").unwrap().name.clone();
        h.state_mut().pr.add_step("Relire", "moi");
        h.run();
        h.get_by_label("Relire").click();
        h.run();
        h.get_by_label("Équipe");
        h.get_by_label("L'équipe de l'espace qui s'occupe de cette tâche.").click();
        h.run();
        h.get_by_label(&dev).click();
        h.run();
        assert_eq!(h.state().pr.steps[0].team_id.as_deref(), Some("dev"));
    }

    #[test]
    fn security_sends_a_task_back_with_a_reason() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        h.state_mut().teams = crate::teams::defaults();
        let id = h.state_mut().pr.add_step("Relire", "moi");
        h.state_mut().pr.set_step_team(&id, Some("tests"));
        h.run();
        h.get_by_label("Relire").click();
        h.run();
        // At the Tests' stage: no veto.
        assert!(h.query_by_label("Renvoyer à Développement…").is_none());
        h.state_mut().pr.set_step_team(&id, Some("security"));
        h.run();
        h.get_by_label("Renvoyer à Développement…").click();
        h.run();
        h.ctx.memory_mut(|m| m.request_focus(tasks::veto_why_id(&id).with("field")));
        h.run();
        type_text(&mut h, "Le jeton est écrit dans les journaux");
        for _ in 0..24 {
            h.step();
        }
        h.get_by_label("Renvoyer à Développement").click();
        h.run();
        let s = h.state().pr.steps[0].clone();
        assert_eq!((s.team_id.as_deref(), s.status), (Some("dev"), StepStatus::Todo));
        assert_eq!(s.sent_back.unwrap().reason, "Le jeton est écrit dans les journaux");
        // Shown red, with why; no veto at the developers' stage.
        h.get_by_label("Renvoyée par la Sécurité : Le jeton est écrit dans les journaux");
        assert!(h.query_by_label("Renvoyer à Développement…").is_none());
    }

    #[derive(Default)]
    struct S {
        pr: Project,
        new_step: String,
        vers: super::super::versions::Versions,
        ai: super::super::ai_fill::AiJobs,
        actions: Vec<Action>,
        sessions: Vec<StepSession>,
        run_sessions: Vec<LiveSession>,
        runs: Vec<StepRun>,
        answered: Option<(String, String)>,
        questions: Vec<crate::model::InboxMsg>,
        reports: Option<(String, Vec<(String, String, String)>)>,
        chat: Vec<crate::model::ChatMsg>,
        lessons: (Option<String>, Vec<String>),
        recurring: Vec<crate::model::RecurringLesson>,
        skills: Option<super::super::skills_ui::ProjectSkills>,
        side_ask: Option<(crate::model::LiveKind, panel::SideAsk)>,
        /// The new interface's head (`new_project_head`).
        new_ui: bool,
        /// The space's teams, offered for a task.
        teams: Vec<crate::model::Team>,
        /// Drawn only once the app's fonts are in (the card's labels need them).
        draw: bool,
    }

    fn type_text(h: &mut Harness<S>, s: &str) {
        h.event(egui::Event::Text(s.into()));
        h.run();
    }

    /// One card of project « p1 » drawn by `draw`, with the app's fonts.
    fn harness(draw: fn(&mut egui::Ui, &mut Cx)) -> Harness<'static, S> {
        let t = tone(false);
        let mut h = Harness::builder().with_size([700.0, 700.0]).build_ui_state(
            move |ui, s: &mut S| {
                if !s.draw {
                    return;
                }
                let mut cx = Cx {
                    page_id: "p1",
                    title: "Projet".into(),
                    pr: &mut s.pr,
                    new_step: &mut s.new_step,
                    t: &t,
                    live: &[],
                    pages: &[],
                    actions: &mut s.actions,
                    msg: None,
                    reviewing: false,
                    running: false,
                    step_sessions: s.sessions.clone(),
                    run_sessions: s.run_sessions.clone(),
                    step_runs: s.runs.clone(),
                    can_launch: true,
                    peers: vec![],
                    vers: &mut s.vers,
                    small_tasks: None,
                    launchers: vec![],
                    ai: &mut s.ai,
                    questions: &s.questions,
                    answered: &mut s.answered,
                    team: Default::default(),
                    teams: s.teams.clone(),
                    in_page: vec![],
                    // The tabs, as on a page in « Lecture seule »: most tests below look
                    // for a card in its tab.
                    tabs: true,
                    side: false,
                    side_ask: None,
                    reports: s.reports.clone(),
                    chat: s.chat.clone(),
                    lessons: s.lessons.clone(),
                    recurring: s.recurring.clone(),
                    skills: s.skills.clone(),
                    new_ui: s.new_ui,
                    menu_button: None,
                };
                // The gutter a page keeps left of its blocks, where the tasks' handles are.
                egui::Frame::new()
                    .inner_margin(egui::Margin { left: BLOCK_GUTTER as i8, ..Default::default() })
                    .show(ui, |ui| draw(ui, &mut cx));
                s.side_ask = cx.side_ask.or(s.side_ask);
            },
            S::default(),
        );
        setup_fonts(&h.ctx);
        // The tasks as a list, which most tests below are about; `as_kanban` for the board.
        folded::set(&h.ctx, folded::Kept::TaskList, "p1", true);
        h.run();
        h.state_mut().draw = true;
        h
    }

    /// The new interface's page, open on `tab`.
    fn new_tab_harness(tab: ProjectTab) -> Harness<'static, S> {
        let mut h = harness(|ui, cx| {
            project_panel(ui, cx);
        });
        h.state_mut().new_ui = true;
        h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("project-tab", "p1")), tab));
        h
    }

    /// « Pages » in the new interface: a grid of cards, the last one adding a page.
    #[test]
    fn the_new_pages_tab_adds_a_page_from_its_grid() {
        let mut h = new_tab_harness(ProjectTab::Pages);
        h.run_steps(3);
        h.get_by_label("Le README et le dossier docs/ du projet apparaîtront ici en pages.");
        h.get_all_by_label("+ Nouvelle page").next().unwrap().click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::NewPage(Some(p)) if p == "p1")));
    }

    /// « Regard extérieur » in the new interface: a card per section of the review, the
    /// suggestions as « À faire en premier », whose points « Transformer en étapes » adds as
    /// steps, never twice.
    #[test]
    fn the_new_review_tab_turns_its_suggestions_into_steps() {
        let mut h = new_tab_harness(ProjectTab::Review);
        let s = h.state_mut();
        s.pr.review = Some(crate::project::Review {
            text: "### Avis\n- Solide\n\n### Projets similaires\n- rien de notable\n\n### Suggestions\n- Export : ajouter le CSV\n- **Tests** : couvrir l'import\n".into(),
            by: "Claude Code".into(),
            at: crate::model::now_ms(),
        });
        s.pr.add_step("Export : ajouter le CSV", "moi");
        h.run_steps(4);
        h.get_by_label("Avis");
        h.get_by_label("Projets similaires");
        h.get_by_label("À faire en premier");
        h.get_by_label("Redemander un avis");
        h.get_by_label("Transformer en étapes").click();
        h.run_steps(3);
        let titles: Vec<&str> = h.state().pr.steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Export : ajouter le CSV", "Tests : couvrir l'import"]);
        // Every point is a step now: no button.
        assert!(h.query_by_label("Transformer en étapes").is_none());
    }

    /// A review in the three sections asked for now: one card each, « À faire en premier »
    /// alone with the button, whose points become steps.
    #[test]
    fn the_new_review_tab_shows_the_three_blocks() {
        let mut h = new_tab_harness(ProjectTab::Review);
        h.state_mut().pr.review = Some(crate::project::Review {
            text: "### Points forts\n- Solide, plus simple que Notion\n### Points faibles\n- Pas d'export\n### À faire en premier\n- Export : ajouter le CSV\n".into(),
            by: "Claude Code".into(),
            at: crate::model::now_ms(),
        });
        h.run_steps(4);
        h.get_by_label("Points forts");
        h.get_by_label("Points faibles");
        h.get_by_label("À faire en premier");
        h.get_by_label("Transformer en étapes").click();
        h.run_steps(3);
        let titles: Vec<&str> = h.state().pr.steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Export : ajouter le CSV"]);
    }

    /// « Membres » in the new interface: the people with their role, the AIs with their
    /// agent, in two cards.
    #[test]
    fn the_new_members_tab_lists_people_and_ais() {
        let mut h = new_tab_harness(ProjectTab::Members);
        h.state_mut().pr.members = vec![
            crate::project::ProjectMember {
                id: "a".into(),
                name: "Ana".into(),
                role: crate::team::Role::Admin,
                ai: String::new(),
            },
            crate::project::ProjectMember {
                id: "ia:Maison".into(),
                name: "Maison".into(),
                role: crate::team::Role::Member,
                ai: "codex".into(),
            },
        ];
        h.run_steps(4);
        let people = h.get_by_label("Humains").rect();
        let ais = h.get_by_label("IA de l'espace").rect();
        assert!(people.max.x < ais.min.x, "{people:?} {ais:?}");
        h.get_by_label("manager");
        h.get_by_label("Codex");
        assert!(h.query_by_label("Gérer les membres…").is_none());
    }

    fn as_kanban(h: &Harness<S>) {
        folded::set(&h.ctx, folded::Kept::TaskList, "p1", false);
    }

    /// Moves the pointer from `a` to `b`, the button held.
    fn drag_card(h: &mut Harness<S>, a: egui::Pos2, b: egui::Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for event in [
            egui::Event::PointerMoved(a),
            button(a, true),
            egui::Event::PointerMoved(a.lerp(b, 0.5)),
            egui::Event::PointerMoved(b),
            button(b, false),
        ] {
            h.event(event);
            h.step();
        }
        h.run();
    }

    /// The kanban: a column per state, side by side; a card dragged to another column takes
    /// its state, in the place it is dropped.
    #[test]
    fn a_card_dragged_to_another_column_changes_state() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        as_kanban(&h);
        let pr = &mut h.state_mut().pr;
        let a = pr.add_step("Interface : écrire", "moi");
        let b = pr.add_step("Tester", "moi");
        pr.set_step_status(&b, StepStatus::Doing);
        h.run();
        let (from, to) = (h.get_by_label("écrire").rect(), h.get_by_label("Tester").rect());
        assert!(to.left() > from.right(), "{from:?} {to:?}");
        drag_card(&mut h, from.center(), to.center_top() + egui::vec2(0.0, 4.0));
        let pr = &h.state().pr;
        let order: Vec<_> = pr.steps.iter().map(|s| (s.id.clone(), s.status)).collect();
        assert_eq!(order, [(a, StepStatus::Doing), (b, StepStatus::Doing)]);
        let (a, b) = (h.get_by_label("écrire").rect(), h.get_by_label("Tester").rect());
        assert!((a.left() - b.left()).abs() < 1.0 && a.bottom() < b.top(), "{a:?} {b:?}");
    }

    /// Without dragging: the card's menu moves it, a click opens its details, Escape closes.
    #[test]
    fn a_card_is_moved_and_opened_without_dragging() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        as_kanban(&h);
        h.state_mut().pr.add_step("Interface : écrire", "moi");
        h.run();
        h.get_by_label("Actions : écrire").click();
        h.run();
        h.get_by_label("Passer à « Terminé »").click();
        h.run();
        assert_eq!(h.state().pr.steps[0].status, StepStatus::Done);
        h.get_by_label("écrire").click();
        h.run();
        h.get_by_label("Supprimer la tâche");
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(h.query_by_label("Supprimer la tâche").is_none());
    }

    /// Each open column adds its own tasks; « Liste » and « Kanban » change the view.
    #[test]
    fn a_task_is_added_in_the_column_asked() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        as_kanban(&h);
        h.run();
        h.get_by_label("Nouvelle tâche · En cours").click();
        h.run();
        type_text(&mut h, "Relire");
        h.key_press(egui::Key::Enter);
        h.run();
        let s = &h.state().pr.steps[0];
        assert_eq!((s.title.as_str(), s.status), ("Relire", StepStatus::Doing));
        h.get_by_label("Liste").click();
        h.run();
        assert!(h.query_by_label("Nouvelle tâche · À faire").is_none());
        h.get_by_label("Kanban").click();
        h.run();
        h.get_by_label("Nouvelle tâche · À faire");
    }

    /// A question waiting for the person comes right under the head, answerable there in one
    /// line; of several, one is open at a time. Answered questions are folded in the Activity
    /// block.
    #[test]
    fn a_waiting_question_comes_first_on_the_page() {
        use crate::model::{InboxMsg, LiveKind};
        let mut h = harness(|ui, cx| {
            cx.tabs = false;
            cx.in_page = vec![LiveKind::Activity];
            project_panel(ui, cx);
            assert!(live_card(ui, cx, LiveKind::Activity));
        });
        let q = |id: &str, text: &str, answer: &str| InboxMsg {
            id: id.into(),
            kind: "question".into(),
            project: "p1".into(),
            text: text.into(),
            answer: answer.into(),
            ..Default::default()
        };
        let s = h.state_mut();
        s.pr.folder = std::env::temp_dir().to_string_lossy().into_owned();
        s.pr.add_step("Relire", "moi");
        s.questions = vec![
            q("q1", "Garder l'export CSV ?", ""),
            q("q2", "Quelle licence ?", "MIT"),
            q("q3", "Garder la corbeille ?", ""),
        ];
        h.run_steps(5);
        let band = h.get_by_label("2 questions").rect();
        let asked = h.get_by_label("Garder l'export CSV ?").rect();
        let answer = h.get_by_label("Répondre").rect();
        assert!(band.max.y <= asked.min.y && asked.max.y < answer.min.y, "{band:?} {asked:?}");
        // Answered: below, in the Activity block, folded.
        assert!(h.query_by_label("Quelle licence ?").is_none());
        h.get_by_label_contains("Réponses (1)").click();
        h.run_steps(2);
        assert!(h.get_by_label("Quelle licence ?").rect().min.y > answer.max.y);
        // A click on the other question opens it instead: still one field to answer.
        h.get_by_label("Garder la corbeille ?").click();
        h.run_steps(2);
        assert!(h.get_by_label("Répondre").rect().min.y > answer.min.y);
        h.get_by_label("Garder l'export CSV ?").click();
        h.run_steps(2);
        let edit = egui::Id::unique(("inbox-draft", &"q1".to_string())).with("line");
        h.ctx.memory_mut(|m| m.request_focus(edit));
        h.run_steps(2);
        h.event(egui::Event::Text("Oui".into()));
        h.run_steps(2);
        h.get_by_label("Répondre").click();
        h.run_steps(2);
        assert_eq!(h.state().answered, Some(("q1".into(), "Oui".into())));
        // No question waits: no band.
        for m in h.state_mut().questions.iter_mut() {
            m.answer = "Oui".into();
        }
        h.run_steps(2);
        assert!(h.query_by_label("2 questions").is_none());
        assert!(h.query_by_label("Répondre").is_none());
        h.get_by_label("Lancer une IA");
    }

    /// The « Ajouter une étape » field keeps the focus while steps are added above it
    /// (by Enter, or by an AI meanwhile): what is typed goes on landing in it.
    #[test]
    fn typing_a_step_is_not_cut_when_the_list_above_changes() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        // Open the field, as a click on « Ajouter une étape » does.
        h.ctx
            .data_mut(|d| d.insert_temp(egui::Id::unique(("adding-step", "p1")), true));
        h.run();
        type_text(&mut h, "Première");
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().pr.steps.len(), 1);
        // Right after Enter, the next step is typed in the same field.
        type_text(&mut h, "Deux");
        assert_eq!(h.state().new_step, "Deux");
        // An AI adds a step above while the person types: the typing goes on.
        h.state_mut().pr.add_step("Étape d'une IA", "claude-code");
        h.run();
        type_text(&mut h, "ième");
        assert_eq!(h.state().new_step, "Deuxième");
        h.key_press(egui::Key::Enter);
        h.run();
        let titles: Vec<&str> = h
            .state()
            .pr
            .steps
            .iter()
            .map(|s| s.title.as_str())
            .collect();
        assert_eq!(titles, ["Première", "Étape d'une IA", "Deuxième"]);
    }

    /// The new interface's page with a question waiting, a state of play and a session.
    fn new_overview_harness() -> Harness<'static, S> {
        let mut h = harness(|ui, cx| {
            project_panel(ui, cx);
        });
        let s = h.state_mut();
        s.new_ui = true;
        s.pr.add_step("Relire", "moi");
        s.pr.summary = "### Fait\n- Le tableau est fini. Les tests passent.\n\n### En cours\n- La page projet\n\n### Bloquants\n- Il manque un jeton".into();
        s.questions = vec![crate::model::InboxMsg {
            id: "q1".into(),
            kind: "question".into(),
            project: "p1".into(),
            text: "Garder l'export CSV ?".into(),
            options: vec!["Le garder".into(), "Le retirer".into()],
            ..Default::default()
        }];
        s.run_sessions = vec![LiveSession {
            run: "r1".into(),
            title: "Refaire l'onglet".into(),
            state: "tour 2".into(),
            ai: "Claude Code".into(),
            ..Default::default()
        }];
        h.run_steps(4);
        h
    }

    /// The new interface: tabs under the head; the overview starts with the question waiting,
    /// a button per option, then the state of play and the live sessions side by side.
    #[test]
    fn the_new_overview_puts_the_question_above_two_cards() {
        let mut h = new_overview_harness();
        let tab = h.get_by_label("Vue d'ensemble").rect();
        let question = h.get_by_label("Garder l'export CSV ?").rect();
        let keep = h.get_by_label("Le garder").rect();
        let state = h.get_by_label("État des lieux").rect();
        let live = h.get_by_label("Sessions en direct").rect();
        assert!(tab.max.y < question.min.y && question.max.y < keep.min.y, "{tab:?} {question:?} {keep:?}");
        assert!(keep.max.y < state.min.y, "{keep:?} {state:?}");
        assert!((state.center().y - live.center().y).abs() < 2.0, "{state:?} {live:?}");
        assert!(state.max.x < live.min.x, "{state:?} {live:?}");
        h.get_by_label("Recommandée");
        // A sentence for each part of the state of play.
        h.get_by_label("Le tableau est fini.");
        h.get_by_label("La page projet");
        h.get_by_label("Il manque un jeton");
        // The old page's bars and orange band are gone.
        assert!(h.query_by_label("1 question").is_none());
        // A click on an option answers with it.
        h.get_by_label("Le retirer").click();
        h.run_steps(2);
        assert_eq!(h.state().answered, Some(("q1".into(), "Le retirer".into())));
        // A click on a session watches it.
        h.get_by_label("Refaire l'onglet · tour 2 · Claude Code").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::WatchRun(r) if r == "r1")));
    }

    /// « Répondre autrement » opens a field; « Tout lire » the whole state of play; nothing
    /// waiting and nothing at work says so.
    #[test]
    fn the_new_overview_answers_otherwise_and_reads_all() {
        let mut h = new_overview_harness();
        h.get_by_label("Répondre autrement").click();
        h.run_steps(2);
        let edit = egui::Id::unique(("overview-draft", &"q1".to_string())).with("line");
        h.ctx.memory_mut(|m| m.request_focus(edit));
        h.run_steps(2);
        h.event(egui::Event::Text("Plus tard".into()));
        h.run_steps(2);
        h.get_by_label("Répondre").click();
        h.run_steps(2);
        assert_eq!(h.state().answered, Some(("q1".into(), "Plus tard".into())));
        // The whole state of play, then folded back.
        assert!(h.query_by_label("Les tests passent.").is_none());
        h.get_by_label("Tout lire").click();
        h.run_steps(2);
        h.get_by_label_contains("Les tests passent.");
        h.get_by_label("Réduire").click();
        h.run_steps(2);
        // Nothing waits, nobody works.
        {
            let s = h.state_mut();
            s.questions[0].answer = "Plus tard".into();
            s.run_sessions.clear();
            s.pr.summary.clear();
        }
        h.run_steps(3);
        assert!(h.query_by_label("Une IA attend ta réponse").is_none());
        h.get_by_label("Aucune IA ne travaille sur ce projet en ce moment.");
        h.get_by_label_contains("Pas encore d'état des lieux");
    }
}

#[cfg(test)]
mod card_layout_tests {
    use super::{Module, ProjectTab, project_tabs, tab_of_mark};

    /// An open session offers « Reprendre ici »; the macOS Terminal and the command to copy
    /// wait in its « … » menu. Without the terminal module, only the command to copy shows.
    #[test]
    fn a_session_keeps_its_other_ways_to_resume_in_a_menu() {
        use super::{egui, session_row, tone};
        use crate::sessions::{SessionInfo, Tool};
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        use std::path::PathBuf;
        let s = SessionInfo {
            tool: Tool::ClaudeCode,
            id: "abc12345-0000".into(),
            cwd: String::new(),
            title: "Corriger le menu".into(),
            last_reply: String::new(),
            model: String::new(),
            git_branch: String::new(),
            started: 0,
            last_activity: 0,
            user_messages: 1,
            agent_messages: 1,
            tokens: Default::default(),
            path: PathBuf::new(),
            internal: false,
            skills: Default::default(),
        };
        let row = |modules: Vec<Module>| {
            let s = s.clone();
            Harness::builder().with_size([700.0, 300.0]).build_ui_state(
                move |ui, msg: &mut Option<super::super::notices::Notice>| {
                    // The arrow of « Reprendre ici » comes from the system's fonts.
                    ui.ctx()
                        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                    let key = egui::Id::unique(("session-open", s.id.as_str()));
                    ui.ctx().data_mut(|d| d.insert_temp(key, true));
                    if let Some(m) = session_row(ui, "p1", &s, &modules, &tone(false)) {
                        *msg = Some(m);
                    }
                },
                None,
            )
        };
        let mut h = row(vec![Module::Terminal]);
        h.run();
        h.get_by_label("Reprendre ici");
        assert!(h.query_by_label("Copier la commande").is_none());
        assert!(h.query_by_label("Terminal macOS").is_none());
        h.get_by_label("Autres façons de reprendre").click();
        h.run();
        h.get_by_label("Terminal macOS");
        h.get_by_label("Copier la commande").click();
        h.run();
        assert!(matches!(
            h.state(),
            Some(super::super::notices::Notice::Ack(m)) if m == "Commande copiée."
        ));
        h.run();
        assert!(h.query_by_label("Terminal macOS").is_none());
        let mut h = row(vec![]);
        h.run();
        assert!(h.query_by_label("Reprendre ici").is_none());
        assert!(h.query_by_label("Autres façons de reprendre").is_none());
        h.get_by_label("Copier la commande");
    }

    /// « Relecture du code » asks for the Git module and for tests in the folder, and is
    /// left out of a read-only project.
    #[test]
    fn the_code_review_asks_for_git_and_tests() {
        let dir = |tests: bool| {
            let dir = std::env::temp_dir().join(format!("orch-review-{}", crate::model::new_id()));
            std::fs::create_dir_all(&dir).unwrap();
            if tests {
                std::fs::write(dir.join("Cargo.toml"), "").unwrap();
            }
            dir
        };
        let (with, without) = (dir(true), dir(false));
        let mut pr = crate::project::Project::new(&*with.to_string_lossy());
        pr.set_module(Module::Git, Some(true));
        assert!(super::offers_code_review(&pr));
        pr.set_module(Module::Git, Some(false));
        assert!(!super::offers_code_review(&pr));
        pr.set_module(Module::Git, Some(true));
        pr.read_only = true;
        assert!(!super::offers_code_review(&pr));
        pr.read_only = false;
        pr.folder = without.to_string_lossy().into_owned();
        assert!(!super::offers_code_review(&pr));
        let _ = std::fs::remove_dir_all(with);
        let _ = std::fs::remove_dir_all(without);
    }

    /// The page opens on the overview; versions and the watch only with their modules (a
    /// project without code has none by itself); a tour pointing at a card finds it in its
    /// tab.
    #[test]
    fn project_tabs_follow_the_kind_of_project() {
        use ProjectTab::*;
        let mut pr = crate::project::Project::new("");
        pr.code = Some(true);
        assert_eq!(
            project_tabs(false, &pr.modules()),
            [Overview, Steps, Versions, Watch, Pages, Review]
        );
        pr.code = Some(false);
        assert_eq!(
            project_tabs(false, &pr.modules()),
            [Overview, Steps, Pages, Review]
        );
        assert_eq!(
            project_tabs(true, &pr.modules()),
            [Overview, Steps, Pages, Review, Members]
        );
        // A module turned off takes its tabs with it; versions need git too.
        assert_eq!(
            project_tabs(false, &[Module::Git]),
            [Overview, Steps, Watch, Pages, Review]
        );
        assert_eq!(
            project_tabs(false, &[Module::Versions]),
            [Overview, Steps, Pages, Review]
        );
        assert_eq!(tab_of_mark("card:steps"), Some(Steps));
        assert_eq!(tab_of_mark("card:members"), Some(Members));
        assert_eq!(ProjectTab::default(), Overview);
        assert_eq!(tab_of_mark("card:versions"), Some(Versions));
        assert_eq!(tab_of_mark("card:sessions"), Some(Overview));
        assert_eq!(tab_of_mark("card:pages"), Some(Pages));
        assert_eq!(tab_of_mark("orch:running"), None);
    }
}

#[cfg(test)]
mod glow_tests {
    /// The Steps card glows fully, then fades, then stops (never before, never after).
    #[test]
    fn steps_glow_holds_then_fades() {
        assert_eq!(super::steps_glow(-0.1), 0.0);
        assert_eq!(super::steps_glow(0.0), 1.0);
        assert_eq!(super::steps_glow(2.4), 1.0);
        let mid = super::steps_glow(3.25);
        assert!(mid > 0.4 && mid < 0.6);
        assert_eq!(super::steps_glow(4.0), 0.0);
        assert_eq!(super::steps_glow(60.0), 0.0);
    }
}

/// Height of a one-line field behind an icon (« + Ajouter une étape »).
const INLINE_H: f32 = 22.0;

/// A row of exactly `INLINE_H`, its items centred on it. `ui.horizontal` centres each item
/// on the row as it stands when the item is added, so a field after a taller icon sat high.
fn inline_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), INLINE_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_height(INLINE_H);
            add(ui)
        },
    )
    .inner
}

/// The id of a project's « Ajouter une étape » field, the same whatever is drawn above it.
fn new_step_edit_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("new-step-edit", page_id))
}

/// A frameless one-line field, as tall as its row, its text centred vertically.
fn inline_edit<'t>(ui: &egui::Ui, edit: egui::TextEdit<'t>) -> egui::TextEdit<'t> {
    edit.frame(egui::Frame::NONE)
        .font(faces::Faces::of(ui.ctx()).text(TEXT))
        .margin(egui::Margin::symmetric(4, 0))
        .min_size(egui::vec2(0.0, INLINE_H))
        .align(egui::Align2::LEFT_CENTER)
}

/// The tab title of a quick question carried on in a terminal: the question, short.
pub(super) fn resume_title(question: &str) -> String {
    let q = crate::richtext::one_line(question, 40);
    if q.is_empty() {
        crate::tr!("Question rapide", "Quick question").to_string()
    } else {
        q
    }
}
