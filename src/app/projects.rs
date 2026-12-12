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

pub(super) mod proto;
mod tasks;
pub(super) use tasks::select_task;
use tasks::steps_card;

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

/// The tool of a session ("Claude Code", "Codex"…) as a chip in a fixed-width column, so
/// the titles of the rows below each other start at the same place.
fn tool_chip(ui: &mut egui::Ui, label: &str, t: &Tone) {
    let col = ui
        .painter()
        .layout_no_wrap(
            "Claude Code".into(),
            FontId::proportional(12.0),
            t.secondary,
        )
        .size()
        .x
        + 14.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(col, 20.0), egui::Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    chip(&mut child, label, t.secondary, egui::Sense::hover());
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

/// What the « Nouveau projet » form holds.
#[derive(Default)]
pub(super) struct NewProject {
    pub title: String,
    pub folder: String,
    /// None: a bare project, whose kind and modules are guessed from its folder.
    pub template: Option<Template>,
}

impl NewProject {
    /// Create the project in `ws` and return its page id.
    pub fn create_in(&self, ws: &mut Workspace) -> String {
        match self.template {
            Some(template) => ws.create_project_from(template, &self.title, &self.folder),
            None => ws.create_project(&self.title, &self.folder),
        }
    }
}

/// The choice of a template in the « Nouveau projet » form, and what the choice gives, with the
/// pack of skills it suggests. True: the person asked to see that pack in Settings › AI › Skills.
fn template_picker(ui: &mut egui::Ui, chosen: &mut Option<Template>, t: &Tone) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.label(crate::tr!("Modèle", "Template"));
        ui.selectable_value(chosen, None, crate::tr!("Aucun", "None"));
        for template in Template::ALL {
            let text = format!("{} {}", template.icon(), template.label());
            ui.selectable_value(chosen, Some(template), text);
        }
    });
    let about = match *chosen {
        Some(template) => {
            let pages: Vec<&str> = template.pages().iter().map(|p| p.title).collect();
            let pages = pages.join(", ");
            let blocks: Vec<&str> = template.live_blocks().iter().map(|k| k.label()).collect();
            let blocks = blocks.join(", ");
            let description = template.description();
            crate::trf!(
                "{description} Blocs : {blocks}. Pages : {pages}.",
                "{description} Blocks: {blocks}. Pages: {pages}."
            )
        }
        None => crate::tr!(
            "Un projet vide : ses modules suivent le contenu de son dossier.",
            "An empty project: its modules follow what its folder holds."
        )
        .to_string(),
    };
    ui.label(RichText::new(about).size(12.5).color(t.tertiary));
    let Some(pack) = chosen.and_then(crate::skills::packs::Pack::for_template) else {
        return false;
    };
    let mut open = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new(crate::trf!(
                "Pack de skills proposé : {} ({} skills).",
                "Suggested pack of skills: {} ({} skills).",
                pack.label(),
                pack.skills.len()
            ))
            .size(12.5)
            .color(t.tertiary),
        );
        open = quiet_link(ui, crate::tr!("Voir le pack", "See the pack"), t)
            .on_hover_text(crate::tr!(
                "Dans Paramètres › Skills : vous voyez chaque skill, ses fichiers et sa vérification de sécurité avant de l'ajouter.",
                "In Settings › Skills: you see each skill, its files and its security check before adding it."
            ))
            .clicked();
    });
    open
}

impl NotesApp {
    /// "Projets": every AI project as a card, most recent activity first.
    pub(super) fn projects_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = tone(ui.visuals().dark_mode);
        let avail = ui.available_width();
        let width = 960.0f32.min(avail - 40.0).max(300.0);
        ui.add_space(50.0);
        ui.horizontal(|ui| {
            ui.add_space(((avail - width) / 2.0).max(20.0));
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::tr!("Projets", "Projects")).font(bold(super::style::TITLE)).color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.new_project.is_none() {
                            let r = super::style::primary(ui, crate::tr!("+ Nouveau projet", "+ New project"));
                            super::tutorial::mark(ui, "projects:new", r.rect);
                            if r.clicked() {
                                self.new_project = Some(NewProject::default());
                            }
                        }
                        let busy = self.sync_dialog.is_some() || self.sync_run.is_some();
                        let sync = ui
                            .add_enabled_ui(!busy, |ui| super::style::secondary(ui, crate::tr!("Synchroniser avec les IA", "Sync with the AIs")))
                            .inner
                            .on_hover_text(crate::tr!("Demande à Claude Code (ou Codex) de se brancher au tableau de bord et de faire l'état des lieux de vos projets", "Asks Claude Code (or Codex) to plug into the dashboard and write where each of your projects stands"));
                        super::tutorial::mark(ui, "projects:sync", sync.rect);
                        if sync.clicked() {
                            self.sync_dialog = Some(self.sync_candidates());
                        }
                    });
                });
                ui.label(RichText::new(crate::tr!("Où en est chaque projet et ce qu'il reste à faire.", "Where each project stands and what is left to do.")).color(t.secondary));
                self.mcp_line(ui, &t);
                ui.add_space(16.0);

                self.sync_view(ui, width, &t);

                // A folder dropped on the window: start a project from it.
                let dropped: Option<std::path::PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| p.is_dir()));
                if let Some(dir) = dropped {
                    let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    // A template already picked in the open form stays picked.
                    let template = self.new_project.as_ref().and_then(|f| f.template);
                    self.new_project = Some(NewProject { title: name, folder: dir.display().to_string(), template });
                }

                // New project form: a name, the folder, and whether an AI should analyse it.
                let mut create = None;
                let mut cancel = false;
                let mut open_packs = false;
                if let Some(NewProject { title, folder, template }) = self.new_project.as_mut() {
                    egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(12.0).inner_margin(egui::Margin::symmetric(18, 16)).show(ui, |ui| {
                        ui.set_width(width - 38.0);
                        ui.label(RichText::new(crate::tr!("Nouveau projet", "New project")).font(semibold(16.0)).color(t.text));
                        ui.label(
                            RichText::new(crate::tr!("Un projet existant, même sans IA jusqu'ici : indiquez son dossier, une IA l'analyse et remplit le tableau de bord. Astuce : glissez un dossier sur la fenêtre.", "An existing project, even without AI so far: give its folder, an AI analyses it and fills in the dashboard. Tip: drop a folder on the window."))
                                .size(13.0)
                                .color(t.secondary),
                        );
                        ui.add_space(8.0);
                        egui::Grid::new("new-project").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                            ui.label(crate::tr!("Dossier", "Folder"));
                            if let Some(dir) = folder_picker::take("new-project") {
                                *folder = dir.display().to_string();
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let busy = folder_picker::busy();
                                let browse = ui
                                    .add_enabled(!busy, egui::Button::new(crate::tr!("Parcourir…", "Browse…")))
                                    .on_hover_text(crate::tr!("Choisir le dossier dans le Finder / l'explorateur", "Pick the folder in the Finder / file explorer"))
                                    .on_disabled_hover_text(crate::tr!("Fenêtre de choix ouverte", "Picker window open"));
                                if browse.clicked() {
                                    let start = crate::project::normalize_folder(folder.trim());
                                    folder_picker::start(ui.ctx(), "new-project", crate::tr!("Dossier du projet", "Project folder"), start.is_dir().then_some(start).or_else(dirs::home_dir));
                                }
                                let fr = ui.add(egui::TextEdit::singleline(folder).hint_text(crate::tr!("~/Code/mon-projet", "~/Code/my-project")).font(FontId::monospace(13.0)).desired_width(f32::INFINITY));
                                if title.is_empty() && folder.is_empty() && !fr.has_focus() && !busy {
                                    fr.request_focus();
                                }
                            });
                            ui.end_row();
                            ui.label(crate::tr!("Nom", "Name"));
                            let auto = std::path::Path::new(folder.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            ui.add(egui::TextEdit::singleline(title).hint_text(if auto.is_empty() { crate::tr!("Mon projet", "My project").to_string() } else { auto }).desired_width(f32::INFINITY));
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        open_packs = template_picker(ui, template, &t);
                        let analyse_key = egui::Id::unique("new-project-analyse");
                        let mut analyse = ui.ctx().data(|d| d.get_temp::<bool>(analyse_key)).unwrap_or(true);
                        let folder_ok = crate::project::normalize_folder(folder.trim()).is_dir();
                        ui.add_space(4.0);
                        ui.add_enabled_ui(folder_ok, |ui| {
                            if ui.checkbox(&mut analyse, crate::tr!("Faire remplir le projet par une IA : état des lieux, statut, regard extérieur (lecture seule ; pas les tâches)", "Have an AI fill in the project: current state, status, outside view (read-only; not the tasks)")).changed() {
                                ui.ctx().data_mut(|d| d.insert_temp(analyse_key, analyse));
                            }
                        });
                        if !folder.trim().is_empty() && !folder_ok {
                            ui.label(RichText::new(crate::tr!("Ce dossier n'existe pas sur cette machine.", "This folder doesn't exist on this computer.")).size(12.5).color(ORANGE));
                        }
                        // A template says the kind of project itself.
                        if folder_ok && template.is_none() {
                            // Detected once per folder typed, not on every frame.
                            let kind_key = egui::Id::unique(("new-project-code", folder.trim().to_string()));
                            let code = ui.ctx().data(|d| d.get_temp::<bool>(kind_key)).unwrap_or_else(|| {
                                let c = crate::project::is_code_folder(&crate::project::normalize_folder(folder.trim()));
                                ui.ctx().data_mut(|d| d.insert_temp(kind_key, c));
                                c
                            });
                            let text = if code { crate::tr!("Projet de code détecté", "Code project detected") } else { crate::tr!("Projet sans code (documents, cours, démarches…)", "Non-code project (documents, school, paperwork…)") };
                            ui.label(RichText::new(text).size(12.5).color(t.tertiary));
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let name = if title.trim().is_empty() {
                                std::path::Path::new(folder.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
                            } else {
                                title.trim().to_string()
                            };
                            let ok = !name.is_empty();
                            let enter = ui.input(|i| i.key_pressed(Key::Enter));
                            let label = if analyse && folder_ok { crate::tr!("Créer et analyser", "Create and analyse") } else { crate::tr!("Créer", "Create") };
                            if ui.add_enabled(ok, egui::Button::new(label)).clicked() || (ok && enter) {
                                let new = NewProject { title: name, folder: folder.trim().to_string(), template: *template };
                                create = Some((new, analyse && folder_ok));
                            }
                            if ui.button(crate::tr!("Annuler", "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                                cancel = true;
                            }
                        });
                    });
                    ui.add_space(16.0);
                }
                if let Some((new, analyse)) = create {
                    let folder = new.folder.clone();
                    actions.push(Action::NewProject(new));
                    self.new_project = None;
                    if analyse {
                        super::ai_fill::request(ui.ctx(), super::ai_fill::AiReq::FillFolder { folder });
                    }
                } else if cancel {
                    self.new_project = None;
                }
                // The form stays open behind the settings, its template still chosen.
                if open_packs {
                    self.show_skill_packs();
                }

                let projects: Vec<(String, String, String, Project, u64)> = self
                    .ws
                    .projects()
                    .into_iter()
                    .map(|p| (p.id.clone(), page_icon(p).to_string(), p.display_title(), p.project.clone().unwrap_or_default(), p.updated))
                    .collect();
                let mut projects = projects;
                projects.sort_by_key(|(id, _, _, pr, upd)| {
                    std::cmp::Reverse(activity(pr, *upd, self.agents.by_project.get(id).map(Vec::as_slice).unwrap_or(&[])).0)
                });
                if projects.is_empty() && self.agents.unassigned.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(crate::tr!("Aucun projet pour l'instant", "No project yet")).size(18.0).color(t.secondary));
                        ui.add_space(6.0);
                        ui.label(RichText::new(crate::tr!("Créez-en un ici, ou demandez à votre IA de le faire une fois branchée :", "Create one here, or ask your AI to do it once plugged in:")).color(t.tertiary));
                    });
                    ui.add_space(10.0);
                    let mut cmd = mcp_command();
                    ui.add(egui::TextEdit::singleline(&mut cmd).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
                    return;
                }

                // Cards, three per row on a wide window.
                if projects.is_empty() {
                    ui.label(RichText::new(crate::tr!("Aucun projet pour l'instant : synchronisez avec l'IA ou ajoutez-en un ci-dessous.", "No project yet: sync with the AI or add one below.")).color(t.secondary));
                }
                let gap = 14.0;
                let cols = ((width + gap) / (300.0 + gap)).floor().max(1.0);
                let card_w = (width - gap * (cols - 1.0)) / cols;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for (id, icon, title, pr, updated) in &projects {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, 168.0), egui::Sense::click());
                        if projects.first().is_some_and(|f| f.0 == *id) {
                            super::tutorial::mark(ui, "projects:card", rect);
                        }
                        let p = ui.painter();
                        p.rect_filled(rect, 12.0, if resp.hovered() { t.selected } else { t.card });
                        p.rect_stroke(rect, 12.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                        let inner = rect.shrink(16.0);
                        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
                        ui2.spacing_mut().item_spacing.y = 6.0;
                        ui2.horizontal(|ui| {
                            ui.label(RichText::new(icon).size(20.0));
                            let mut job = egui::text::LayoutJob::single_section(title.clone(), egui::TextFormat::simple(semibold(super::style::HEADING), t.text));
                            job.wrap = egui::text::TextWrapping::truncate_at_width(card_w - 140.0);
                            cut_label(ui, job);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                chip(ui, pr.status.label(), status_color(pr.status, &t), egui::Sense::hover());
                            });
                        });
                        let folder = if pr.folder.trim().is_empty() { crate::tr!("Pas de dossier", "No folder").to_string() } else { format!("📁 {}", short_folder(&pr.folder)) };
                        let mut job = egui::text::LayoutJob::single_section(folder, egui::TextFormat::simple(FontId::proportional(12.0), t.tertiary));
                        job.wrap = egui::text::TextWrapping::truncate_at_width(card_w - 34.0);
                        let r = ui2.label(job);
                        if !pr.folder.trim().is_empty() {
                            r.on_hover_text(tilde(&pr.folder));
                        }
                        // Progress bar.
                        let (done, total) = pr.progress();
                        let (bar, _) = ui2.allocate_exact_size(egui::vec2(card_w - 32.0, 6.0), egui::Sense::hover());
                        ui2.painter().rect_filled(bar, 3.0, t.fill);
                        if total > 0 {
                            let w = bar.width() * done as f32 / total as f32;
                            ui2.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(w, bar.height())), 3.0, GREEN);
                        }
                        ui2.label(RichText::new(crate::trf!("{done} sur {total} tâches faites", "{done} of {total} tasks done")).size(12.0).color(t.secondary));
                        let next = pr.next_step().map(|s| format!("→ {}", s.title)).unwrap_or_else(|| crate::tr!("Aucune tâche en attente", "No task pending").into());
                        let mut job = egui::text::LayoutJob::single_section(next, egui::TextFormat::simple(FontId::proportional(13.0), t.text));
                        job.wrap = egui::text::TextWrapping::truncate_at_width(card_w - 34.0);
                        ui2.label(job);
                        let live = self.agents.by_project.get(id).map(Vec::as_slice).unwrap_or(&[]);
                        let (last, count, tokens) = activity(pr, *updated, live);
                        let mut meta = relative_time(last);
                        match count {
                            0 => {}
                            1 => meta.push_str(crate::tr!(" · 1 session IA", " · 1 AI session")),
                            n => meta.push_str(&crate::trf!(" · {n} sessions IA", " · {n} AI sessions")),
                        }
                        if tokens > 0 {
                            meta.push_str(&crate::trf!(" · {} tokens", " · {} tokens", human_tokens(tokens)));
                        }
                        ui2.horizontal(|ui| {
                            if live.iter().any(|s| s.is_live(now())) {
                                ui.label(RichText::new("●").size(10.0).color(GREEN)).on_hover_text(crate::tr!("Une IA travaille en ce moment sur ce projet", "An AI is working on this project right now"));
                            }
                            ui.label(RichText::new(meta).size(12.0).color(t.tertiary));
                            // Teammates in this project right now.
                            let peers = self.peers_in_project(id);
                            if !peers.is_empty() {
                                let names: Vec<String> = peers.iter().map(|(n, _)| n.clone()).collect();
                                super::live_ui::faces(ui, &names, t.card);
                            }
                        });
                        if resp.clicked() {
                            actions.push(Action::Open(id.clone()));
                        }
                    }
                });
                self.more_projects_view(ui, width, &t);
            });
        });
    }
}

impl NotesApp {
    /// Below the cards: bring in more projects, by syncing with the AIs (every folder where
    /// Claude Code or Codex worked is offered there) or by adding one by hand.
    fn more_projects_view(&mut self, ui: &mut egui::Ui, width: f32, t: &Tone) {
        if self.sync_dialog.is_some() || self.sync_run.is_some() || self.new_project.is_some() {
            return;
        }
        let waiting = self.agents.unassigned.len();
        // The head of the page already offers both actions: this box only speaks up when it
        // has news (folders where an AI worked, with no project yet) or when the list is empty.
        if waiting == 0 && !self.ws.projects().is_empty() {
            return;
        }
        ui.add_space(28.0);
        egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(14.0).inner_margin(egui::Margin::symmetric(24, 22)).show(ui, |ui| {
            ui.set_width(width - 50.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(crate::tr!("D'autres projets à suivre ?", "More projects to follow?")).font(semibold(17.0)).color(t.text));
                ui.add_space(4.0);
                let line = match waiting {
                    0 => crate::tr!("Les IA font l'état des lieux de vos dossiers, ou ajoutez un projet vous-même.", "The AIs write where your folders stand, or add a project yourself.").to_string(),
                    1 => crate::tr!("1 dossier où une IA a travaillé n'a pas encore de projet.", "1 folder where an AI worked has no project yet.").to_string(),
                    n => crate::trf!("{n} dossiers où une IA a travaillé n'ont pas encore de projet.", "{n} folders where an AI worked have no project yet."),
                };
                ui.label(RichText::new(line).size(13.5).color(t.secondary));
                ui.add_space(14.0);
                // Two buttons side by side, centred.
                let gap = 12.0;
                let total = 340.0;
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                    ui.spacing_mut().item_spacing.x = gap;
                    if super::style::primary(ui, crate::tr!("Synchroniser avec les IA", "Sync with the AIs"))
                        .on_hover_text(crate::tr!("Choisissez les dossiers : Claude Code (ou Codex) crée les projets et fait leur état des lieux", "Pick the folders: Claude Code (or Codex) creates the projects and writes where they stand"))
                        .clicked()
                    {
                        self.sync_dialog = Some(self.sync_candidates());
                    }
                    if super::style::secondary(ui, crate::tr!("+ Nouveau projet", "+ New project")).on_hover_text(crate::tr!("À partir d'un dossier ; astuce : glissez-le sur la fenêtre", "From a folder; tip: drop it on the window")).clicked() {
                        self.new_project = Some(NewProject::default());
                    }
                });
            });
        });
    }
}

// ---------------------------------------------------------------- project page panel
//
// Layout, top to bottom, each part a section without a frame, apart by space alone:
//   head     status · the folder's Git branch · « … » (the project's actions, where it stands)
//   summary  the state of play, folded to a few lines with a fade and "Afficher tout"
//   steps    open steps one line each (click to unfold), done steps folded away
//   sessions one compact line each, details and resume buttons on unfold

const TEXT: f32 = 14.0;

thread_local! {
    /// Set while the project page draws its sections (`as_sections`): `card` then draws
    /// them without a frame, apart from each other by space alone.
    static SECTIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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

/// A card (`card`), or with `bare` its content alone, as a section of a larger card (the
/// Activity block's): returns its natural height either way.
fn card_or_bare(
    ui: &mut egui::Ui,
    t: &Tone,
    extra: f32,
    bare: bool,
    add: impl FnOnce(&mut egui::Ui),
) -> f32 {
    if !bare {
        return card(ui, t, extra, add);
    }
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        add(ui);
    })
    .response
    .rect
    .height()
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
    // A plain title: colour is kept for meaning (running, waiting, error), not decoration.
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(semibold(super::style::SMALL))
                .color(t.secondary),
        );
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

/// A secondary action (delete, clear…): grey text that darkens under the pointer, quieter
/// than the blue pills of the main actions.
pub(super) fn quiet_link(ui: &mut egui::Ui, text: &str, t: &Tone) -> egui::Response {
    let font = FontId::proportional(12.5);
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, t.tertiary);
    let (rect, resp) =
        ui.allocate_exact_size(g.size() + egui::vec2(4.0, 8.0), egui::Sense::click());
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
    let color = t.tertiary.lerp_to_gamma(t.secondary, a);
    let pos = egui::pos2(rect.left() + 2.0, rect.center().y - g.size().y / 2.0);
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
/// text, like `quiet_link`, so that the blue stays with the actions that move the project.
fn link(ui: &mut egui::Ui, text: &str) -> bool {
    let t = super::tone(ui.visuals().dark_mode);
    quiet_link(ui, text, &t).clicked()
}

