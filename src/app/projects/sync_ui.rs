//! « Synchroniser avec les IA » on the "Projets" dashboard: the folders to pick, the run's
//! progress, and the line of the AIs plugged in.

use super::*;

impl NotesApp {
    /// Folders to offer: every repository where Claude Code / Codex worked (last 60 days)
    /// and every project with a folder. Recent ones (30 days) are ticked, at most 8.
    pub(in crate::app) fn sync_candidates(&self) -> Vec<SyncCandidate> {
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
    pub(super) fn sync_view(&mut self, ui: &mut egui::Ui, width: f32, t: &Tone) {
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
                            Failed(_) => ("✖", crate::app::style::RED),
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
    pub(super) fn mcp_line(&mut self, ui: &mut egui::Ui, t: &Tone) {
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
                                        .color(crate::app::style::RED),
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
