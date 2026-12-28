//! Updates in the window: a check at start-up (then every 6 hours), a card in the sidebar
//! when a newer version is out, and the settings (repository, automatic check).

use super::*;
use crate::update::{self, Release};
use std::sync::{Arc, Mutex};

type Slot<T> = Arc<Mutex<Option<T>>>;

/// What the window says when the workspace file was written by a newer Orchestra.
pub(super) fn newer_data_message() -> String {
    crate::tr!(
        "Données écrites par une version plus récente d'Orchestra : mettez Orchestra à jour pour ne rien perdre de ce qu'elle a ajouté.",
        "Data written by a newer version of Orchestra: update Orchestra so nothing it added is lost."
    )
    .to_string()
}

/// The details, on hover: which file, and the two format numbers.
fn newer_data_detail(read: u32, path: &std::path::Path) -> String {
    crate::trf!(
        "{} est au format de données {read}, cette version ({}) lit jusqu'au format {}.",
        "{} is in data format {read}, this version ({}) reads up to format {}.",
        path.display(),
        update::VERSION,
        crate::model::DATA_FORMAT
    )
}

#[derive(Default)]
pub struct Upd {
    check: Slot<Result<Release, String>>,
    checking: bool,
    checked: Option<Instant>,
    started: Option<Instant>,
    pub available: Option<Release>,
    /// The latest published version, newer or not: its notes are shown in the settings.
    latest: Option<Release>,
    /// The settings show the release notes (asked before the check came back: shown then).
    notes_open: bool,
    pub last: Option<Result<String, String>>,
    install: Slot<Result<std::path::PathBuf, String>>,
    installing: bool,
    ready: Option<std::path::PathBuf>,
}

impl NotesApp {
    fn update_repo(&self) -> String {
        let r = self.ws.settings.update_repo.trim();
        if r.is_empty() {
            update::built_in_repo().unwrap_or("").to_string()
        } else {
            r.to_string()
        }
    }

    pub(super) fn check_updates(&mut self, ctx: &egui::Context) {
        let repo = self.update_repo();
        if repo.is_empty() || self.upd.checking {
            return;
        }
        self.upd.checking = true;
        self.upd.checked = Some(Instant::now());
        let (slot, c) = (self.upd.check.clone(), ctx.clone());
        std::thread::spawn(move || {
            *slot.lock_or_recover() = Some(update::latest(&repo));
            c.request_repaint();
        });
    }

    /// Once per frame: start the checks, collect their results.
    pub(super) fn update_tick(&mut self, ctx: &egui::Context) {
        let started = *self.upd.started.get_or_insert_with(Instant::now);
        let auto = !self.ws.settings.no_update_check
            && self.windows.main()
            && std::env::var_os("ORCHESTRA_NO_SESSIONS").is_none();
        let due = match self.upd.checked {
            None => started.elapsed().as_secs() >= 5,
            Some(t) => t.elapsed().as_secs() >= 6 * 3600,
        };
        if auto && due {
            self.check_updates(ctx);
        }
        if let Some(r) = self.upd.check.lock_or_recover().take() {
            self.upd.checking = false;
            if let Ok(rel) = &r {
                self.upd.latest = Some(rel.clone());
            }
            match r {
                Ok(rel) if update::newer(&rel.tag, update::VERSION) => {
                    self.upd.last = Some(Ok(crate::trf!(
                        "Version {} disponible.",
                        "Version {} available.",
                        rel.tag
                    )));
                    self.upd.available = Some(rel);
                }
                Ok(rel) => {
                    self.upd.last = Some(Ok(crate::trf!(
                        "À jour (dernière version : {}).",
                        "Up to date (latest version: {}).",
                        rel.tag
                    )));
                    self.upd.available = None;
                }
                Err(e) => self.upd.last = Some(Err(e)),
            }
        }
        let done = self.upd.install.lock_or_recover().take();
        if let Some(r) = done {
            self.upd.installing = false;
            match r {
                Ok(p) => {
                    self.upd.ready = Some(p);
                    self.info(crate::tr!(
                        "Mise à jour installée : redémarrez pour l'utiliser.",
                        "Update installed: restart to use it."
                    ));
                }
                Err(e) => self.fail(crate::trf!(
                    "Mise à jour impossible : {e}",
                    "Update failed: {e}"
                )),
            }
        }
    }