/// A small action: a soft blue pill that brightens under the pointer, an arrow that slides
/// in, and a press that sinks it a little.
pub(super) fn action_link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let arrow = !text.starts_with('+') && !text.ends_with('▾') && !text.ends_with('▴');
    let font = FontId::proportional(12.5);
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), BLUE);
    let extra = if arrow { 14.0 } else { 0.0 };
    let size = g.size() + egui::vec2(18.0 + extra, 8.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.16);
    let down = ui.ctx().animate_bool_with_time(
        resp.id.with("down"),
        resp.is_pointer_button_down_on(),
        0.08,
    );
    let r = rect.shrink(1.2 * down);
    let p = ui.painter();
    p.rect_filled(r, 8.0, BLUE.gamma_multiply(0.10 + 0.14 * a));
    if a > 0.0 {
        p.rect_stroke(
            r,
            8.0,
            egui::Stroke::new(1.0, BLUE.gamma_multiply(0.45 * a)),
            egui::StrokeKind::Inside,
        );
    }
    let color = BLUE.lerp_to_gamma(Color32::from_rgb(120, 180, 255), a * 0.6);
    let pos = egui::pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0);
    p.galley(pos, g, color);
    if arrow {
        let x = r.right() - 13.0 + 3.0 * a;
        p.text(
            egui::pos2(x, r.center().y),
            egui::Align2::CENTER_CENTER,
            "→",
            font,
            color.gamma_multiply(0.35 + 0.65 * a),
        );
    }
    // Screen readers (and the tests) find it by its text, like a button.
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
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
fn split_theme(title: &str) -> (Option<&str>, &str) {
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
struct StepGroup {
    /// None: the steps without a theme.
    theme: Option<String>,
    open: Vec<usize>,
    done: Vec<usize>,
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
fn step_groups(steps: &[crate::project::Step]) -> Vec<StepGroup> {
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
    let bg = hover_begin(ui);
    let row = ui.horizontal(|ui| {
        let live = s.is_live(now());
        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 20.0), egui::Sense::hover());
        if live {
            pulse_dot(ui, r.center(), GREEN);
        } else {
            ui.painter().circle_filled(r.center(), 4.0, t.border);
        }
        tool_chip(ui, s.tool.label(), t);
        // The dot's meaning in words, before the date.
        let (word, color) = if live {
            (crate::tr!("en cours", "running"), GREEN)
        } else {
            (crate::tr!("terminée", "finished"), t.tertiary)
        };
        let when = format!("{word} · {}", relative_time(s.last_activity));
        let when_w = ui
            .painter()
            .layout_no_wrap(when.clone(), FontId::proportional(12.5), color)
            .size()
            .x;
        let room = ui.available_width() - when_w - 16.0;
        let job = egui::text::LayoutJob::single_section(
            s.display_title(),
            egui::TextFormat::simple(FontId::proportional(TEXT), t.text),
        );
        let r = line(ui, job, room);
        ui.label(RichText::new(when).size(12.5).color(color));
        r
    });
    hover_end(
        ui,
        bg,
        row.response.rect,
        egui::Id::unique(("session-row", &s.id)),
        t,
    );
    let resp = row.inner;
    if resp.clicked() {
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
    /// The cards the page shows in its live blocks (`live_card`): not drawn in the tabs
    /// above then (no « Tâches » tab for the steps, no state of play in the overview).
    pub in_page: Vec<crate::model::LiveKind>,
    /// The cards are shown in tabs under the header: only on a page in « Lecture seule »,
    /// whose text (and so its live blocks) can't be clicked in. Elsewhere every card is a
    /// live block of the page, and there are no tabs.
    pub tabs: bool,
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
        CardKind::NewSession => new_session_card(ui, cx, extra, false),
        CardKind::Sessions => sessions_card(ui, cx, extra, false),
        CardKind::Activity => activity_card(ui, cx, extra),
        CardKind::Pages => pages_card(ui, cx, extra),
        CardKind::Questions => questions_card(ui, cx, extra, false),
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
    let asks = project_head(ui, cx);
    ui.add_space(12.0);
    let add_step_asked = asks.add_step;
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
    // What waits for the person comes before everything else.
    if waiting_questions(cx.questions) > 0 {
        waiting_band(ui, cx);
        ui.add_space(12.0);
    }
    quick_question(ui, cx);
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
    if let Some(t2) = tab_bar(ui, &tabs, tab, cx.t) {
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
    ui.add_space(14.0);
    // Sections bring their own space above and under (`SECTION_PAD`).
    let gap = 8.0;
    use CardKind::*;
    // The cards shown in live blocks of the page aren't drawn here too.
    let activity_in_page = cx.in_page.contains(&crate::model::LiveKind::Activity);
    match tab {
        ProjectTab::Overview if no_overview => {}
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
        ProjectTab::Steps => {
            columns(ui, cx, &[vec![Steps]], gap);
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

/// What the head of a project's page asks for, done once it no longer holds the project.
#[derive(Default)]
struct HeadAsks {
    launch: bool,
    launch_all: bool,
    follow: bool,
    settings: bool,
    add_step: bool,
    /// The « Skills » submenu is open: the skills of Orchestra are read (again if old).
    read_skills: bool,
    /// A skill of Orchestra (its folder) ticked (true) or unticked in « Skills ».
    switch_skill: Option<(std::path::PathBuf, bool)>,
    /// « Gérer les skills… »: Settings › AI › Skills.
    show_skills: bool,
}

/// « Skills ▸ » in the « … » menu of a project's page: each skill of Orchestra, ticked when it
/// is switched on for this project only; a click switches it on or off here. `skills` None:
/// not read yet (asked through `asks`).
fn skills_menu(
    ui: &mut egui::Ui,
    skills: Option<&super::skills_ui::ProjectSkills>,
    t: &Tone,
    asks: &mut HeadAsks,
) {
    use super::skills_ui::ProjectSkills;
    let r = ui.menu_button("Skills", |ui| {
        const W: f32 = 300.0;
        ui.set_width(W);
        asks.read_skills = true;
        // Left-aligned: the menu's justified layout would stretch the words apart.
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.tertiary)).wrap());
            });
        };
        match skills {
            None => {
                ui.add(egui::Spinner::new().size(12.0));
                ui.ctx().request_repaint();
            }
            Some(ProjectSkills::NoFolder) => note(
                ui,
                crate::tr!(
                    "Le dossier du projet n'est pas sur cet ordinateur : un skill ne peut pas y être activé.",
                    "The project's folder isn't on this computer: a skill can't be switched on in it."
                ),
            ),
            Some(ProjectSkills::List(list)) if list.is_empty() => note(
                ui,
                crate::tr!(
                    "Aucun skill dans Orchestra pour l'instant.",
                    "No skill in Orchestra yet."
                ),
            ),
            Some(ProjectSkills::List(list)) => {
                note(
                    ui,
                    crate::tr!(
                        "Coché : activé pour ce projet. Les IA le lisent à leur prochaine session.",
                        "Ticked: switched on for this project. The AIs read it from their next session."
                    ),
                );
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for s in list {
                        let detail = if s.danger && !s.on {
                            crate::tr!("bloqué", "blocked")
                        } else if s.global {
                            crate::tr!("aussi tous les projets", "also all projects")
                        } else {
                            ""
                        };
                        let mut name = format!("Skill « {} »", s.name);
                        if !detail.is_empty() {
                            name = format!("{name} · {detail}");
                        }
                        let mut row = super::conversation::menu_row(ui, &s.name, detail, &name, s.on, W, t);
                        if s.danger && !s.on {
                            row = row.on_hover_text(crate::tr!(
                                "La vérification de sécurité y a trouvé un danger : vous confirmerez dans Paramètres › Skills.",
                                "The security check found a danger in it: you confirm in Settings › Skills."
                            ));
                        } else if s.global {
                            row = row.on_hover_text(crate::tr!(
                                "Déjà activé pour tous les projets : les IA le lisent aussi dans celui-ci.",
                                "Already switched on for all projects: the AIs read it in this one too."
                            ));
                        }
                        if row.clicked() {
                            asks.switch_skill = Some((s.dir.clone(), !s.on));
                            ui.close();
                        }
                    }
                });
            }
        }
        ui.separator();
        if ui.button(crate::tr!("Gérer les skills…", "Manage skills…")).clicked() {
            asks.show_skills = true;
            ui.close();
        }
    });
    r.response.on_hover_text(crate::tr!(
        "Activer un skill de Paramètres › Skills pour ce projet seulement.",
        "Switch on a skill of Settings › Skills for this project only."
    ));
}

/// The head of a project's page, under its title: the folder's Git branch (click to work
/// on another one), the status as a discreet pill beside it, and the « … » menu of the project's actions (`head_menu`).
/// The folder's field shows under it while there is none, or while it is being changed.
fn project_head(ui: &mut egui::Ui, cx: &mut Cx) -> HeadAsks {
    let mut asks = HeadAsks::default();
    let (page_id, t) = (cx.page_id, cx.t);
    let filling = cx.ai.filling(page_id);
    let launch = head_launch(cx);
    // One main button per screen: the answer to a waiting question takes it.
    let kind = if waiting_questions(cx.questions) > 0 {
        super::style::Kind::Secondary
    } else {
        super::style::Kind::Primary
    };
    let more = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let pr = &mut *cx.pr;
            if pr.has_module(Module::Git) {
                let folder = pr.folder.clone();
                super::versions::branch_switch(ui, cx.vers, page_id, &folder, t);
            }
            let pill = ui
                .add_enabled_ui(!pr.read_only, |ui| status_pill(ui, pr.status, t))
                .inner;
            status_menu(&pill, &mut pr.status, t);
            // Asked from the menu, and long: said here while it runs.
            if filling {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(RichText::new(crate::tr!("L'IA remplit le projet… (1 à 3 min)", "The AI is filling in the project… (1 to 3 min)")).size(12.5).color(BLUE));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = crate::tr!("Actions du projet", "Project actions");
                let more = icons::button(ui, icons::Icon::More, 28.0, t.text, t.hover, name);
                more.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name));
                let mut marked = more.rect;
                if let Some(r) = launch_button(ui, &launch, kind, &mut asks) {
                    marked = marked.union(r.rect);
                }
                super::tutorial::mark(ui, "project:actions", marked);
                more
            })
            .inner
        })
        .inner;
    // Why « Lancer une IA » is greyed out: said under it, not only on hover.
    if let HeadLaunch::Launch {
        blocked: Some(why), ..
    } = launch
        && launch_block_line(ui, why, t)
    {
        asks.add_step = true;
    }
    let mut review = false;
    egui::Popup::menu(&more).show(|ui| {
        ui.set_min_width(260.0);
        ui.set_max_width(320.0);
        head_menu(ui, cx, filling, &mut asks, &mut review);
    });
    if offers_code_review(cx.pr) {
        let existing: Vec<String> = cx.pr.steps.iter().map(|s| s.title.clone()).collect();
        let folder = cx.pr.folder.clone();
        code_review_popup(&more, review, t, &folder, (&mut *cx.ai, page_id, &existing));
    }
    // The folder: set here when there is none yet, else changed from the menu.
    let pr = &mut *cx.pr;
    let editing = flag(ui, ("edit-folder", page_id));
    if !pr.read_only && (editing || pr.folder.trim().is_empty()) {
        let r = ui.add(
            egui::TextEdit::singleline(&mut pr.folder)
                .hint_text(crate::tr!(
                    "Dossier du projet, ex. ~/Code/mon-projet",
                    "Project folder, e.g. ~/Code/my-project"
                ))
                .font(FontId::monospace(12.5))
                .desired_width(f32::INFINITY),
        );
        if r.lost_focus() && !pr.folder.trim().is_empty() && editing {
            toggle_flag(ui, ("edit-folder", page_id));
        }
    }
    asks
}

/// How many of `questions` still wait for the person's answer.
fn waiting_questions(questions: &[crate::model::InboxMsg]) -> usize {
    questions.iter().filter(|m| m.answer.trim().is_empty()).count()
}

/// The questions the person already answered.
fn answered_questions(
    questions: &[crate::model::InboxMsg],
) -> impl Iterator<Item = &crate::model::InboxMsg> {
    questions.iter().filter(|m| !m.answer.trim().is_empty())
}

/// Under the head, when AIs wait for the person: « 1 question vous attend » and the
/// questions, answerable right here, before anything else of the page. Nothing otherwise.
fn waiting_band(ui: &mut egui::Ui, cx: &mut Cx) {
    let n = waiting_questions(cx.questions);
    if n == 0 {
        return;
    }
    let t = cx.t;
    let msgs: Vec<&crate::model::InboxMsg> = cx
        .questions
        .iter()
        .filter(|m| m.answer.trim().is_empty())
        .collect();
    let mut sent = None;
    egui::Frame::new()
        .fill(ORANGE.gamma_multiply(0.05))
        .stroke(egui::Stroke::new(1.0, ORANGE.gamma_multiply(0.35)))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = if n == 1 {
                crate::tr!("1 question vous attend", "1 question is waiting for you").to_string()
            } else {
                crate::trf!("{n} questions vous attendent", "{n} questions are waiting for you")
            };
            ui.label(RichText::new(title).font(semibold(super::style::HEADING)).color(t.text));
            ui.add_space(4.0);
            sent = super::orch_ui::question_list(ui, &msgs, |_| None, t);
        });
    if sent.is_some() {
        *cx.answered = sent;
    }
}

/// What the head offers to start an AI: follow the one at work, start one (greyed out
/// with its reason, or with the plan of a session per AI), or nothing.
enum HeadLaunch {
    None,
    Follow,
    Launch {
        blocked: Option<LaunchBlock>,
        split: Option<LaunchSplit>,
    },
}

fn head_launch(cx: &Cx) -> HeadLaunch {
    let pr = &*cx.pr;
    if cx.running {
        HeadLaunch::Follow
    } else if !pr.read_only && pr.has_module(Module::Autonomous) {
        let blocked = launch_block(cx.can_launch, !pr.folder.trim().is_empty(), pr);
        // Steps entrusted to other AIs than the one starting wait for their own session:
        // said before starting, instead of letting it look like the whole project starts.
        let split = blocked
            .is_none()
            .then(|| launch_split(pr, &cx.team.me))
            .flatten();
        HeadLaunch::Launch { blocked, split }
    } else {
        HeadLaunch::None
    }
}

/// « Lancer une IA » (or « IA au travail · Suivre ») in the head's right-to-left row: the
/// project's main action, in `kind`.
fn launch_button(
    ui: &mut egui::Ui,
    launch: &HeadLaunch,
    kind: super::style::Kind,
    asks: &mut HeadAsks,
) -> Option<egui::Response> {
    match launch {
        HeadLaunch::None => None,
        HeadLaunch::Follow => {
            let r = super::style::secondary(
                ui,
                crate::tr!("IA au travail · Suivre", "AI at work · Follow"),
            )
            .on_hover_text(crate::tr!(
                "Voir la session dans Orchestration",
                "See the session in Orchestration"
            ));
            if r.clicked() {
                asks.follow = true;
            }
            Some(r)
        }
        HeadLaunch::Launch { blocked, split } => {
            let t = super::tone(ui.visuals().dark_mode);
            let label = crate::tr!("Lancer une IA", "Start an AI");
            let tip = crate::tr!(
                "Une IA avance seule sur ses tâches et les tâches libres, dans une copie à part du dossier, avec les réglages de lancement de ce projet. Une tâche confiée à une autre IA attend la session de celle-ci.",
                "An AI works alone on its own tasks and the free ones, in a separate copy of the folder, with this project's launch settings. A task entrusted to another AI waits for that AI's session."
            );
            let r = ui
                .add_enabled_ui(blocked.is_none(), |ui| super::style::button(ui, kind, label))
                .inner;
            let r = match blocked {
                Some(why) => r.on_disabled_hover_text(why.why()),
                None => r.on_hover_text(tip),
            };
            match split {
                Some(split) => {
                    egui::Popup::menu(&r).show(|ui| {
                        ui.set_max_width(320.0);
                        match launch_split_ui(ui, split, &t) {
                            Some(true) => asks.launch_all = true,
                            Some(false) => asks.launch = true,
                            None => {}
                        }
                    });
                }
                None if r.clicked() => asks.launch = true,
                None => {}
            }
            Some(r)
        }
    }
}

/// The « … » menu of a project's head: the launch settings, fill the project in with the
/// AI, the code review, the folder; then where the project stands, in small.
fn head_menu(
    ui: &mut egui::Ui,
    cx: &mut Cx,
    filling: bool,
    asks: &mut HeadAsks,
    review: &mut bool,
) {
    let (page_id, t, live) = (cx.page_id, cx.t, cx.live);
    let prefer = live.first().map(|s| s.tool);
    let pr = &mut *cx.pr;
    let folder = pr.folder.trim().to_string();
    let mut any = false;
    // « Lancer une IA » itself is a button of the head (`launch_button`).
    if !cx.running && !pr.read_only && pr.has_module(Module::Autonomous) {
        any = true;
        if ui
            .button(crate::tr!("Réglages de lancement…", "Launch settings…"))
            .on_hover_text(crate::tr!("L'IA, le modèle, le plafond, une consigne, le mode sans fin : gardés pour les prochaines sessions de ce projet.", "The AI, the model, the ceiling, a mission, endless mode: kept for this project's next sessions."))
            .clicked()
        {
            asks.settings = true;
            ui.close();
        }
    }
    if !pr.read_only {
        if any {
            ui.separator();
        }
        any = true;
        // Fill (again) the cards with the AI: after a warning, since it replaces them.
        let ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
        let fill = crate::tr!("Remplir avec l'IA", "Fill in with the AI");
        if filling || !ok {
            // Why it is greyed out: said under it, like « Lancer une IA » in the head.
            let why = if filling {
                crate::tr!("L'IA remplit déjà le projet.", "The AI is already filling in the project.")
            } else {
                crate::tr!("Indiquez d'abord le dossier du projet.", "Set the project's folder first.")
            };
            ui.add_enabled(false, egui::Button::new(fill));
            ui.add(egui::Label::new(RichText::new(why).size(12.0).color(t.tertiary)).wrap());
        } else {
            ui.menu_button(fill, |ui| {
                ui.set_max_width(300.0);
                ui.label(RichText::new(crate::tr!("Tout faire remplir par l'IA ?", "Have the AI fill everything in?")).font(semibold(14.0)).color(t.text));
                ui.add_space(2.0);
                let has = !pr.summary.trim().is_empty() || pr.review.is_some();
                ui.add(
                    egui::Label::new(
                        RichText::new(if has {
                            crate::tr!("L'état des lieux, le statut et le regard extérieur actuels seront remplacés. Les tâches ne sont pas touchées.", "The current state, status and outside view will be replaced. The tasks aren't touched.")
                        } else {
                            crate::tr!("L'IA lit le projet sans rien modifier et écrit l'état des lieux, le statut et un regard extérieur. Les tâches ne sont pas touchées.", "The AI reads the project without changing anything and writes the current state, the status and an outside view. The tasks aren't touched.")
                        })
                        .size(12.5)
                        .color(if has { ORANGE } else { t.secondary }),
                    )
                    .wrap(),
                );
                // A model chosen in the settings: say who gets the project's summary.
                if let Some(service) = cx.ai.fill_via {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(RichText::new(crate::trf!("Par {} : son serveur reçoit un résumé du dossier (Paramètres › Assistants).", "By {}: its server gets a summary of the folder (Settings › Assistants).", service)).size(12.5).color(t.secondary)).wrap());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(if has { crate::tr!("Remplacer", "Replace") } else { crate::tr!("Remplir", "Fill in") }).clicked() {
                        super::ai_fill::request(ui.ctx(), super::ai_fill::AiReq::Fill { page_id: page_id.to_string(), folder: folder.clone(), prefer });
                        ui.close();
                    }
                    if ui.button(crate::tr!("Annuler", "Cancel")).clicked() {
                        ui.close();
                    }
                });
            });
        }
        if offers_code_review(pr) && ui.button(crate::tr!("Relecture du code…", "Code review…")).clicked() {
            *review = true;
            ui.close();
        }
        skills_menu(ui, cx.skills.as_ref(), t, asks);
        // The folder's name only (the full path shows under the pointer).
        let name = if folder.is_empty() {
            crate::tr!("Pas de dossier", "No folder").to_string()
        } else {
            short_folder(&folder)
        };
        if ui
            .button(crate::trf!("Dossier : {name}…", "Folder: {name}…"))
            .on_hover_text(format!("{}\n{}", tilde(&folder), crate::tr!("Cliquer pour modifier le dossier", "Click to change the folder")))
            .clicked()
        {
            if !flag(ui, ("edit-folder", page_id)) {
                toggle_flag(ui, ("edit-folder", page_id));
            }
            ui.close();
        }
    } else if !folder.is_empty() {
        any = true;
        ui.label(RichText::new(format!("📁 {}", tilde(&folder))).size(12.5).color(t.tertiary));
    }
    // Where the project stands, in small: its steps, its last activity, its tokens.
    if any {
        ui.separator();
    }
    let (done, total) = pr.progress();
    let (last, _, tokens) = activity(pr, 0, live);
    let mut stands = crate::trf!("{done} sur {total} tâches faites · {}", "{done} of {total} tasks done · {}", relative_time(last));
    if tokens > 0 && pr.has_module(Module::Budget) {
        stands.push_str(&crate::trf!(" · {} tokens", " · {} tokens", human_tokens(tokens)));
    }
    ui.label(RichText::new(stands).size(12.0).color(t.tertiary));
    // The team, live: whose AI is working (who is here shows at the top of the page).
    let working: Vec<&str> = cx.peers.iter().filter(|(_, ai)| *ai).map(|(n, _)| n.as_str()).collect();
    if !working.is_empty() {
        ui.label(RichText::new(crate::trf!("IA au travail chez {}", "AI at work at {}", working.join(", "))).size(12.0).color(GREEN));
    }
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

/// The longest goal the Objectif block keeps (characters): a few paragraphs.
pub(super) const GOAL_MAX: usize = 4000;

/// The id of the Objectif block's text field on a project page.
fn goal_edit_id(page_id: &str) -> egui::Id {
    egui::Id::unique(("goal-edit", page_id))
}

/// The Objectif live block: what the person wants to obtain, written in their words, right
/// in the block (`Project::goal`). The AIs read it with the project's state.
fn goal_card(ui: &mut egui::Ui, cx: &mut Cx) -> f32 {
    let t = cx.t;
    let id = goal_edit_id(cx.page_id);
    card(ui, t, 0.0, |ui| {
        card_title(ui, crate::tr!("Objectif", "Goal"), "", t);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Ce que vous voulez obtenir, avec vos mots : les IA partent de là.",
                    "What you want to obtain, in your own words: the AIs start from there."
                ))
                .size(12.0)
                .color(t.tertiary),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::multiline(&mut cx.pr.goal)
                .id(id)
                .char_limit(GOAL_MAX)
                .hint_text(crate::tr!(
                    "Par exemple : « Une appli de suivi de mes dépenses, simple sur téléphone, avec un export pour mon comptable. »",
                    "For example: « An app to track my spending, simple on a phone, with an export for my accountant. »"
                ))
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .font(FontId::proportional(TEXT)),
        );
        if !cx.tabs {
            ui.add_space(8.0);
            goal_plan(ui, cx);
        }
    })
}

