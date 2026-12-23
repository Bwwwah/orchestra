//! The "Projets" dashboard: one card per project, the « Nouveau projet » form, and the offer to
//! bring in more projects.

use super::*;

/// What the « Nouveau projet » form holds.
#[derive(Default)]
pub(in crate::app) struct NewProject {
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
pub(super) fn template_picker(ui: &mut egui::Ui, chosen: &mut Option<Template>, t: &Tone) -> bool {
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
    pub(in crate::app) fn projects_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if self.ws.settings.new_ui {
            return self.project_choice_view(ui, actions);
        }
        let t = tone(ui.visuals().dark_mode);
        let avail = ui.available_width();
        let width = 960.0f32.min(avail - 40.0).max(300.0);
        ui.add_space(50.0);
        ui.horizontal(|ui| {
            ui.add_space(((avail - width) / 2.0).max(20.0));
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::tr!("Projets", "Projects")).font(bold(crate::app::style::TITLE)).color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.new_project.is_none() {
                            let r = crate::app::style::primary(ui, crate::tr!("+ Nouveau projet", "+ New project"));
                            crate::app::tutorial::mark(ui, "projects:new", r.rect);
                            if r.clicked() {
                                self.new_project = Some(NewProject::default());
                            }
                        }
                        let busy = self.sync_dialog.is_some() || self.sync_run.is_some();
                        let sync = ui
                            .add_enabled_ui(!busy, |ui| crate::app::style::secondary(ui, crate::tr!("Synchroniser avec les IA", "Sync with the AIs")))
                            .inner
                            .on_hover_text(crate::tr!("Demande à Claude Code (ou Codex) de se brancher au tableau de bord et de faire l'état des lieux de vos projets", "Asks Claude Code (or Codex) to plug into the dashboard and write where each of your projects stands"));
                        crate::app::tutorial::mark(ui, "projects:sync", sync.rect);
                        if sync.clicked() {
                            self.sync_dialog = Some(self.sync_candidates());
                        }
                    });
                });
                ui.label(RichText::new(crate::tr!("Où en est chaque projet et ce qu'il reste à faire.", "Where each project stands and what is left to do.")).color(t.secondary));
                self.mcp_line(ui, &t);
                ui.add_space(16.0);

                self.project_forms(ui, width, &t, actions);

                let projects: Vec<(String, String, String, Project, u64)> = self
                    .ws
                    .projects()
                    .into_iter()
                    .map(|p| (p.id.clone(), page_icon(p).to_string(), p.display_title(), p.project.clone().unwrap_or_default(), p.updated))
                    .collect();
                self.project_cards(ui, width, &t, actions, projects);
            });
        });
    }

    /// The forms above the projects, on both interfaces: the sync with the AIs while it is
    /// asked or running, and « Nouveau projet » while it is open (a folder dropped on the
    /// window opens it).
    pub(super) fn project_forms(&mut self, ui: &mut egui::Ui, width: f32, t: &Tone, actions: &mut Vec<Action>) {
                self.sync_view(ui, width, t);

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
                                let fr = ui.add(egui::TextEdit::singleline(folder).hint_text(crate::tr!("~/Code/mon-projet", "~/Code/my-project")).font(faces::Faces::of(ui.ctx()).code(13.0)).desired_width(f32::INFINITY));
                                if title.is_empty() && folder.is_empty() && !fr.has_focus() && !busy {
                                    fr.request_focus();
                                }
                            });
                            ui.end_row();
                            ui.label(crate::tr!("Nom", "Name"));
                            let auto = std::path::Path::new(folder.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            ui.add(egui::TextEdit::singleline(title).hint_text(if auto.is_empty() { crate::tr!("Mon projet", "My project").to_string() } else { auto }).font(faces::field(ui)).desired_width(f32::INFINITY));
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
                        crate::app::ai_fill::request(ui.ctx(), crate::app::ai_fill::AiReq::FillFolder { folder });
                    }
                } else if cancel {
                    self.new_project = None;
                }
                // The form stays open behind the settings, its template still chosen.
                if open_packs {
                    self.show_skill_packs();
                }
    }

    /// The old interface's cards, most recent activity first, or what to do without any.
    fn project_cards(&mut self, ui: &mut egui::Ui, width: f32, t: &Tone, actions: &mut Vec<Action>, projects: Vec<(String, String, String, Project, u64)>) {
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
                            crate::app::tutorial::mark(ui, "projects:card", rect);
                        }
                        let p = ui.painter();
                        p.rect_filled(rect, 12.0, if resp.hovered() { t.selected } else { t.card });
                        p.rect_stroke(rect, 12.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                        let inner = rect.shrink(16.0);
                        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
                        ui2.spacing_mut().item_spacing.y = 6.0;
                        ui2.horizontal(|ui| {
                            ui.label(RichText::new(icon).size(20.0));
                            let mut job = egui::text::LayoutJob::single_section(title.clone(), egui::TextFormat::simple(semibold(crate::app::style::HEADING), t.text));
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
                        // One bar per task, as at the top of the project's page.
                        ui2.add_space(6.0);
                        if pr.steps.is_empty() {
                            ui2.add_space(14.0);
                        } else {
                            crate::app::parts::score(&mut ui2, &pr.steps, crate::app::parts::ScoreSize::Card, &t);
                        }
                        ui2.add_space(6.0);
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
                                crate::app::live_ui::faces(ui, &names, t.card);
                            }
                        });
                        if resp.clicked() {
                            actions.push(Action::Open(id.clone()));
                        }
                    }
                });
                self.more_projects_view(ui, width, t);
    }
}

impl NotesApp {
    /// Below the cards: bring in more projects, by syncing with the AIs (every folder where
    /// Claude Code or Codex worked is offered there) or by adding one by hand.
    pub(super) fn more_projects_view(&mut self, ui: &mut egui::Ui, width: f32, t: &Tone) {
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
                    if crate::app::style::primary(ui, crate::tr!("Synchroniser avec les IA", "Sync with the AIs"))
                        .on_hover_text(crate::tr!("Choisissez les dossiers : Claude Code (ou Codex) crée les projets et fait leur état des lieux", "Pick the folders: Claude Code (or Codex) creates the projects and writes where they stand"))
                        .clicked()
                    {
                        self.sync_dialog = Some(self.sync_candidates());
                    }
                    if crate::app::style::secondary(ui, crate::tr!("+ Nouveau projet", "+ New project")).on_hover_text(crate::tr!("À partir d'un dossier ; astuce : glissez-le sur la fenêtre", "From a folder; tip: drop it on the window")).clicked() {
                        self.new_project = Some(NewProject::default());
                    }
                });
            });
        });
    }
}
