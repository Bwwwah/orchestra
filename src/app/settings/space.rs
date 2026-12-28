//! Settings › Équipe › Espace et membres: the space's name, its data folder and backups,
//! and deleting it.

use super::*;

impl NotesApp {
    pub(super) fn tab_general(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Espace et membres", "Space and members"),
            crate::tr!(
                "Le nom de votre espace et l'endroit où il est enregistré",
                "Your workspace's name and where it is saved"
            ),
            t,
        );
        section(ui, crate::tr!("Espace de travail", "Workspace"), t, l);
        row(
            ui,
            crate::tr!("Nom", "Name"),
            crate::tr!(
                "Affiché en haut du volet de gauche.",
                "Shown at the top of the left pane."
            ),
            t,
            |ui| self.space_name_field(ui, t, l),
        );
        self.member_settings(ui, t, l);
        self.team_settings(ui, t, l);
        section(ui, crate::tr!("Données", "Data"), t, l);
        let dir = store::data_dir();
        let path = dir.display().to_string();
        // What it holds first; the path from the home folder (« ~/… »), without the
        // account's name. « Copier le chemin » gives it whole.
        let shown = crate::app::projects::tilde(&path);
        row(
            ui,
            crate::tr!("Dossier des données", "Data folder"),
            &crate::trf!(
                "Vos pages et réglages, les copies des sessions autonomes, le suivi de l'abonnement.\n{shown}",
                "Your pages and settings, the copies of autonomous sessions, the subscription tracking.\n{shown}"
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Copier le chemin", "Copy the path"), t, l).clicked() {
                    ui.ctx().copy_text(path.clone());
                    self.ack(crate::tr!("Chemin copié.", "Path copied."));
                }
                if button(ui, crate::tr!("Ouvrir le dossier", "Open the folder"), t, l).clicked() {
                    let _ = std::fs::create_dir_all(&dir);
                    if let Err(e) = crate::opener::open_path(&dir) {
                        self.fail(crate::trf!(
                            "Impossible d'ouvrir le dossier : {e}",
                            "Couldn't open the folder: {e}"
                        ));
                    }
                }
            },
        );
        self.restore_rows(ui, t, l);
        self.data_folder_choice(ui, t, l);
        // « Mon espace » can't be deleted: no danger zone there.
        let here = store::space_id();
        if crate::space::load()
            .spaces
            .iter()
            .any(|s| !s.is_local() && s.id == here)
        {
            danger_zone(ui, t, |ui| self.delete_space_rows(ui, t, l));
        }
    }

    /// « Sauvegardes »: puts a daily backup, or a copy set aside, in place of the space's
    /// workspace.json once confirmed. The file as it was is kept aside first and shows in
    /// the same list, so a restoration can be undone. Not in a team space, whose common
    /// copy is the server's: a restored file would only be merged back into it.
    fn restore_rows(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let team = crate::space::current().server().is_some();
        let open = self.saved_copies.is_some();
        let desc = if team {
            crate::tr!(
                "Dans un espace d'équipe, le serveur garde la copie commune : la restauration n'est pas proposée ici.",
                "In a team space, the server keeps the common copy: restoring isn't offered here."
            )
        } else {
            crate::tr!(
                "Une copie par jour des 7 derniers jours d'utilisation, et celles mises de côté quand le fichier de vos pages était illisible ou avant une restauration.",
                "One copy a day for the last 7 days of use, and those kept aside when the file of your pages couldn't be read or before a restoration."
            )
        };
        row(ui, crate::tr!("Sauvegardes", "Backups"), desc, t, |ui| {
            if team {
                return;
            }
            let label = if open {
                crate::tr!("Fermer", "Close")
            } else {
                crate::tr!("Restaurer…", "Restore…")
            };
            if button(ui, label, t, l).clicked() {
                self.saved_copies = if open {
                    None
                } else {
                    Some(store::saved_copies(&store::workspace_path()))
                };
            }
        });
        let Some(copies) = self.saved_copies.clone() else {
            if self
                .danger_armed
                .as_deref()
                .is_some_and(|k| k.starts_with("restore:"))
            {
                self.danger_armed = None;
            }
            return;
        };
        if copies.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tr!(
                        "Aucune copie pour l'instant : une sauvegarde est faite chaque jour où Orchestra est utilisé.",
                        "No copy yet: a backup is made each day Orchestra is used."
                    ))
                    .size(13.0)
                    .color(t.secondary),
                )
                .wrap(),
            );
            return;
        }
        let local = store::space_id() == crate::space::LOCAL;
        let mut chosen = None;
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 16,
                ..Default::default()
            })
            .show(ui, |ui| {
                for c in &copies {
                    let key = format!("restore:{}", c.path.display());
                    let armed = self.danger_armed.as_deref() == Some(key.as_str());
                    let (title, desc) = saved_copy_label(c);
                    row(ui, &title, &desc, t, |ui| {
                        if c.pages.is_ok()
                            && !armed
                            && button(ui, crate::tr!("Restaurer…", "Restore…"), t, l).clicked()
                        {
                            self.danger_armed = Some(key.clone());
                        }
                    });
                    if !armed {
                        continue;
                    }
                    for line in restore_consequences(local) {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("• {line}")).size(13.0).color(t.text),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let confirm = crate::tr!(
                            "Confirmer : restaurer cette copie",
                            "Confirm: restore this copy"
                        );
                        if danger_button(ui, confirm, t).clicked() {
                            chosen = Some(c.path.clone());
                        }
                        if cancel_button(ui, t, l) {
                            self.danger_armed = None;
                        }
                    });
                    ui.add_space(8.0);
                }
            });
        if let Some(from) = chosen {
            self.danger_armed = None;
            self.restore_copy(&from);
        }
    }

    /// Puts the copy at `from` in place of the space's workspace.json (see `restore_rows`),
    /// then shows it. The changes not saved yet are saved first, so that the copy kept
    /// aside holds them. Away from « Mon espace », the person's own settings stay.
    fn restore_copy(&mut self, from: &std::path::Path) {
        self.detect_changes();
        self.history.flush(&crate::history::dir(), &self.ws);
        if self.dirty_since.is_some() {
            self.save_now();
        }
        let path = store::workspace_path();
        let restored = {
            let _lock = store::lock_workspace();
            store::restore(&path, from)
        };
        let kept = match restored {
            Ok(kept) => kept,
            Err(e) => {
                self.fail(crate::trf!(
                    "Restauration impossible : {e}",
                    "Couldn't restore: {e}"
                ));
                return;
            }
        };
        let mut ws = store::load();
        if store::space_id() != crate::space::LOCAL {
            ws.settings = self.ws.settings.clone();
        }
        self.ws = ws;
        self.known_mtime = store::modified(&path);
        // A copy older than this setting. Before the snapshot: the pages aren't edited by this.
        let taken = crate::skills::picker::take_over(&mut self.ws);
        self.dirty_since = taken.then(std::time::Instant::now);
        self.take_snapshot();
        if let Some(c) = &self.current
            && self.ws.page(c).is_none()
        {
            self.current = None;
        }
        if self.ws.newer_format() {
            self.warn_newer_data();
        }
        self.saved_copies = Some(store::saved_copies(&path));
        self.ack(if kept.is_some() {
            crate::tr!(
                "Copie restaurée. L'état d'avant est en tête de la liste, pour revenir en arrière.",
                "Copy restored. The state before is at the top of the list, to go back."
            )
        } else {
            crate::tr!("Copie restaurée.", "Copy restored.")
        });
    }

    /// The name of the space shown, as the sidebar and the list of spaces give it. Only
    /// « Mon espace » keeps it in its settings (every other workspace.json holds a « Mon
    /// espace » nobody reads); a team space is named by its server.
    fn space_name_field(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let here = store::space_id();
        let list = crate::space::load();
        let Some(space) = list.get(&here) else {
            return;
        };
        let local = space.is_local();
        let mut name = if local {
            self.ws.settings.workspace_name.clone()
        } else {
            space.name.clone()
        };
        let from_server = space.server().is_some();
        let hint = if local {
            crate::tr!("Mon espace", "My workspace")
        } else {
            crate::tr!("Espace", "Space")
        };
        let r = ui.add_enabled(!from_server, field(&mut name, hint, 240.0, t, l));
        if !r.changed() {
            return;
        }
        if local {
            self.ws.settings.workspace_name = name.clone();
        }
        // The list keeps it too: the space menu reads it while another space is shown.
        if !name.trim().is_empty() {
            let renamed = crate::space::edit(|l| {
                if let Some(s) = l.spaces.iter_mut().find(|s| s.id == here) {
                    s.name = name.trim().to_string();
                }
            });
            if let Err(e) = renamed {
                self.fail(crate::trf!(
                    "Impossible d'enregistrer le nom : {e}",
                    "Couldn't save the name: {e}"
                ));
            }
        }
    }

    /// « Supprimer l'espace »: the space shown, as the settings are its own. None in « Mon
    /// espace », which is the data folder itself and stays.
    fn delete_space_rows(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let mut delete = None;
        let here = store::space_id();
        for s in crate::space::load().spaces {
            if s.is_local() || s.id != here {
                continue;
            }
            let name = if s.name.trim().is_empty() {
                crate::tr!("Espace", "Space").to_string()
            } else {
                s.name.trim().to_string()
            };
            let desc = if s.server().is_some() {
                crate::tr!(
                    "Efface la copie de cet ordinateur, avec les modifications pas encore envoyées. Le serveur et les autres membres gardent l'espace ; pour y revenir, il faudra un lien d'invitation. Impossible à annuler.",
                    "Deletes this computer's copy, with the changes not sent yet. The server and the other members keep the space; coming back will take an invitation link. Can't be undone."
                )
            } else {
                crate::tr!(
                    "Efface de cet ordinateur ses pages, ses projets et leur historique. Impossible à annuler. Pour garder les fichiers, utilisez plutôt « Retirer cet espace » dans le menu des espaces.",
                    "Deletes its pages, projects and their history from this computer. Can't be undone. To keep the files, use « Remove this space » in the space menu instead."
                )
            };
            if typed_confirmation_row(
                ui,
                &mut self.danger_armed,
                &mut self.danger_typed,
                &format!("delete-space:{}", s.id),
                (
                    &crate::trf!("Supprimer l'espace « {name} »", "Delete the space « {name} »"),
                    desc,
                    &name,
                ),
                (
                    crate::tr!("Supprimer…", "Delete…"),
                    crate::tr!("Supprimer définitivement", "Delete for good"),
                ),
                t,
                l,
            ) {
                delete = Some(s.id.clone());
            }
        }
        if let Some(id) = delete {
            self.delete_space(&id);
        }
    }

    /// « Changer de dossier »: pick another data folder, used from the next launch (see
    /// data_folder.rs).
    fn data_folder_choice(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::data_folder;
        use crate::app::projects::folder_picker;
        let title = crate::tr!("Changer de dossier", "Change folder");
        if store::forced_data_dir().is_some() {
            let desc = crate::tr!(
                "Ce dossier est imposé par la façon dont Orchestra a été lancé (variable ORCHESTRA_DIR) : lancez-le normalement pour le choisir ici.",
                "This folder is imposed by the way Orchestra was started (ORCHESTRA_DIR variable): start it the usual way to choose it here."
            );
            row(ui, title, desc, t, |_| {});
            return;
        }
        let (base, usual) = (data_folder::base_dir(), store::usual_data_dir());
        let current = store::data_dir();
        let chosen = data_folder::chosen_in(&base);
        if let Some(dir) = folder_picker::take("data-folder") {
            self.data_dir_draft = dir.display().to_string();
        }
        if let Some(wanted) = data_folder::wanted_in(&base) {
            let to = wanted.display().to_string();
            let what = match data_folder::check(&current, &wanted, &usual) {
                Ok(data_folder::Plan::Copy) => crate::tr!(
                    "Vos données d'aujourd'hui y seront copiées.",
                    "Today's data will be copied there."
                )
                .to_string(),
                Ok(data_folder::Plan::UseExisting) => crate::tr!(
                    "Il contient déjà des données : elles seront utilisées telles quelles, rien n'y sera copié.",
                    "It already holds data: it will be used as it is, nothing will be copied there."
                )
                .to_string(),
                Err(e) => crate::trf!("Impossible en l'état : {e}.", "Not possible as it is: {e}."),
            };
            row(
                ui,
                crate::tr!("Nouveau dossier au prochain lancement", "New folder at the next launch"),
                &crate::trf!(
                    "{to}\n{what} Fermez les sessions d'IA en cours (elles écriraient encore dans l'ancien dossier), puis quittez et rouvrez Orchestra.",
                    "{to}\n{what} Close the running AI sessions (they would still write to the old folder), then quit and reopen Orchestra."
                ),
                t,
                |ui| {
                    if button(ui, crate::tr!("Annuler", "Cancel"), t, l).clicked() {
                        data_folder::cancel_in(&base);
                    }
                },
            );
            return;
        }
        let missing = chosen.as_ref().filter(|c| **c != current);
        let desc = match missing {
            Some(c) => crate::trf!(
                "Le dossier choisi ({}) était introuvable au lancement : le dossier habituel est utilisé. Rebranchez son disque puis relancez Orchestra.",
                "The chosen folder ({}) wasn't found at launch: the usual folder is in use. Plug its disk back in, then relaunch Orchestra.",
                c.display()
            ),
            None => crate::tr!(
                "Pris en compte au prochain lancement. Un dossier vide reçoit une copie de vos données ; un dossier de données d'Orchestra est utilisé tel quel. Rien n'est effacé de l'ancien, qui garde aussi les copies des sessions autonomes.",
                "Takes effect at the next launch. An empty folder gets a copy of your data; an Orchestra data folder is used as it is. Nothing is deleted from the old one, which also keeps the copies of autonomous sessions."
            )
            .to_string(),
        };
        row(ui, title, &desc, t, |ui| {
            if missing.is_some() {
                if button(ui, crate::tr!("Oublier ce dossier", "Forget this folder"), t, l).clicked() {
                    data_folder::forget_in(&base);
                }
            } else if chosen.is_some()
                && button(ui, crate::tr!("Revenir au dossier habituel", "Back to the usual folder"), t, l).clicked()
                && let Err(e) = data_folder::request_in(&base, &current, &usual, &usual)
            {
                self.fail(crate::trf!(
                    "Impossible de changer de dossier : {e}",
                    "Couldn't change the folder: {e}"
                ));
            }
        });
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let typed = !self.data_dir_draft.trim().is_empty();
                let apply = ui
                    .add_enabled_ui(typed, |ui| {
                        button(ui, crate::tr!("Utiliser ce dossier", "Use this folder"), t, l)
                    })
                    .inner;
                if apply.clicked() {
                    let target = data_folder::expand(&self.data_dir_draft);
                    match data_folder::request_in(&base, &current, &target, &usual) {
                        Ok(()) => self.data_dir_draft.clear(),
                        Err(e) => self.fail(crate::trf!(
                            "Impossible de changer de dossier : {e}",
                            "Couldn't change the folder: {e}"
                        )),
                    }
                }
                let browse = ui
                    .add_enabled_ui(!folder_picker::busy(), |ui| {
                        button(ui, crate::tr!("Parcourir…", "Browse…"), t, l)
                    })
                    .inner;
                if browse.clicked() {
                    folder_picker::start(
                        ui.ctx(),
                        "data-folder",
                        crate::tr!("Dossier des données", "Data folder"),
                        dirs::home_dir(),
                    );
                }
                ui.add(field(
                    &mut self.data_dir_draft,
                    crate::tr!("/chemin/du/nouveau/dossier", "/path/to/the/new/folder"),
                    f32::INFINITY,
                    t,
                    l,
                ));
            });
        });
    }
}