/// The difficulty of a plan's step, in a word.
fn tier_word(tier: crate::catalog::Tier) -> &'static str {
    use crate::catalog::Tier;
    match tier {
        Tier::Light => crate::tr!("léger", "light"),
        Tier::Mid => crate::tr!("intermédiaire", "intermediate"),
        Tier::High => crate::tr!("haut de gamme", "high-end"),
    }
}

/// Who would do a plan's step and for how much, in one line: « Claude Code · Sonnet 5.5 ·
/// intermédiaire · ≈ $1,20 ».
pub(super) fn plan_step_line(s: &crate::maestro::PlanStep) -> String {
    let mut parts: Vec<String> = vec![];
    match s.agent {
        Some(a) => parts.push(a.label().to_string()),
        None => parts.push(crate::tr!("aucune IA disponible ici", "no AI available here").into()),
    }
    if s.agent.is_some() {
        parts.push(if s.model_label.is_empty() {
            crate::tr!("son modèle par défaut", "its default model").to_string()
        } else {
            s.model_label.clone()
        });
    }
    parts.push(tier_word(s.tier).to_string());
    if s.cost > 0 {
        parts.push(format!("≈ {}", crate::pricing::dollars(s.cost)));
    }
    parts.join(" · ")
}

/// Why the maestro's plan can't be started from its box with « Valider et lancer » (its
/// steps can still be added); None: it can.
fn plan_start_block(cx: &Cx, folder_ok: bool) -> Option<&'static str> {
    if cx.pr.read_only || !cx.pr.has_module(Module::Autonomous) {
        Some(crate::tr!(
            "Les sessions autonomes sont désactivées pour ce projet : ajoutez les étapes, puis lancez-les vous-même.",
            "Autonomous sessions are off for this project: add the steps, then start them yourself."
        ))
    } else if cx.running {
        Some(crate::tr!(
            "Une IA travaille déjà sur ce projet : ajoutez les étapes, elle prendra les siennes et les étapes libres.",
            "An AI is already at work on this project: add the steps, it will take its own and the free ones."
        ))
    } else if !cx.can_launch {
        Some(LaunchBlock::NoAi.why())
    } else if !folder_ok {
        Some(LaunchBlock::NoFolder.why())
    } else {
        None
    }
}

/// Under the goal: ask the maestro for a plan, and the plan once made, each step with its AI,
/// model and estimated cost. Its steps join the project only on the person's click.
fn goal_plan(ui: &mut egui::Ui, cx: &mut Cx) {
    let (page_id, t) = (cx.page_id, cx.t);
    let folder = cx.pr.folder.trim().to_string();
    let folder_ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
    let prefer = cx.live.first().map(|s| s.tool);
    let existing: Vec<String> = cx
        .pr
        .steps
        .iter()
        .filter(|s| s.status != StepStatus::Done)
        .map(|s| s.title.clone())
        .collect();
    let ask = |ui: &egui::Ui, goal: &str| {
        super::ai_fill::request(
            ui.ctx(),
            super::ai_fill::AiReq::Plan {
                page_id: page_id.to_string(),
                folder: folder.clone(),
                goal: goal.to_string(),
                existing: existing.clone(),
                prefer,
            },
        )
    };
    if cx.ai.planning(page_id) {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(12.0));
            ui.label(
                RichText::new(crate::tr!(
                    "Le maestro prépare un plan…",
                    "The maestro is preparing a plan…"
                ))
                .size(13.0)
                .color(t.secondary),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(crate::tr!("Annuler", "Cancel"))
                            .size(13.0)
                            .color(t.tertiary),
                    )
                    .frame(false),
                )
                .clicked()
            {
                cx.ai.cancel_plan(page_id);
                ui.ctx().request_repaint();
            }
        });
        return;
    }
    if let Some(plan) = cx.ai.plans.get(page_id) {
        let (mut add, mut go, mut again, mut drop) = (false, false, false, false);
        // What keeps « Valider et lancer » from starting the sessions; the steps can still
        // be added without starting anything.
        let start_block = plan_start_block(cx, folder_ok);
        egui::Frame::new()
            .fill(BLUE.gamma_multiply(0.05))
            .stroke(egui::Stroke::new(1.0, BLUE.gamma_multiply(0.25)))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(crate::tr!(
                        "Plan proposé par le maestro",
                        "Plan proposed by the maestro"
                    ))
                    .size(12.5)
                    .color(BLUE),
                );
                ui.add_space(4.0);
                for (i, s) in plan.iter().enumerate() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{}. {}", i + 1, s.title))
                                .size(13.5)
                                .color(t.text),
                        )
                        .wrap(),
                    );
                    let line = ui.add(
                        egui::Label::new(
                            RichText::new(plan_step_line(s)).size(12.0).color(t.tertiary),
                        )
                        .wrap(),
                    );
                    if !s.reason.is_empty() {
                        line.on_hover_text(&s.reason);
                    }
                    ui.add_space(4.0);
                }
                let (sum, unknown) = crate::maestro::total(plan);
                let total = match (sum, unknown) {
                    (0, _) => crate::tr!("Coût estimé : inconnu", "Estimated cost: unknown").to_string(),
                    (s, false) => crate::trf!("Coût estimé : ≈ {}", "Estimated cost: ≈ {}", crate::pricing::dollars(s)),
                    (s, true) => crate::trf!(
                        "Coût estimé : ≈ {} sans les étapes au modèle par défaut",
                        "Estimated cost: ≈ {} without the steps on a default model",
                        crate::pricing::dollars(s)
                    ),
                };
                ui.label(RichText::new(total).size(12.5).color(t.secondary)).on_hover_text(
                    crate::tr!(
                        "Au prix des API, pour une session typique de cette difficulté : un ordre de grandeur pour comparer, pas une facture. Avec un abonnement, cela se décompte de ses limites.",
                        "At API prices, for a typical session of that difficulty: a rough figure to compare, not a bill. With a subscription, it counts against its limits."
                    ),
                );
                // The maestro's sessions stop short of them (`RunRecord::person_ships`).
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::tr!(
                            "Ensuite, à vous : la fusion sur main, l'envoi sur GitHub et la publication d'une version.",
                            "Then, yours: merging into main, sending to GitHub and publishing a version."
                        ))
                        .size(12.0)
                        .color(t.tertiary),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if start_block.is_none() {
                        go = super::style::primary(
                            ui,
                            crate::tr!("Valider et lancer", "Approve and start"),
                        )
                        .on_hover_text(crate::tr!(
                            "Ajoute ces étapes, chacune avec l'IA et le modèle proposés, et lance tout de suite une session par IA, chacune dans sa copie du dossier : vous n'avez rien d'autre à valider. Le travail reste sur la branche dev : la fusion sur main, l'envoi sur GitHub et la publication d'une version restent à vous.",
                            "Adds these steps, each with the AI and model proposed, and starts one session per AI right away, each in its own copy of the folder: nothing else to approve. The work stays on the dev branch: merging into main, sending to GitHub and publishing a version stay yours."
                        ))
                        .clicked();
                    }
                    add = ui
                        .button(
                            RichText::new(if start_block.is_none() {
                                crate::trf!(
                                    "Ajouter sans lancer ({})",
                                    "Add without starting ({})",
                                    plan.len()
                                )
                            } else {
                                crate::trf!(
                                    "Ajouter aux étapes ({})",
                                    "Add to the steps ({})",
                                    plan.len()
                                )
                            })
                            .size(13.0),
                        )
                        .on_hover_text(crate::tr!(
                            "Chaque étape garde l'IA et le modèle proposés ; rien ne démarre.",
                            "Each step keeps the AI and model proposed; nothing starts."
                        ))
                        .clicked();
                    again = ui
                        .add(
                            egui::Button::new(
                                RichText::new(crate::tr!("Reproposer", "Propose again"))
                                    .size(13.0)
                                    .color(t.secondary),
                            )
                            .frame(false),
                        )
                        .clicked();
                    drop = ui
                        .add(
                            egui::Button::new(
                                RichText::new(crate::tr!("Ignorer", "Dismiss"))
                                    .size(13.0)
                                    .color(t.tertiary),
                            )
                            .frame(false),
                        )
                        .clicked();
                });
                if let Some(why) = start_block {
                    ui.add(
                        egui::Label::new(RichText::new(why).size(12.0).color(t.tertiary)).wrap(),
                    );
                }
            });
        if go {
            add = true;
            cx.actions.push(Action::LaunchPlan(page_id.to_string()));
        }
        if add {
            for s in plan {
                let id = cx.pr.add_step(&s.title, crate::project::SOURCE_ACCEPTED);
                if let Some(step) = cx.pr.steps.iter_mut().find(|x| x.id == id) {
                    step.agent = s.agent;
                    step.model = s.model.clone();
                    step.tier = Some(s.tier);
                }
            }
        }
        if add || drop {
            cx.ai.plans.remove(page_id);
        }
        if again && folder_ok {
            ask(ui, &cx.pr.goal);
        }
        return;
    }
    let ready = folder_ok && !cx.pr.goal.trim().is_empty();
    let r = ui
        .add_enabled_ui(ready, |ui| {
            action_link(ui, crate::tr!("Proposer un plan", "Propose a plan"))
        })
        .inner
        .on_hover_text(crate::tr!(
            "Le maestro lit le projet sans rien modifier et découpe l'objectif en étapes, chacune avec l'IA, le modèle et le coût estimé ; un clic sur « Valider et lancer » les met au travail.",
            "The maestro reads the project without changing anything and splits the goal into steps, each with its AI, model and estimated cost; one click on « Approve and start » sets them to work."
        ))
        .on_disabled_hover_text(if folder_ok {
            crate::tr!("Écrivez d'abord l'objectif", "Write the goal first")
        } else {
            crate::tr!("Indiquez d'abord le dossier du projet", "Set the project's folder first")
        });
    if r.clicked() && ready {
        ask(ui, &cx.pr.goal);
    }
}

/// The lessons a Lessons block shows, at most: the latest (the page adds them at its end).
const LESSONS_SHOWN: usize = 8;

/// The Lessons live block: what the project's « Leçons » page says (the lessons sessions
/// left, what the person wrote there), the latest ones, and a link to the page.
fn lessons_card(ui: &mut egui::Ui, cx: &mut Cx) -> f32 {
    let t = cx.t;
    let (page, lessons) = cx.lessons.clone();
    let n = lessons.len();
    card(ui, t, 0.0, |ui| {
        card_title(
            ui,
            crate::tr!("Leçons", "Lessons"),
            &if n > 0 { n.to_string() } else { String::new() },
            t,
        );
        if n == 0 {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tr!(
                        "Pas encore de leçon : chaque session autonome en laisse quelques-unes à la fin, pour les suivantes.",
                        "No lesson yet: each autonomous session leaves a few when it ends, for the next ones."
                    ))
                    .color(t.tertiary)
                    .italics(),
                )
                .wrap(),
            );
        }
        // The lessons that keep coming back first: the sessions keep learning them.
        for r in &cx.recurring {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("↻").size(TEXT).color(t.secondary));
                ui.vertical(|ui| {
                    let text = RichText::new(&r.text).size(TEXT).color(t.text);
                    ui.add(egui::Label::new(text).wrap());
                    ui.label(
                        RichText::new(crate::trf!(
                            "Revient dans {} sessions",
                            "Back in {} sessions",
                            r.sessions
                        ))
                        .size(super::style::SMALL)
                        .color(t.secondary),
                    );
                    lesson_skill_offer(ui, cx.pr, cx.actions, cx.page_id, r, t);
                });
            });
            ui.add_space(4.0);
        }
        if !cx.recurring.is_empty() && n > 0 {
            card_rule(ui, t);
            ui.add_space(4.0);
        }
        for lesson in lessons
            .iter()
            .skip(n.saturating_sub(LESSONS_SHOWN))
            .filter(|l| !cx.recurring.iter().any(|r| r.text == **l))
        {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").size(TEXT).color(t.tertiary));
                ui.add(egui::Label::new(RichText::new(lesson).size(TEXT).color(t.text)).wrap());
            });
            ui.add_space(2.0);
        }
        if let Some(page) = page {
            ui.add_space(4.0);
            let label = if n > LESSONS_SHOWN {
                crate::trf!(
                    "Toutes les leçons ({})",
                    "All the lessons ({})",
                    n
                )
            } else {
                crate::tr!("Ouvrir la page Leçons", "Open the Lessons page").to_string()
            };
            if link(ui, &label) {
                cx.actions.push(Action::Open(page));
            }
        }
    })
}

/// Under a recurring lesson: the offer to make it a skill of the project, to accept or refuse,
/// or the answer given, which can be taken back. Accepted, the skill is written for this
/// project (`Action::LessonSkill`); taken back, it is removed.
fn lesson_skill_offer(
    ui: &mut egui::Ui,
    pr: &mut Project,
    actions: &mut Vec<Action>,
    page_id: &str,
    r: &crate::model::RecurringLesson,
    t: &Tone,
) {
    let small = |s: &str| {
        RichText::new(s)
            .size(super::style::SMALL)
            .color(t.secondary)
    };
    match pr.lesson_skill(&r.blocks) {
        None => {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(small(crate::tr!(
                    "En faire un skill du projet ? Les sessions le liront au lieu de le réapprendre.",
                    "Make it a skill of the project? Sessions will read it instead of learning it again."
                )))
                .wrap(),
            );
            ui.horizontal(|ui| {
                let yes = action_link(ui, crate::tr!("Créer le skill", "Create the skill"))
                    .on_hover_text(crate::tr!(
                        "Le skill sera écrit pour ce projet seulement, après la vérification de sécurité.",
                        "The skill will be written for this project only, after the security check."
                    ));
                if yes.clicked() {
                    pr.choose_lesson_skill(&r.blocks, Some(true));
                    actions.push(Action::LessonSkill(page_id.to_string(), r.clone(), true));
                }
                if link(ui, crate::tr!("Non merci", "No thanks")) {
                    pr.choose_lesson_skill(&r.blocks, Some(false));
                }
            });
        }
        Some(accepted) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(small(if accepted {
                    crate::tr!(
                        "Skill accepté : il sera écrit pour ce projet.",
                        "Skill accepted: it will be written for this project."
                    )
                } else {
                    crate::tr!(
                        "Pas de skill pour cette leçon.",
                        "No skill for this lesson."
                    )
                }));
                let undo = if accepted {
                    crate::tr!("Annuler", "Undo")
                } else {
                    crate::tr!("Proposer de nouveau", "Offer again")
                };
                if link(ui, undo) {
                    pr.choose_lesson_skill(&r.blocks, None);
                    if accepted {
                        actions.push(Action::LessonSkill(page_id.to_string(), r.clone(), false));
                    }
                }
            });
        }
    }
}

/// The Activity live block: what happens on the project, in one card. The AIs' questions
/// first when some wait, then starting a session, the sessions, the latest reports and the
/// team's discussion.
fn activity_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let t = cx.t;
    card(ui, t, extra, |ui| {
        if answered_questions(cx.questions).next().is_some() {
            questions_card(ui, cx, 0.0, true);
            card_rule(ui, t);
            ui.add_space(4.0);
        }
        // Starting a new session is an action of the sessions' title (`sessions_card`).
        // The tour presents the sessions here when they are in this block.
        let top = ui.cursor().min;
        sessions_card(ui, cx, 0.0, true);
        let w = ui.available_width();
        super::tutorial::mark(
            ui,
            "card:sessions",
            egui::Rect::from_min_max(top, egui::pos2(top.x + w, ui.cursor().min.y)),
        );
        card_rule(ui, t);
        ui.add_space(4.0);
        reports_section(ui, cx);
        card_rule(ui, t);
        ui.add_space(4.0);
        discussion_section(ui, cx);
    })
}

/// The project's latest reports (« Rapports des IA › <project> »), each opening its page.
fn reports_section(ui: &mut egui::Ui, cx: &mut Cx) {
    let t = cx.t;
    let (shelf, reports) = match &cx.reports {
        Some((shelf, r)) => (Some(shelf.clone()), r.clone()),
        None => (None, vec![]),
    };
    card_title(ui, crate::tr!("Rapports", "Reports"), "", t);
    if reports.is_empty() {
        ui.label(
            RichText::new(crate::tr!(
                "Pas encore de rapport : chaque session autonome en écrit un à la fin.",
                "No report yet: each autonomous session writes one when it ends."
            ))
            .color(t.tertiary)
            .italics(),
        );
    }
    for (id, title, day) in &reports {
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 90.0).max(80.0);
            let r = ui
                .scope(|ui| {
                    ui.set_max_width(w);
                    ui.add(
                        egui::Label::new(RichText::new(title).size(TEXT).color(t.text))
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                })
                .inner
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.clicked() {
                cx.actions.push(Action::Open(id.clone()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(day).size(12.0).color(t.tertiary));
            });
        });
        ui.add_space(2.0);
    }
    if let Some(shelf) = shelf
        && !reports.is_empty()
    {
        ui.add_space(4.0);
        if link(ui, crate::tr!("Tous les rapports", "All the reports")) {
            cx.actions.push(Action::Open(shelf));
        }
    }
}

/// The team's latest messages on the project, and a link to the side panel to write.
fn discussion_section(ui: &mut egui::Ui, cx: &mut Cx) {
    let t = cx.t;
    let n = cx.chat.len();
    card_title(
        ui,
        crate::tr!("Discussion", "Discussion"),
        &if n > 0 { n.to_string() } else { String::new() },
        t,
    );
    if n == 0 {
        ui.label(
            RichText::new(crate::tr!("Pas encore de message.", "No message yet."))
                .color(t.tertiary)
                .italics(),
        );
    }
    for m in cx.chat.iter().skip(n.saturating_sub(3)) {
        let name = m.author_name(&cx.pr.members);
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).font(semibold(13.0)).color(t.text));
            ui.label(RichText::new(relative_time(m.at)).size(11.5).color(t.tertiary));
        });
        let first = m.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        ui.add(egui::Label::new(RichText::new(first).size(13.5).color(t.secondary)).truncate());
        ui.add_space(4.0);
    }
    ui.add_space(2.0);
    let label = if n == 0 {
        crate::tr!("Écrire à l'équipe…", "Write to the team…")
    } else {
        crate::tr!("Ouvrir la discussion…", "Open the discussion…")
    };
    // A button, not a grey line that reads like a hint; its border lines up with the column.
    if super::style::secondary(ui, label).clicked() {
        cx.actions.push(Action::OpenDiscussion);
    }
}

/// Whether the project's page has « Relecture du code »: the Git module is on and the
/// folder has tests, what lets a simplification be checked to change nothing.
fn offers_code_review(pr: &Project) -> bool {
    !pr.read_only && pr.has_module(Module::Git) && crate::verify::detected_tests(&pr.folder)
}

/// « Relecture du code », under `anchor` (the head's « … » button), opened with `open`:
/// says what the review is and what the code measures, without AI.
fn code_review_popup(
    anchor: &egui::Response,
    open: bool,
    t: &Tone,
    folder: &str,
    steps: (&mut super::ai_fill::AiJobs, &str, &[String]),
) {
    // A click inside, such as on the scroll bar, must not close it.
    let popup = egui::Popup::from_response(anchor)
        .id(anchor.id.with("code-review"))
        .kind(egui::PopupKind::Menu)
        .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    popup.show(|ui| {
        ui.set_width(380.0);
        ui.label(
            RichText::new(crate::tr!("Relecture du code", "Code review"))
                .font(semibold(14.0))
                .color(t.text),
        );
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Chercher comment simplifier le code sans changer ce qu'il fait. Les simplifications trouvées sont classées par gain et risque ; vous pouvez les proposer comme tâches.",
                    "Looking for ways to simplify the code without changing what it does. The simplifications found are ranked by gain and risk; you can propose them as tasks."
                ))
                .size(12.5)
                .color(t.secondary),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.separator();
        let ctx = ui.ctx().clone();
        match crate::measure::of_folder(folder, move || ctx.request_repaint()) {
            Some(m) => {
                let height = ui.ctx().content_rect().height() * 0.6;
                // Else the popup keeps the few lines of height it had while measuring.
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .min_scrolled_height(height)
                    .show(ui, |ui| {
                        code_measures(ui, t, &m);
                        linter_warnings(ui, t, folder);
                        ai_review(ui, t, folder, &m, steps);
                    });
            }
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(crate::tr!("Mesure du code…", "Measuring the code…"))
                            .size(12.5)
                            .color(t.secondary),
                    );
                });
            }
        }
    });
}

/// The rows shown in each list of the code's measures.
const MEASURED_ROWS: usize = 5;

fn measure_note(ui: &mut egui::Ui, t: &Tone, text: impl Into<String>) {
    let text = RichText::new(text).size(12.0).color(t.tertiary);
    ui.add(egui::Label::new(text).wrap());
}

fn measure_title(ui: &mut egui::Ui, t: &Tone, text: impl Into<String>) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(semibold(12.5)).color(t.text));
}

/// One line of a list, cut off when too long; `more` shows on hover.
fn measure_row(ui: &mut egui::Ui, t: &Tone, text: String, more: String) {
    let text = RichText::new(text)
        .font(FontId::monospace(11.5))
        .color(t.secondary);
    ui.add(egui::Label::new(text).truncate())
        .on_hover_text(more);
}

