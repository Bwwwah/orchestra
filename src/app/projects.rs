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
mod code_tab;
mod dashboard;
mod finished_tasks;
mod folded;
pub(super) mod folder;
mod goal;
mod head;
mod launch;
mod new_task;
mod outside_view;
mod overview;
mod pages;
mod project_menu;
mod queue_strip;
mod settings_panel;
mod suggest;
mod sync_ui;
mod task_cards;
mod task_debate;
pub(super) mod task_pictures;
mod task_select;
mod task_skills;
mod tasks;
pub(super) use launch::task_block;
pub(super) use task_cards::{TEAM_H, TEAM_W, no_team, team_button, team_menu};
pub(super) use task_select::pick_box;
pub(super) use tasks::{ai_choices, bar_frame, chosen_count, launch_label, set_ai};
mod team_board;
mod team_steps;
use assign::{
    FIELD_W, assignee_face, assignee_name, field_label, step_assign_pick, step_assignee_pick,
};
pub(super) use choice::forget_invited_project;
use code_review::{code_review_popup, offers_code_review};
pub(super) use code_tab::{CodeView, code_views};
pub(super) use dashboard::NewProject;
#[cfg(test)]
use dashboard::template_picker;
use goal::{goal_line, plan_card};
pub(super) use head::crumbs;
use head::project_head;
use launch::{
    LaunchBlock, LaunchSplit, MY_STEP_LAUNCH_W, STEP_LAUNCH_W, by_hand_why, launch_block,
    launch_block_line,
    launch_split, launch_split_ui, step_launch_block,
};
pub use outside_view::ReviewJob;
pub use pages::PageRow;
pub(super) use pages::{folder_view, page_tree, source_banner};
pub(super) use settings_panel::SettingsPanel;
use suggest::{ai_steps, more_tasks_menu};
pub(super) use tasks::{select_task, task_open};
use tasks::steps_card;
pub(super) use team_steps::{check_box, note_added, note_trashed, show_new_task, tasks_shown};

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
    /// Set while a tab draws its cards in the kit's look (`as_kit_cards`): `card`
    /// then takes the kit's frame and `card_title` its typefaces.
    static KIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Draws `f` with every `card` in it as the kit's card (`kit::card_frame`,
/// `typo::title`): its tabs keep the old cards' content and actions.
pub(super) fn as_kit_cards<R>(f: impl FnOnce() -> R) -> R {
    let before = KIT.with(|s| s.replace(true));
    let r = f();
    KIT.with(|s| s.set(before));
    r
}

/// Whether the cards drawn now are the kit's (`as_kit_cards`).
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
    let font = faces::Faces::OURS.text(12.5);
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
    // In our look (`skin`): its accent and its typeface.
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
    /// Its tasks to run one after the other, if any.
    pub queue: Option<crate::launch_queue::Line>,
    /// The autonomous sessions at work on this project now, step or not, for the overview.
    pub run_sessions: Vec<LiveSession>,
    /// The sessions of this project that are over, newest first, for each task's history.
    pub step_runs: Vec<StepRun>,
    /// An AI able to work alone is plugged in (Claude Code): « Lancer une IA » can start.
    pub can_launch: bool,
    pub vers: &'a mut super::versions::Versions,
    /// The agent chosen in Settings › IA for small tasks (commit messages, release notes);
    /// None: automatic.
    pub small_tasks: Option<crate::sessions::Tool>,
    /// The AI filling the cards, proposing steps.
    pub ai: &'a mut super::ai_fill::AiJobs,
    /// The AIs' questions about this project (waiting first, then answered), from the inbox.
    pub questions: &'a [crate::model::InboxMsg],
    /// The debates on its tasks (`group_debates`).
    pub debates: &'a [GroupDebate],
    /// An answer typed in the Questions card: (inbox message id, text), saved by the caller.
    pub answered: &'a mut Option<(String, String)>,
    /// The team space of a project with members (`Project::members`), for their card.
    pub team: super::members_ui::TeamCx,
    /// The space's teams (`Workspace::teams`), offered for a task.
    pub teams: Vec<crate::model::Team>,
    /// The AI planned for each task whose team chooses by itself (`NotesApp::team_picks`).
    pub planned: Vec<(String, crate::team_ai::pick::Pick)>,
    /// Where the project's skills stand, for a task's details (`NotesApp::task_shelf`; None: not
    /// read yet, or no task open).
    pub skills: Option<Arc<crate::skills::shelf::Shelf>>,
    /// The AIs added by hand, offered for a task.
    pub own_ais: Vec<crate::own_ai::OwnAi>,
    /// The « … » button of that head, for the caller to put the menu under
    /// (`NotesApp::project_menu`).
    pub menu_button: Option<egui::Response>,
    /// Where the « Demander à l'IA » tab goes, when it is the one open: it is drawn once the
    /// page is done with the project (`NotesApp::ask_tab`).
    pub ask_room: Option<egui::Rect>,
}

/// A debate on a task of a project: its id, and where it stands.
pub(super) type GroupDebate = (String, crate::debate::Status);

/// The debates on the tasks of project `page_id` that are still there.
pub(super) fn group_debates(ws: &Workspace, page_id: &str) -> Vec<GroupDebate> {
    let Some(pr) = ws.page(page_id).and_then(|p| p.project.as_ref()) else {
        return vec![];
    };
    let about = |id: &String| {
        let mut tasks = pr.debated().chain(pr.dropped());
        tasks.any(|g| g.debate.as_ref() == Some(id))
    };
    let found = ws.debates.iter().filter(|d| about(&d.id));
    found.map(|d| (d.id.clone(), d.status)).collect()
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

/// A session at work on the project now, as the overview lists it.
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

/// The Tasks card (`steps_card`) as a bare section, fading in when the page opens.
fn steps_section(ui: &mut egui::Ui, cx: &mut Cx) {
    let t0: f64 = ui
        .ctx()
        .data(|d| d.get_temp(appear_key()))
        .map(|(_, t): (String, f64)| t)
        .unwrap_or(0.0);
    let p = (((ui.input(|i| i.time) - t0) as f32 - 0.07) / 0.35).clamp(0.0, 1.0);
    let e = 1.0 - (1.0 - p).powi(3);
    if e < 1.0 {
        ui.ctx().request_repaint();
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
        ui.set_width(ui.available_width());
        ui.multiply_opacity(e);
        if e < 1.0 {
            ui.add_space(10.0 * (1.0 - e));
        }
        as_sections(|| steps_card(ui, cx, 0.0));
    });
}

fn appear_key() -> egui::Id {
    egui::Id::unique("project-panel-appear")
}

/// A project's page, under its title: its head, then its tabs and what the open one holds.
pub(super) fn project_panel(ui: &mut egui::Ui, cx: &mut Cx) -> Option<super::notices::Notice> {
    ui.spacing_mut().item_spacing.y = 6.0;
    let shown: Option<(String, f64)> = ui.ctx().data(|d| d.get_temp(appear_key()));
    if shown.as_ref().is_none_or(|(id, _)| id != cx.page_id) {
        let now_t = ui.input(|i| i.time);
        ui.ctx()
            .data_mut(|d| d.insert_temp(appear_key(), (cx.page_id.to_string(), now_t)));
    }
    // ---- Head: the status, the folder's branch and the « … » menu of the project's actions.
    let asks = project_head(ui, cx);
    if asks.plan {
        // The plan shows there, in the making then to approve.
        show_plan(ui.ctx(), cx.page_id, true);
    }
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
    if asks.plug_ai {
        cx.actions.push(Action::ShowAiSettings);
    }
    if let Some(ask) = asks.folder {
        let id = cx.page_id.to_string();
        cx.actions.push(match ask {
            folder::FolderAsk::Browse => Action::PickFolder(id),
            folder::FolderAsk::Set(folder) => Action::SetFolder(id, folder),
        });
    }
    ui.add_space(12.0);
    // The rest in tabs: the overview (where it stands, what is left, the sessions) is what
    // one comes for; the code and the pages are a click away.
    let tabs = project_tabs(!cx.pr.members.is_empty(), cx.pr.is_code(), &cx.pr.modules());
    let tab_key = tab_key(cx.page_id);
    let mut tab = tab_of(ui.ctx(), cx.page_id);
    // The outside view is part of « Code »; on its own only where there is no such tab.
    let mut lone = tab == ProjectTab::Review;
    if lone && tabs.contains(&ProjectTab::Code) {
        folded::set_code_view(ui.ctx(), cx.page_id, CodeView::Review);
        tab = ProjectTab::Code;
        lone = false;
    }
    if (!lone && !tabs.contains(&tab)) || add_step_asked {
        tab = ProjectTab::Overview;
    }
    if add_step_asked {
        if tabs.contains(&ProjectTab::Steps) {
            tab = ProjectTab::Steps;
        }
        open_new_step(ui.ctx(), cx.page_id);
    }
    let flaws = code_tab::flaws_badge(cx);
    let count = team_steps::count(&cx.pr.steps);
    if let Some(picked) = tab_bar(ui, &tabs, tab, &count, flaws.as_deref()) {
        tab = picked;
    }
    ui.ctx().data_mut(|d| d.insert_temp(tab_key, tab));
    ui.add_space(if tab == ProjectTab::Ask { 12.0 } else { 20.0 });
    match tab {
        ProjectTab::Overview => overview::overview(ui, cx),
        ProjectTab::Ask => {
            // Down to the bottom of the window; a low one scrolls the page.
            let h = (ui.available_height() - ASK_UNDER).max(ASK_MIN_H);
            let size = egui::vec2(ui.available_width(), h);
            cx.ask_room = Some(ui.allocate_exact_size(size, egui::Sense::hover()).0);
        }
        ProjectTab::Steps => team_steps::steps_tab(ui, cx),
        ProjectTab::Code => code_tab::code_tab(ui, cx),
        ProjectTab::Pages => pages::pages_grid(ui, cx),
        ProjectTab::Review => code_tab::lone_review(ui, cx),
        ProjectTab::Members => {
            if super::members_ui::members_tab(ui, &cx.pr.members, &cx.team) {
                cx.actions.push(Action::ManageMembers);
            }
        }
    }
    cx.msg.take()
}

/// What the « Demander à l'IA » tab leaves under it, and the least height it takes.
const ASK_UNDER: f32 = 12.0;
const ASK_MIN_H: f32 = 380.0;

fn tab_key(page_id: &str) -> egui::Id {
    egui::Id::unique(("project-tab", page_id))
}

/// The tab open on project `page_id`'s page.
fn tab_of(ctx: &egui::Context, page_id: &str) -> ProjectTab {
    ctx.data(|d| d.get_temp(tab_key(page_id)))
        .unwrap_or_default()
}

/// Whether project `page_id`'s page is on its « Demander à l'IA » tab.
pub(super) fn asks_ai(ctx: &egui::Context, page_id: &str) -> bool {
    tab_of(ctx, page_id) == ProjectTab::Ask
}

/// For a project about to be opened on its conversations with the AI.
pub(super) fn show_ask(ctx: &egui::Context, page_id: &str) {
    ctx.data_mut(|d| d.insert_temp(tab_key(page_id), ProjectTab::Ask));
}

