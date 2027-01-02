//! The "Projets" dashboard: one card per project, the « Nouveau projet » form, and the offer to
//! bring in more projects.

use super::*;

/// What the « Nouveau projet » form holds.
#[derive(Default)]
pub(in crate::app) struct NewProject {
    pub title: String,
    pub folder: String,
    /// What the person wants to obtain (`Project::goal`); empty when not said.
    pub goal: String,
    /// None: a bare project, whose kind and modules are guessed from its folder.
    pub template: Option<Template>,
    /// Asked for from a question of « Demander à l'IA », which will be about it.
    pub for_question: bool,
}

impl NewProject {
    /// The form for the idea written as a question: it becomes the goal, on one line like its
    /// field. What the form already holds stays.
    pub fn from_question(mut self, idea: &str) -> Self {
        let words: Vec<&str> = idea.split_whitespace().collect();
        if !words.is_empty() {
            self.goal = words.join(" ").chars().take(super::goal::GOAL_MAX).collect();
        }
        self.for_question = true;
        self
    }

    /// Create the project in `ws` and return its page id.
    pub fn create_in(&self, ws: &mut Workspace) -> String {
        let id = match self.template {
            Some(template) => ws.create_project_from(template, &self.title, &self.folder),
            None => ws.create_project(&self.title, &self.folder),
        };
        let goal = self.goal.trim();
        if !goal.is_empty()
            && let Some(pr) = ws.page_mut(&id).and_then(|p| p.project.as_mut())
        {
            pr.goal = goal.to_string();
        }
        id
    }
}

/// The choice of a template in the « Nouveau projet » form, and what the choice gives, with the
/// pack of skills it suggests. True: the person asked to see that pack on the screen Skills.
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
                "Dans Réglages › Skills : ce que fait chaque skill, à ajouter un par un. Chacun est contrôlé, et ce que le contrôle relève t'est expliqué avant de l'activer.",
                "In Settings › Skills: what each skill does, to add one by one. Each is checked, and what the check finds is explained before it is switched on."
            ))
            .clicked();
    });
    open
}

impl NotesApp {
    /// "Projets": every AI project as a card, most recent activity first.
    pub(in crate::app) fn projects_view(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        self.project_choice_view(ui, actions);
    }

    /// The forms above the projects: the sync with the AIs while it is
    /// asked or running, and « Nouveau projet » while it is open (a folder dropped on the
    /// window opens it).
    pub(super) fn project_forms(&mut self, ui: &mut egui::Ui, width: f32, t: &Tone, actions: &mut Vec<Action>) {
                self.sync_view(ui, width, t);

                // A folder dropped on the window: start a project from it.
                let dropped: Option<std::path::PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| p.is_dir()));
                if let Some(dir) = dropped {
                    let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    // The template picked and the goal written in the open form stay.
                    let form = self.new_project.take().unwrap_or_default();
                    self.new_project = Some(NewProject { title: name, folder: dir.display().to_string(), ..form });
                }

                // New project form: a name, the folder, and whether an AI should analyse it.
                let mut create = None;
                let mut cancel = false;
                let mut open_packs = false;
                if let Some(NewProject { title, folder, goal, template, for_question }) = self.new_project.as_mut() {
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
                                if folder::browse_button(ui, folder.trim().is_empty()) {
                                    folder::browse(ui.ctx(), "new-project", folder);
                                }
                                let fr = ui.add(egui::TextEdit::singleline(folder).hint_text(crate::tr!("~/Code/mon-projet", "~/Code/my-project")).font(faces::Faces::OURS.code(13.0)).desired_width(f32::INFINITY));
                                // Not while the person is in another field: they may start by the goal.
                                let elsewhere = ui.memory(|m| m.focused().is_some());
                                if title.is_empty() && folder.is_empty() && !elsewhere && !busy {
                                    fr.request_focus();
                                }
                            });
                            ui.end_row();
                            ui.label(crate::tr!("Nom", "Name"));
                            let auto = std::path::Path::new(folder.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            ui.add(egui::TextEdit::singleline(title).hint_text(if auto.is_empty() { crate::tr!("Mon projet", "My project").to_string() } else { auto }).font(faces::field(ui)).desired_width(f32::INFINITY));
                            ui.end_row();
                            ui.label(crate::tr!("Objectif", "Goal"));
                            ui.add(egui::TextEdit::singleline(goal).char_limit(super::goal::GOAL_MAX).hint_text(crate::tr!("Ce que le projet doit permettre d'obtenir (facultatif)", "What the project is meant to obtain (optional)")).font(faces::field(ui)).desired_width(f32::INFINITY));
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
                                let new = NewProject { title: name, folder: folder.trim().to_string(), goal: goal.clone(), template: *template, for_question: *for_question };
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
                let template = self.new_project.as_ref().and_then(|f| f.template);
                if let Some(pack) = template.and_then(crate::skills::packs::Pack::for_template)
                    && open_packs
                {
                    self.show_skill_pack(pack);
                }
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