/// What was measured: the longest files and functions, the copied code and the
/// dependencies without use.
fn code_measures(ui: &mut egui::Ui, t: &Tone, m: &crate::measure::Measures) {
    if m.files.is_empty() {
        measure_note(
            ui,
            t,
            crate::tr!("Aucun fichier de code mesuré.", "No code file measured."),
        );
    } else {
        measure_note(
            ui,
            t,
            crate::trf!(
                "Fichiers de code : {} · lignes : {} · fonctions repérées : {}",
                "Code files: {} · lines: {} · functions found: {}",
                m.files.len(),
                m.lines(),
                m.functions.len()
            ),
        );
    }
    if !m.files.is_empty() {
        measure_note(
            ui,
            t,
            crate::trf!(
                "Coût estimé d'une relecture par une IA : {} tokens pour tout le code (ordre de grandeur, avant tout lancement).",
                "Estimated cost of an AI review: {} tokens for all the code (rough, before any launch).",
                crate::measure::estimate::range(m.lines())
            ),
        );
    }
    code_parts(ui, t, &m.parts);
    code_lengths(ui, t, m);
    code_copies(ui, t, m);
    unused_dependencies(ui, t, &m.dependencies);
    if m.left_out > 0 {
        ui.add_space(4.0);
        measure_note(
            ui,
            t,
            crate::trf!(
                "Fichiers laissés de côté (trop gros ou produits automatiquement) : {}",
                "Files left out (too big or generated): {}",
                m.left_out
            ),
        );
    }
}

/// The modules shown of a large project; the others are listed on hover.
const SHOWN_PARTS: usize = 10;

/// The files named on hovering a module.
const HOVERED_FILES: usize = 20;

/// A large project: the review proposed module by module, and what each one holds.
fn code_parts(ui: &mut egui::Ui, t: &Tone, parts: &[crate::measure::Part]) {
    if parts.is_empty() {
        return;
    }
    measure_title(
        ui,
        t,
        crate::trf!(
            "Relecture module par module proposée ({} modules)",
            "Review module by module proposed ({} modules)",
            parts.len()
        ),
    );
    measure_note(
        ui,
        t,
        crate::trf!(
            "Ce projet dépasse {} lignes de code : mieux vaut le relire un module à la fois. Le découpage suit les dossiers.",
            "This project is over {} lines of code: better to review it one module at a time. The cut follows the folders.",
            crate::measure::LARGE_PROJECT
        ),
    );
    for p in parts.iter().take(SHOWN_PARTS) {
        let text = format!(
            "{:>5}  {}  ~{} tok",
            p.lines,
            part_name(p),
            crate::measure::estimate::range(p.lines)
        );
        let mut files: Vec<String> = p.files.iter().take(HOVERED_FILES).cloned().collect();
        if p.files.len() > HOVERED_FILES {
            files.push(crate::trf!(
                "et {} de plus",
                "and {} more",
                p.files.len() - HOVERED_FILES
            ));
        }
        measure_row(ui, t, text, files.join("\n"));
    }
    if parts.len() > SHOWN_PARTS {
        let rest: Vec<String> = parts[SHOWN_PARTS..]
            .iter()
            .map(|p| format!("{:>5}  {}", p.lines, part_name(p)))
            .collect();
        let more = crate::trf!("et {} de plus", "and {} more", parts.len() - SHOWN_PARTS);
        measure_row(ui, t, more, rest.join("\n"));
    }
}

/// A module's name: its folder, and what of it when it isn't the whole.
fn part_name(p: &crate::measure::Part) -> String {
    let mut name = if p.folder.is_empty() {
        crate::tr!("Racine du projet", "Project root").to_string()
    } else {
        format!("{}/", p.folder)
    };
    if p.direct {
        name.push_str(crate::tr!(" (hors sous-dossiers)", " (without subfolders)"));
    }
    if let Some((n, count)) = p.slice {
        name.push_str(&format!("  {n}/{count}"));
    }
    name
}

fn code_lengths(ui: &mut egui::Ui, t: &Tone, m: &crate::measure::Measures) {
    use crate::measure::{LONG_FILE, LONG_FUNCTION};
    // The length first, so a long path is the part cut off.
    if !m.files.is_empty() {
        measure_title(
            ui,
            t,
            crate::trf!(
                "Fichiers les plus longs ({} de plus de {} lignes)",
                "Longest files ({} over {} lines)",
                m.long_files(),
                LONG_FILE
            ),
        );
        for f in m.files.iter().take(MEASURED_ROWS) {
            let text = format!("{:>5}  {}", f.lines, f.path);
            measure_row(ui, t, text, f.path.clone());
        }
    }
    if !m.functions.is_empty() {
        measure_title(
            ui,
            t,
            crate::trf!(
                "Fonctions les plus longues ({} de plus de {} lignes)",
                "Longest functions ({} over {} lines)",
                m.long_functions(),
                LONG_FUNCTION
            ),
        );
        for f in m.functions.iter().take(MEASURED_ROWS) {
            let file = f.path.rsplit('/').next().unwrap_or(&f.path);
            let text = format!("{:>5}  {}  ·  {file}", f.lines, f.name);
            measure_row(ui, t, text, format!("{}:{}", f.path, f.line));
        }
    }
    ui.add_space(4.0);
    measure_note(
        ui,
        t,
        crate::tr!(
            "Longueurs en lignes ; les fonctions sont repérées dans le texte, sans compiler.",
            "Lengths in lines; functions are found in the text, without compiling."
        ),
    );
}

/// The copied blocks with the most lines to spare.
fn code_copies(ui: &mut egui::Ui, t: &Tone, m: &crate::measure::Measures) {
    if m.files.is_empty() {
        return;
    }
    measure_title(
        ui,
        t,
        crate::trf!(
            "Code répété (blocs : {} · lignes en trop : {})",
            "Copied code (blocks: {} · lines to spare: {})",
            m.duplicates.len(),
            m.copied_lines()
        ),
    );
    for d in m.duplicates.iter().take(MEASURED_ROWS) {
        let mut files: Vec<&str> = d
            .places
            .iter()
            .map(|p| p.path.rsplit('/').next().unwrap_or(&p.path))
            .collect();
        files.dedup();
        let text = format!("{:>5}  ×{}  {}", d.lines, d.places.len(), files.join(", "));
        let places: Vec<String> = d
            .places
            .iter()
            .map(|p| format!("{}:{}-{}", p.path, p.line, p.end))
            .collect();
        measure_row(ui, t, text, places.join("\n"));
    }
    ui.add_space(4.0);
    measure_note(
        ui,
        t,
        crate::trf!(
            "Au moins {} lignes identiques, sans compter les lignes vides, les commentaires, les accolades seules et les imports. Une copie aux noms changés n'est pas repérée.",
            "At least {} identical lines, not counting blank lines, comments, lone braces and imports. A copy with renamed names isn't found.",
            crate::measure::COPY_LINES
        ),
    );
}

fn unused_dependencies(ui: &mut egui::Ui, t: &Tone, d: &crate::measure::Dependencies) {
    measure_title(
        ui,
        t,
        crate::trf!(
            "Dépendances sans usage trouvé : {}",
            "Dependencies with no use found: {}",
            d.unused.len()
        ),
    );
    if d.checked.is_empty() {
        measure_note(
            ui,
            t,
            crate::tr!(
                "Non vérifiées : seuls Cargo (Cargo.toml) et npm (package.json) le sont.",
                "Not checked: only Cargo (Cargo.toml) and npm (package.json) are."
            ),
        );
        return;
    }
    for u in d.unused.iter().take(MEASURED_ROWS) {
        let text = format!("{}  ·  {}", u.name, u.manifest);
        measure_row(ui, t, text.clone(), text);
    }
    // All of them on hover: each one may be removed.
    if d.unused.len() > MEASURED_ROWS {
        let rest: Vec<String> = d.unused[MEASURED_ROWS..]
            .iter()
            .map(|u| format!("{}  ·  {}", u.name, u.manifest))
            .collect();
        let more = crate::trf!(
            "et {} de plus",
            "and {} more",
            d.unused.len() - MEASURED_ROWS
        );
        measure_row(ui, t, more, rest.join("\n"));
    }
    measure_note(
        ui,
        t,
        crate::trf!(
            "Fichiers vérifiés : {}. À confirmer avant de retirer une dépendance : un outil ou un module chargé sans être nommé dans le code peut apparaître ici. Les dépendances de développement npm ne sont pas vérifiées.",
            "Files checked: {}. Confirm before removing a dependency: a tool or a plugin loaded without being named in the code may be listed. npm development dependencies aren't checked.",
            d.checked.join(", ")
        ),
    );
}

/// The review by an AI, read-only, started on a click from the measures (and the linter's
/// warnings when they were collected). It only gives its list: nothing is changed.
fn ai_review(
    ui: &mut egui::Ui,
    t: &Tone,
    folder: &str,
    m: &std::sync::Arc<crate::measure::Measures>,
    steps: (&mut super::ai_fill::AiJobs, &str, &[String]),
) {
    let (ai, page_id, existing) = steps;
    use crate::measure::{lint, session};
    measure_title(ui, t, crate::tr!("Relecture par une IA", "AI review"));
    let answer = match session::state(folder) {
        session::State::Running => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(crate::tr!(
                        "Relecture en cours, souvent plusieurs minutes…",
                        "Review running, often for several minutes…"
                    ))
                    .size(12.5)
                    .color(t.secondary),
                );
            });
            return;
        }
        session::State::NotRun => None,
        session::State::Done(answer) => Some(answer),
    };
    match answer.as_deref() {
        Some(Ok(review)) => {
            measure_note(
                ui,
                t,
                crate::trf!("Relecture par {}", "Reviewed by {}", review.ai),
            );
            if review.ranked.is_empty() {
                // The AI ignored the format: show what it wrote.
                ui.add(
                    egui::Label::new(RichText::new(&review.text).size(12.0).color(t.secondary))
                        .wrap(),
                );
            }
            for (i, s) in review.ranked.iter().enumerate() {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{}. {}", i + 1, s.title))
                            .size(13.0)
                            .strong()
                            .color(t.text),
                    )
                    .wrap(),
                );
                let line = crate::trf!(
                    "Gain {} · risque {} · {}",
                    "Gain {} · risk {} · {}",
                    s.gain.label(),
                    s.risk.label(),
                    s.place
                );
                measure_note(ui, t, line);
                ui.add(egui::Label::new(RichText::new(&s.change).size(12.0).color(t.secondary)).wrap());
            }
            if !review.ranked.is_empty() {
                ui.add_space(4.0);
                let n = review.ranked.len();
                let label = crate::trf!("Proposer comme tâches ({n})", "Propose as tasks ({n})");
                if super::style::secondary(ui, &label)
                    .on_hover_text(crate::tr!(
                        "Les ajoute aux tâches proposées par une IA : vous cochez celles à garder, rien n'est ajouté sans votre clic.",
                        "Adds them to the tasks proposed by an AI: you tick the ones to keep, nothing is added without your click."
                    ))
                    .clicked()
                {
                    let titles = crate::measure::rank::step_titles(&review.ranked);
                    let list = ai.proposals.entry(page_id.to_string()).or_default();
                    super::ai_fill::merge_proposals(list, existing, titles);
                    if list.is_empty() {
                        ai.proposals.remove(page_id);
                    }
                    ui.ctx().request_repaint();
                }
                measure_note(
                    ui,
                    t,
                    crate::tr!(
                        "Elles apparaissent dans l'encadré Tâches du projet.",
                        "They appear in the project's Tasks box."
                    )
                    .to_string(),
                );
            }
        }
        Some(Err(why)) => {
            let text = crate::trf!("La relecture a échoué : {}", "The review failed: {}", why);
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.secondary)).wrap());
        }
        None => {}
    }
    ui.add_space(4.0);
    let label = if answer.is_some() {
        crate::tr!("Relancer la relecture", "Run the review again")
    } else {
        crate::tr!("Lancer la relecture", "Start the review")
    };
    if super::style::secondary(ui, label).clicked() {
        let report = match lint::state(folder) {
            lint::State::Done(r) => Some(r),
            _ => None,
        };
        let ctx = ui.ctx().clone();
        session::start(folder, m.clone(), report, move || ctx.request_repaint());
        ui.ctx().request_repaint();
    }
    measure_note(
        ui,
        t,
        crate::trf!(
            "Une IA lit le code, sans rien modifier (lecture seule, sans commande qui écrit), et propose des simplifications. Coût estimé : {} tokens.",
            "An AI reads the code without changing anything (read-only, no command that writes) and proposes simplifications. Estimated cost: {} tokens.",
            crate::measure::estimate::range(m.lines())
        ),
    );
}

/// The linter's warnings, run on a click only: unlike the other measures, it runs code.
fn linter_warnings(ui: &mut egui::Ui, t: &Tone, folder: &str) {
    use crate::measure::lint::{self, State};
    measure_title(
        ui,
        t,
        crate::tr!("Avertissements du linter", "Linter warnings"),
    );
    let report = match lint::state(folder) {
        State::Running => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(crate::tr!(
                        "Linter en cours, parfois plusieurs minutes…",
                        "Linter running, sometimes for several minutes…"
                    ))
                    .size(12.5)
                    .color(t.secondary),
                );
            });
            return;
        }
        State::NotRun => None,
        State::Done(report) => Some(report),
    };
    if let Some(report) = &report {
        linter_report(ui, t, report);
    }
    ui.add_space(4.0);
    let label = if report.is_some() {
        crate::tr!("Relancer le linter", "Run the linter again")
    } else {
        crate::tr!("Lancer le linter", "Run the linter")
    };
    if super::style::secondary(ui, label).clicked() {
        let ctx = ui.ctx().clone();
        lint::start(folder, move || ctx.request_repaint());
        ui.ctx().request_repaint();
    }
    measure_note(
        ui,
        t,
        crate::tr!(
            "Clippy, ESLint ou Ruff, s'ils sont installés. Cela peut exécuter du code du projet sur cet ordinateur (scripts de compilation, configuration d'ESLint). Aucune correction n'est appliquée.",
            "Clippy, ESLint or Ruff, when installed. This may run the project's code on this computer (build scripts, ESLint's configuration). No fix is applied."
        ),
    );
}

/// For each linter run, how many warnings it gave and the first ones.
fn linter_report(ui: &mut egui::Ui, t: &Tone, report: &crate::measure::lint::Report) {
    if report.runs.is_empty() && report.skipped.is_empty() {
        measure_note(
            ui,
            t,
            crate::tr!(
                "Aucun linter pris en charge à la racine du projet (Cargo, npm, Python).",
                "No supported linter at the project's root (Cargo, npm, Python)."
            ),
        );
    }
    for run in &report.runs {
        let errors = run.warnings.iter().filter(|w| w.error).count();
        // Nothing to count when it couldn't give its list.
        if run.failure.is_none() || !run.warnings.is_empty() {
            measure_note(
                ui,
                t,
                crate::trf!(
                    "{} · avertissements : {} · erreurs : {}",
                    "{} · warnings: {} · errors: {}",
                    run.linter.name(),
                    run.warnings.len() - errors,
                    errors
                ),
            );
        }
        if let Some(why) = &run.failure {
            let text = format!("{} : {why}", run.linter.name());
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(t.secondary)).wrap());
        }
        for w in run.warnings.iter().take(MEASURED_ROWS) {
            let file = w.path.rsplit('/').next().unwrap_or(&w.path);
            let rule = if w.rule.is_empty() {
                &w.message
            } else {
                &w.rule
            };
            let text = format!("{file}:{}  {rule}", w.line);
            measure_row(
                ui,
                t,
                text,
                format!("{}:{}\n{}\n{}", w.path, w.line, w.rule, w.message),
            );
        }
        if run.warnings.len() > MEASURED_ROWS {
            measure_note(
                ui,
                t,
                crate::trf!(
                    "et {} de plus",
                    "and {} more",
                    run.warnings.len() - MEASURED_ROWS
                ),
            );
        }
    }
    for skipped in &report.skipped {
        measure_note(ui, t, skipped.clone());
    }
}

/// What « Lancer une IA » starts when some open steps are entrusted to other AIs: the AI
/// starting (None: the one Orchestra picks at the start) with how many steps it may take,
/// and the AIs left waiting with theirs. None: one session covers every open step.
struct LaunchSplit {
    starter: Option<crate::auto::Agent>,
    covered: usize,
    left: Vec<(crate::auto::Agent, usize)>,
}

/// `me`: the person (`ProjectMember::id`); steps given to another member aren't counted.
fn launch_split(pr: &Project, me: &str) -> Option<LaunchSplit> {
    let (computer, now) = (crate::store::computer_id(), crate::model::now_ms());
    let plan = pr.launch_plan(&computer, me, now);
    let prefs = pr.launch.as_ref();
    // The AI of the free steps: the one kept in the launch settings, unless Orchestra picks.
    let free_ai = match prefs {
        Some(l) if !l.auto_agent => Some(l.agent.unwrap_or(crate::auto::Agent::ClaudeCode)),
        _ => None,
    };
    let starter = pr.next_step_as(&computer, Some(me), now)?.agent.or(free_ai);
    let mut covered = 0;
    let mut left = Vec::new();
    for (a, n) in plan {
        match a {
            None => covered += n,
            Some(a) if Some(a) == starter => covered += n,
            Some(a) => left.push((a, n)),
        }
    }
    (!left.is_empty()).then_some(LaunchSplit { starter, covered, left })
}

/// The popup of « Lancer une IA » for a `LaunchSplit`. Some(true): a session per AI;
/// Some(false): the first one alone; None: nothing yet.
fn launch_split_ui(ui: &mut egui::Ui, split: &LaunchSplit, t: &Tone) -> Option<bool> {
    let who = split.starter.map_or(
        crate::tr!("L'IA choisie par Orchestra", "The AI Orchestra picks").to_string(),
        |a| a.label().to_string(),
    );
    ui.label(
        RichText::new(crate::tr!("Une session par IA", "One session per AI"))
            .font(semibold(14.0))
            .color(t.text),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new(crate::trf!(
            "▶ {who} : {} tâche(s), les siennes et les tâches libres",
            "▶ {who}: {} task(s), its own and the free ones",
            split.covered
        ))
        .size(12.5)
        .color(t.secondary),
    );
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new(crate::tr!(
                "Confiées à une autre IA, ces tâches ont leur propre session, en parallèle, chacune dans sa copie :",
                "Entrusted to another AI, these tasks get its own session, in parallel, each in its own copy:"
            ))
            .size(12.5)
            .color(t.secondary),
        )
        .wrap(),
    );
    for (a, n) in &split.left {
        ui.label(
            RichText::new(crate::trf!("▶ {} : {n} tâche(s)", "▶ {}: {n} task(s)", a.label()))
                .size(12.5)
                .color(t.tertiary),
        );
    }
    ui.add_space(6.0);
    let mut go = None;
    let n = split.left.len() + 1;
    ui.horizontal(|ui| {
        if super::style::primary(ui, &crate::trf!("Lancer les {n} sessions", "Start the {n} sessions"))
            .clicked()
        {
            go = Some(true);
        }
        let alone = match split.starter {
            Some(a) => crate::trf!("Seulement {}", "Only {}", a.label()),
            None => crate::tr!("Seulement la première", "Only the first").to_string(),
        };
        if ui.button(alone).clicked() {
            go = Some(false);
        }
        if ui.button(crate::tr!("Annuler", "Cancel")).clicked() {
            ui.close();
        }
    });
    if go.is_some() {
        ui.close();
    }
    go
}

/// What keeps « Lancer une IA » greyed out.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LaunchBlock {
    NoAi,
    NoFolder,
    NoStep,
    /// There are steps, all of them finished.
    AllDone,
}

impl LaunchBlock {
    fn why(self) -> &'static str {
        match self {
            LaunchBlock::NoAi => crate::tr!(
                "Pour lancer une IA, branchez d'abord Claude Code (Paramètres › IA).",
                "To start an AI, plug in Claude Code first (Settings › AI)."
            ),
            LaunchBlock::NoFolder => crate::tr!(
                "Pour lancer une IA, indiquez d'abord le dossier du projet.",
                "To start an AI, set the project's folder first."
            ),
            LaunchBlock::NoStep => crate::tr!(
                "Pour lancer une IA, ajoutez d'abord une tâche : elle les prend une à une.",
                "To start an AI, add a task first: it takes them one by one."
            ),
            LaunchBlock::AllDone => crate::tr!(
                "Toutes les tâches sont terminées : ajoutez-en une pour relancer une IA.",
                "All tasks are finished: add one to start an AI again."
            ),
        }
    }
}

/// The first thing missing to start an AI on this project, if any. The endless mode
/// needs no open step.
fn launch_block(can_launch: bool, folder_ok: bool, pr: &Project) -> Option<LaunchBlock> {
    let open = pr.steps.iter().any(|s| s.status != StepStatus::Done);
    let endless = pr.launch.as_ref().is_some_and(|l| l.endless);
    if !can_launch {
        Some(LaunchBlock::NoAi)
    } else if !folder_ok {
        Some(LaunchBlock::NoFolder)
    } else if open || endless {
        None
    } else if pr.steps.is_empty() {
        Some(LaunchBlock::NoStep)
    } else {
        Some(LaunchBlock::AllDone)
    }
}

/// Room kept at the end of a step's row for its « Lancer » button.
const STEP_LAUNCH_W: f32 = 60.0;
/// The same for the longer « Lancer avec mon IA ».
const MY_STEP_LAUNCH_W: f32 = 132.0;

/// What keeps a step's « Lancer » greyed out, said on hover.
fn step_launch_block(
    can_launch: bool,
    folder_ok: bool,
    held_elsewhere: bool,
) -> Option<&'static str> {
    if held_elsewhere {
        Some(crate::tr!(
            "Une IA d'un autre ordinateur a réservé cette tâche.",
            "An AI on another computer has reserved this task."
        ))
    } else if !can_launch {
        Some(LaunchBlock::NoAi.why())
    } else if !folder_ok {
        Some(LaunchBlock::NoFolder.why())
    } else {
        None
    }
}

/// The reason under the greyed button, in the head's « … » menu; when a step is what is
/// missing, with the way to add one. True when that is asked.
fn launch_block_line(ui: &mut egui::Ui, block: LaunchBlock, t: &Tone) -> bool {
    let mut add = false;
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.add(egui::Label::new(RichText::new(block.why()).size(12.5).color(t.secondary)).wrap());
        if matches!(block, LaunchBlock::NoStep | LaunchBlock::AllDone) {
            add = action_link(ui, crate::tr!("+ Ajouter une tâche", "+ Add a task")).clicked();
        }
    });
    add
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