/// Back to the overview from « Demander à l'IA », which hides the page's text.
pub(super) fn leave_ask(ctx: &egui::Context, page_id: &str) {
    if asks_ai(ctx, page_id) {
        ctx.data_mut(|d| d.insert_temp(tab_key(page_id), ProjectTab::Overview));
    }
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
/// in its « Liste détaillée » (the cards have no details), the step chosen there.
pub(super) fn show_step_details(ctx: &egui::Context, page_id: &str, step: &str) {
    show_steps(ctx, page_id);
    select_task(ctx, page_id, step);
    team_steps::set_mode(ctx, page_id, team_steps::Mode::List);
}

/// For a project about to be opened on what an AI proposes: the maestro's plan, at the top of
/// its overview, else the steps to tick, in the « Liste détaillée » of its Steps tab.
pub(super) fn show_plan(ctx: &egui::Context, page_id: &str, maestro: bool) {
    if maestro {
        let key = egui::Id::unique(("project-tab", page_id));
        ctx.data_mut(|d| d.insert_temp(key, ProjectTab::Overview));
    } else {
        show_steps(ctx, page_id);
        team_steps::set_mode(ctx, page_id, team_steps::Mode::List);
    }
}

/// For a project about to be opened on one choice of its « Code » tab.
pub(super) fn show_code(ctx: &egui::Context, page_id: &str, view: CodeView) {
    folded::set_code_view(ctx, page_id, view);
    ctx.data_mut(|d| d.insert_temp(tab_key(page_id), ProjectTab::Code));
    ctx.request_repaint();
}

/// For a project about to be opened on its outside view, with a « Code » tab or without.
pub(super) fn show_review(ctx: &egui::Context, page_id: &str) {
    ctx.data_mut(|d| d.insert_temp(tab_key(page_id), ProjectTab::Review));
    ctx.request_repaint();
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
    /// The project's conversations with the AI (`ask_ui`).
    Ask,
    Steps,
    /// Versions, vulnerabilities and outside view (`code_tab`).
    Code,
    Pages,
    /// Never in the tab bar: the outside view of a project without « Code », from its menu.
    Review,
    Members,
}

impl ProjectTab {
    fn label(self) -> &'static str {
        match self {
            ProjectTab::Overview => crate::tr!("Vue d'ensemble", "Overview"),
            ProjectTab::Ask => crate::tr!("Demander à l'IA", "Ask the AI"),
            ProjectTab::Steps => crate::tr!("Tâches", "Tasks"),
            ProjectTab::Code => crate::tr!("Code", "Code"),
            ProjectTab::Pages => crate::tr!("Pages", "Pages"),
            ProjectTab::Review => crate::tr!("Regard extérieur", "Outside view"),
            ProjectTab::Members => crate::tr!("Membres", "Members"),
        }
    }
}

/// The tabs shown: « Code » only for a project with code (`code_views`); the members only
/// for a project of a team space.
pub(super) fn project_tabs(team: bool, code: bool, modules: &[Module]) -> Vec<ProjectTab> {
    let mut v = vec![ProjectTab::Overview, ProjectTab::Ask, ProjectTab::Steps];
    if !code_views(code, modules).is_empty() {
        v.push(ProjectTab::Code);
    }
    v.push(ProjectTab::Pages);
    if team {
        v.push(ProjectTab::Members);
    }
    v
}