    fn install_update(&mut self, ctx: &egui::Context) {
        let Some(rel) = self.upd.available.clone() else {
            return;
        };
        let repo = self.update_repo();
        self.upd.installing = true;
        let (slot, c) = (self.upd.install.clone(), ctx.clone());
        std::thread::spawn(move || {
            *slot.lock_or_recover() = Some(update::install(&repo, &rel));
            c.request_repaint();
        });
    }

    /// An update is in place, not running yet.
    pub(super) fn update_waits(&self) -> bool {
        self.upd.ready.is_some()
    }

    fn restart_now(&mut self) {
        // Two versions of Orchestra must not write the same files.
        if let Some(name) = self.other_window() {
            self.info(crate::trf!(
                "« {name} » est ouvert dans une autre fenêtre : fermez-la, puis redémarrez.",
                "« {name} » is open in another window: close it, then restart."
            ));
            return;
        }
        if let Some(p) = self.upd.ready.clone() {
            // `exit` below runs no destructor: the terminals and sessions are stopped first
            // (a merge of a copy finishing meanwhile), then everything is saved.
            self.stop_children();
            self.keep_unsorted();
            self.save_now();
            self.windows.leave();
            update::restart(&p);
            std::process::exit(0);
        }
    }

    /// Sidebar, while the workspace file comes from a newer Orchestra (`newer_format`): a
    /// card that says so and asks to update, with a check for the new version.
    pub(super) fn newer_data_card(&mut self, ui: &mut egui::Ui, t: &Tone) {
        if !self.ws.newer_format() {
            return;
        }
        ui.add_space(6.0);
        let orange = super::style::ORANGE;
        let ctx = ui.ctx().clone();
        let mut check = false;
        egui::Frame::new()
            .fill(orange.gamma_multiply(0.12))
            .stroke(egui::Stroke::new(1.0, orange.gamma_multiply(0.5)))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // The sidebar's bottom is laid out bottom-up, its height not known ahead:
                // the lines are added last first, so the card reads title, message, action.
                // The update card offers to install it once the check found it.
                if self.upd.available.is_none() {
                    if self.upd.checking {
                        ui.add(egui::Spinner::new().size(12.0));
                    } else if update::target().is_none() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::tr!(
                                    "Lancée depuis le code : git pull puis cargo build.",
                                    "Running from source: git pull then cargo build."
                                ))
                                .size(12.0)
                                .color(t.tertiary),
                            )
                            .wrap(),
                        );
                    } else if super::projects::action_link(
                        ui,
                        crate::tr!("Chercher la mise à jour", "Look for the update"),
                    )
                    .clicked()
                    {
                        check = true;
                    }
                    ui.add_space(4.0);
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(newer_data_message())
                            .size(12.0)
                            .color(t.secondary),
                    )
                    .wrap(),
                );
                ui.label(
                    RichText::new(crate::tr!(
                        "Données d'une version plus récente",
                        "Data from a newer version"
                    ))
                    .font(semibold(13.0))
                    .color(t.text),
                )
                .on_hover_text(newer_data_detail(
                    self.ws.data_format,
                    &store::workspace_path(),
                ));
            });
        if check {
            self.check_updates(&ctx);
        }
    }

    /// Once, when the workspace read is found to come from a newer Orchestra: a red popup
    /// (nothing written, the inbox untouched; the sidebar card stays).
    pub(super) fn warn_newer_data(&mut self) {
        if self.ws.newer_format() {
            self.push_toast(newer_data_message(), true);
        }
    }

    /// Sidebar: "Mise à jour v0.3.0" with its notes on hover, then Installer / Redémarrer.
    pub(super) fn update_card(&mut self, ui: &mut egui::Ui, t: &Tone) {
        let Some(rel) = self.upd.available.clone() else {
            return;
        };
        ui.add_space(6.0);
        let accent = super::style::PURPLE;
        let ctx = ui.ctx().clone();
        let mut act = 0;
        egui::Frame::new()
            .fill(accent.gamma_multiply(0.12))
            .stroke(egui::Stroke::new(1.0, accent.gamma_multiply(0.45)))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let head = ui.label(
                    RichText::new(crate::trf!("Mise à jour {}", "Update {}", rel.tag))
                        .font(semibold(13.0))
                        .color(t.text),
                );
                if !rel.notes.is_empty() {
                    head.on_hover_ui(|ui| {
                        ui.set_max_width(320.0);
                        super::rich::markdown(ui, &rel.notes, 13.0, t);
                    });
                }
                ui.label(
                    RichText::new(crate::trf!(
                        "Vous avez la {}.",
                        "You have {}.",
                        update::VERSION
                    ))
                    .size(12.0)
                    .color(t.tertiary),
                );
                ui.add_space(4.0);
                if self.upd.ready.is_some() {
                    if super::projects::action_link(ui, crate::tr!("Redémarrer", "Restart"))
                        .clicked()
                    {
                        act = 2;
                    }
                } else if self.upd.installing {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(12.0));
                        ui.label(
                            RichText::new(crate::tr!("Installation…", "Installing…"))
                                .size(12.5)
                                .color(t.secondary),
                        );
                    });
                } else if update::target().is_none() {
                    ui.label(
                        RichText::new(crate::tr!(
                            "Lancée depuis le code : git pull puis cargo build.",
                            "Running from source: git pull then cargo build."
                        ))
                        .size(12.0)
                        .color(t.tertiary),
                    );
                } else if super::projects::action_link(ui, crate::tr!("Installer", "Install"))
                    .clicked()
                {
                    act = 1;
                }
            });
        match act {
            1 => self.install_update(&ctx),
            2 => self.restart_now(),
            _ => {}
        }
    }

    /// Settings › General › Updates.
    pub(super) fn update_settings(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        l: &super::settings::Look,
    ) {
        super::settings::section(ui, crate::tr!("Mises à jour", "Updates"), t, l);
        let built = update::built_in_repo().unwrap_or("");
        let ctx = ui.ctx().clone();
        super::settings::row(
            ui,
            crate::trf!("Version {}", "Version {}", update::VERSION).as_str(),
            crate::tr!(
                "Les nouvelles versions viennent des versions publiées sur le dépôt GitHub du projet.",
                "New versions come from the releases published on the project's GitHub repository."
            ),
            t,
            |ui| {
                if self.upd.checking {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if super::settings::button(
                    ui,
                    crate::tr!("Chercher une mise à jour", "Look for an update"),
                    t,
                    l,
                )
                .clicked()
                {
                    self.check_updates(&ctx);
                }
            },
        );
        if let Some(r) = &self.upd.last {
            let (text, color) = match r {
                Ok(m) => (m.clone(), t.secondary),
                Err(e) => (e.clone(), super::style::hues(ui).orange),
            };
            ui.label(RichText::new(text).size(13.0).color(color));
        }
        // What's in the latest version: its notes, fetched with the check.
        let repo = self.update_repo();
        super::settings::row(
            ui,
            crate::tr!("Notes de version", "Release notes"),
            crate::tr!(
                "Ce qui a changé dans la dernière version publiée.",
                "What changed in the latest published version."
            ),
            t,
            |ui| {
                let label = if self.upd.notes_open {
                    crate::tr!("Masquer", "Hide")
                } else {
                    crate::tr!("Voir", "Show")
                };
                if super::settings::button(ui, label, t, l).clicked() {
                    self.upd.notes_open = !self.upd.notes_open;
                    if self.upd.notes_open && self.upd.latest.is_none() {
                        self.check_updates(&ctx);
                    }
                }
            },
        );
        if self.upd.notes_open {
            egui::Frame::new()
                .fill(t.card)
                .stroke(egui::Stroke::new(1.0, t.border))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match &self.upd.latest {
                        Some(rel) => {
                            let font = super::faces::Faces::in_ui(ui).strong(14.0);
                            ui.label(
                                RichText::new(rel.tag.as_str())
                                    .font(font)
                                    .color(t.text),
                            );
                            if rel.notes.trim().is_empty() {
                                ui.label(
                                    RichText::new(crate::tr!(
                                        "Pas de notes pour cette version.",
                                        "No notes for this version."
                                    ))
                                    .size(13.0)
                                    .color(t.tertiary)
                                    .italics(),
                                );
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("release-notes")
                                    .max_height(320.0)
                                    .show(ui, |ui| {
                                        super::rich::markdown(ui, &rel.notes, 13.0, t);
                                    });
                            }
                        }
                        None if self.upd.checking => {
                            ui.horizontal(|ui| {
                                ui.add(egui::Spinner::new().size(12.0));
                                ui.label(
                                    RichText::new(crate::tr!(
                                        "Lecture des versions publiées…",
                                        "Reading the published versions…"
                                    ))
                                    .size(13.0)
                                    .color(t.secondary),
                                );
                            });
                        }
                        None => {
                            let why = if repo.is_empty() {
                                crate::tr!(
                                    "Indiquez le dépôt GitHub ci-dessous.",
                                    "Set the GitHub repository below."
                                )
                            } else {
                                crate::tr!(
                                    "Notes indisponibles pour l'instant.",
                                    "Notes unavailable for now."
                                )
                            };
                            ui.label(RichText::new(why).size(13.0).color(t.tertiary));
                        }
                    }
                    if !repo.is_empty()
                        && super::projects::action_link(
                            ui,
                            crate::tr!("Toutes les versions sur GitHub", "All versions on GitHub"),
                        )
                        .clicked()
                        && let Err(e) = crate::opener::open_url(&format!(
                            "https://github.com/{}/releases",
                            repo.trim()
                        ))
                    {
                        self.fail(e);
                    }
                });
        }
        let hint = if built.is_empty() {
            crate::tr!("compte/projet", "account/project").to_string()
        } else {
            built.to_string()
        };
        super::settings::row(
            ui,
            crate::tr!("Dépôt", "Repository"),
            crate::tr!(
                "Le projet GitHub d'où viennent les versions (compte/projet). S'il est privé, chaque personne doit y avoir accès et être connectée à GitHub sur son ordinateur.",
                "The GitHub project the versions come from (account/project). If it is private, each person needs access to it and to be signed in to GitHub on their computer."
            ),
            t,
            |ui| {
                if ui
                    .add(super::settings::field(
                        &mut self.ws.settings.update_repo,
                        &hint,
                        220.0,
                        t,
                        l,
                    ))
                    .changed()
                {
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
            },
        );
        let mut auto = !self.ws.settings.no_update_check;
        super::settings::row(
            ui,
            crate::tr!("Vérifier automatiquement", "Check automatically"),
            crate::tr!(
                "Au démarrage, puis toutes les 6 heures.",
                "At start-up, then every 6 hours."
            ),
            t,
            |ui| {
                if super::settings::switch(ui, &mut auto, l).changed() {
                    self.ws.settings.no_update_check = !auto;
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DATA_FORMAT, Workspace};

    /// Only a file in a format newer than this version's asks to update: an older file
    /// (0, before the number was written) or one of this version's doesn't.
    #[test]
    fn only_a_newer_data_format_asks_to_update() {
        let read = |n: u32| -> Workspace {
            serde_json::from_str(&format!("{{\"data_format\": {n}}}")).unwrap()
        };
        assert!(!read(0).newer_format());
        assert!(!read(DATA_FORMAT).newer_format());
        assert!(read(DATA_FORMAT + 1).newer_format());
        assert!(!Workspace::default().newer_format());
        let detail = newer_data_detail(DATA_FORMAT + 1, std::path::Path::new("/d/workspace.json"));
        assert!(detail.contains("/d/workspace.json"), "{detail}");
        assert!(detail.contains(&(DATA_FORMAT + 1).to_string()), "{detail}");
        assert!(detail.contains(update::VERSION), "{detail}");
        assert!(!newer_data_message().is_empty());
    }
}