/// Opens the « Ajouter une étape » field of this project's Steps card and brings it into view.
fn open_new_step(ctx: &egui::Context, page_id: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique(("adding-step", page_id)), true);
        d.insert_temp(steps_scroll_key(page_id), true);
    });
}

/// A module's name and what it shows, in the « Modules » menu.
fn module_texts(module: Module) -> (&'static str, &'static str) {
    match module {
        Module::Git => (
            crate::tr!("Git", "Git"),
            crate::tr!(
                "Les onglets Versions et Veille CVE, et la veille automatique.",
                "The Versions and CVE watch tabs, and the automatic watch."
            ),
        ),
        Module::Terminal => (
            crate::tr!("Terminal", "Terminal"),
            crate::tr!(
                "La carte pour ouvrir une session dans le terminal, et la reprise d'une session.",
                "The card to open a session in the terminal, and resuming a session."
            ),
        ),
        Module::Autonomous => (
            crate::tr!("Sessions autonomes", "Autonomous sessions"),
            crate::tr!(
                "Lancer une IA qui travaille seule, sur le projet ou sur une tâche, et la veille automatique.",
                "Starting an AI that works on its own, on the project or on a task, and the automatic watch."
            ),
        ),
        Module::Budget => (
            crate::tr!("Budget", "Budget"),
            crate::tr!(
                "Les tokens et le coût estimé du projet et de ses sessions.",
                "The tokens and estimated cost of the project and its sessions."
            ),
        ),
        Module::Versions => (
            crate::tr!("Versions", "Versions"),
            crate::tr!("L'onglet Versions.", "The Versions tab."),
        ),
        Module::Craft => (
            crate::tr!("Apps Craft", "Crafting Apps"),
            crate::tr!(
                "Donner aux sessions autonomes les apps Craft activées dans Réglages → IA. Leurs outils alourdissent chaque session : désactivé d'office pour un projet de code.",
                "Giving the autonomous sessions the Crafting Apps switched on in Settings → AI. Their tools weigh on every session: off by default in a code project."
            ),
        ),
    }
}

/// « Modules », in a project's settings: one box per module, and the way back to the
/// defaults once a choice was made. Stays open on a click inside, to set several in a row.
fn modules_menu(ui: &mut egui::Ui, pr: &mut Project) {
    egui::containers::menu::SubMenuButton::new(crate::tr!("Modules", "Modules"))
        .config(
            egui::containers::menu::MenuConfig::new()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, |ui| {
            ui.set_min_width(220.0);
            // Read once per frame: for a code module without a choice, the folder is looked at.
            let git = pr.has_module(Module::Git);
            for module in Module::ALL {
                let (name, what) = module_texts(module);
                // The Versions tab only comes with Git (`project_tabs`): off without it.
                let needs_git = module == Module::Versions && !git;
                let mut on = !needs_git && pr.has_module(module);
                if ui
                    .add_enabled(!needs_git, egui::Checkbox::new(&mut on, name))
                    .on_hover_text(what)
                    .on_disabled_hover_text(crate::tr!(
                        "Demande le module Git.",
                        "Needs the Git module."
                    ))
                    .changed()
                {
                    pr.set_module(module, Some(on));
                }
            }
            // Only our own modules: the choice for one of a newer version is kept.
            let chosen = Module::ALL
                .iter()
                .any(|m| pr.module_choices.contains_key(m.key()));
            if chosen {
                ui.separator();
                if ui
                    .button(crate::tr!("Revenir à l'automatique", "Back to automatic"))
                    .on_hover_text(crate::tr!(
                        "Git, Terminal et Versions suivent le type du projet, Apps Craft est activé hors projet de code ; les autres sont activés.",
                        "Git, Terminal and Versions follow the project's type, Crafting Apps is on outside code projects; the others are on."
                    ))
                    .clicked()
                {
                    for module in Module::ALL {
                        pr.set_module(module, None);
                    }
                }
            }
        });
}

/// A project's settings in its page's « … » menu: Lecture seule, code or not, its modules,
/// Privé or Partagé. Sharing has effects beyond the project (sending, notice): the choice made is
/// returned in `share` for the caller to apply; so is a local copy, in `copy`.
pub(super) fn project_menu(
    ui: &mut egui::Ui,
    pr: &mut Project,
    share: &mut Option<bool>,
    copy: &mut bool,
) {
    let mut ro = pr.read_only;
    if ui
        .checkbox(&mut ro, crate::tr!("Lecture seule", "Read-only"))
        .on_hover_text(crate::tr!("Empêche de modifier ce projet et ses pages par erreur. Les IA peuvent toujours mettre à jour l'état des lieux et les tâches.", "Prevents editing this project and its pages by mistake. The AIs can still update the current state and the tasks."))
        .changed()
    {
        pr.read_only = ro;
    }
    // Code or not: detected from the folder, or forced here (the detection can be wrong).
    let detected = crate::project::detected_code(&pr.folder);
    let kind = if pr.code.unwrap_or(detected) {
        crate::tr!("Code", "Code")
    } else {
        crate::tr!("Sans code", "No code")
    };
    let label = if pr.code.is_some() {
        crate::trf!("Type : {kind}", "Type: {kind}")
    } else {
        crate::trf!("Type : {kind} (auto)", "Type: {kind} (auto)")
    };
    ui.add_enabled_ui(!pr.read_only, |ui| {
        ui.menu_button(label, |ui| {
            ui.set_min_width(220.0);
            let auto = crate::trf!(
                "Automatique (détecté : {})",
                "Automatic (detected: {})",
                if detected {
                    crate::tr!("code", "code")
                } else {
                    crate::tr!("sans code", "no code")
                }
            );
            for (choice, text) in [
                (None, auto.as_str()),
                (Some(true), crate::tr!("Projet de code", "Code project")),
                (Some(false), crate::tr!("Projet sans code", "Project without code")),
            ] {
                if ui.selectable_label(pr.code == choice, text).clicked() {
                    pr.code = choice;
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(crate::tr!(
            "Projet de code ou non : décide des modules code (Versions, veille, terminal) et de ce que l'IA regarde et répond. Détecté d'après le dossier (un dépôt Git compte comme du code) ; choisissez ici si la détection se trompe.",
            "Code project or not: decides the code modules (Versions, watch, terminal) and what the AI looks at and answers. Detected from the folder (a git repository counts as code); choose here if the detection is wrong."
        ));
        modules_menu(ui, pr);
    });
    let label = if pr.shared {
        crate::tr!("Visibilité : Partagé", "Visibility: Shared")
    } else {
        crate::tr!("Visibilité : Privé", "Visibility: Private")
    };
    ui.menu_button(label, |ui| {
        ui.set_min_width(240.0);
        if pr.shared {
            if ui.button(crate::tr!("Rendre privé", "Make private")).on_hover_text(crate::tr!("Le projet ne part plus chez les autres ; ils gardent leur copie.", "The project no longer goes to the others; they keep their copy.")).clicked() {
                *share = Some(false);
                ui.close();
            }
            if ui.button(crate::tr!("Garder une copie locale", "Keep a local copy")).on_hover_text(crate::tr!("Une copie privée qui ne suit plus le projet partagé.", "A private copy that no longer follows the shared project.")).clicked() {
                *copy = true;
                ui.close();
            }
        } else if ui.button(crate::tr!("Partager avec l'équipe", "Share with the team")).on_hover_text(crate::tr!("Le projet, ses pages et sa discussion partent par la collaboration branchée.", "The project, its pages and its discussion go through the collaboration you set up.")).clicked() {
            *share = Some(true);
            ui.close();
        }
    })
    .response
    .on_hover_text(crate::tr!("Seuls les projets partagés quittent cette machine (collaboration). Les autres restent privés.", "Only shared projects leave this computer (collaboration). The others stay private."));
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

/// The questions the AIs asked about this project (ask_human) and the person's answers:
/// those waiting first, answerable right here, as on the Orchestration page.
/// `bare`: without its card, as a section of the Activity block.
/// Those waiting are at the top of the page (`waiting_band`): only the answered ones here.
fn questions_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32, bare: bool) -> f32 {
    let t = cx.t;
    let msgs: Vec<&crate::model::InboxMsg> = answered_questions(cx.questions).collect();
    let mut sent = None;
    let h = card_or_bare(ui, t, extra, bare, |ui| {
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

fn summary_card(ui: &mut egui::Ui, cx: &mut Cx, folded_h: f32, extra: f32) -> f32 {
    let (page_id, pr, t) = (cx.page_id, &*cx.pr, cx.t);
    // ---- State of play: folded to ~8 lines unless unfolded.
    card(ui, t, extra, |ui| {
        let by = if pr.summary_by.is_empty() {
            String::new()
        } else {
            // « Claude Code », not the « claude-code » an AI signs with.
            format!("{} · {}", tool_label(&pr.summary_by), relative_time(pr.summary_updated))
        };
        card_title(ui, crate::tr!("État des lieux", "Current state"), &by, t);
        if cx.ai.filling(page_id) {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "L'IA lit le projet et écrit l'état des lieux…",
                        "The AI is reading the project and writing its state…"
                    ))
                    .size(13.0)
                    .color(t.secondary),
                );
            });
            ui.add_space(4.0);
        }
        if pr.summary.trim().is_empty() {
            if !cx.ai.filling(page_id) {
                ui.label(RichText::new(crate::tr!("Pas encore écrit. Choisissez « Remplir avec l'IA » dans le menu « … » en haut, ou demandez à votre IA : « fais l'état des lieux de ce projet dans le tableau de bord ».", "Not written yet. Pick « Fill in with the AI » in the « … » menu at the top, or ask your AI: « write the current state of this project in the dashboard ».")).color(t.tertiary).italics());
            }
        } else {
            summary_text(ui, page_id, pr, folded_h, cx.ai.filling(page_id), t);
        }
        decisions_section(ui, page_id, &pr.decisions, t);
    })
}

/// The decisions noted by the AIs (`add_decision`), under the state of play: a folded
/// line « Décisions (n) » that unfolds to the list, newest first, read only.
fn decisions_section(ui: &mut egui::Ui, page_id: &str, all: &[crate::project::Decision], t: &Tone) {
    if all.is_empty() {
        return;
    }
    card_rule(ui, t);
    let key = ("decisions-open", page_id);
    let open = flag(ui, key);
    let label = format!(
        "{} ({}) {}",
        crate::tr!("Décisions", "Decisions"),
        all.len(),
        if open { "▴" } else { "▾" }
    );
    if link(ui, &label) {
        toggle_flag(ui, key);
    }
    if !open {
        return;
    }
    ui.add_space(4.0);
    let mut sorted: Vec<&crate::project::Decision> = all.iter().collect();
    sorted.sort_by(|a, b| b.at.cmp(&a.at));
    let w = 760.0f32.min(ui.available_width());
    for (i, d) in sorted.into_iter().enumerate() {
        if i > 0 {
            ui.add_space(8.0);
        }
        ui.scope(|ui| {
            ui.set_max_width(w);
            let meta = [crate::auto::local_day(d.at), d.author.clone(), d.ai.clone()]
                .into_iter()
                .filter(|x| !x.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            ui.label(RichText::new(meta).size(12.5).color(t.tertiary));
            super::rich::markdown(ui, d.text.trim(), TEXT, t);
        });
    }
}

/// The state of play's text, folded to `folded_h` unless unfolded.
fn summary_text(
    ui: &mut egui::Ui,
    page_id: &str,
    pr: &Project,
    folded_h: f32,
    filling: bool,
    t: &Tone,
) {
    {
        // Above the text, so it shows while the card is folded.
        if !filling
            && let Some(note) = pr.stale_summary_note()
        {
            // An orange dot says it; the sentence itself stays quiet.
            super::spaces_ui::dot_line(ui, &note, t.secondary);
            ui.add_space(6.0);
        }
        let key = ("summary-open", page_id);
        let open = flag(ui, key);
        // Written with the sections Fait / En cours / Bloquants: three lines and « Voir
        // plus », the whole text once unfolded.
        if let Some(d) = crate::project::summary_digest(&pr.summary) {
            let label = if open {
                ui.scope(|ui| {
                    ui.set_max_width(760.0f32.min(ui.available_width()));
                    super::rich::markdown(ui, &pr.summary, TEXT, t);
                });
                Some(crate::tr!("Réduire ▴", "Show less ▴"))
            } else {
                let cut = summary_digest_lines(ui, &d, t);
                (d.more || cut).then_some(crate::tr!("Voir plus ▾", "See more ▾"))
            };
            if let Some(label) = label {
                ui.add_space(2.0);
                if link(ui, label) {
                    toggle_flag(ui, key);
                }
            }
            return;
        }
        // Drawn in a clipped child, not a scroll area: the mouse wheel keeps scrolling
        // the page, wherever the pointer is.
        let w = ui.available_width();
        let top = ui.cursor().min;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(top, egui::vec2(w, f32::INFINITY)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        if !open {
            child.set_clip_rect(
                egui::Rect::from_min_size(top, egui::vec2(w, folded_h)).intersect(ui.clip_rect()),
            );
        }
        child.set_max_width(760.0f32.min(w));
        super::rich::markdown(&mut child, &pr.summary, TEXT, t);
        let content_h = child.min_rect().height();
        let overflows = content_h > folded_h + 4.0;
        let shown = if open || !overflows {
            content_h
        } else {
            folded_h
        };
        let shown_rect = egui::Rect::from_min_size(top, egui::vec2(w, shown));
        ui.allocate_rect(shown_rect, egui::Sense::hover());
        // Folded, the lines past the fold can't be selected: a mouse selection begun in the
        // text that reaches the fold unfolds the card, so it can go on to the last line.
        if overflows && !open {
            let reach = ui.input(|i| {
                (
                    i.pointer.primary_down(),
                    i.pointer.press_origin(),
                    i.pointer.interact_pos(),
                )
            });
            if selection_reaches_fold(reach.0, reach.1, reach.2, shown_rect) {
                toggle_flag(ui, key);
                ui.ctx().request_repaint();
            }
        }
        if overflows && !open {
            // Fade the last lines into the card.
            let fade = egui::Rect::from_min_max(
                egui::pos2(shown_rect.left(), shown_rect.bottom() - 48.0),
                shown_rect.max,
            );
            let mut mesh = egui::Mesh::default();
            let clear = t.card.gamma_multiply(0.0);
            mesh.colored_vertex(fade.left_top(), clear);
            mesh.colored_vertex(fade.right_top(), clear);
            mesh.colored_vertex(fade.right_bottom(), t.card);
            mesh.colored_vertex(fade.left_bottom(), t.card);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(mesh);
        }
        if overflows
            && link(
                ui,
                if open {
                    crate::tr!("Réduire ▴", "Collapse ▴")
                } else {
                    crate::tr!("Afficher tout ▾", "Show all ▾")
                },
            )
        {
            toggle_flag(ui, key);
        }
    }
}

/// The folded state of play: one line each for done, in progress and blocking — the
/// section's first item cut to the line, and « +n » for the items that follow. True when
/// an item was cut.
fn summary_digest_lines(ui: &mut egui::Ui, d: &crate::project::SummaryDigest, t: &Tone) -> bool {
    let names = [
        crate::tr!("Fait", "Done"),
        crate::tr!("En cours", "In progress"),
        crate::tr!("Bloquant", "Blocking"),
    ];
    let w = 760.0f32.min(ui.available_width());
    let col = 84.0;
    let mut cut = false;
    for (name, line) in names.into_iter().zip(&d.lines) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let r = ui.label(RichText::new(name).size(13.0).color(t.secondary));
            ui.add_space((col - r.rect.width()).max(8.0));
            let Some((first, n)) = line else {
                ui.label(RichText::new("—").size(TEXT).color(t.tertiary));
                return;
            };
            let count = (*n > 0).then(|| format!("  +{n}"));
            let count_w = count.as_ref().map_or(0.0, |c| {
                ui.painter()
                    .layout_no_wrap(c.clone(), FontId::proportional(12.5), t.tertiary)
                    .size()
                    .x
            });
            let mut job = egui::text::LayoutJob::single_section(
                first.clone(),
                egui::TextFormat::simple(FontId::proportional(TEXT), t.text),
            );
            job.wrap = egui::text::TextWrapping {
                max_width: (w - col - count_w - 4.0).max(40.0),
                max_rows: 1,
                break_anywhere: false,
                overflow_character: Some('…'),
            };
            let g = ui.fonts_mut(|f| f.layout_job(job));
            let elided = g.elided;
            cut |= elided;
            let resp = ui.label(g);
            if elided {
                resp.on_hover_text(first.as_str());
            }
            if let Some(c) = count {
                ui.label(RichText::new(c).size(12.5).color(t.tertiary));
            }
        });
    }
    cut
}

/// A drag (button `down`, begun at `origin`) in a folded text shown in `shown`, whose pointer
/// is now at `pos`, near or past the fold.
fn selection_reaches_fold(
    down: bool,
    origin: Option<egui::Pos2>,
    pos: Option<egui::Pos2>,
    shown: egui::Rect,
) -> bool {
    down && origin.is_some_and(|p| shown.contains(p))
        && pos.is_some_and(|p| p.y > shown.bottom() - 12.0)
}

#[test]
fn a_selection_reaching_the_fold_unfolds_the_state_of_play() {
    let shown = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
    let (inside, near, past) = (
        egui::pos2(20.0, 10.0),
        egui::pos2(30.0, 195.0),
        egui::pos2(30.0, 260.0),
    );
    assert!(selection_reaches_fold(
        true,
        Some(inside),
        Some(near),
        shown
    ));
    assert!(selection_reaches_fold(
        true,
        Some(inside),
        Some(past),
        shown
    ));
    // Still in the visible lines, button up, or a drag begun elsewhere: stays folded.
    assert!(!selection_reaches_fold(
        true,
        Some(inside),
        Some(egui::pos2(30.0, 100.0)),
        shown
    ));
    assert!(!selection_reaches_fold(
        false,
        Some(inside),
        Some(past),
        shown
    ));
    assert!(!selection_reaches_fold(
        true,
        Some(egui::pos2(30.0, 300.0)),
        Some(past),
        shown
    ));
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

/// The width of a field (a menu) in a task's details, after its name.
const FIELD_W: f32 = 180.0;

/// A field's name in a task's details, in a column of the same width so the fields line up.
fn field_label(ui: &mut egui::Ui, text: &str, t: &Tone) {
    ui.allocate_ui_with_layout(
        egui::vec2(84.0, 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(egui::vec2(84.0, 22.0));
            ui.label(RichText::new(text).size(12.5).color(t.tertiary));
        },
    );
}

/// The name of a step's responsible person, « (vous) » for oneself; None when `id` is
/// nobody among the members (gone from the space, or not received yet).
fn assignee_name(members: &[ProjectMember], id: &str, me: &str) -> Option<String> {
    let m = members.iter().find(|m| m.id == id && m.ai.is_empty())?;
    Some(if m.id == me {
        crate::trf!("{} (vous)", "{} (you)", m.name)
    } else {
        m.name.clone()
    })
}

fn unknown_assignee() -> &'static str {
    crate::tr!("Membre inconnu", "Unknown member")
}

/// The responsible person on a step's row: their initial in their colour (a grey « ? » for
/// someone not among the members), their name on hover.
fn assignee_face(ui: &mut egui::Ui, members: &[ProjectMember], id: &str, me: &str, t: &Tone) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::hover());
    let name = assignee_name(members, id, me);
    // The colour follows the name alone, as on the members card.
    let (color, initial) = match members.iter().find(|m| m.id == id && m.ai.is_empty()) {
        Some(m) => (
            super::side::person_color(&m.name),
            m.name.chars().next().map(|c| c.to_uppercase().collect()),
        ),
        None => (t.tertiary, Some("?".to_string())),
    };
    ui.painter().circle_filled(r.center(), 9.0, color);
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        initial.unwrap_or_default(),
        semibold(10.5),
        Color32::WHITE,
    );
    let said = crate::trf!(
        "Responsable : {}",
        "Responsible: {}",
        name.as_deref().unwrap_or(unknown_assignee())
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
    resp.on_hover_text(said);
}

/// « Responsable »: the person in charge of a step, among the project's people (its AIs are
/// chosen with « Confiée à »).
fn step_assignee_pick(
    ui: &mut egui::Ui,
    step_id: &str,
    members: &[ProjectMember],
    me: &str,
    who: &mut String,
    t: &Tone,
) {
    let nobody = crate::tr!("Personne", "Nobody");
    let shown = if who.is_empty() {
        nobody.to_string()
    } else {
        assignee_name(members, who, me).unwrap_or_else(|| unknown_assignee().to_string())
    };
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Responsable", "Responsible"), t);
        egui::ComboBox::from_id_salt(("step-assignee", step_id))
            .selected_text(RichText::new(shown).size(12.0))
            .width(FIELD_W)
            .show_ui(ui, |ui| {
                ui.set_min_width(200.0);
                if ui
                    .add(egui::Button::selectable(who.is_empty(), nobody))
                    .clicked()
                {
                    who.clear();
                }
                for m in members.iter().filter(|m| m.ai.is_empty()) {
                    let name = assignee_name(members, &m.id, me).unwrap_or_default();
                    if ui
                        .add(egui::Button::selectable(*who == m.id, name))
                        .clicked()
                    {
                        *who = m.id.clone();
                    }
                }
            })
            .response
            .on_hover_text(crate::tr!(
                "La personne responsable de cette tâche, vue par toute l'équipe.",
                "The person responsible for this task, seen by the whole team."
            ));
    });
}