/// The tabs of the page (`kit::tabs`); returns the one clicked. The steps' tab has
/// `steps_count` (« 4/7 ») beside it, the code's `flaws` (« 1 faille ») in red.
fn tab_bar(
    ui: &mut egui::Ui,
    tabs: &[ProjectTab],
    open: ProjectTab,
    steps_count: &str,
    flaws: Option<&str>,
) -> Option<ProjectTab> {
    use super::parts::kit;
    let items: Vec<kit::Tab<'_, ProjectTab>> = tabs
        .iter()
        .map(|&k| kit::Tab {
            value: k,
            label: k.label(),
            count: match k {
                ProjectTab::Steps => Some(steps_count),
                ProjectTab::Code => flaws,
                _ => None,
            },
        })
        .collect();
    let mut shown = open;
    kit::tabs_alerting(ui, &mut shown, &items, Some(ProjectTab::Code))
        .changed()
        .then_some(shown)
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

    /// The head of a project's page: the folder, the branch, the last version and the status
    /// on one line; « Terminal », « Ouvrir dans l'éditeur », « Nouvelle session » and « … »,
    /// under it on a narrow page and right of it on a wide one; then the teams' flow, up to
    /// the merge.
    #[test]
    fn the_head_shows_where_the_project_lives_its_actions_and_the_flow() {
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
            cx.pr.code = Some(true);
            project_panel(ui, cx);
        });
        {
            let s = h.state_mut();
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
            cx.pr.code = Some(true);
            project_panel(ui, cx);
        });
        {
            let s = h.state_mut();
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

    /// The flow counts the open steps of each team, and those waiting for the merge.
    #[test]
    fn the_flow_counts_each_team_and_the_merge() {
        let mut pr = Project::default();
        for team in ["dev", "security", crate::teams::MERGE] {
            let id = pr.add_step("Relire", "moi");
            pr.set_step_team(&id, Some(team));
        }
        // Finished by its team: no longer counted anywhere.
        let security = pr.steps[1].id.clone();
        crate::teams::finish(&mut pr, &security);
        let teams: Vec<_> =
            crate::teams::defaults().iter().map(super::super::nav_column::NavTeam::of).collect();
        let stages = head::flow_stages(&pr.steps, &teams);
        let got: Vec<(&str, usize)> = stages.iter().map(|s| (s.name.as_str(), s.tasks)).collect();
        assert_eq!(
            got,
            [("Design", 0), ("Développement", 1), ("Tests", 0), ("Sécurité", 0), ("Fusion", 1)]
        );
        assert_eq!(stages[1].color, egui::Color32::from_rgb(0x60, 0xA5, 0xFA));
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

    /// « Écrire l'objectif » opens a field where the person writes what they want: what is typed
    /// lands in the project's goal, which the AIs read with its state; « Terminé » folds it back
    /// into a line, and a click on that line opens it again.
    #[test]
    fn the_goal_line_keeps_what_the_person_writes_in_the_project() {
        let mut h = harness(|ui, cx| {
            goal_line(ui, cx);
        });
        h.run_steps(5);
        // Nothing to plan before a goal is written.
        assert!(h.query_by_label("Proposer un plan").is_none());
        h.get_by_label("Écrire l'objectif").click();
        h.run_steps(5);
        type_text(&mut h, "Une appli de dépenses");
        assert_eq!(h.state().pr.goal, "Une appli de dépenses");
        type_text(&mut h, " simple");
        assert_eq!(h.state().pr.goal, "Une appli de dépenses simple");
        h.get_by_label("Terminé").click();
        h.run_steps(5);
        assert!(h.query_by_label("Terminé").is_none());
        h.get_by_label("Proposer un plan");
        h.get_by_label_contains("Une appli de dépenses simple").click();
        h.run_steps(5);
        h.get_by_label("Terminé");
        h.key_press(egui::Key::Escape);
        h.run_steps(5);
        assert!(h.query_by_label("Terminé").is_none());
        assert_eq!(h.state().pr.goal, "Une appli de dépenses simple");
    }

    /// In a read-only project the goal is read, never changed.
    #[test]
    fn a_read_only_project_only_shows_its_goal() {
        let mut h = harness(|ui, cx| {
            cx.pr.read_only = true;
            goal_line(ui, cx);
        });
        h.run_steps(3);
        assert!(h.query_by_label("Écrire l'objectif").is_none());
        h.state_mut().pr.goal = "Une appli de dépenses".into();
        h.run_steps(3);
        h.get_by_label_contains("Une appli de dépenses");
        assert!(h.query_by_label("Proposer un plan").is_none());
    }

    /// « Voir le plan » (the morning dashboard) opens the page on the plan, whatever tab was
    /// open: under the goal and the tabs, above the overview's cards.
    #[test]
    fn a_plan_to_approve_heads_the_overview() {
        let mut h = new_tab_harness(ProjectTab::Steps);
        let s = h.state_mut();
        s.pr.goal = "Une appli de dépenses".into();
        s.pr.summary = "### Fait\n- Le tableau est fini.".into();
        s.ai.plans.insert(
            "p1".into(),
            vec![crate::maestro::PlanStep {
                title: "Export : ajouter le CSV".into(),
                tier: crate::catalog::Tier::Light,
                agent: None,
                model: String::new(),
                model_label: String::new(),
                cost: 0,
                reason: String::new(),
            }],
        );
        h.run_steps(4);
        assert!(h.query_by_label("Plan proposé par le maestro").is_none());
        show_plan(&h.ctx, "p1", true);
        h.run_steps(4);
        let goal = h.get_by_label_contains("Une appli de dépenses").rect();
        let tab = h.get_by_label("Vue d'ensemble").rect();
        let plan = h.get_by_label("Plan proposé par le maestro").rect();
        let state = h.get_by_label("État des lieux").rect();
        assert!(goal.max.y < tab.min.y && tab.max.y < plan.min.y, "{goal:?} {tab:?} {plan:?}");
        assert!(plan.max.y < state.min.y, "{plan:?} {state:?}");
        // Dismissed, it leaves the overview.
        h.get_by_label("Ignorer").click();
        h.run_steps(4);
        assert!(h.query_by_label("Plan proposé par le maestro").is_none());
    }

    /// The maestro's plan lists its steps, each step with its AI, model, difficulty and
    /// cost, and the total; « Ajouter aux étapes » puts them in the project, in order, with
    /// their AI and model, and the plan goes.
    #[test]
    fn the_maestro_plan_lists_each_step_with_its_ai_model_and_cost() {
        use crate::catalog::Tier;
        use crate::maestro::PlanStep;
        let mut h = harness(|ui, cx| {
            plan_card(ui, cx);
        });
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
        let mut h = harness(|ui, cx| {
            plan_card(ui, cx);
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
        let mut h = harness(|ui, cx| {
            cx.running = true;
            plan_card(ui, cx);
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

    /// With no AI plugged in, the head's button leads to the settings that plug one in,
    /// instead of a greyed-out one and a sentence.
    #[test]
    fn without_an_ai_the_head_offers_to_plug_one_in() {
        let mut h = harness(|ui, cx| {
            cx.can_launch = false;
            project_panel(ui, cx);
        });
        h.state_mut().pr.add_step("Relire", "moi");
        h.run_steps(3);
        assert!(h.query_by_label("Nouvelle session").is_none());
        assert!(h.query_by_label(super::LaunchBlock::NoAi.why()).is_none());
        h.get_by_label("Brancher une IA").click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::ShowAiSettings)));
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
        // Open ones by default, with the one finished today, ticked.
        h.get_by_label("Écrire");
        h.get_by_label("Publier");
        // One « Filtrer » button: the filters are in its menu, not on the card.
        assert!(h.query_by_label("Toutes 3").is_none());
        assert!(h.query_by_label("Effacer").is_none());
        h.get_by_label("Filtrer").click();
        h.run();
        // Those left to do; the finished ones have a view of their own.
        h.get_by_label("Ouvertes 2");
        assert!(h.query_by_label_contains("Terminées").is_none());
        h.get_by_label("Toutes 3").click();
        h.run();
        // Chosen, the menu closes and the button names the filter.
        assert!(h.query_by_label("Toutes 3").is_none());
        use egui_kittest::kittest::NodeT;
        assert_eq!(
            h.get_by_label("Filtrer").accesskit_node().value().as_deref(),
            Some("Toutes")
        );
        // The day after, « Publier » is only in « Terminées ».
        let old = |s: &mut crate::project::Step| s.done_at -= 2 * 86_400_000;
        h.state_mut().pr.steps.iter_mut().filter(|s| s.done_at > 0).for_each(old);
        h.run();
        h.get_by_label("Écrire");
        assert!(h.query_by_label("Publier").is_none());
        h.get_by_label("Filtrer").click();
        h.run();
        h.get_by_label("Toutes 2").click();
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
        h.get_by_label("2 tâches sélectionnées");
        h.get_by_label("Tout désélectionner");
        h.get_by_label("Modifier ▾").click();
        h.run();
        h.get_by_label("Priorité").click();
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
        assert_eq!(ws.page(&bare).unwrap().project.as_ref().unwrap().goal, "");

        // Started from a goal, without any folder.
        let form = NewProject {
            title: "Dépenses".into(),
            goal: " Suivre mes dépenses ".into(),
            ..Default::default()
        };
        let id = form.create_in(&mut ws);
        let pr = ws.page(&id).unwrap().project.as_ref().unwrap();
        assert_eq!(pr.goal, "Suivre mes dépenses");

        // From a question: the idea is the goal, and the folder already given stays.
        let form = NewProject {
            folder: "/tmp/depenses".into(),
            ..Default::default()
        };
        let form = form.from_question("Suivre mes dépenses,\nsur téléphone");
        assert_eq!(form.goal, "Suivre mes dépenses, sur téléphone");
        assert!(form.for_question && form.folder == "/tmp/depenses");
        assert_eq!(form.from_question(" ").goal, "Suivre mes dépenses, sur téléphone");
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
        // No teams given: no team to choose.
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

    /// The details of a step say that it waits for the merge, and no longer show a route.
    #[test]
    fn a_task_waiting_for_the_merge_says_so() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        h.state_mut().teams = crate::teams::defaults();
        let id = h.state_mut().pr.add_step("Relire", "moi");
        h.state_mut().pr.set_step_team(&id, Some("dev"));
        h.run();
        h.get_by_label("Relire").click();
        h.run();
        h.get_by_label("Équipe");
        assert!(h.query_by_label("Parcours").is_none());
        assert!(h.query_by_label_contains("elle attend la fusion sur main").is_none());
        h.state_mut().pr.set_step_team(&id, Some(crate::teams::MERGE));
        h.run();
        h.get_by_label_contains("Les équipes ont fini : elle attend la fusion sur main");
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

    /// The details of a task whose team chooses by itself say which AI is planned, and why.
    #[test]
    fn the_ai_planned_by_the_team_is_said_in_the_details() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        let id = h.state_mut().pr.add_step("Coder", "moi");
        let why = "tâche courte".to_string();
        let pick = crate::team_ai::pick::Pick { agent: crate::auto::Agent::Codex, why };
        h.state_mut().planned = vec![(id, pick)];
        h.run();
        h.get_by_label("Coder").click();
        h.run();
        h.get_by_label("IA prévue : Codex (tâche courte).");
        h.state_mut().planned.clear();
        h.run();
        assert!(h.query_by_label_contains("IA prévue").is_none());
    }

    /// In a group, a Tests sub-task offers it too, once its turn has come; the one to do
    /// again says why.
    #[test]
    fn tests_sends_the_development_sub_task_back() {
        let mut h = harness(|ui, cx| {
            steps_card(ui, cx, 0.0);
        });
        let teams = crate::teams::defaults();
        h.state_mut().teams = teams.clone();
        let pr = &mut h.state_mut().pr;
        let g = pr.add_group("Demande", None);
        let dev = pr.add_step("Coder", "moi");
        let tests = pr.add_step("Relire", "moi");
        pr.set_step_team(&dev, Some("dev"));
        pr.set_step_team(&tests, Some("tests"));
        assert!(pr.set_step_group(&dev, Some(&g), &[]));
        assert!(pr.set_step_group(&tests, Some(&g), std::slice::from_ref(&dev)));
        h.run();
        h.get_by_label("Relire").click();
        h.run();
        assert!(h.query_by_label("Renvoyer à Développement…").is_none());
        crate::teams::finish(&mut h.state_mut().pr, &dev);
        h.run();
        h.get_by_label("Renvoyer à Développement…");
        let pr = &mut h.state_mut().pr;
        crate::teams::send_back(pr, &tests, &teams, "Bouton mort", "Ana").unwrap();
        h.run();
        assert!(h.query_by_label("Renvoyer à Développement…").is_none());
        for _ in 0..24 {
            h.step();
        }
        h.get_by_label("Coder").click();
        h.run();
        h.get_by_label("Renvoyée par les Tests (Ana) : Bouton mort");
    }

    #[derive(Default)]
    struct S {
        pr: Project,
        new_step: String,
        vers: super::super::versions::Versions,
        ai: super::super::ai_fill::AiJobs,
        actions: Vec<Action>,
        sessions: Vec<StepSession>,
        queue: Option<crate::launch_queue::Line>,
        run_sessions: Vec<LiveSession>,
        runs: Vec<StepRun>,
        answered: Option<(String, String)>,
        questions: Vec<crate::model::InboxMsg>,
        debates: Vec<GroupDebate>,
        /// The space's teams, offered for a task.
        teams: Vec<crate::model::Team>,
        planned: Vec<(String, crate::team_ai::pick::Pick)>,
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
        // The folder's state, read in the background, may ask for a frame at any time.
        let mut h = Harness::builder().with_size([700.0, 700.0]).with_max_steps(20).build_ui_state(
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
                    queue: s.queue.clone(),
                    run_sessions: s.run_sessions.clone(),
                    step_runs: s.runs.clone(),
                    can_launch: true,
                    vers: &mut s.vers,
                    small_tasks: None,
                    ai: &mut s.ai,
                    questions: &s.questions,
                    debates: &s.debates,
                    answered: &mut s.answered,
                    team: Default::default(),
                    teams: s.teams.clone(),
                    planned: s.planned.clone(),
                    skills: None,
                    own_ais: vec![],
                    menu_button: None,
                    ask_room: None,
                };
                // The gutter a page keeps left of its blocks, where the tasks' handles are.
                egui::Frame::new()
                    .inner_margin(egui::Margin { left: BLOCK_GUTTER as i8, ..Default::default() })
                    .show(ui, |ui| draw(ui, &mut cx));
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

    /// The project's page, open on `tab`.
    fn new_tab_harness(tab: ProjectTab) -> Harness<'static, S> {
        let h = harness(|ui, cx| {
            project_panel(ui, cx);
        });
        h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("project-tab", "p1")), tab));
        h
    }

    /// « Demander à l'IA »: the page leaves it all its room, without the teams' line.
    #[test]
    fn the_ask_tab_fills_the_page_without_the_teams_line() {
        let merge = "Fusion";
        let mut h = harness(|ui, cx| {
            let bottom = ui.max_rect().bottom();
            project_panel(ui, cx);
            if let Some(room) = cx.ask_room {
                // Down to the bottom, or its least height and the page scrolls.
                let fills = (bottom - ASK_UNDER - room.bottom()).abs() < 1.0;
                assert!(fills || room.height() == ASK_MIN_H, "{room:?} in {bottom}");
                ui.put(room, egui::Label::new("la conversation"));
            }
        });
        h.run_steps(3);
        assert!(h.query_by_label("la conversation").is_none());
        assert!(h.query_all_by_label_contains(merge).next().is_some());
        h.get_by_label("Demander à l'IA").click();
        h.run_steps(24);
        h.get_by_label("la conversation");
        assert!(h.query_all_by_label_contains(merge).next().is_none());
        assert!(asks_ai(&h.ctx, "p1"));
        // On the way to a passage of the page's text.
        leave_ask(&h.ctx, "p1");
        h.run_steps(3);
        assert!(h.query_by_label("la conversation").is_none());
        // From elsewhere: the bubble.
        show_ask(&h.ctx, "p1");
        h.run_steps(3);
        h.get_by_label("la conversation");
    }

    /// « Pages »: a grid of cards, the last one adding a page.
    #[test]
    fn the_new_pages_tab_adds_a_page_from_its_grid() {
        let mut h = new_tab_harness(ProjectTab::Pages);
        h.run_steps(3);
        h.get_by_label("Le README et le dossier docs/ du projet apparaîtront ici en pages.");
        h.get_all_by_label("+ Nouvelle page").next().unwrap().click();
        h.run_steps(2);
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::NewPage(Some(p)) if p == "p1")));
    }

    /// « Regard extérieur »: a card per section of the review, the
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

    /// A choice of the « Code » tab, as its selector shows it.
    fn choice<'a>(h: &'a Harness<'static, S>, label: &'a str) -> egui_kittest::Node<'a> {
        h.get_by_role_and_label(egui::Role::RadioButton, label)
    }

    fn pick(h: &mut Harness<'static, S>, label: &str) {
        choice(h, label).click();
        h.run_steps(24);
    }

    fn open_tab(h: &mut Harness<'static, S>, label: &str) {
        h.get_by_role_and_label(egui::Role::Tab, label).click();
        h.run_steps(24);
    }

    const NO_OPINION: &str = "Pas encore d'avis";
    const NO_FOLDER_VERSIONS: &str = "Indiquez le dossier du projet pour suivre ses versions.";

    /// « Code » holds the versions, the vulnerabilities and the outside view, one at a time,
    /// and comes back to the one last chosen, on a wide page as on a narrow one.
    #[test]
    fn the_code_tab_shows_one_of_its_three_choices_and_keeps_it() {
        for width in [1200.0, 420.0] {
            let mut h = new_tab_harness(ProjectTab::Overview);
            h.set_size(egui::vec2(width, 900.0));
            h.state_mut().pr.code = Some(true);
            h.run_steps(3);
            for gone in ["Versions", "Veille CVE", "Regard extérieur"] {
                let tab = h.query_by_role_and_label(egui::Role::Tab, gone);
                assert!(tab.is_none(), "{gone} at {width}");
            }
            open_tab(&mut h, "Code");
            h.get_by_label(NO_FOLDER_VERSIONS);
            assert!(h.query_by_label(NO_OPINION).is_none());
            for name in ["Versions", "Failles", "Relecture"] {
                let r = choice(&h, name).rect();
                assert!(r.left() >= 0.0 && r.right() <= width, "{name} at {width}: {r:?}");
            }
            pick(&mut h, "Failles");
            h.get_by_label_contains("Aucune dépendance suivie ici");
            assert!(h.query_by_label(NO_FOLDER_VERSIONS).is_none());
            pick(&mut h, "Relecture");
            h.get_by_label(NO_OPINION);
            open_tab(&mut h, "Pages");
            assert!(h.query_by_label(NO_OPINION).is_none());
            open_tab(&mut h, "Code");
            h.get_by_label(NO_OPINION);
            // Kept by project, not just while the window remembers the page.
            assert_eq!(folded::code_view(&h.ctx, "p1"), Some(CodeView::Review));
        }
    }

    /// A link to one of the choices opens it, whatever was chosen before.
    #[test]
    fn a_link_opens_its_choice_of_the_code_tab() {
        let mut h = new_tab_harness(ProjectTab::Overview);
        h.state_mut().pr.code = Some(true);
        show_code(&h.ctx, "p1", CodeView::Review);
        h.run_steps(3);
        h.get_by_label(NO_OPINION);
        show_code(&h.ctx, "p1", CodeView::Versions);
        h.run_steps(3);
        h.get_by_label(NO_FOLDER_VERSIONS);
        // The outside view, asked for on its own (the project menu's row).
        show_review(&h.ctx, "p1");
        h.run_steps(3);
        h.get_by_label(NO_OPINION);
        assert!(choice(&h, "Relecture").rect().is_positive());
    }

    /// The tab says how many vulnerabilities the last check found, nothing when none.
    #[test]
    fn the_code_tab_counts_the_known_vulnerabilities() {
        let dir = std::env::temp_dir().join(format!("orch-flaws-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().into_owned();
        let mut h = new_tab_harness(ProjectTab::Overview);
        h.state_mut().pr.code = Some(true);
        h.state_mut().pr.folder = folder.clone();
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::Tab, "Code");
        super::super::watch::found_for_test(&folder, 1);
        h.run_steps(3);
        open_tab(&mut h, "Code 1 faille");
        choice(&h, "Failles · 1");
        super::super::watch::found_for_test(&folder, 2);
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::Tab, "Code 2 failles");
        super::super::watch::found_for_test(&folder, 0);
        h.run_steps(3);
        h.get_by_role_and_label(egui::Role::Tab, "Code");
        choice(&h, "Failles");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A single choice left: it fills the tab, without a selector.
    #[test]
    fn a_code_tab_with_one_choice_has_no_selector() {
        let mut h = new_tab_harness(ProjectTab::Overview);
        h.state_mut().pr.code = Some(true);
        h.state_mut().pr.set_module(Module::Git, Some(false));
        h.run_steps(3);
        open_tab(&mut h, "Code");
        h.get_by_label(NO_OPINION);
        assert!(h.query_by_role_and_label(egui::Role::RadioButton, "Relecture").is_none());
    }

    /// A project without code has no « Code » tab; its outside view, asked for from the
    /// project menu, takes the page until another tab is picked.
    #[test]
    fn without_code_the_outside_view_opens_on_its_own() {
        let mut h = new_tab_harness(ProjectTab::Overview);
        h.state_mut().pr.code = Some(false);
        h.run_steps(3);
        assert!(h.query_by_role_and_label(egui::Role::Tab, "Code").is_none());
        show_review(&h.ctx, "p1");
        h.run_steps(3);
        h.get_by_label("Regard extérieur");
        h.get_by_label(NO_OPINION);
        assert!(h.query_by_role_and_label(egui::Role::RadioButton, "Relecture").is_none());
        open_tab(&mut h, "Pages");
        assert!(h.query_by_label(NO_OPINION).is_none());
    }

    /// « Membres »: the people with their role, the AIs with their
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
        h.get_by_label("État : À faire").click();
        h.run();
        // The column has the same name.
        h.get_by_role_and_label(egui::Role::MenuItemRadio, "Terminé")
            .click();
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

    /// The page with a question waiting, a state of play and a session.
    fn new_overview_harness() -> Harness<'static, S> {
        let mut h = harness(|ui, cx| {
            project_panel(ui, cx);
        });
        // Wide enough for two columns, and tall enough for the whole page: what is out of the
        // window can't be clicked.
        h.set_size(egui::vec2(1200.0, 1100.0));
        let s = h.state_mut();
        s.pr.add_step("Relire", "moi");
        s.pr.decisions = vec![crate::project::Decision {
            id: "d1".into(),
            text: "Pas de **base** en ligne. Raison : rien ne doit sortir.".into(),
            author: "Alex".into(),
            ..Default::default()
        }];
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

    /// Tabs under the head; the main column starts with the question waiting, a button per
    /// option, then the next steps and the decisions; the live sessions and the state of play
    /// are on the right, from the top.
    #[test]
    fn the_new_overview_has_two_columns() {
        let mut h = new_overview_harness();
        let tab = h.get_by_label("Vue d'ensemble").rect();
        let question = h.get_by_label("Garder l'export CSV ?").rect();
        let keep = h.get_by_label("Le garder").rect();
        let next = h.get_by_label("Prochaines étapes").rect();
        let decisions = h.get_by_label("Décisions récentes").rect();
        let state = h.get_by_label("État des lieux").rect();
        let live = h.get_by_label("Sessions en direct").rect();
        assert!(tab.max.y < question.min.y && question.max.y < keep.min.y, "{tab:?} {question:?} {keep:?}");
        assert!(keep.max.y < next.min.y && next.max.y < decisions.min.y, "{keep:?} {next:?} {decisions:?}");
        assert!(live.min.y < keep.min.y && live.max.y < state.min.y, "{live:?} {state:?}");
        assert!(live.min.x > 800.0 && (live.min.x - state.min.x).abs() < 1.0, "{live:?} {state:?}");
        // The first sentence of a decision, without its Markdown.
        h.get_by_label("Pas de base en ligne.");
        // No commit to show: no card.
        assert!(h.query_by_label("Derniers changements").is_none());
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

    /// On a narrow page, one column: the main cards, then the sessions and the state of play.
    #[test]
    fn the_new_overview_is_one_column_when_narrow() {
        let mut h = new_overview_harness();
        h.set_size(egui::vec2(700.0, 1400.0));
        h.run_steps(4);
        let mut above = h.get_by_label("Une IA attend ta réponse").rect();
        for title in ["Prochaines étapes", "Décisions récentes", "Sessions en direct", "État des lieux"] {
            let r = h.get_by_label(title).rect();
            assert!(above.max.y < r.min.y && r.min.x < 100.0, "{title}: {above:?} {r:?}");
            above = r;
        }
    }

    /// A step of « Prochaines étapes » opens its details in the Steps tab; the link under them
    /// opens the tab.
    #[test]
    fn the_new_overview_opens_the_steps() {
        let mut h = new_overview_harness();
        h.get_by_label("Relire · À faire").click();
        h.run_steps(4);
        assert!(h.query_by_label("Prochaines étapes").is_none());
        // The « Liste détaillée », with its own views.
        h.get_by_label("Kanban");
        let mut h = new_overview_harness();
        h.get_by_label("Voir toutes les étapes").click();
        h.run_steps(4);
        assert!(h.query_by_label("Prochaines étapes").is_none());
        h.get_by_label("Par équipe");
    }

    /// « Tâches »: the team's button gives the task to another one, said with « Annuler »,
    /// which puts it back. The two views and the detailed list are a click away.
    #[test]
    fn the_tasks_tab_changes_a_team_and_undoes_it() {
        let mut h = new_tab_harness(ProjectTab::Steps);
        h.set_size(egui::vec2(1000.0, 800.0));
        let s = h.state_mut();
        s.teams = crate::teams::defaults();
        let id = s.pr.add_step("Relire", "moi");
        s.pr.set_step_team(&id, Some("dev"));
        h.run_steps(4);
        h.get_by_label("Équipe de « Relire » : Développement").click();
        h.run_steps(24);
        h.get_by_label("Tests").click();
        h.run_steps(24);
        assert_eq!(h.state().pr.steps[0].team_id.as_deref(), Some("tests"));
        h.get_by_label("« Relire » passe à l'équipe Tests.");
        h.get_by_label("Annuler").click();
        h.run_steps(24);
        assert_eq!(h.state().pr.steps[0].team_id.as_deref(), Some("dev"));
        assert!(h.query_by_label("Annuler").is_none());
        // Without a team; the message goes by itself.
        h.get_by_label("Équipe de « Relire » : Développement").click();
        h.run_steps(24);
        h.get_by_label("Sans équipe").click();
        h.run_steps(4);
        assert_eq!(h.state().pr.steps[0].team_id, None);
        h.get_by_label("« Relire » n'a plus d'équipe.");
        h.run_steps(60);
        assert!(h.query_by_label("Annuler").is_none());
        // The detailed list, then back.
        h.get_by_label("Liste détaillée").click();
        h.run_steps(24);
        h.get_by_label("Kanban");
        h.get_by_label("Par tâche").click();
        h.run_steps(24);
        assert!(h.query_by_label("Kanban").is_none());
        // A click on the title opens its details, in the list.
        h.get_by_role_and_label(egui::Role::Label, "Relire").click();
        h.run_steps(24);
        h.get_by_label("Fermer le détail");
    }

    /// « Par équipe »: a card dropped in another column, or the « Équipe » of its menu, gives
    /// the task to that team, said with « Annuler ». The order of the steps never changes.
    #[test]
    fn a_card_dragged_to_another_team_is_said_and_undone() {
        let mut h = new_tab_harness(ProjectTab::Steps);
        h.set_size(egui::vec2(1200.0, 800.0));
        let s = h.state_mut();
        s.teams = crate::teams::defaults();
        let g = s.pr.add_group("Export", None);
        let code = s.pr.add_step("Coder", "moi");
        let tests = s.pr.add_step("Essayer", "moi");
        s.pr.set_step_team(&code, Some("dev"));
        s.pr.set_step_team(&tests, Some("tests"));
        assert!(s.pr.set_step_group(&code, Some(&g), &[]));
        assert!(s.pr.set_step_group(&tests, Some(&g), std::slice::from_ref(&code)));
        team_steps::set_mode(&h.ctx, "p1", team_steps::Mode::Teams);
        h.run_steps(4);
        let team = |h: &Harness<S>| h.state().pr.steps[0].team_id.clone();
        let to = h.get_by_label("Sécurité : 0 tâches ouvertes").rect().center();
        // Its lower right corner, away from what the card holds.
        let from = h.get_by_role_and_label(egui::Role::Button, "Coder").rect().right_bottom()
            - egui::vec2(16.0, 5.0);
        drag_card(&mut h, from, to + egui::vec2(-20.0, 30.0));
        assert_eq!(team(&h).as_deref(), Some("security"));
        h.get_by_label("« Coder » passe à l'équipe Sécurité.");
        let order: Vec<String> =
            h.state().pr.subtasks(&g).iter().map(|s| s.id.clone()).collect();
        assert_eq!(order, [code.clone(), tests]);
        assert_eq!(h.state().pr.steps[1].after, [code]);
        h.get_by_label("Annuler").click();
        h.run_steps(24);
        assert_eq!(team(&h).as_deref(), Some("dev"));
        // The same from its « … ».
        h.get_by_label("Actions : Coder").click();
        h.run_steps(24);
        h.get_by_label("Équipe : Développement").click();
        h.run_steps(24);
        h.get_by_label("Aucune").click();
        h.run_steps(4);
        assert_eq!(team(&h), None);
        h.get_by_label("« Coder » n'a plus d'équipe.");
        h.get_by_label("Annuler").click();
        h.run_steps(24);
        assert_eq!(team(&h).as_deref(), Some("dev"));
    }

    /// Writes `text` in the field at the top of the « Tâches » tab, asked for like from
    /// elsewhere, and sends it with Enter.
    fn ask_task(h: &mut Harness<S>, text: &str) {
        super::open_new_step(&h.ctx, "p1");
        h.run_steps(3);
        h.event(egui::Event::Text(text.into()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(4);
    }

    /// The « Tâches » tab of a space with its four teams.
    fn tasks_tab() -> Harness<'static, S> {
        let mut h = new_tab_harness(ProjectTab::Steps);
        h.set_size(egui::vec2(1100.0, 900.0));
        h.state_mut().teams = crate::teams::defaults();
        h.run_steps(4);
        h
    }

    fn click(h: &mut Harness<S>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(24);
    }

    /// The texts sent to the AI for project « p1 » since the last call.
    fn sent(h: &Harness<S>) -> Vec<String> {
        use super::super::ai_fill::{AiReq, take_requests};
        let sort = |r| match r {
            AiReq::Sort { page_id, wish, .. } if page_id == "p1" => Some(wish.text),
            _ => None,
        };
        take_requests(&h.ctx).into_iter().filter_map(sort).collect()
    }

    /// Without teams, or with « Je fais tout moi-même », the task is added as it is written; so
    /// is one given to a team. No AI is asked, « Annuler » takes it back.
    #[test]
    fn the_tasks_tab_adds_a_task_without_the_ai() {
        let mut h = new_tab_harness(ProjectTab::Steps);
        h.run_steps(4);
        h.get_by_label("Aucune tâche pour l'instant.");
        ask_task(&mut h, "Relire");
        assert_eq!(h.state().pr.steps[0].title, "Relire");

        let mut h = tasks_tab();
        click(&mut h, "Équipe de la nouvelle tâche : L'IA choisit l'équipe");
        click(&mut h, "Tests");
        ask_task(&mut h, "Essayer l'export");
        let s = &h.state().pr.steps[0];
        assert_eq!((s.title.as_str(), s.team_id.as_deref()), ("Essayer l'export", Some("tests")));
        h.get_by_label("Tâche ajoutée dans Tests");
        click(&mut h, "Annuler");
        assert!(h.state().pr.steps.is_empty());
        // The team stays chosen for the next one, until the person changes it.
        click(&mut h, "Équipe de la nouvelle tâche : Tests");
        click(&mut h, "L'IA choisit l'équipe");
        h.state_mut().pr.new_tasks = crate::project::NewTasks::Manual;
        h.run_steps(2);
        h.get_by_label("Équipe de la nouvelle tâche : Sans équipe");
        ask_task(&mut h, "Publier");
        assert_eq!(h.state().pr.steps[0].team_id, None);
        h.get_by_label("Tâche ajoutée sans équipe");
        assert!(sent(&h).is_empty());
    }

    /// The AI is asked: the field is free for the next one, and waiting can be given up, which
    /// gives the text back. What it added is said with « Annuler ».
    #[test]
    fn the_tasks_tab_asks_the_ai_and_waits() {
        let mut h = tasks_tab();
        ask_task(&mut h, "Un export PDF");
        assert_eq!(sent(&h), ["Un export PDF"]);
        assert!(h.state().pr.steps.is_empty());
        // The app has taken the request in (`NotesApp::start_sort`).
        let new = super::super::ai_sort::Target::New;
        h.state_mut().ai.sort_forever("p1", "Un export PDF", new);
        h.run_steps(2);
        h.get_by_label("L'IA cherche les équipes pour « Un export PDF »");
        ask_task(&mut h, "Relire");
        assert_eq!(sent(&h), ["Relire"]);
        click(&mut h, "Annuler");
        assert!(h.state().ai.sorting_in("p1").is_empty());
        // Its text is back in the field.
        ask_task(&mut h, "");
        assert_eq!(sent(&h), ["Un export PDF"]);

        let pr = &mut h.state_mut().pr;
        let id = pr.add_step("Relire", "moi");
        pr.set_step_team(&id, Some("tests"));
        let added = super::super::ai_sort::Added::one(id);
        note_added(&h.ctx, "p1", added, "L'IA l'a rangée dans Tests".into());
        h.run_steps(2);
        assert!(tasks_shown(&h.ctx, "p1"));
        h.get_by_label("L'IA l'a rangée dans Tests");
        click(&mut h, "Annuler");
        assert!(h.state().pr.steps.is_empty());
    }

    /// Not sorted in time: the text is kept, to be sent again, added as it is or taken back.
    /// While the AI is at it, the person can add it without waiting.
    #[test]
    fn a_request_not_sorted_is_sent_again_or_added() {
        let mut h = tasks_tab();
        let note = "Une longue note, avec des détails";
        let fail = |h: &mut Harness<S>| {
            h.state_mut().ai.sort_failed("p1", note.into(), "l'IA met trop de temps".into());
            h.run_steps(3);
            h.get_by_label(
                "L'IA n'a pas rangé cette demande : l'IA met trop de temps. Ton texte est gardé.",
            );
        };
        fail(&mut h);
        click(&mut h, "Réessayer");
        assert_eq!(sent(&h), [note]);
        assert!(h.state().ai.sorting_in("p1").is_empty() && h.state().pr.steps.is_empty());

        fail(&mut h);
        click(&mut h, "Ajouter telle quelle");
        assert_eq!(h.state().pr.steps[0].title, note);
        h.get_by_label("Tâche ajoutée sans équipe");
        click(&mut h, "Annuler");
        assert!(h.state().pr.steps.is_empty());

        fail(&mut h);
        click(&mut h, "Annuler");
        assert!(h.state().ai.sorting_in("p1").is_empty());
        ask_task(&mut h, "");
        assert_eq!(sent(&h), [note]);

        let new = super::super::ai_sort::Target::New;
        h.state_mut().ai.sort_forever("p1", note, new);
        h.run_steps(3);
        click(&mut h, "Ajouter sans attendre");
        assert_eq!(h.state().pr.steps[0].title, note);
        assert!(h.state().ai.sorting_in("p1").is_empty() && sent(&h).is_empty());
    }

    /// The pictures sent to the AI with each request for project « p1 » since the last call.
    fn sent_pictures(h: &Harness<S>) -> Vec<crate::project::StepImages> {
        use super::super::ai_fill::{AiReq, take_requests};
        let sort = |r| match r {
            AiReq::Sort { page_id, wish, .. } if page_id == "p1" => Some(wish.images),
            _ => None,
        };
        take_requests(&h.ctx).into_iter().filter_map(sort).collect()
    }

    /// Waits until the pictures being joined are all there.
    fn pictures_in(h: &mut Harness<S>) {
        for _ in 0..500 {
            h.run_steps(1);
            if h.query_by_label("Une image arrive…").is_none() {
                return h.run_steps(2);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the pictures never come");
    }

    #[derive(Debug)]
    struct Dropped(std::path::PathBuf);

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    /// Drops files with these contents on the window.
    fn drop_files(h: &mut Harness<S>, c: &crate::mockups::tests::Copy, files: &[(&str, Vec<u8>)]) {
        let dropped = |(name, bytes): &(&str, Vec<u8>)| -> egui::DroppedFileHandle {
            std::sync::Arc::new(Dropped(c.root().join(c.file(name, bytes))))
        };
        h.input_mut().dropped_files = files.iter().map(dropped).collect();
        pictures_in(h);
    }

    /// Dropped on the window or pasted in the field: shown with a cross, then sent with the
    /// text, or kept with the task when no AI is asked.
    #[test]
    fn pictures_are_joined_to_a_new_task() {
        use crate::mockups::tests::{Copy, png};
        crate::store::test_data_dir();
        let c = Copy::new();
        let mut h = tasks_tab();
        let there = |name: &String| crate::task_images::dir().join(name).is_file();
        h.get_by_label("Joindre une image");
        let files = [("a.png", png(8, 8, 1)), ("notes.txt", b"du texte".to_vec()), ("b.png", png(8, 8, 2))];
        drop_files(&mut h, &c, &files);
        // In a row, whatever the crosses over them.
        let top = |label: &str| h.get_by_label(label).rect().top();
        assert_eq!(top("Ouvrir l'image 1"), top("Ouvrir l'image 2"));
        h.get_by_label("« notes.txt » n'est pas jointe : ce n'est pas une image PNG, JPEG, GIF ou WebP");
        // A picture alone isn't a task.
        ask_task(&mut h, "");
        assert!(sent_pictures(&h).is_empty());
        // Pasted, once the field has the focus.
        let pasted = egui::ColorImage::filled([5, 3], egui::Color32::RED);
        h.event(egui::Event::PasteImage(std::sync::Arc::new(pasted)));
        pictures_in(&mut h);
        h.get_by_label("Ouvrir l'image 3");
        click(&mut h, "Retirer l'image 1");
        assert!(h.query_by_label("Ouvrir l'image 3").is_none());

        ask_task(&mut h, "Corriger ceci");
        let images = sent_pictures(&h).remove(0);
        assert!(images.here() && images.files.len() == 2 && images.files.iter().all(there));
        assert_eq!(std::fs::read(crate::task_images::dir().join(&images.files[0])).unwrap(), png(8, 8, 2));
        // The field has none left for the next one.
        assert!(h.query_by_label("Ouvrir l'image 1").is_none());
        ask_task(&mut h, "Relire");
        assert!(sent_pictures(&h)[0].is_empty());

        // Given up: they come back in the field with the text, then go with a task added by hand.
        let wish = super::super::ai_sort::Wish { text: "Corriger ceci".into(), images: images.clone() };
        h.state_mut().ai.sort_failed("p1", wish, "trop long".into());
        h.run_steps(3);
        h.get_by_label("2 images jointes");
        click(&mut h, "Annuler");
        h.get_by_label("Ouvrir l'image 2");
        h.state_mut().pr.new_tasks = crate::project::NewTasks::Manual;
        ask_task(&mut h, "");
        let s = &h.state().pr.steps[0];
        assert_eq!((s.title.as_str(), &s.images), ("Corriger ceci", &images));
    }

    /// Past the limit, the others are refused and their files don't stay.
    #[test]
    fn a_task_has_a_few_pictures_at_most() {
        use crate::mockups::tests::{Copy, png};
        crate::store::test_data_dir();
        let c = Copy::new();
        let mut h = tasks_tab();
        let names: Vec<String> = (0..8).map(|i| format!("{i}.png")).collect();
        let files: Vec<_> = names.iter().zip(1..).map(|(n, i)| (n.as_str(), png(4, 4, i))).collect();
        drop_files(&mut h, &c, &files);
        h.get_by_label("Ouvrir l'image 6");
        assert!(h.query_by_label("Ouvrir l'image 7").is_none());
        h.get_by_label("6 images au plus");
        // Those of a request given up come on top: nothing is sent until some are taken out.
        let images = crate::project::StepImages::of(vec![format!("{:032x}.png", 9)]);
        let wish = super::super::ai_sort::Wish { text: "Encore".into(), images };
        h.state_mut().ai.sort_failed("p1", wish, "trop long".into());
        h.run_steps(3);
        click(&mut h, "Annuler");
        h.get_by_label("6 images au plus : retires-en 1.");
        ask_task(&mut h, "");
        assert!(sent_pictures(&h).is_empty());
        click(&mut h, "Retirer l'image 1");
        ask_task(&mut h, "");
        assert_eq!(sent_pictures(&h)[0].files.len(), 6);
    }

    /// In the details of a task: its pictures, or where they are.
    #[test]
    fn the_details_show_the_pictures_or_say_they_are_missing() {
        use crate::mockups::tests::png;
        crate::store::test_data_dir();
        let dir = crate::task_images::dir();
        let name = crate::task_images::add(&dir, &png(8, 8, 3)).unwrap();
        let mut h = tasks_tab();
        let pr = &mut h.state_mut().pr;
        pr.add_step("Relire", "moi");
        pr.steps[0].images = crate::project::StepImages::of(vec![name.clone(), format!("{:032x}.png", 8)]);
        h.run_steps(2);
        h.get_by_role_and_label(egui::Role::Label, "Relire").click();
        h.run_steps(24);
        h.get_by_label("Ouvrir l'image 1");
        h.get_by_label("1 image(s) introuvable(s) : le fichier n'est plus sur cet ordinateur.");
        // Received from another computer of a shared project.
        h.state_mut().pr.steps[0].images.on = "un autre".into();
        h.run_steps(3);
        assert!(h.query_by_label("Ouvrir l'image 1").is_none());
        h.get_by_label(
            "2 image(s) non visible(s) ici : elles sont restées sur l'ordinateur où la tâche a été écrite.",
        );
        crate::task_images::remove(&dir, [&name]);
    }

    /// Shift+Enter starts a line, a pasted text keeps its own, and Enter sends them all.
    #[test]
    fn a_new_task_is_written_on_several_lines() {
        let mut h = tasks_tab();
        super::open_new_step(&h.ctx, "p1");
        h.run_steps(3);
        h.event(egui::Event::Text("Un export :".into()));
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::SHIFT, Key::Enter);
        h.run_steps(2);
        assert!(sent(&h).is_empty());
        h.event(egui::Event::Paste("- le PDF\n- les images".into()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(4);
        assert_eq!(sent(&h), ["Un export :\n- le PDF\n- les images"]);
        // The field is empty and still has the focus.
        h.event(egui::Event::Text("Relire".into()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(4);
        assert_eq!(sent(&h), ["Relire"]);
    }

    /// The field grows with the text, up to eight lines, and the team and « Ajouter » stay in
    /// view, beside it or under it on a narrow window.
    #[test]
    fn the_new_task_field_grows_then_scrolls() {
        for width in [1100.0, 480.0] {
            let mut h = tasks_tab();
            h.set_size(egui::vec2(width, 900.0));
            h.run_steps(4);
            // What is under the card goes down as much as the field grows.
            let under = |h: &Harness<S>| h.get_by_label("Aucune tâche pour l'instant.").rect().top();
            let empty = under(&h);
            super::open_new_step(&h.ctx, "p1");
            h.run_steps(3);
            let mut grown = vec![];
            for text in ["Un mot", "\ndeux\ntrois", &"\nmot".repeat(20), &"mot ".repeat(750)] {
                h.event(egui::Event::Paste(text.into()));
                h.run_steps(6);
                grown.push(under(&h) - empty);
                let screen = h.ctx.content_rect();
                for name in ["Ajouter", "Équipe de la nouvelle tâche : L'IA choisit l'équipe"] {
                    let r = h.get_by_label(name).rect();
                    assert!(screen.contains_rect(r), "{name} at {r:?}, {width} wide");
                }
            }
            assert!(grown[0].abs() < 1.0, "one line at first: {grown:?}");
            assert!(grown[1] > 30.0 && grown[2] > grown[1] + 60.0, "{grown:?}");
            assert!((grown[3] - grown[2]).abs() < 1.0, "it scrolls: {grown:?}");
            // The end, where the person writes, is in view.
            h.run_steps(60);
            let written = |n: &egui_kittest::Node| n.value().is_some_and(|v| v.starts_with("Un mot"));
            let field = h.get_all_by_role(egui::accesskit::Role::MultilineTextInput).find(written);
            let bottom = field.unwrap().rect().bottom();
            assert!(bottom < under(&h), "{bottom}, {}", under(&h));
            click(&mut h, "Ajouter");
            let text = sent(&h).remove(0);
            assert!(text.starts_with("Un mot\ndeux\ntrois\nmot") && text.chars().count() > 3000);
            // Pasted at once in the empty field too.
            super::open_new_step(&h.ctx, "p1");
            h.run_steps(3);
            h.event(egui::Event::Paste("Un mot ".repeat(430)));
            h.run_steps(60);
            let field = h.get_all_by_role(egui::accesskit::Role::MultilineTextInput).find(written);
            let bottom = field.unwrap().rect().bottom();
            assert!(bottom < under(&h), "{bottom}, {}", under(&h));
        }
    }

    /// Its end would be lost: it is said, and nothing is sent.
    #[test]
    fn a_text_too_long_is_not_sent() {
        use crate::sync::split::TEXT_MAX;
        let mut h = tasks_tab();
        ask_task(&mut h, &"a".repeat(TEXT_MAX + 1));
        h.get_by_label_contains("Texte trop long : 20001 caractères, 20000 au plus.");
        assert!(sent(&h).is_empty() && h.state().pr.steps.is_empty());
    }

    /// A note that asks for several things: a row for each, without order nor teams left out.
    #[test]
    fn the_requests_of_a_note_are_read_over_then_added() {
        let mut h = tasks_tab();
        h.state_mut().pr.new_tasks = crate::project::NewTasks::Auto;
        propose(&mut h);
        let p = &mut h.state_mut().ai.splits.get_mut("p1").unwrap()[0];
        p.parts = vec!["le PDF".into(), "le document vide".into()];
        p.subtasks[1].after.clear();
        h.run_steps(3);
        h.get_by_label("Ta note contient plusieurs demandes : une tâche pour chacune");
        assert!(h.query_by_label("commence tout de suite").is_none());
        assert!(h.query_by_label_contains("Sans Design").is_none());
        assert!(h.query_by_label("Lancer un débat").is_none());
        h.get_by_label("Garder une seule tâche");
        click(&mut h, "Ajouter les 2 tâches");
        let pr = &h.state().pr;
        let got: Vec<_> = pr.steps.iter().map(|s| s.description.as_str()).collect();
        assert_eq!(got, ["le PDF", "le document vide"]);
        assert!(pr.groups.is_empty());
        h.get_by_label("2 tâches ajoutées");
        click(&mut h, "Annuler");
        assert!(h.state().pr.steps.is_empty());
    }

    /// Ten tasks, « T0 » to « T9 », all selected in « Par tâche ».
    fn ten_selected() -> (Harness<'static, S>, Vec<String>) {
        let mut h = tasks_tab();
        h.state_mut().pr.folder = "/tmp/projet".into();
        let ids = (0..10).map(|i| h.state_mut().pr.add_step(&format!("T{i}"), "moi")).collect();
        h.run_steps(4);
        click(&mut h, "Sélectionner");
        assert!(h.query_by_label("Équipe").is_none(), "nothing selected, no bar");
        click(&mut h, "Tout sélectionner");
        h.get_by_label("10 tâches choisies");
        (h, ids)
    }

    /// Their teams, in the project's order.
    fn teams_of<'a>(h: &'a Harness<'_, S>) -> Vec<Option<&'a str>> {
        h.state().pr.steps.iter().map(|s| s.team_id.as_deref()).collect()
    }

    /// Ten tasks change team at once, and one « Annuler » gives each its own back.
    #[test]
    fn the_tasks_selected_change_together_and_are_undone_at_once() {
        let (mut h, ids) = ten_selected();
        h.state_mut().pr.set_step_team(&ids[3], Some("design"));
        click(&mut h, "Équipe");
        click(&mut h, "Tests");
        assert_eq!(teams_of(&h), [Some("tests"); 10]);
        h.get_by_label("10 tâches passent à l'équipe Tests.");
        h.get_by_label("10 tâches choisies");
        // The message is over the bar, and the bar leaves its place to the AI bubble.
        let (said, bar) = ("10 tâches passent à l'équipe Tests.", "10 tâches choisies");
        assert!(h.get_by_label(said).rect().bottom() < h.get_by_label(bar).rect().top());
        let close = h.get_by_label("Fermer").rect();
        assert!(close.right() <= 1100.0 - super::super::parts::BALL_ROOM, "{close:?}");
        click(&mut h, "Annuler");
        let mut was = [None; 10];
        was[3] = Some("design");
        assert_eq!(teams_of(&h), was);
        assert!(h.query_by_label("Annuler").is_none());
        click(&mut h, "Fermer");
        assert!(h.query_by_label("10 tâches choisies").is_none());
        h.get_by_label("Sélectionner");
    }

    /// One an AI takes once selected keeps its team, and the message says so; one taken after
    /// the change is left out of « Annuler ».
    #[test]
    fn a_task_taken_meanwhile_is_left_as_it_is() {
        let (mut h, ids) = ten_selected();
        let take = |h: &mut Harness<S>, id: &str| {
            let on = StepSession { step: id.into(), ai: "Codex".into(), ..Default::default() };
            h.state_mut().sessions.push(on);
            h.run_steps(2);
        };
        take(&mut h, &ids[0]);
        click(&mut h, "Équipe");
        click(&mut h, "Tests");
        assert_eq!(teams_of(&h)[0], None);
        h.get_by_label(
            "9 tâches passent à l'équipe Tests. Laissée telle quelle : 1 prise par une IA.",
        );
        take(&mut h, &ids[1]);
        h.get_by_label_contains("1 a changé depuis");
        click(&mut h, "Annuler");
        let mut left = [None; 10];
        left[1] = Some("tests");
        assert_eq!(teams_of(&h), left);
    }

    /// The trash asks first, with how many go; « Annuler » is asked of the app.
    #[test]
    fn the_tasks_selected_go_to_the_trash_once_confirmed() {
        let (mut h, ids) = ten_selected();
        let trashed = |h: &Harness<S>| {
            h.state().actions.iter().find_map(|a| match a {
                Action::TrashSelected(p, ids, said) if p == "p1" => Some((ids.clone(), said.clone())),
                _ => None,
            })
        };
        click(&mut h, "Corbeille");
        h.get_by_label_contains("Mettre ces 10 tâches à la corbeille ?");
        click(&mut h, "Annuler");
        assert!(h.query_by_label("Mettre à la corbeille").is_none(), "closed");
        assert!(trashed(&h).is_none());
        click(&mut h, "Corbeille");
        click(&mut h, "Mettre à la corbeille");
        let (gone, said) = trashed(&h).unwrap();
        assert_eq!((gone, said.as_str()), (ids, "10 tâches sont à la corbeille."));
        // What the app does then.
        h.state_mut().pr.steps.clear();
        note_trashed(&h.ctx, "p1", Default::default(), said);
        h.run_steps(4);
        assert!(h.query_by_label("10 tâches choisies").is_none());
        click(&mut h, "Annuler");
        assert!(h.state().actions.iter().any(|a| matches!(a, Action::PutBackSteps(p, _) if p == "p1")));
    }

    /// The tasks sent to the launch queue, with how many were left out.
    fn sent_to_queue(h: &Harness<S>) -> Vec<(Vec<String>, usize)> {
        let of = |a: &Action| match a {
            Action::QueueTasks(p, ids, left) if p == "p1" => Some((ids.clone(), *left)),
            _ => None,
        };
        h.state().actions.iter().filter_map(of).collect()
    }

    /// « Lancer 9 sur 10 » sends to the queue those that can go, in the project's order: one that
    /// waits for another keeps its turn there, one another member's AI does stays selected.
    #[test]
    fn the_tasks_selected_join_the_launch_queue() {
        let (mut h, ids) = ten_selected();
        let pr = &mut h.state_mut().pr;
        let g = pr.add_group("Demande", None);
        assert!(pr.set_step_group(&ids[1], Some(&g), &[]));
        assert!(pr.set_step_group(&ids[0], Some(&g), &ids[1..2]));
        pr.steps[9].assignee = "bob".into();
        h.run_steps(4);
        click(&mut h, "Lancer 9 sur 10");
        assert_eq!(sent_to_queue(&h), [(ids[..9].to_vec(), 1)]);
        h.get_by_label("1 tâche choisie");
        // Alone, a task starts at once, as from its menu.
        h.state_mut().pr.steps[9].assignee.clear();
        h.run_steps(4);
        click(&mut h, "Lancer");
        assert!(h.state().actions.iter().any(
            |a| matches!(a, Action::LaunchStep(p, s) if p == "p1" && *s == ids[9])
        ));
        assert_eq!(sent_to_queue(&h).len(), 1);
    }

    /// Without a folder, none can.
    #[test]
    fn nothing_joins_the_queue_without_a_folder() {
        let (mut h, _) = ten_selected();
        h.state_mut().pr.folder.clear();
        h.run_steps(4);
        click(&mut h, "Lancer les 10");
        assert!(sent_to_queue(&h).is_empty());
    }

    /// The queue over the tasks: why it is stopped, « Reprendre », « Retirer ».
    #[test]
    fn the_launch_queue_is_shown_and_sent_on() {
        use crate::launch_queue::{Act, Hold, Line, Queued};
        let mut h = tasks_tab();
        assert!(h.query_by_label("File de lancement").is_none());
        let task = h.state_mut().pr.add_step("Refaire le menu", "moi");
        let queued = Queued {
            task: task.clone(),
            agent: Some(crate::auto::Agent::Codex),
            at: 1,
        };
        let mut line = Line::default();
        line.tasks.push(queued);
        line.hold = Some(Hold::Paused);
        h.state_mut().queue = Some(line.clone());
        h.run_steps(4);
        h.get_by_label("File de lancement");
        h.get_by_label_contains("En pause");
        h.get_by_label("Codex");
        click(&mut h, "Reprendre");
        click(&mut h, "Retirer");
        line.hold = Some(Hold::Stopped("sa session te pose une question".into()));
        h.state_mut().queue = Some(line.clone());
        h.run_steps(4);
        h.get_by_label("Arrêtée : sa session te pose une question.");
        line.hold = None;
        h.state_mut().queue = Some(line);
        h.run_steps(4);
        click(&mut h, "Mettre en pause");
        let acts: Vec<Act> = h
            .state()
            .actions
            .iter()
            .filter_map(|a| match a {
                Action::Queue(p, act) if p == "p1" => Some(act.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(acts, [Act::Resume, Act::Remove(task), Act::Pause]);
    }

    /// In a narrow window, the bar's buttons go on several lines and stay reachable.
    #[test]
    fn the_bar_fits_a_narrow_window() {
        let (mut h, _) = ten_selected();
        h.set_size(egui::vec2(560.0, 900.0));
        h.run_steps(6);
        let right = 560.0 - super::super::parts::BALL_ROOM;
        for name in ["Équipe", "IA", "Priorité", "Corbeille", "Lancer les 10", "Fermer"] {
            let r = h.get_by_label(name).rect();
            assert!(r.right() <= right && r.bottom() <= 900.0, "{name}: {r:?}");
        }
    }

    /// « Export »: Développement, then Tests, Design left out by the AI.
    fn propose(h: &mut Harness<S>) {
        use crate::sync::split::{Skipped, Subtask};
        let subtask = |title: &str, team: &str, after: &[usize]| Subtask {
            title: title.into(),
            team: Some(team.into()),
            after: after.to_vec(),
            skills: None,
        };
        let p = super::super::ai_sort::Proposal {
            text: "Un export PDF".into(),
            images: Default::default(),
            title: "Export".into(),
            subtasks: vec![
                subtask("Export : écrire le PDF", "dev", &[]),
                subtask("Export : essayer un document vide", "tests", &[0]),
            ],
            skipped: vec![Skipped {
                team: "design".into(),
                reason: "rien ne change à l'écran".into(),
            }],
            step: None,
            group: None,
            decided: String::new(),
            parts: vec![],
        };
        h.state_mut().ai.splits.insert("p1".into(), vec![p]);
        h.run_steps(3);
    }

    /// A feature is proposed: teams and titles are changed, a team left out is put back,
    /// another taken out, then all is added at once and undone at once.
    #[test]
    fn a_proposal_is_corrected_then_added() {
        let mut h = tasks_tab();
        propose(&mut h);
        h.get_by_label("commence tout de suite");
        h.get_by_label("après Développement");
        click(&mut h, "Sans Design : rien ne change à l'écran");
        h.get_by_label("après Design");
        // Its title has the keyboard, to be written.
        h.event(egui::Event::Text(" des boutons".into()));
        h.run_steps(2);
        click(&mut h, "Équipe de « Export : essayer un document vide » : Tests");
        click(&mut h, "Sécurité");
        click(&mut h, "Sans Tests");
        h.get_by_label("Sans débat, ajouter les 4 sous-tâches");
        click(&mut h, "Retirer : Export : partie Tests");
        // Another screen meanwhile: the proposal is as it was left.
        let tab = egui::Id::unique(("project-tab", "p1"));
        h.ctx.data_mut(|d| d.insert_temp(tab, ProjectTab::Pages));
        h.run_steps(3);
        assert!(h.query_by_label("Sans débat, ajouter les 3 sous-tâches").is_none());
        assert!(!tasks_shown(&h.ctx, "p1"));
        h.ctx.data_mut(|d| d.insert_temp(tab, ProjectTab::Steps));
        h.run_steps(3);
        click(&mut h, "Sans débat, ajouter les 3 sous-tâches");
        let pr = &h.state().pr;
        let subs = pr.subtasks(&pr.groups[0].id);
        let got: Vec<_> = subs.iter().map(|s| (s.title.as_str(), s.team_id.as_deref())).collect();
        assert_eq!(
            got,
            [
                ("Export : partie Design des boutons", Some("design")),
                ("Export : écrire le PDF", Some("dev")),
                ("Export : essayer un document vide", Some("security")),
            ]
        );
        assert_eq!(subs[2].after, [subs[1].id.clone()]);
        assert!(h.state().ai.splits.is_empty());
        h.get_by_label("3 sous-tâches ajoutées");
        click(&mut h, "Annuler");
        assert!(h.state().pr.steps.is_empty() && h.state().pr.groups.is_empty());
    }

    /// The two other ways out: one task as it was written, or nothing, the text given back.
    /// A last sub-task can't be taken out, and is added as an ordinary task.
    #[test]
    fn a_proposal_is_kept_whole_or_given_up() {
        let mut h = tasks_tab();
        propose(&mut h);
        click(&mut h, "Garder une seule tâche");
        let s = &h.state().pr.steps[0];
        assert_eq!((s.title.as_str(), s.team_id.as_deref()), ("Un export PDF", None));
        assert!(h.state().ai.splits.is_empty());
        click(&mut h, "Annuler");

        propose(&mut h);
        click(&mut h, "Annuler");
        assert!(h.state().pr.steps.is_empty() && h.state().ai.splits.is_empty());
        ask_task(&mut h, "");
        assert_eq!(sent(&h), ["Un export PDF"]);

        propose(&mut h);
        click(&mut h, "Retirer : Export : écrire le PDF");
        h.get_by_label("commence tout de suite");
        assert!(h.query_by_label_contains("Retirer :").is_none());
        click(&mut h, "Ajouter cette tâche");
        let pr = &h.state().pr;
        assert_eq!((pr.steps.len(), pr.groups.len()), (1, 0));
        assert_eq!(pr.steps[0].team_id.as_deref(), Some("tests"));
    }

    /// « Lancer un débat »: asked of the app, which adds the task without sub-tasks. It says
    /// where its debate stands; once that is gone, it is debated again or goes to the teams.
    #[test]
    fn a_new_feature_is_debated_before_its_teams_start() {
        use crate::debate::Status;
        let mut h = tasks_tab();
        propose(&mut h);
        h.get_by_label("C'est une nouvelle fonctionnalité. En débattre d'abord ?");
        h.get_by_label("Sinon, 2 équipes se suivent");
        click(&mut h, "Lancer un débat");
        assert!(h.state().ai.splits.is_empty() && h.state().pr.steps.is_empty());
        let Some(Action::DebateTask(page, p)) = h.state_mut().actions.pop() else {
            panic!("no debate asked");
        };
        assert_eq!((page.as_str(), p.title.as_str()), ("p1", "Export"));

        // The app has started it (`ai_sort::debate_task`).
        let s = h.state_mut();
        let g = s.pr.add_group("Export", Some("d1"));
        let plan = crate::project::GroupPlan {
            text: p.text.clone(),
            subtasks: p.subtasks.clone(),
            skipped: p.skipped.clone(),
            ..Default::default()
        };
        s.pr.set_group_plan(&g, Some(plan));
        s.debates = vec![("d1".into(), Status::Debating)];
        h.run_steps(3);
        assert!(h.query_by_label("Aucune tâche pour l'instant.").is_none());
        for mode in [team_steps::Mode::Teams, team_steps::Mode::Tasks] {
            team_steps::set_mode(&h.ctx, "p1", mode);
            h.run_steps(3);
            h.get_by_label("Export");
            h.get_by_label("en débat");
        }
        assert!(h.query_by_label("Passer aux équipes").is_none());
        click(&mut h, "Ouvrir le débat");
        assert!(matches!(h.state_mut().actions.pop(), Some(Action::OpenDebate(d)) if d == "d1"));

        // Its debate is gone.
        h.state_mut().debates.clear();
        h.run_steps(3);
        h.get_by_label("débat introuvable");
        assert!(h.query_by_label("Ouvrir le débat").is_none());
        click(&mut h, "Relancer un débat");
        let again = h.state_mut().actions.pop();
        assert!(matches!(again, Some(Action::DebateTask(_, p)) if p.group.as_ref() == Some(&g)));
        click(&mut h, "Passer aux équipes");
        // The proposal is back, to correct or to add; it isn't debated from there.
        assert!(h.query_by_label("Lancer un débat").is_none());
        click(&mut h, "Annuler");
        assert_eq!(h.state().pr.debated().count(), 1);
        click(&mut h, "Passer aux équipes");
        click(&mut h, "Ajouter les 2 sous-tâches");
        assert_eq!(h.state().pr.subtasks(&g).len(), 2);
        assert!(h.query_by_label("débat introuvable").is_none());
        h.get_by_label("2 sous-tâches ajoutées");
        click(&mut h, "Annuler");
        assert_eq!((h.state().pr.steps.len(), h.state().pr.debated().count()), (0, 1));
        // Only read: nothing to change.
        h.state_mut().pr.read_only = true;
        h.run_steps(3);
        h.get_by_label("débat introuvable");
        assert!(h.query_by_label("Passer aux équipes").is_none());
    }

    /// A project with « Export », whose debate « d1 » stands at `status`.
    fn debated_tab(status: crate::debate::Status) -> (Harness<'static, S>, String) {
        let mut h = tasks_tab();
        propose(&mut h);
        let s = h.state_mut();
        let p = s.ai.splits.remove("p1").unwrap().remove(0);
        let g = s.pr.add_group("Export", Some("d1"));
        let plan = crate::project::GroupPlan {
            text: p.text,
            subtasks: p.subtasks,
            skipped: p.skipped,
            ..Default::default()
        };
        s.pr.set_group_plan(&g, Some(plan));
        s.debates = vec![("d1".into(), status)];
        h.run_steps(3);
        (h, g)
    }

    /// Its debate accepted: the app is asked for the sub-tasks, waited for and proposed in the
    /// place of the task's card, and added once accepted.
    #[test]
    fn an_accepted_task_gets_its_sub_tasks_from_the_debate() {
        use super::super::ai_sort::{Proposal, Target};
        let (mut h, g) = debated_tab(crate::debate::Status::Accepted);
        h.get_by_label("acceptée");
        click(&mut h, "Passer aux équipes");
        let asked = h.state_mut().actions.pop();
        assert!(matches!(asked, Some(Action::PrepareTask(p, id)) if p == "p1" && id == g));
        assert!(h.state().ai.splits.is_empty(), "not what was proposed before the debate");

        // The app has asked the AI (`NotesApp::prepare_debated`).
        h.state_mut().ai.sort_forever("p1", "Un export PDF", Target::Group(g.clone()));
        h.run_steps(3);
        h.get_by_label("L'IA prépare les sous-tâches de « Export » d'après le débat");
        assert!(h.query_by_label("acceptée").is_none(), "shown once");
        click(&mut h, "Annuler");
        h.get_by_label("acceptée");

        // Answered: kept with the task, and proposed.
        let s = h.state_mut();
        let mut plan = s.pr.debated().next().unwrap().plan.clone().unwrap();
        plan.decided = "Sans les images.".into();
        s.pr.set_group_plan(&g, Some(plan));
        let p = Proposal::of_group(s.pr.debated().next().unwrap()).unwrap();
        s.ai.splits.insert("p1".into(), vec![p]);
        h.run_steps(3);
        h.get_by_label("Découpage proposé après le débat");
        assert!(h.query_by_label("acceptée").is_none());
        assert!(h.query_by_label("Lancer un débat").is_none());
        // Put off: found again without asking the AI.
        click(&mut h, "Annuler");
        click(&mut h, "Passer aux équipes");
        assert!(h.state().actions.is_empty());
        click(&mut h, "Ajouter les 2 sous-tâches");
        let subs = h.state().pr.subtasks(&g);
        assert_eq!(subs.len(), 2);
        assert_eq!(
            subs[1].description,
            "Un export PDF\n\nDécidé après débat : Sans les images."
        );
    }

    /// Given up: closed without sub-tasks, under both views, until it is opened again.
    #[test]
    fn a_task_given_up_is_closed_and_can_be_opened_again() {
        let (mut h, g) = debated_tab(crate::debate::Status::Dropped);
        h.state_mut().pr.set_group_closed(&g, true);
        for mode in [team_steps::Mode::Teams, team_steps::Mode::Tasks] {
            team_steps::set_mode(&h.ctx, "p1", mode);
            h.run_steps(3);
            h.get_by_label("Déplier : 1 tâche abandonnée");
            assert!(h.query_by_label("Export").is_none());
        }
        h.get_by_label("Aucune tâche pour l'instant.");
        click(&mut h, "Déplier : 1 tâche abandonnée");
        h.get_by_label("Export");
        h.get_by_label("Abandonnée après débat");
        click(&mut h, "Ouvrir le débat");
        assert!(matches!(h.state_mut().actions.pop(), Some(Action::OpenDebate(d)) if d == "d1"));
        // Only read: it stays closed.
        h.state_mut().pr.read_only = true;
        h.run_steps(3);
        assert!(h.query_by_label("Rouvrir").is_none());
        h.state_mut().pr.read_only = false;
        h.run_steps(3);
        click(&mut h, "Rouvrir");
        assert_eq!((h.state().pr.debated().count(), h.state().pr.dropped().count()), (1, 0));
        assert!(h.query_by_label("Abandonnée après débat").is_none());
        h.get_by_label("rouverte");
        // Without another debate, it goes to the teams as it was proposed.
        click(&mut h, "Passer aux équipes");
        h.get_by_label("Ajouter les 2 sous-tâches");
    }

    /// « L'IA range et découpe »: only the question is asked, the sub-tasks aren't shown to be
    /// read over.
    #[test]
    fn an_ai_that_splits_by_itself_still_asks_about_the_debate() {
        let mut h = tasks_tab();
        h.state_mut().pr.new_tasks = crate::project::NewTasks::Auto;
        propose(&mut h);
        h.get_by_label("C'est une nouvelle fonctionnalité. En débattre d'abord ?");
        h.get_by_label("Sinon, 2 équipes se suivent : Développement, Tests");
        assert!(h.query_by_label_contains("Retirer :").is_none());
        assert!(h.query_by_label("Garder une seule tâche").is_none());
        click(&mut h, "Sans débat, ajouter les 2 sous-tâches");
        assert_eq!(h.state().pr.steps.len(), 2);
    }

    /// « Découper avec l'IA »: asked from the task's menu, waited for at the top of the tab,
    /// then the task gives its place to the sub-tasks accepted; « Annuler » puts it back.
    #[test]
    fn a_task_is_split_from_its_menu() {
        let mut h = tasks_tab();
        let id = h.state_mut().pr.add_step("Export : écrire le PDF", "moi");
        h.state_mut().pr.set_step_description(&id, "Avec les images");
        h.run_steps(3);
        click(&mut h, "Actions : Export : écrire le PDF");
        click(&mut h, "Découper avec l'IA");
        let asked = |a: &Action| matches!(a, Action::SplitStep(p, s) if p == "p1" && *s == id);
        assert!(h.state().actions.iter().any(asked));

        // The app has taken the request in (`NotesApp::start_split`).
        let text = "Export : écrire le PDF\n\nAvec les images";
        let split = super::super::ai_sort::Target::Step(id.clone());
        h.state_mut().ai.sort_forever("p1", text, split);
        h.run_steps(2);
        h.get_by_label("L'IA cherche comment découper « Export : écrire le PDF »");
        click(&mut h, "Annuler");
        assert!(h.state().ai.sorting_in("p1").is_empty());
        // Nothing is left in the field: the task is still there.
        ask_task(&mut h, "");
        assert!(sent(&h).is_empty());

        let split = |h: &mut Harness<S>| {
            propose(h);
            h.state_mut().ai.splits.get_mut("p1").unwrap()[0].step = Some(id.clone());
            h.run_steps(3);
        };
        split(&mut h);
        assert!(h.query_by_label("Garder une seule tâche").is_none());
        // Two at least.
        assert!(h.query_by_label_contains("Retirer :").is_none());
        click(&mut h, "Annuler");
        assert!(h.state().ai.splits.is_empty());
        assert_eq!(h.state().pr.steps.len(), 1);

        split(&mut h);
        // An AI took it meanwhile.
        h.state_mut().pr.set_step_status(&id, StepStatus::Doing);
        h.run_steps(2);
        click(&mut h, "Découper en 2 sous-tâches");
        assert!(h.state().pr.groups.is_empty());
        h.state_mut().pr.set_step_status(&id, StepStatus::Todo);
        h.run_steps(2);
        click(&mut h, "Découper en 2 sous-tâches");
        let pr = &h.state().pr;
        assert_eq!((pr.steps.len(), pr.groups[0].title.as_str()), (2, "Export : écrire le PDF"));
        assert!(h.state().ai.splits.is_empty());
        h.get_by_label("« Export : écrire le PDF » découpée en 2 sous-tâches");
        click(&mut h, "Annuler");
        let pr = &h.state().pr;
        assert_eq!((pr.steps.len(), pr.groups.len()), (1, 0));
        assert_eq!((&pr.steps[0].id, pr.steps[0].description.as_str()), (&id, "Avec les images"));
        // Deleted meanwhile: the proposal goes with it.
        split(&mut h);
        h.state_mut().pr.remove_step(&id);
        h.run_steps(2);
        assert!(h.state().ai.splits.is_empty());
    }

    /// « Terminées »: by week, searched, opened again and back with « Annuler ».
    #[test]
    fn the_finished_tasks_have_their_own_view() {
        const DAY: u64 = 86_400_000;
        let mut h = tasks_tab();
        let pr = &mut h.state_mut().pr;
        let now = crate::model::now_ms();
        let g = pr.add_group("Export : livrer", None);
        let mut ids = vec![];
        for (title, team, ai, ago) in [
            ("Écran : élargir le menu", "dev", "codex", 30),
            ("Relire la page", "security", "moi", 30),
            ("Coder l'export", "dev", "claude-code", 60),
            ("Essayer l'export", "tests", "codex", 60),
        ] {
            let id = pr.add_step(title, "moi");
            pr.set_step_team(&id, Some(team));
            pr.set_step_status(&id, StepStatus::Done);
            pr.note_done_by(&id, ai);
            pr.steps.last_mut().unwrap().done_at = now - ago * DAY;
            ids.push(id);
        }
        for id in &ids[2..] {
            assert!(pr.set_step_group(id, Some(&g), &[]));
        }
        pr.add_step("Encore ouverte", "moi");
        h.run_steps(4);
        // Finished long ago: in none of the lists, but still counted.
        assert!(h.query_by_label("Écran : élargir le menu").is_none());
        assert_eq!(h.state().pr.progress(), (4, 5));
        click(&mut h, "Terminées");
        assert!(h.query_by_label("Encore ouverte").is_none());
        assert!(h.query_by_label("Ajouter").is_none(), "nothing is added here");
        for said in ["Écran : élargir le menu", "Relire la page", "Export : livrer"] {
            assert!(h.query_all_by_label(said).next().is_some(), "{said}");
        }
        h.get_by_label("Équipe de « Écran : élargir le menu » : Développement");
        h.get_by_label("Codex");
        h.get_by_label("Toi");
        h.get_by_label("2 sous-tâches");
        assert_eq!(h.query_all_by_label_contains("Semaine du ").count(), 2);

        // Without the accents; by team; by who did it; by a sub-task, then shown.
        let find = |h: &mut Harness<S>, words: &str| {
            h.ctx.data_mut(|d| {
                d.insert_temp(finished_tasks::search_id("p1").with("typed"), words.to_string());
            });
            h.run_steps(4);
            ["Écran : élargir le menu", "Relire la page", "Export : livrer", "Coder l'export"]
                .map(|l| h.query_all_by_label(l).next().is_some())
        };
        assert_eq!(find(&mut h, "ELARGIR ecran"), [true, false, false, false]);
        assert_eq!(find(&mut h, "sécurité"), [false, true, false, false]);
        assert_eq!(find(&mut h, "claude"), [false, false, true, true]);
        assert_eq!(find(&mut h, "livrer"), [false, false, true, false]);
        assert_eq!(find(&mut h, "introuvable"), [false; 4]);
        h.get_by_label("Aucune tâche terminée ne correspond à « introuvable ».");
        // Typed in the field.
        find(&mut h, "");
        h.ctx.memory_mut(|m| m.request_focus(finished_tasks::search_id("p1")));
        h.run_steps(2);
        h.event(egui::Event::Text("relire".into()));
        h.run_steps(4);
        assert!(h.query_by_label("Export : livrer").is_none());
        find(&mut h, "");

        // Opened again, then back where it was.
        let end = h.state().pr.steps[0].done_at;
        click(&mut h, "Rouvrir : Écran : élargir le menu");
        let s = &h.state().pr.steps[0];
        assert_eq!((s.status, s.done_at), (StepStatus::Todo, 0));
        assert!(h.query_by_label("Équipe de « Écran : élargir le menu » : Développement").is_none());
        h.get_by_label("« Écran : élargir le menu » est de nouveau à faire.");
        click(&mut h, "Annuler");
        let s = &h.state().pr.steps[0];
        assert_eq!((s.status, s.done_at, s.done_by.as_str()), (StepStatus::Done, end, "codex"));
        // A request asks which of its sub-tasks; the others stay finished.
        click(&mut h, "Rouvrir : Export : livrer");
        click(&mut h, "Coder l'export");
        let done = |s: &crate::project::Step| s.status == StepStatus::Done;
        assert_eq!(h.state().pr.steps.iter().map(done).collect::<Vec<_>>(), [true, true, false, true, false]);
        assert!(h.query_by_label("Export : livrer").is_none());

        // Its details, though no list has its row; then only read.
        h.get_by_role_and_label(egui::Role::Label, "Relire la page").click();
        h.run_steps(24);
        h.get_by_label("Fermer le détail");
        h.state_mut().pr.read_only = true;
        team_steps::set_mode(&h.ctx, "p1", team_steps::Mode::Finished);
        h.run_steps(4);
        h.get_by_label("Codex");
        assert!(h.query_by_label_contains("Rouvrir").is_none());
    }

    /// Two thousand finished tasks: only the rows in sight are drawn, and no view takes long.
    #[test]
    fn two_thousand_finished_tasks_stay_fluid() {
        let mut h = tasks_tab();
        let pr = &mut h.state_mut().pr;
        let now = crate::model::now_ms();
        let groups: Vec<String> = (0..200).map(|g| pr.add_group(&format!("Lot {g}"), None)).collect();
        for i in 0..2000_usize {
            let id = pr.add_step(&format!("Thème {} : tâche {i}", i % 30), "moi");
            pr.set_step_description(&id, &"Dans src/app/projects.rs, à relire. ".repeat(12));
            pr.set_step_status(&id, StepStatus::Done);
            let s = pr.steps.last_mut().unwrap();
            s.done_at = now - (i as u64 + 48) * 3_600_000;
            s.group_id = (i % 2 == 0).then(|| groups[i / 10].clone());
        }
        let time = |h: &mut Harness<S>| {
            h.run_steps(2);
            let t = std::time::Instant::now();
            h.run_steps(10);
            t.elapsed().as_millis() / 10
        };
        let mut took = vec![];
        for mode in [
            team_steps::Mode::Tasks,
            team_steps::Mode::Teams,
            team_steps::Mode::List,
            team_steps::Mode::Finished,
        ] {
            team_steps::set_mode(&h.ctx, "p1", mode);
            took.push((format!("{mode:?}"), time(&mut h)));
        }
        let rows = h.query_all_by_label_contains("Rouvrir : ").count();
        assert!((5..40).contains(&rows), "{rows} rows drawn");
        h.ctx.data_mut(|d| {
            d.insert_temp(finished_tasks::search_id("p1").with("typed"), "tache 1999".to_string());
        });
        took.push(("search".into(), time(&mut h)));
        h.get_by_label("Rouvrir : Thème 19 : tâche 1999");
        println!("ms per frame: {took:?}");
        // Not optimised here: far above what the app takes.
        assert!(took.iter().all(|(_, ms)| *ms < 400), "{took:?}");
    }

    /// From the detailed list, the cards are shown, where the proposal comes.
    #[test]
    fn splitting_a_task_leaves_the_detailed_list() {
        let mut h = tasks_tab();
        team_steps::set_mode(&h.ctx, "p1", team_steps::Mode::List);
        h.run_steps(4);
        h.get_by_label("Kanban");
        show_new_task(&h.ctx, "p1");
        h.run_steps(4);
        assert!(h.query_by_label("Kanban").is_none());
        // « Par équipe » shows proposals too: it stays.
        team_steps::set_mode(&h.ctx, "p1", team_steps::Mode::Teams);
        show_new_task(&h.ctx, "p1");
        h.run_steps(4);
        h.get_by_label("Sécurité : 0 tâches ouvertes");
    }

    /// Nothing can be asked for in a project that is only read.
    #[test]
    fn a_read_only_project_has_no_new_task_field() {
        let mut h = tasks_tab();
        h.get_by_label("Ajouter");
        h.state_mut().pr.read_only = true;
        h.run_steps(3);
        assert!(h.query_by_label("Ajouter").is_none());
    }

    /// « Répondre autrement » opens a field; « Tout lire » the whole state of play; a card
    /// with nothing to say isn't drawn, and a page with none says what to do.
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
        assert!(h.query_by_label("Sessions en direct").is_none());
        assert!(h.query_by_label("État des lieux").is_none());
        // The right column gone, the main one takes the whole width.
        h.get_by_label("Prochaines étapes");
        h.get_by_label("Décisions récentes");
        let s = h.state_mut();
        s.pr.steps.clear();
        s.pr.decisions.clear();
        h.run_steps(3);
        assert!(h.query_by_label("Prochaines étapes").is_none());
        h.get_by_label_contains("Rien à montrer pour l'instant");
    }
}

#[cfg(test)]
mod card_layout_tests {
    use super::{CodeView, Module, ProjectTab, code_views, project_tabs};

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

    /// The page opens on the overview; « Code » only for a project with code, holding
    /// versions and the vulnerabilities only with their modules.
    #[test]
    fn project_tabs_follow_the_kind_of_project() {
        use ProjectTab::*;
        let mut pr = crate::project::Project::new("");
        pr.code = Some(true);
        let tabs = |team, pr: &crate::project::Project| {
            project_tabs(team, pr.is_code(), &pr.modules())
        };
        assert_eq!(tabs(false, &pr), [Overview, Ask, Steps, Code, Pages]);
        pr.code = Some(false);
        assert_eq!(tabs(false, &pr), [Overview, Ask, Steps, Pages]);
        assert_eq!(tabs(true, &pr), [Overview, Ask, Steps, Pages, Members]);
        assert_eq!(ProjectTab::default(), Overview);

        use CodeView::{Flaws, Review, Versions};
        let all = [Module::Git, Module::Versions];
        assert_eq!(code_views(true, &all), [Versions, Flaws, Review]);
        // Git turned on by hand for a project without code brings the tab back.
        assert_eq!(code_views(false, &all), [Versions, Flaws, Review]);
        // A module turned off takes its choice with it; versions need git too.
        assert_eq!(code_views(true, &[Module::Git]), [Flaws, Review]);
        assert_eq!(code_views(true, &[Module::Versions]), [Review]);
        assert_eq!(code_views(false, &[Module::Versions]), []);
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
fn inline_edit(edit: egui::TextEdit<'_>) -> egui::TextEdit<'_> {
    edit.frame(egui::Frame::NONE)
        .font(faces::Faces::OURS.text(TEXT))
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