/// « Confiée à »: who takes a step, in one menu. « N'importe quelle IA » (the project's choice:
/// its AI, or Orchestra's pick), an AI with its model chosen by Orchestra, or an AI and one
/// of its models. Only the AIs able to work alone are offered.
fn step_assign_pick(
    ui: &mut egui::Ui,
    step_id: &str,
    agent: &mut Option<crate::auto::Agent>,
    model: &mut String,
    t: &Tone,
) {
    use crate::auto::Agent;
    let shown = match (&agent, model.is_empty()) {
        (None, true) => crate::tr!("N'importe quelle IA", "Any AI").to_string(),
        (None, false) => model.clone(),
        (Some(a), true) => a.label().to_string(),
        (Some(a), false) => format!("{} · {}", a.label(), model),
    };
    ui.horizontal(|ui| {
        field_label(ui, crate::tr!("Confiée à", "Entrusted to"), t);
        egui::ComboBox::from_id_salt(("step-assign", step_id))
            .selected_text(RichText::new(shown).size(12.0))
            .width(FIELD_W)
            .show_ui(ui, |ui| {
                ui.set_min_width(240.0);
                if ui
                    .add(egui::Button::selectable(
                        agent.is_none() && model.is_empty(),
                        crate::tr!("✨ N'importe quelle IA", "✨ Any AI"),
                    ))
                    .on_hover_text(crate::tr!(
                        "Une tâche libre : la session lancée par « Lancer une IA » la prend, avec l'IA des réglages de lancement du projet. Une tâche confiée à une IA n'est faite que par elle.",
                        "A free task: the session started by « Start an AI » takes it, with the AI of the project's launch settings. A task entrusted to an AI is done by that AI only."
                    ))
                    .clicked()
                {
                    *agent = None;
                    model.clear();
                }
                // Read only while open: the lists come from the AIs' files.
                for a in Agent::ALL.into_iter().filter(|a| a.ready()) {
                    ui.separator();
                    let whole = *agent == Some(a) && model.is_empty();
                    if ui
                        .add(egui::Button::selectable(
                            whole,
                            RichText::new(a.label()).strong(),
                        ))
                        .on_hover_text(crate::tr!(
                            "Cette IA, le modèle choisi par Orchestra",
                            "This AI, the model picked by Orchestra"
                        ))
                        .clicked()
                    {
                        *agent = Some(a);
                        model.clear();
                    }
                    for m in crate::catalog::available(a) {
                        let on = *agent == Some(a) && *model == m.id;
                        let text = RichText::new(format!("    {} · {}", m.label, m.tier.label()))
                            .size(12.5);
                        let r = ui.add_enabled(!m.needs_higher_plan, egui::Button::selectable(on, text));
                        if r.clicked() {
                            *agent = Some(a);
                            *model = m.id.clone();
                        }
                    }
                }
            })
            .response
            .on_hover_text(crate::tr!(
                "L'IA (et le modèle) de la session qui prendra cette tâche. « Automatique » : comme le projet.",
                "The AI (and model) of the session that takes this task. « Automatic »: as the project."
            ));
    });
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
        assert!(p.models.contains(&"opus"));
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
        let gap = h.ctx.global_style().spacing.item_spacing.x;
        drag_by_handle(&mut h, from, gap + 5.0, to, -4.0);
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
        assert!(h.query_by_label("Sans thème").is_none());
        // A step without a theme, beside themed ones, gets its own heading.
        h.state_mut().pr.add_step("Relire", "moi");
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
        assert_eq!(h.query_all_by_label("Sessions IA").count(), 1);
        h.get_by_label("Rapports");
        h.get_by_label("Discussion");
        h.get_by_label("On livre vendredi ?");
        assert!(h.query_by_label("Vue d'ensemble").is_none());
        // (run_steps: the panel's header has a list without a name for the check of `run`.)
        h.get_by_label("Projet · 14:05").click();
        h.run_steps(2);
        h.get_by_label_contains("Ouvrir la discussion").click();
        h.run_steps(2);
        let acts = &h.state().actions;
        assert!(acts.iter().any(|a| matches!(a, Action::Open(id) if id == "r1")));
        assert!(acts.iter().any(|a| matches!(a, Action::OpenDiscussion)));
        // The activity alone in the page: the overview stays, for the state of play, but
        // without the sessions.
        let mut h = harness(|ui, cx| {
            cx.in_page = vec![LiveKind::Activity];
            project_panel(ui, cx);
        });
        h.run_steps(5);
        h.get_by_label("Vue d'ensemble");
        h.get_by_label("État des lieux");
        assert!(h.query_by_label("Sessions IA").is_none());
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

    /// A state of play written in sections reads in three lines, the rest behind « Voir
    /// plus »; unfolded, the whole text, and « Réduire » folds it back.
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
        h.get_by_label("Bloquant");
        assert!(
            h.query_by_label("Tests écrits").is_none(),
            "folded: first item only"
        );
        h.get_by_label_contains("Voir plus").click();
        h.run();
        h.get_by_label("Tests écrits");
        h.get_by_label_contains("Réduire").click();
        h.run();
        assert!(h.query_by_label("Tests écrits").is_none());
        // Everything in the three lines: no « Voir plus ».
        h.state_mut().pr.summary =
            "### Fait\n- A\n\n### En cours\n- B\n\n### Bloquants\n- Aucun.".into();
        h.run();
        h.get_by_label("Aucun.");
        assert!(h.query_by_label_contains("Voir plus").is_none());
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
    }

    #[derive(Default)]
    struct S {
        pr: Project,
        new_step: String,
        vers: super::super::versions::Versions,
        ai: super::super::ai_fill::AiJobs,
        actions: Vec<Action>,
        sessions: Vec<StepSession>,
        runs: Vec<StepRun>,
        answered: Option<(String, String)>,
        questions: Vec<crate::model::InboxMsg>,
        reports: Option<(String, Vec<(String, String, String)>)>,
        chat: Vec<crate::model::ChatMsg>,
        lessons: (Option<String>, Vec<String>),
        recurring: Vec<crate::model::RecurringLesson>,
        skills: Option<super::super::skills_ui::ProjectSkills>,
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
                    in_page: vec![],
                    // The tabs, as on a page in « Lecture seule »: most tests below look
                    // for a card in its tab.
                    tabs: true,
                    reports: s.reports.clone(),
                    chat: s.chat.clone(),
                    lessons: s.lessons.clone(),
                    recurring: s.recurring.clone(),
                    skills: s.skills.clone(),
                };
                draw(ui, &mut cx);
            },
            S::default(),
        );
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().draw = true;
        h
    }

    /// A question waiting for the person comes right under the head, before the quick
    /// question, answerable there with « Répondre » as the one main button; the launch
    /// button steps back. Answered questions stay in the Activity block.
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
        ];
        h.run_steps(5);
        let band = h.get_by_label("1 question vous attend").rect();
        let asked = h.get_by_label("Garder l'export CSV ?").rect();
        // The quick question's field (one line; the answer's box has several).
        let field = h.get_by_role(egui::accesskit::Role::TextInput).rect();
        assert!(band.max.y <= asked.min.y && asked.max.y < field.min.y, "{band:?} {asked:?} {field:?}");
        // Answered: below, in the Activity block, under its title.
        let answered = h.get_by_label("Quelle licence ?").rect();
        assert!(h.get_by_label("Questions des IA").rect().max.y <= answered.min.y);
        assert!(answered.min.y > field.max.y);
        // The waiting one is answered from the band.
        let answer = h.get_by_role(egui::accesskit::Role::MultilineTextInput);
        assert!(answer.rect().max.y < field.min.y, "its answer box too");
        answer.focus();
        h.run();
        type_text(&mut h, "Oui");
        h.get_by_label("Répondre").click();
        h.run_steps(2);
        assert_eq!(h.state().answered, Some(("q1".into(), "Oui".into())));
        // No question waits: no band, and « Lancer une IA » is the main button again.
        h.state_mut().questions[0].answer = "Oui".into();
        h.run_steps(2);
        assert!(h.query_by_label("1 question vous attend").is_none());
        h.get_by_label("Lancer une IA");
    }

    /// The quick question is a compact field: sending asks the AI and opens the project's
    /// conversation in full page; the answer isn't shown under the field, only a line that
    /// leads back to the conversation.
    #[test]
    fn a_quick_question_opens_the_conversation_in_full_page() {
        let mut h = harness(quick_question);
        let open_req = |h: &mut Harness<S>| {
            h.ctx.data_mut(|d| {
                d.remove_temp::<String>(egui::Id::unique("conversation-page-request"))
            })
        };
        h.run();
        // Nothing asked yet: just the field.
        assert!(h.query_by_label("Ouvrir la conversation").is_none());
        h.get_by_role(egui::accesskit::Role::TextInput).focus();
        h.run();
        type_text(&mut h, "Faut-il un mode hors ligne ?");
        h.key_press(egui::Key::Enter);
        h.run();
        let asked = h
            .ctx
            .data_mut(|d| {
                d.remove_temp::<Vec<super::super::ai_fill::AiReq>>(egui::Id::unique(
                    "ai-fill-requests",
                ))
            })
            .unwrap_or_default();
        assert!(
            matches!(
                asked.as_slice(),
                [super::super::ai_fill::AiReq::Question { page_id, question, framing: false, .. }]
                    if page_id == "p1" && question == "Faut-il un mode hors ligne ?"
            ),
            "the question goes to the AI"
        );
        assert_eq!(open_req(&mut h).as_deref(), Some("p1"), "and its conversation opens");
        // Answered: one line back to the conversation, the answer itself isn't in the field.
        h.state_mut().ai.answers.insert(
            "p1".into(),
            super::super::ai_fill::QuickAnswer {
                question: "Faut-il un mode hors ligne ?".into(),
                answer: Ok("Oui, petit changement.".into()),
                by: "Claude Code".into(),
                steps: 0,
                resume: None,
                tool: None,
                earlier: vec![],
                chat: String::new(),
                model: None,
            },
        );
        h.run();
        assert!(h.query_by_label_contains("Oui, petit changement").is_none());
        assert!(h.query_by_label("Répondre dans le volet").is_none());
        assert!(h.query_by_label_contains("Dernière question").is_some());
        h.get_by_label("Ouvrir la conversation").click();
        h.run();
        assert_eq!(open_req(&mut h).as_deref(), Some("p1"));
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
}

#[cfg(test)]
mod card_layout_tests {
    use super::{Module, ProjectTab, project_tabs, tab_of_mark};

    /// The sessions are grouped by AI provider, in the order each first comes (the live
    /// ones first), so each gets a box of its own.
    #[test]
    fn sessions_are_grouped_by_provider() {
        use super::provider_groups;
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let g = provider_groups(
            &s(&["Claude Code", "Codex", "Claude Code"]),
            &s(&["Gemini", "Codex"]),
        );
        let labels: Vec<&str> = g.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(labels, ["Claude Code", "Codex", "Gemini"]);
        assert_eq!((g[0].1.clone(), g[0].2.clone()), (vec![0, 2], vec![]));
        assert_eq!((g[1].1.clone(), g[1].2.clone()), (vec![1], vec![1]));
        assert_eq!((g[2].1.clone(), g[2].2.clone()), (vec![], vec![0]));
        // One provider only: one group (its rows go straight in the card).
        assert_eq!(
            provider_groups(&s(&["Claude Code"]), &s(&["Claude Code"])).len(),
            1
        );
        assert!(provider_groups(&[], &[]).is_empty());
    }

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

/// Height of a one-line field behind an icon (« + Ajouter une étape », « ? Question rapide »).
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
        .font(FontId::proportional(TEXT))
        .margin(egui::Margin::symmetric(4, 0))
        .min_size(egui::vec2(0.0, INLINE_H))
        .align(egui::Align2::LEFT_CENTER)
}

/// Under the steps: ask the AI for steps (from the project or from a pasted text), and
/// the proposals to tick before they become steps. Nothing is added without a click.
fn ai_steps(
    ui: &mut egui::Ui,
    page_id: &str,
    pr: &mut Project,
    ai: &mut super::ai_fill::AiJobs,
    prefer: Option<crate::sessions::Tool>,
    t: &Tone,
) {
    let folder = pr.folder.trim().to_string();
    let folder_ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
    let existing: Vec<String> = pr
        .steps
        .iter()
        .filter(|s| s.status != StepStatus::Done)
        .map(|s| s.title.clone())
        .collect();
    if let Some(list) = ai.proposals.get_mut(page_id) {
        let mut add = false;
        let mut drop = false;
        egui::Frame::new()
            .fill(BLUE.gamma_multiply(0.05))
            .stroke(egui::Stroke::new(1.0, BLUE.gamma_multiply(0.25)))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(crate::tr!(
                        "Proposées par l'IA — cochez celles à garder",
                        "Proposed by the AI — tick the ones to keep"
                    ))
                    .size(12.5)
                    .color(BLUE),
                );
                ui.add_space(2.0);
                for (title, keep) in list.iter_mut() {
                    ui.horizontal(|ui| {
                        ui.checkbox(keep, "");
                        let room = ui.available_width();
                        ui.allocate_ui_with_layout(
                            egui::vec2(room, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(room);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(title.as_str()).size(13.5).color(if *keep {
                                            t.text
                                        } else {
                                            t.tertiary
                                        }),
                                    )
                                    .wrap(),
                                );
                            },
                        );
                    });
                }
                ui.add_space(4.0);
                let n = list.iter().filter(|(_, k)| *k).count();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            n > 0,
                            egui::Button::new(
                                RichText::new(crate::trf!("Ajouter ({n})", "Add ({n})")).size(13.0),
                            ),
                        )
                        .clicked()
                    {
                        add = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(crate::tr!("Ignorer", "Dismiss"))
                                    .size(13.0)
                                    .color(t.tertiary),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        drop = true;
                    }
                });
            });
        if add {
            for (title, keep) in list.iter() {
                if *keep {
                    pr.add_step(title, crate::project::SOURCE_ACCEPTED);
                }
            }
        }
        if add || drop {
            ai.proposals.remove(page_id);
        }
        return;
    }
    if ai.tasking(page_id) {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(12.0));
            ui.label(
                RichText::new(crate::tr!(
                    "L'IA prépare des tâches…",
                    "The AI is preparing tasks…"
                ))
                .size(13.0)
                .color(t.secondary),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(crate::tr!("Annuler", "Cancel"))
                            .size(13.0)
                            .color(t.tertiary),
                    )
                    .frame(false),
                )
                .clicked()
            {
                ai.cancel_task(page_id);
                ui.ctx().request_repaint();
            }
        });
        return;
    }
    let paste_key = ("paste-open", page_id);
    if flag(ui, paste_key) {
        let text_key = egui::Id::unique(("paste-text", page_id));
        let mut text: String = ui.ctx().data(|d| d.get_temp(text_key)).unwrap_or_default();
        ui.add(
            egui::TextEdit::multiline(&mut text)
                .hint_text(crate::tr!("Collez des notes, un mail, une liste en vrac… l'IA en fait des tâches claires.", "Paste notes, an email, a rough list… the AI turns it into clear tasks."))
                .desired_rows(5)
                .desired_width(f32::INFINITY)
                .font(FontId::proportional(13.0)),
        );
        // Joined images (screenshots…): pasted from the clipboard or dropped on the window.
        let img_key = egui::Id::unique(("paste-images", page_id));
        let err_key = egui::Id::unique(("paste-image-error", page_id));
        let mut images: Vec<String> = ui.ctx().data(|d| d.get_temp(img_key)).unwrap_or_default();
        let mut err: Option<String> = ui.ctx().data(|d| d.get_temp(err_key)).unwrap_or_default();
        let dropped: Vec<String> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| crate::sync::is_image(p))
                .map(|p| p.display().to_string())
                .collect()
        });
        for p in dropped {
            if !images.contains(&p) {
                images.push(p);
                err = None;
            }
        }
        let mut remove = None;
        for (i, p) in images.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let name = std::path::Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.clone());
                ui.label(
                    RichText::new(crate::trf!("Image : {name}", "Image: {name}"))
                        .size(12.5)
                        .color(t.secondary),
                )
                .on_hover_text(p.as_str());
                if icons::delete_cross(
                    ui,
                    18.0,
                    t.tertiary,
                    t.text,
                    t.selected,
                    crate::tr!("Retirer l'image", "Remove the image"),
                )
                .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            images.remove(i);
        }
        if let Some(e) = &err {
            ui.label(RichText::new(e.as_str()).size(12.5).color(t.tertiary));
        }
        let mut close = false;
        // The actions, set apart from the field and from one another.
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.spacing_mut().button_padding = egui::vec2(12.0, 5.0);
            let ready = !text.trim().is_empty() || !images.is_empty();
            if ui.add_enabled(ready, egui::Button::new(RichText::new(crate::tr!("Transformer en tâches", "Turn into tasks")).size(13.0))).clicked() {
                super::ai_fill::request(ui.ctx(), super::ai_fill::AiReq::Tasks { page_id: page_id.to_string(), folder: folder.clone(), existing: existing.clone(), prefer, text: Some(text.clone()), images: images.clone() });
                close = true;
            }
            let paste = ui
                .add(egui::Button::new(RichText::new(crate::tr!("Coller une image", "Paste an image")).size(13.0)))
                .on_hover_text(crate::tr!("Joint l'image copiée (une capture d'écran…) ; vous pouvez aussi glisser des images sur la fenêtre", "Joins the copied image (a screenshot…); you can also drop images on the window"));
            if paste.clicked() {
                match crate::clip::paste_image() {
                    Ok(p) => {
                        images.push(p.display().to_string());
                        err = None;
                    }
                    Err(e) => err = Some(crate::trf!("Pas d'image : {e}", "No image: {e}")),
                }
            }
            if ui.add(egui::Button::new(RichText::new(crate::tr!("Annuler", "Cancel")).size(13.0).color(t.tertiary)).frame(false)).clicked() {
                close = true;
            }
        });
        ui.add_space(4.0);
        if close {
            text.clear();
            images.clear();
            err = None;
            toggle_flag(ui, paste_key);
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(text_key, text);
            d.insert_temp(img_key, images);
            d.insert_temp(err_key, err);
        });
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // Blue only while the project has no task: then it is how a project starts. Once
        // it has some, the blue stays with the project's main actions.
        let suggest = crate::tr!("Suggérer des tâches", "Suggest tasks");
        let r = if pr.steps.is_empty() {
            ui.add_enabled_ui(folder_ok, |ui| action_link(ui, suggest)).inner
        } else {
            ui.add_enabled_ui(folder_ok, |ui| quiet_link(ui, suggest, t)).inner
        };
        let how = match ai.steps_via {
            Some(service) => crate::trf!("{} reçoit un résumé du dossier (Paramètres › Assistants) et propose des tâches ; vous choisissez celles à garder.", "{} gets a summary of the folder (Settings › Assistants) and proposes tasks; you choose which to keep.", service),
            None => crate::tr!("L'IA lit le code sans rien modifier et propose des tâches précises (fonctionnalité, technique, sécurité), faites pour être menées par une IA en autonomie ; vous choisissez celles à garder.", "The AI reads the code without changing anything and proposes precise tasks (feature, technical, security), made to be carried out by an AI on its own; you choose which to keep.").to_string(),
        };
        let r = r
            .on_hover_text(how)
            .on_disabled_hover_text(crate::tr!("Indiquez d'abord le dossier du projet", "Set the project's folder first"));
        if r.clicked() && folder_ok {
            super::ai_fill::request(ui.ctx(), super::ai_fill::AiReq::Tasks { page_id: page_id.to_string(), folder: folder.clone(), existing: existing.clone(), prefer, text: None, images: vec![] });
        }
        // Grey: « Suggérer des tâches » is the row's main action.
        if quiet_link(ui, crate::tr!("Depuis un texte", "From a text"), t).on_hover_text(crate::tr!("Collez un texte, joignez des images : l'IA en fait des tâches", "Paste a text, join images: the AI turns them into tasks")).clicked() {
            toggle_flag(ui, paste_key);
        }
    });
}

/// Start a new AI session in the project's folder, in the built-in terminal: its AI and
/// model, then « Ouvrir ». A card of its own, apart from the sessions' list (`sessions_card`);
/// shown only once the project has a folder.
/// `bare`: without its card, as a section of the Activity block.
fn new_session_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32, bare: bool) -> f32 {
    let (page_id, pr, t) = (cx.page_id, &*cx.pr, cx.t);
    card_or_bare(ui, t, extra, bare, |ui| {
        card_title(ui, crate::tr!("Nouvelle session", "New session"), "", t);
        new_session_line(ui, page_id, pr.folder.trim(), &cx.launchers, t);
    })
}

/// The line that starts a new session in the built-in terminal: the AI, its model, « Ouvrir ».
fn new_session_line(
    ui: &mut egui::Ui,
    page_id: &str,
    folder: &str,
    launchers: &[(&'static str, Option<&'static str>, Color32)],
    t: &Tone,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let name = std::path::Path::new(folder)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let (ai_key, model_key) = (
            egui::Id::unique(("session-ai", page_id)),
            egui::Id::unique(("session-model", page_id)),
        );
        let (mut ai, mut model) = ui.ctx().data(|d| {
            (
                d.get_temp::<String>(ai_key).unwrap_or_default(),
                d.get_temp::<String>(model_key).unwrap_or_default(),
            )
        });
        let pick = new_session_pick(launchers, &ai, &model);
        // The AI.
        let before = ai.clone();
        egui::ComboBox::from_id_salt(("session-ai-list", page_id))
            .selected_text(pick.label)
            .width(130.0)
            .show_ui(ui, |ui| {
                for (label, _, _) in launchers {
                    ui.selectable_value(&mut ai, label.to_string(), *label);
                }
            })
            .response
            .on_hover_text(crate::tr!("L'IA à ouvrir", "The AI to open"));
        if ai != before {
            // Another AI: its own models, so back to « par défaut ».
            model.clear();
        }
        let pick = new_session_pick(launchers, &ai, &model);
        // A model this AI doesn't offer (or no longer): back to « par défaut ».
        model = pick.model.clone();
        // Its model: « par défaut » (the AI's own choice), then those it offers. None for the
        // plain terminal, which runs no AI.
        if pick.cmd.is_some() {
            ui.add_enabled_ui(!pick.models.is_empty(), |ui| {
                egui::ComboBox::from_id_salt(("session-model-list", page_id))
                    .selected_text(if model.is_empty() {
                        crate::tr!("Modèle par défaut", "Default model")
                    } else {
                        model.as_str()
                    })
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut model, String::new(), crate::tr!("Par défaut", "Default"));
                        for m in pick.models {
                            ui.selectable_value(&mut model, m.to_string(), *m);
                        }
                    })
                    .response
                    .on_hover_text(crate::tr!(
                        "Le modèle de la session ; « par défaut » laisse l'IA choisir",
                        "The session's model; « default » lets the AI choose"
                    ))
                    .on_disabled_hover_text(crate::tr!(
                        "Cette IA choisit son modèle dans ses propres réglages",
                        "This AI picks its model in its own settings"
                    ));
            });
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(ai_key, ai.clone());
            d.insert_temp(model_key, model.clone());
        });
        // The model just chosen in the list, if any.
        let pick = new_session_pick(launchers, &ai, &model);
        let label = pick.label;
        let accent = if pick.cmd.is_none() {
            t.secondary
        } else {
            pick.accent
        };
        if launch_pill(ui, crate::tr!("Ouvrir", "Open"), accent, t)
            .on_hover_text(crate::trf!(
                "Ouvrir {label} dans {name}, dans le terminal intégré",
                "Open {label} in {name}, in the built-in terminal"
            ))
            .clicked()
        {
            let title = if pick.model.is_empty() {
                format!("{label} · {name}")
            } else {
                format!("{label} ({}) · {name}", pick.model)
            };
            super::term_ui::request(ui.ctx(), &title, folder, pick.command());
        }
    });
}

/// The sessions grouped by AI provider, in the order they first come (the live ones first):
/// each provider's label, then the indices of its live sessions (`live`) and of its other
/// sessions (`others`), both given as their providers' labels.
fn provider_groups(live: &[String], others: &[String]) -> Vec<(String, Vec<usize>, Vec<usize>)> {
    let mut groups: Vec<(String, Vec<usize>, Vec<usize>)> = vec![];
    fn slot<'a>(
        g: &'a mut Vec<(String, Vec<usize>, Vec<usize>)>,
        l: &str,
    ) -> &'a mut (String, Vec<usize>, Vec<usize>) {
        let i = match g.iter().position(|x| x.0 == l) {
            Some(i) => i,
            None => {
                g.push((l.to_string(), vec![], vec![]));
                g.len() - 1
            }
        };
        &mut g[i]
    }
    for (i, l) in live.iter().enumerate() {
        slot(&mut groups, l).1.push(i);
    }
    for (i, l) in others.iter().enumerate() {
        slot(&mut groups, l).2.push(i);
    }
    groups
}

/// A session an AI linked itself (not read from disk): same columns as `session_row`, a
/// hollow dot, the tool, the title, the time.
fn other_session_row(ui: &mut egui::Ui, s: &crate::project::SessionRef, t: &Tone) {
    let bg = hover_begin(ui);
    let row = ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 20.0), egui::Sense::hover());
        ui.painter()
            .circle_stroke(r.center(), 3.5, egui::Stroke::new(1.2, t.border));
        tool_chip(ui, &tool_label(&s.tool), t);
        // The hollow dot in words: noted by an AI (link_session), not read on this computer.
        let when = crate::trf!(
            "notée par l'IA · {}",
            "noted by the AI · {}",
            relative_time(s.last_activity)
        );
        let room = ui.available_width()
            - ui.painter()
                .layout_no_wrap(when.clone(), FontId::proportional(12.5), t.tertiary)
                .size()
                .x
            - 16.0;
        let title = if s.title.is_empty() {
            s.id.clone()
        } else {
            s.title.clone()
        };
        let job = egui::text::LayoutJob::single_section(
            title,
            egui::TextFormat::simple(FontId::proportional(TEXT), t.text),
        );
        line(ui, job, room).on_hover_text(if s.location.is_empty() {
            &s.id
        } else {
            &s.location
        });
        ui.label(RichText::new(when).size(12.5).color(t.tertiary))
            .on_hover_text(crate::tr!(
                "Une IA a noté cette session dans le projet ; elle n'est pas parmi les sessions lues sur cet ordinateur.",
                "An AI noted this session in the project; it isn't among the sessions read on this computer."
            ));
    });
    hover_end(
        ui,
        bg,
        row.response.rect,
        egui::Id::unique(("session-other", &s.id)),
        t,
    );
    ui.add_space(4.0);
}

/// `bare`: without its card, as a section of the Activity block; there, its title also
/// offers « + Nouvelle session », which unfolds `new_session_line` under it.
fn sessions_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32, bare: bool) -> f32 {
    let (page_id, pr, t, live) = (cx.page_id, &*cx.pr, cx.t, cx.live);
    let modules = pr.modules();
    let offer_new = bare && !pr.folder.trim().is_empty() && pr.has_module(Module::Terminal);
    // ---- Sessions: live ones read from disk, plus those an AI linked itself.
    let mut msg = None;
    let mut clear = false;
    let h = card_or_bare(ui, t, extra, bare, |ui| {
        let others: Vec<&crate::project::SessionRef> = pr
            .sessions
            .iter()
            .filter(|x| !live.iter().any(|l| l.id == x.id))
            .collect();
        let n = live.len() + others.len();
        let count = if n > 0 { n.to_string() } else { String::new() };
        if offer_new {
            let key = ("new-session-open", page_id);
            let open = flag(ui, key);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::tr!("Sessions IA", "AI sessions"))
                        .font(semibold(super::style::SMALL))
                        .color(t.secondary),
                );
                ui.label(RichText::new(&count).size(super::style::SMALL).color(t.tertiary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if open {
                        crate::tr!("Fermer", "Close")
                    } else {
                        crate::tr!("+ Nouvelle session", "+ New session")
                    };
                    if quiet_link(ui, label, t)
                        .on_hover_text(crate::tr!(
                            "Ouvrir une IA ou un terminal dans le dossier du projet, dans le terminal intégré",
                            "Open an AI or a terminal in the project's folder, in the built-in terminal"
                        ))
                        .clicked()
                    {
                        toggle_flag(ui, key);
                    }
                });
            });
            ui.add_space(8.0);
            if open {
                new_session_line(ui, page_id, pr.folder.trim(), &cx.launchers, t);
                ui.add_space(8.0);
            }
        } else {
            card_title(ui, crate::tr!("Sessions IA", "AI sessions"), &count, t);
        }
        if n == 0 {
            let hint = if pr.folder.trim().is_empty() {
                crate::tr!(
                    "Indiquez le dossier du projet : ses sessions Claude Code et Codex apparaîtront ici toutes seules.",
                    "Set the project's folder: its Claude Code and Codex sessions will show up here by themselves."
                )
            } else {
                crate::tr!(
                    "Aucune session Claude Code ou Codex trouvée dans ce dossier pour l'instant.",
                    "No Claude Code or Codex session found in this folder yet."
                )
            };
            ui.label(RichText::new(hint).color(t.tertiary).italics());
        }
        let all = flag(ui, ("all-sessions", page_id));
        // One box per AI provider (Claude Code, Codex…) when there are several, each with its
        // own sessions; with a single provider, its rows straight in the card.
        let live_labels: Vec<String> = live.iter().map(|s| s.tool.label().to_string()).collect();
        let other_labels: Vec<String> = others.iter().map(|s| tool_label(&s.tool)).collect();
        let groups = provider_groups(&live_labels, &other_labels);
        let boxed = groups.len() > 1;
        for (label, live_i, other_i) in &groups {
            let mut rows = |ui: &mut egui::Ui| {
                for &i in live_i.iter().take(if all { usize::MAX } else { 4 }) {
                    if let Some(m) = session_row(ui, page_id, &live[i], &modules, t) {
                        msg = Some(m);
                    }
                }
                for &i in other_i.iter().take(if all { usize::MAX } else { 3 }) {
                    other_session_row(ui, others[i], t);
                }
            };
            if boxed {
                let accent = t.secondary;
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, t.border))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(label)
                                    .font(FontId::proportional(13.0))
                                    .strong()
                                    .color(accent),
                            );
                            let k = live_i.len() + other_i.len();
                            ui.label(RichText::new(k.to_string()).size(12.0).color(t.tertiary));
                        });
                        ui.add_space(4.0);
                        rows(ui);
                    });
                ui.add_space(8.0);
            } else {
                rows(ui);
            }
        }
        if n > 0 {
            card_rule(ui, t);
        }
        // Footer: see all (or a hint), then "Effacer l'historique", quieter, on the same line.
        let key = ("clear-sessions", page_id);
        let confirming = n > 0 && !pr.read_only && flag(ui, key);
        if n > 0 && !confirming {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if live.len() > 4 || others.len() > 3 {
                    if link(ui, &if all { crate::tr!("Voir moins", "Show less").to_string() } else { crate::trf!("Voir les {n} sessions", "Show the {n} sessions") }) {
                        toggle_flag(ui, ("all-sessions", page_id));
                    }
                } else {
                    ui.label(RichText::new(crate::tr!("Cliquer sur une session pour la reprendre.", "Click a session to resume it.")).size(12.0).color(t.tertiary));
                }
                if !pr.read_only {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet_link(ui, crate::tr!("Effacer l'historique", "Clear the history"), t)
                            .on_hover_text(crate::tr!("Retire les sessions passées de ce projet, sans supprimer leurs fichiers", "Removes the past sessions from this project, without deleting their files"))
                            .clicked()
                        {
                            toggle_flag(ui, key);
                        }
                    });
                }
            });
        }
        // "Effacer l'historique": a second click confirms. The sessions' files stay on disk.
        if confirming {
            {
                ui.horizontal_wrapped(|ui| {
                    let sure = crate::tr!(
                        "Confirmer : effacer l'historique",
                        "Confirm: clear the history"
                    );
                    if ui
                        .add(
                            egui::Label::new(
                                RichText::new(sure).size(13.0).color(super::style::RED),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        clear = true;
                        toggle_flag(ui, key);
                    }
                    if quiet_link(ui, crate::tr!("Annuler", "Cancel"), t).clicked() {
                        toggle_flag(ui, key);
                    }
                });
                ui.label(RichText::new(crate::tr!("Les sessions disparaissent de ce projet ; leurs fichiers restent sur le disque et une session reprise réapparaît.", "The sessions leave this project; their files stay on disk and a resumed session shows up again.")).size(12.0).color(t.tertiary));
            }
        }
    });
    if msg.is_some() {
        cx.msg = msg;
    }
    if clear {
        cx.pr.clear_sessions();
    }
    h
}

// ---------------------------------------------------------------- synchronisation with the AIs

impl NotesApp {
    /// Folders to offer: every repository where Claude Code / Codex worked (last 60 days)
    /// and every project with a folder. Recent ones (30 days) are ticked, at most 8.
    pub(super) fn sync_candidates(&self) -> Vec<SyncCandidate> {
        use crate::sessions::Tool;
        let mut out: Vec<SyncCandidate> = vec![];
        for s in self.agents.all().iter().filter(|s| !s.internal) {
            let root = crate::sync::repo_root(&s.cwd);
            match out.iter_mut().find(|c| c.folder == root) {
                Some(c) => {
                    if s.last_activity > c.last {
                        c.last = s.last_activity;
                        c.tool = s.tool;
                    }
                }
                None => out.push(SyncCandidate {
                    name: std::path::Path::new(&root)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| root.clone()),
                    folder: root,
                    tool: s.tool,
                    last: s.last_activity,
                    is_project: false,
                    checked: false,
                }),
            }
        }
        for p in self.ws.projects() {
            let Some(pr) = p.project.as_ref() else {
                continue;
            };
            if pr.folder.trim().is_empty() {
                continue;
            }
            let f = crate::project::normalize_folder(&pr.folder)
                .display()
                .to_string();
            match out.iter_mut().find(|c| c.folder == f) {
                Some(c) => {
                    c.is_project = true;
                    c.name = p.display_title();
                }
                None => out.push(SyncCandidate {
                    folder: f,
                    name: p.display_title(),
                    tool: Tool::ClaudeCode,
                    last: pr.last_activity,
                    is_project: true,
                    checked: false,
                }),
            }
        }
        for c in out.iter_mut() {
            if let Some(p) = self.ws.project_for_path(std::path::Path::new(&c.folder)) {
                c.is_project = true;
                c.name = p.display_title();
            }
        }
        out.sort_by_key(|x| std::cmp::Reverse(x.last));
        let month_ago = now().saturating_sub(30 * 24 * 3600 * 1000);
        for c in out.iter_mut().take(8) {
            c.checked = c.last >= month_ago;
        }
        out
    }

    /// The choice of folders, then the progress of the run.
    fn sync_view(&mut self, ui: &mut egui::Ui, width: f32, t: &Tone) {
        if self.sync_dialog.is_none() && self.sync_run.is_none() {
            return;
        }
        let mut start = None;
        let mut close = false;
        egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(12.0).inner_margin(egui::Margin::symmetric(18, 16)).show(ui, |ui| {
            ui.set_width(width - 38.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            if let Some(cands) = self.sync_dialog.as_mut() {
                ui.label(RichText::new(crate::tr!("Synchroniser avec les IA", "Sync with the AIs")).font(semibold(16.0)).color(t.text));
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            crate::tr!("Pour chaque dossier coché, Claude Code (ou Codex) se branche au tableau de bord, lit le projet sans rien modifier, \
                             puis écrit son état des lieux et ses prochaines étapes. Un dossier après l'autre, 1 à 3 minutes chacun, \
                             sur votre abonnement Claude / Codex.", "For each folder ticked, Claude Code (or Codex) plugs into the dashboard, reads the project without changing anything, then writes its current state and next steps. One folder after the other, 1 to 3 minutes each, on your Claude / Codex subscription."),
                        )
                        .size(13.0)
                        .color(t.secondary),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                if cands.is_empty() {
                    ui.label(RichText::new(crate::tr!("Aucun dossier trouvé : aucune session Claude Code ou Codex sur cette machine, et aucun projet avec un dossier.", "No folder found: no Claude Code or Codex session on this computer, and no project with a folder.")).color(t.tertiary).italics());
                }
                ui.scope(|ui| {
                    for c in cands.iter_mut().take(25) {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut c.checked, "");
                            ui.label(RichText::new(&c.name).font(semibold(14.0)).color(t.text));
                            if c.is_project {
                                chip(ui, crate::tr!("projet existant", "existing project"), GREEN, egui::Sense::hover());
                            }
                            chip(ui, c.tool.label(), t.secondary, egui::Sense::hover());
                            let room = ui.available_width() - 90.0;
                            let job = egui::text::LayoutJob::single_section(tilde(&c.folder), egui::TextFormat::simple(FontId::monospace(11.5), t.tertiary));
                            line(ui, job, room);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if c.last > 0 {
                                    ui.label(RichText::new(relative_time(c.last)).size(12.0).color(t.tertiary));
                                }
                            });
                        });
                    }
                });
                ui.add_space(6.0);
                let n = cands.iter().filter(|c| c.checked).count();
                ui.horizontal(|ui| {
                    if ui.add_enabled(n > 0, egui::Button::new(crate::trf!("Lancer ({n} dossier{})", "Start ({n} folder{})", if n > 1 { "s" } else { "" }))).clicked() {
                        start = Some(cands.iter().filter(|c| c.checked).map(|c| (c.folder.clone(), c.tool)).collect::<Vec<_>>());
                    }
                    if ui.button(crate::tr!("Annuler", "Cancel")).clicked() {
                        close = true;
                    }
                    if link(ui, crate::tr!("Tout cocher", "Tick all")) {
                        let all = cands.iter().all(|c| c.checked);
                        cands.iter_mut().for_each(|c| c.checked = !all);
                    }
                });
            } else if let Some(run) = &self.sync_run {
                let (jobs, notes, finished) = run.snapshot();
                let done = jobs.iter().filter(|j| matches!(j.state, crate::sync::JobState::Done(_))).count();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::tr!("Synchronisation avec les IA", "Syncing with the AIs")).font(semibold(16.0)).color(t.text));
                    ui.label(RichText::new(format!("{done} / {}", jobs.len())).color(t.tertiary));
                    if !finished {
                        ui.add(egui::Spinner::new().size(14.0));
                    }
                });
                for n in &notes {
                    ui.add(egui::Label::new(RichText::new(n).size(13.0).color(ORANGE)).wrap());
                }
                for j in &jobs {
                    ui.horizontal(|ui| {
                        use crate::sync::JobState::*;
                        let (mark, color) = match &j.state {
                            Waiting => ("○", t.tertiary),
                            Running => ("◐", BLUE),
                            Done(_) => ("✔", GREEN),
                            Failed(_) => ("✖", super::style::RED),
                        };
                        ui.label(RichText::new(mark).color(color));
                        let name = std::path::Path::new(&j.folder).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        ui.label(RichText::new(name).color(t.text));
                        chip(ui, j.tool.label(), t.secondary, egui::Sense::hover());
                        let detail = match &j.state {
                            Waiting => crate::tr!("en attente", "waiting").to_string(),
                            Running => crate::tr!("analyse en cours…", "analysing…").to_string(),
                            Done(m) | Failed(m) => m.clone(),
                        };
                        let room = ui.available_width();
                        let job = egui::text::LayoutJob::single_section(detail.clone(), egui::TextFormat::simple(FontId::proportional(12.5), color));
                        line(ui, job, room).on_hover_text(detail);
                    });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if finished {
                        if ui.button(crate::tr!("Fermer", "Close")).clicked() {
                            close = true;
                        }
                        ui.label(RichText::new(crate::tr!("Les projets se sont mis à jour au fil de l'eau.", "The projects were updated along the way.")).size(12.5).color(t.tertiary));
                    } else {
                        if ui.button(crate::tr!("Arrêter", "Stop")).clicked() {
                            run.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        ui.label(RichText::new(crate::tr!("Vous pouvez continuer à utiliser l'app pendant ce temps.", "You can keep using the app meanwhile.")).size(12.5).color(t.tertiary));
                    }
                });
            }
        });
        ui.add_space(16.0);
        if let Some(wanted) = start {
            let ctx = ui.ctx().clone();
            self.sync_run = Some(crate::sync::SyncRun::start(wanted, move || {
                ctx.request_repaint()
            }));
            self.sync_dialog = None;
        }
        if close {
            self.sync_dialog = None;
            self.sync_run = None;
        }
    }
}

impl NotesApp {
    /// "IA branchées : Claude Code ✔ · Codex ✔", the subscription's use, and a way to manage them.
    fn mcp_line(&mut self, ui: &mut egui::Ui, t: &Tone) {
        let states = self.ais.states.lock_or_recover().clone();
        let report = self.mcp_report.lock_or_recover().clone();
        let mut open_ai = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(crate::tr!("IA branchées :", "AIs plugged in:"))
                    .size(12.5)
                    .color(t.tertiary),
            );
            match &states {
                None => {
                    ui.add(egui::Spinner::new().size(11.0));
                    ui.label(
                        RichText::new(crate::tr!("recherche des IA…", "looking for AIs…"))
                            .size(12.5)
                            .color(t.tertiary),
                    );
                }
                Some(s) if !s.iter().any(|x| x.plugged) => {
                    ui.label(
                        RichText::new(crate::tr!("aucune pour l'instant", "none yet"))
                            .size(12.5)
                            .color(t.tertiary),
                    );
                }
                Some(s) => {
                    for x in s.iter().filter(|x| x.plugged) {
                        let failed = report
                            .as_ref()
                            .and_then(|r| r.iter().find(|(n, _)| n == x.ai.label()))
                            .and_then(|(_, o)| {
                                if let crate::setup::Outcome::Failed(e) = o {
                                    Some(e.clone())
                                } else {
                                    None
                                }
                            });
                        match failed {
                            Some(e) => ui
                                .label(
                                    RichText::new(format!("{} ✖", x.ai.label()))
                                        .size(12.5)
                                        .color(super::style::RED),
                                )
                                .on_hover_text(e),
                            None => ui.label(
                                RichText::new(format!("{} ✔", x.ai.label()))
                                    .size(12.5)
                                    .color(GREEN),
                            ),
                        };
                    }
                }
            }
            if link(ui, crate::tr!("Gérer les IA", "Manage AIs")) {
                open_ai = true;
            }
        });
        if open_ai {
            self.open_settings(SettingsTab::Ai);
        }
    }
}

/// The strip above a page that mirrors a project file (README, docs…).
pub(super) fn source_banner(
    ui: &mut egui::Ui,
    page_id: &str,
    src: &crate::docs::PageSource,
    edited: bool,
    actions: &mut Vec<Action>,
) {
    let t = tone(ui.visuals().dark_mode);
    if src.is_dir || src.rel.is_empty() {
        return;
    }
    egui::Frame::new().fill(t.fill).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(crate::tr!("Fichier", "File")).size(12.5).color(t.tertiary));
            ui.label(RichText::new(&src.rel).font(FontId::monospace(12.0)).color(t.secondary));
            let (msg, color) = if src.missing {
                (crate::tr!("· le fichier a été supprimé, cette page est gardée car modifiée ici", "· the file was deleted, this page is kept because it was edited here"), ORANGE)
            } else if src.conflict {
                (crate::tr!("· le fichier a changé, mais cette page a été modifiée ici : elle n'est plus mise à jour", "· the file changed, but this page was edited here: it's no longer updated"), ORANGE)
            } else if edited {
                (crate::tr!("· modifiée ici : elle ne suit plus le fichier", "· edited here: it no longer follows the file"), ORANGE)
            } else {
                (crate::tr!("· suit le fichier automatiquement", "· follows the file automatically"), t.tertiary)
            };
            ui.label(RichText::new(msg).size(12.5).color(color));
            if (edited || src.conflict) && !src.missing && link(ui, crate::tr!("Revenir au fichier", "Back to the file")) {
                actions.push(Action::RevertDoc(page_id.to_string()));
            }
            if !src.missing && link(ui, crate::tr!("Ouvrir le fichier", "Open the file")) {
                let _ = crate::opener::open_path(std::path::Path::new(&src.path));
            }
        });
    });
}

/// One row of the project's page tree.
#[derive(Clone)]
pub struct PageRow {
    pub id: String,
    pub depth: usize,
    pub icon: String,
    pub title: String,
    pub has_kids: bool,
    pub rel: String,
}

/// The project's sub-pages, depth first.
pub(super) fn page_tree(ws: &Workspace, root: &str) -> Vec<PageRow> {
    fn walk(ws: &Workspace, id: &str, depth: usize, out: &mut Vec<PageRow>) {
        for c in ws.children(Some(id)) {
            let kids = !ws.children(Some(&c.id)).is_empty();
            out.push(PageRow {
                id: c.id.clone(),
                depth,
                icon: page_icon(c).to_string(),
                title: c.display_title(),
                has_kids: kids,
                rel: c.source.as_ref().map(|s| s.rel.clone()).unwrap_or_default(),
            });
            if depth < 6 {
                walk(ws, &c.id, depth + 1, out);
            }
        }
    }
    let mut out = vec![];
    walk(ws, root, 0, &mut out);
    out
}

/// The project's pages (README, documentation…) as a tidy, foldable tree.
fn pages_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let (page_id, t, ro) = (cx.page_id, cx.t, cx.pr.read_only);
    let pages = cx.pages;
    let actions = &mut *cx.actions;
    card(ui, t, extra, |ui| {
        card_title(
            ui,
            "Pages",
            &if pages.is_empty() {
                String::new()
            } else {
                pages.len().to_string()
            },
            t,
        );
        if pages.is_empty() {
            ui.label(
                RichText::new(crate::tr!(
                    "Le README et le dossier docs/ du projet apparaîtront ici en pages.",
                    "The project's README and docs/ folder will show up here as pages."
                ))
                .color(t.tertiary)
                .italics(),
            );
        }
        tree_list(ui, pages, 1, t, actions);
        if !ro {
            ui.add_space(4.0);
            if link(ui, crate::tr!("+ Nouvelle page", "+ New page")) {
                actions.push(Action::NewPage(Some(page_id.to_string())));
            }
        }
    })
}

/// Rows of a page tree: fold arrows, icon, title, the file path on hover; a click opens.
/// Branches at `fold_from` levels and deeper start folded.
pub(super) fn tree_list(
    ui: &mut egui::Ui,
    pages: &[PageRow],
    fold_from: usize,
    t: &Tone,
    actions: &mut Vec<Action>,
) {
    // Folded branches: everything below a folded row is skipped.
    let mut hide_below: Option<usize> = None;
    for p in pages {
        if let Some(d) = hide_below {
            if p.depth > d {
                continue;
            }
            hide_below = None;
        }
        let fold_key = ("page-folded", p.id.as_str());
        let folded = p.has_kids && (flag(ui, fold_key) != (p.depth >= fold_from));
        let row_h = 28.0;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
        let a = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
        if a > 0.0 {
            ui.painter()
                .rect_filled(rect, 6.0, t.hover.gamma_multiply(a));
        }
        let x0 = rect.left() + 4.0 + p.depth as f32 * 18.0 + 3.0 * a;
        // Fold arrow.
        let arrow =
            egui::Rect::from_min_size(egui::pos2(x0, rect.top() + 6.0), egui::vec2(16.0, 16.0));
        let mut arrow_clicked = false;
        if p.has_kids {
            let ar = ui.interact(arrow, resp.id.with("fold"), egui::Sense::click());
            icons::paint(
                ui.painter(),
                arrow.shrink(2.0),
                if folded {
                    icons::Icon::ChevronRight
                } else {
                    icons::Icon::ChevronDown
                },
                t.tertiary,
            );
            arrow_clicked = ar.clicked();
            if arrow_clicked {
                toggle_flag(ui, fold_key);
            }
        }
        let x = x0 + 20.0;
        ui.painter().text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            &p.icon,
            FontId::proportional(14.0),
            t.text,
        );
        let path_w = if p.rel.is_empty() {
            0.0
        } else {
            ui.painter()
                .layout_no_wrap(p.rel.clone(), FontId::monospace(11.0), t.tertiary)
                .size()
                .x
                .min(w * 0.4)
        };
        let mut job = egui::text::LayoutJob::single_section(
            p.title.clone(),
            egui::TextFormat::simple(FontId::proportional(14.0), t.text),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (rect.right() - x - 26.0 - path_w - 16.0).max(40.0),
        );
        let g = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(
            egui::pos2(x + 24.0, rect.center().y - g.size().y / 2.0),
            g,
            t.text,
        );
        if !p.rel.is_empty() && resp.hovered() {
            let mut job = egui::text::LayoutJob::single_section(
                p.rel.clone(),
                egui::TextFormat::simple(FontId::monospace(11.0), t.tertiary),
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(path_w);
            let g = ui.fonts_mut(|f| f.layout_job(job));
            ui.painter().galley(
                egui::pos2(
                    rect.right() - 8.0 - g.size().x,
                    rect.center().y - g.size().y / 2.0,
                ),
                g,
                t.tertiary,
            );
        }
        if resp.clicked() && !arrow_clicked {
            actions.push(Action::Open(p.id.clone()));
        }
        if folded {
            hide_below = Some(p.depth);
        }
    }
}

/// A documentation folder: everything inside it, as a tree.
pub(super) fn folder_view(
    ui: &mut egui::Ui,
    rel: &str,
    pages: &[PageRow],
    t: &Tone,
    actions: &mut Vec<Action>,
) {
    let files = pages.iter().filter(|p| !p.has_kids).count();
    card(ui, t, 0.0, |ui| {
        let what = if rel.is_empty() {
            crate::tr!("Dossier", "Folder").to_string()
        } else {
            crate::trf!("Dossier {rel}", "Folder {rel}")
        };
        card_title(
            ui,
            crate::tr!("Contenu", "Contents"),
            &crate::trf!(
                "{files} fichier{s}",
                "{files} file{s}",
                s = crate::i18n::plural(files)
            ),
            t,
        );
        ui.label(
            RichText::new(what)
                .font(FontId::monospace(12.0))
                .color(t.tertiary),
        );
        ui.add_space(6.0);
        if pages.is_empty() {
            ui.label(
                RichText::new(crate::tr!("Ce dossier est vide.", "This folder is empty."))
                    .color(t.tertiary)
                    .italics(),
            );
        }
        tree_list(ui, pages, usize::MAX, t, actions);
    });
}

/// "Nouvelle session" buttons: a small terminal mark tinted per tool, then the name.
/// What the « Nouvelle session » line of the « Sessions IA » card opens.
#[derive(Debug, PartialEq)]
struct SessionPick {
    label: &'static str,
    cmd: Option<&'static str>,
    accent: Color32,
    /// The models offered for it (empty: only « par défaut »).
    models: &'static [&'static str],
    /// The model chosen; empty for « par défaut ».
    model: String,
}

/// The AI chosen by its label among `launchers` (the first one when that label is gone, an
/// AI unplugged meanwhile), and the model chosen if that AI offers it (else « par défaut »).
fn new_session_pick(
    launchers: &[(&'static str, Option<&'static str>, Color32)],
    ai: &str,
    model: &str,
) -> SessionPick {
    let (label, cmd, accent) = launchers
        .iter()
        .find(|(l, _, _)| *l == ai)
        .or(launchers.first())
        .copied()
        .unwrap_or(("Terminal", None, Color32::GRAY));
    let models = crate::setup::Ai::from_label(label)
        .map(|a| a.models())
        .unwrap_or(&[]);
    let model = if models.contains(&model) {
        model.to_string()
    } else {
        String::new()
    };
    SessionPick {
        label,
        cmd,
        accent,
        models,
        model,
    }
}

impl SessionPick {
    /// The command opened in the terminal: the AI's program, with `--model <name>` (an option
    /// Claude Code, Codex and Gemini CLI all take) for a chosen model, and nothing added for
    /// « par défaut ». None: the shell.
    fn command(&self) -> Option<String> {
        let cmd = self.cmd?;
        Some(if self.model.is_empty() {
            cmd.to_string()
        } else {
            format!(
                "{cmd} --model {}",
                crate::sessions::launch_quote(&self.model)
            )
        })
    }
}

fn launch_pill(ui: &mut egui::Ui, label: &str, accent: Color32, t: &Tone) -> egui::Response {
    let font = FontId::proportional(12.5);
    let g = ui.painter().layout_no_wrap(label.to_string(), font, t.text);
    let size = egui::vec2(g.size().x + 40.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 13.0, if resp.hovered() { t.hover } else { t.card });
    p.rect_stroke(
        rect,
        13.0,
        egui::Stroke::new(
            1.0,
            if resp.hovered() {
                accent.gamma_multiply(0.8)
            } else {
                t.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    // Terminal mark: a rounded square with "›_".
    let m = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::vec2(16.0, 14.0),
    );
    p.rect_filled(m, 3.0, accent.gamma_multiply(0.22));
    let c = m.center();
    let s = egui::Stroke::new(1.4, accent);
    p.line_segment([c + egui::vec2(-4.5, -3.0), c + egui::vec2(-1.5, 0.0)], s);
    p.line_segment([c + egui::vec2(-1.5, 0.0), c + egui::vec2(-4.5, 3.0)], s);
    p.line_segment([c + egui::vec2(0.5, 3.5), c + egui::vec2(4.5, 3.5)], s);
    p.galley(
        egui::pos2(rect.left() + 30.0, rect.center().y - g.size().y / 2.0),
        g,
        t.text,
    );
    resp
}

// ---------------------------------------------------------------- "Regard extérieur"

/// The review and the AI that wrote it, or why it failed: filled by the background thread.
type ReviewResult = Arc<std::sync::Mutex<Option<Result<(String, crate::sessions::Tool), String>>>>;

/// A review being written in the background.
pub struct ReviewJob {
    result: ReviewResult,
}

#[derive(Clone, Default)]
struct ReviewRequest {
    page_id: String,
    folder: String,
    prefer: Option<crate::sessions::Tool>,
}

fn review_key() -> egui::Id {
    egui::Id::unique("review-request")
}

impl NotesApp {
    /// Start the review a button asked for, and collect the finished ones.
    pub(super) fn review_tick(&mut self, ctx: &egui::Context) {
        if let Some(r) = ctx.data_mut(|d| d.remove_temp::<ReviewRequest>(review_key()))
            && !self.reviews.contains_key(&r.page_id)
        {
            let out: Arc<std::sync::Mutex<Option<_>>> = Arc::default();
            let (o2, c2) = (out.clone(), ctx.clone());
            let code = self.code_forced(&r.page_id);
            std::thread::spawn(move || {
                let res = crate::sync::ask_review(&r.folder, code, r.prefer);
                *o2.lock_or_recover() = Some(res);
                c2.request_repaint();
            });
            self.reviews
                .insert(r.page_id.clone(), ReviewJob { result: out });
        }
        let done: Vec<String> = self
            .reviews
            .iter()
            .filter(|(_, j)| j.result.lock_or_recover().is_some())
            .map(|(k, _)| k.clone())
            .collect();
        for id in done {
            let Some(job) = self.reviews.remove(&id) else {
                continue;
            };
            let Some(res) = job.result.lock_or_recover().take() else {
                continue;
            };
            match res {
                Ok((text, tool)) => {
                    if let Some(pr) = self.ws.page_mut(&id).and_then(|p| p.project.as_mut()) {
                        pr.review = Some(crate::project::Review {
                            text: crate::richtext::clean(&text, 2500),
                            by: tool.label().to_string(),
                            at: crate::model::now_ms(),
                        });
                        pr.touch();
                    }
                    self.detect_changes();
                }
                Err(e) => self.fail(crate::trf!(
                    "Regard extérieur impossible : {e}",
                    "Outside view failed: {e}"
                )),
            }
        }
        if !self.reviews.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }
}

/// "### Avis / ### Projets similaires / ### Suggestions": side by side when there is room
/// (each in a soft tile with its accent), one under the other otherwise.
fn review_sections(ui: &mut egui::Ui, text: &str, t: &Tone) {
    let mut parts: Vec<(String, String)> = vec![];
    for line in text.lines() {
        if let Some(h) = line.trim().strip_prefix("### ") {
            parts.push((h.trim().to_string(), String::new()));
        } else if let Some(last) = parts.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        } else if !line.trim().is_empty() {
            parts.push((String::new(), format!("{line}\n")));
        }
    }
    let w = ui.available_width();
    let n = parts.len();
    let cols = if n >= 2 && w >= 860.0 {
        n.min(3)
    } else if n >= 2 && w >= 560.0 {
        2
    } else {
        1
    };
    if cols == 1 {
        super::rich::markdown(ui, text, TEXT, t);
        return;
    }
    let accents = [super::style::PINK, super::style::PURPLE, GREEN];
    let gap = 12.0;
    // Tiles of a row share the tallest one's height (from the last frame); a row with
    // fewer tiles shares its width between them.
    for (ri, row) in parts.chunks(cols).enumerate() {
        let k = row.len() as f32;
        let cw = ((w - gap * (k - 1.0)) / k).floor();
        let key = egui::Id::unique(("review-row", ri, cols, (w as i32)));
        let tallest: f32 = ui.ctx().data(|d| d.get_temp(key)).unwrap_or(0.0);
        let mut now = 0.0f32;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (ci, (title, body)) in row.iter().enumerate() {
                let accent = accents[(ri * cols + ci) % accents.len()];
                let r = egui::Frame::new()
                    .fill(accent.gamma_multiply(0.06))
                    .stroke(egui::Stroke::new(1.0, accent.gamma_multiply(0.25)))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(cw - 26.0);
                        ui.vertical(|ui| {
                            ui.set_width(cw - 26.0);
                            let top = ui.cursor().top();
                            if !title.is_empty() {
                                ui.label(
                                    RichText::new(title)
                                        .font(semibold(14.0))
                                        .color(accent.lerp_to_gamma(t.text, 0.4)),
                                );
                                ui.add_space(4.0);
                            }
                            super::rich::markdown(ui, body.trim(), 13.5, t);
                            let used = ui.cursor().top() - top;
                            now = now.max(used);
                            if tallest > used {
                                ui.add_space(tallest - used);
                            }
                        });
                    });
                let _ = r;
            }
        });
        if (now - tallest).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(key, now));
            ui.ctx().request_repaint();
        }
        ui.add_space(gap);
    }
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

/// "Question rapide": one compact line to ask the AI something about the project (« would
/// this feature be worth it? »), with no card around it. Sending opens the project's
/// conversation in full page (`conversation`), where the answer comes and the thread goes
/// on; under the field, one line leads back to it while the AI answers or after.
fn quick_question(ui: &mut egui::Ui, cx: &mut Cx) {
    let (page_id, t) = (cx.page_id, cx.t);
    let prefer = cx.live.first().map(|s| s.tool);
    let folder = cx.pr.folder.trim().to_string();
    let text_key = egui::Id::unique(("quick-question", page_id));
    let mut text: String = ui.ctx().data(|d| d.get_temp(text_key)).unwrap_or_default();
    let asking = cx.ai.asking(page_id).map(String::from);
    let hint = if cx.pr.is_code() {
        crate::tr!(
            "Question rapide à l'IA, ex. « telle fonctionnalité serait-elle intéressante ? »",
            "Quick question to the AI, e.g. « would this feature be worth it? »"
        )
    } else {
        crate::tr!(
            "Question rapide à l'IA, ex. « que me reste-t-il à rendre ? », « quel document manque ? »",
            "Quick question to the AI, e.g. « what do I still have to hand in? », « which document is missing? »"
        )
    };
    // A field with a thin border, one line high: the page's text goes on right under it.
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            // Full width, so its right edge lines up with the band and the sections around it.
            ui.set_width(ui.available_width());
            inline_row(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(18.0, INLINE_H), egui::Sense::hover());
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    "?",
                    semibold(15.0),
                    super::style::PURPLE,
                );
                let send_w = 180.0;
                let edit = ui.add_enabled(
                    asking.is_none(),
                    inline_edit(egui::TextEdit::singleline(&mut text))
                        .hint_text(hint)
                        .char_limit(crate::sync::QUESTION_MAX)
                        .desired_width((ui.available_width() - send_w).max(80.0)),
                );
                let ready = asking.is_none() && !text.trim().is_empty();
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let sent = ui
                    .add_enabled_ui(ready, |ui| action_link(ui, crate::tr!("Demander", "Ask")))
                    .inner
                    .clicked();
                // « Avis d'abord »: the AI gives its opinion on the idea and asks its questions
                // first. Grey: « Demander » is the field's main action, the one blue.
                let framed = ui
                    .add_enabled_ui(ready, |ui| {
                        quiet_link(ui, crate::tr!("Avis d'abord", "Opinion first"), t).on_hover_text(crate::tr!(
                            "L'IA donne son avis sur l'idée et pose ses questions avant toute étape.",
                            "The AI gives its opinion on the idea and asks its questions before any step."
                        ))
                    })
                    .inner
                    .clicked();
                if ready && (sent || enter || framed) {
                    super::ai_fill::request(
                        ui.ctx(),
                        super::ai_fill::AiReq::Question {
                            page_id: page_id.to_string(),
                            folder: folder.clone(),
                            question: text.trim().to_string(),
                            prefer,
                            framing: framed,
                        },
                    );
                    text.clear();
                    // The answer comes in the conversation, in full page.
                    super::conversation::open(ui.ctx(), page_id);
                }
            });
        });
    // The conversation going on, or the last one: one line to go back to it.
    let last = asking
        .clone()
        .or_else(|| cx.ai.answers.get(page_id).map(|a| a.question.clone()));
    if let Some(q) = last {
        ui.add_space(2.0);
        inline_row(ui, |ui| {
            ui.add_space(8.0);
            let busy = asking.is_some();
            if busy {
                ui.add(egui::Spinner::new().size(12.0));
            }
            let open_w = 150.0;
            let line = if busy {
                crate::trf!(
                    "L'IA répond à « {} »",
                    "The AI is answering « {} »",
                    crate::richtext::one_line(&q, 60)
                )
            } else {
                crate::trf!(
                    "Dernière question : « {} »",
                    "Last question: « {} »",
                    crate::richtext::one_line(&q, 60)
                )
            };
            ui.allocate_ui(egui::vec2((ui.available_width() - open_w).max(60.0), INLINE_H), |ui| {
                ui.add(
                    egui::Label::new(RichText::new(line).size(12.5).color(t.tertiary)).truncate(),
                );
            });
            // Grey: « Demander », just above, is the field's one blue action.
            if quiet_link(
                ui,
                crate::tr!("Ouvrir la conversation", "Open the conversation"),
                t,
            )
            .on_hover_text(crate::tr!(
                "La question, la réponse de l'IA et la suite de l'échange, en pleine page",
                "The question, the AI's answer and the rest of the exchange, in full page"
            ))
            .clicked()
            {
                super::conversation::open(ui.ctx(), page_id);
            }
        });
    }
    ui.ctx().data_mut(|d| d.insert_temp(text_key, text));
}

fn review_card(ui: &mut egui::Ui, cx: &mut Cx) {
    let (page_id, t) = (cx.page_id, cx.t);
    let pr = &*cx.pr;
    let prefer = cx.live.first().map(|s| s.tool);
    let reviewing = cx.reviewing || cx.ai.filling(page_id);
    let code = pr.is_code();
    card(ui, t, 0.0, |ui| {
        let by = pr
            .review
            .as_ref()
            .map(|r| format!("{} · {}", r.by, relative_time(r.at)))
            .unwrap_or_default();
        card_title(ui, crate::tr!("Regard extérieur", "Outside view"), &by, t);
        let ask = |ui: &mut egui::Ui, label: &str| {
            let folder = pr.folder.trim().to_string();
            let ok = !folder.is_empty() && crate::project::normalize_folder(&folder).is_dir();
            let r = ui.add_enabled(ok, egui::Button::new(RichText::new(label).size(13.0)));
            let r = if ok {
                r.on_hover_text(crate::tr!("L'IA lit le projet sans rien modifier, regarde le web, puis répond en quelques lignes (1 à 3 min, sur votre abonnement).", "The AI reads the project without changing anything, looks at the web, then answers in a few lines (1 to 3 min, on your subscription)."))
            } else {
                r.on_disabled_hover_text(crate::tr!(
                    "Indiquez d'abord le dossier du projet",
                    "Set the project's folder first"
                ))
            };
            if r.clicked() {
                let req = ReviewRequest {
                    page_id: page_id.to_string(),
                    folder,
                    prefer,
                };
                ui.ctx().data_mut(|d| d.insert_temp(review_key(), req));
            }
        };
        if reviewing {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0));
                let text = if code {
                    crate::tr!("L'IA lit le projet et cherche des projets similaires… (1 à 3 minutes)", "The AI reads the project and looks for similar projects… (1 to 3 minutes)")
                } else {
                    crate::tr!("L'IA parcourt les documents et cherche des ressources utiles… (1 à 3 minutes)", "The AI looks through the documents and for useful resources… (1 to 3 minutes)")
                };
                ui.label(RichText::new(text).color(t.secondary));
            });
        } else if let Some(r) = &pr.review {
            review_sections(ui, &r.text, t);
            ui.add_space(6.0);
            ask(ui, crate::tr!("Redemander un avis", "Ask again"));
        } else {
            ui.add(
                egui::Label::new(
                    RichText::new(if code {
                        crate::tr!("Demandez à l'IA branchée sur ce projet un avis court et sans complaisance, les projets similaires apparus récemment, et des idées pour la suite.", "Ask the AI plugged into this project for a short, frank opinion, the similar projects that appeared recently, and ideas for what's next.")
                    } else {
                        crate::tr!("Demandez à l'IA un avis court et sans complaisance sur ce projet, des ressources utiles (sites officiels, guides, modèles) et les prochaines actions.", "Ask the AI for a short, frank opinion on this project, useful resources (official sites, guides, templates) and the next actions.")
                    })
                        .color(t.secondary),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            ask(
                ui,
                crate::tr!("Demander un avis à l'IA", "Ask the AI for an opinion"),
            );
        }
    });
}
