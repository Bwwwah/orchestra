//! Settings › AI › Crafting Apps: which tools are on this computer, a switch per installed one
//! (common to all the AIs, `Settings::craft_on`), and an « Installer » button for a missing one (downloaded from the app's GitHub releases, checked against SHA256SUMS).

use super::*;
use crate::craft::{self, CraftApp, Found};
use std::sync::{Arc, Mutex};

type Slot<T> = Arc<Mutex<Option<T>>>;

#[derive(Default)]
pub struct CraftUi {
    /// What was found, once the detection came back.
    found: Option<Vec<Found>>,
    detect: Slot<Vec<Found>>,
    detecting: bool,
    /// The apps whose tool is being installed.
    installing: Vec<&'static str>,
    installed: Slot<Vec<(CraftApp, Result<std::path::PathBuf, String>)>>,
    /// What the AIs' settings said once a switch moved (`setup::sync_craft_all`).
    synced: Slot<crate::setup::Report>,
}

impl NotesApp {
    fn craft_detect(&mut self, ctx: &egui::Context) {
        if self.craft.detecting {
            return;
        }
        self.craft.detecting = true;
        let (slot, c) = (self.craft.detect.clone(), ctx.clone());
        std::thread::spawn(move || {
            *slot.lock_or_recover() = Some(craft::detect());
            c.request_repaint();
        });
    }

    fn craft_install(&mut self, app: CraftApp, ctx: &egui::Context) {
        if self.craft.installing.contains(&app.id) {
            return;
        }
        self.craft.installing.push(app.id);
        let (slot, c) = (self.craft.installed.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = craft::install(app);
            slot.lock_or_recover().get_or_insert_with(Vec::new).push((app, r));
            c.request_repaint();
        });
    }

    /// Inscribe the Craft servers switched on in the AIs' own settings, for the terminals the
    /// person opens (`setup::sync_craft_all`), in the background.
    fn craft_sync(&mut self, ctx: &egui::Context) {
        let (slot, c) = (self.craft.synced.clone(), ctx.clone());
        let off = self.ws.settings.ai_off.clone();
        let on = self.ws.settings.craft_on.clone();
        std::thread::spawn(move || {
            let r = crate::setup::sync_craft_all(&off, &on);
            *slot.lock_or_recover() = Some(r);
            c.request_repaint();
        });
    }

    /// Collect what the threads brought back.
    fn craft_collect(&mut self, ctx: &egui::Context) {
        let synced = self.craft.synced.lock_or_recover().take();
        if let Some(r) = synced {
            // Only failures are worth a word: a switch that took is what the person expects.
            let failed: Vec<String> = r
                .into_iter()
                .filter_map(|(n, o)| match o {
                    crate::setup::Outcome::Failed(e) => Some(format!("{n} ({e})")),
                    _ => None,
                })
                .collect();
            if !failed.is_empty() {
                self.fail(crate::trf!(
                    "Inscription des apps Craft impossible : {}",
                    "Couldn't add the Crafting Apps: {}",
                    failed.join(", ")
                ));
            }
        }
        if let Some(f) = self.craft.detect.lock_or_recover().take() {
            self.craft.detecting = false;
            self.craft.found = Some(f);
        }
        let done = self.craft.installed.lock_or_recover().take();
        for (app, r) in done.unwrap_or_default() {
            self.craft.installing.retain(|id| *id != app.id);
            match r {
                Ok(p) => self.info(crate::trf!(
                    "{} installé : {}",
                    "{} installed: {}",
                    app.cli_name(),
                    p.display()
                )),
                Err(e) => self.fail(crate::trf!(
                    "Installation de {} impossible : {e}",
                    "Couldn't install {}: {e}",
                    app.cli_name()
                )),
            }
            self.craft_detect(ctx);
        }
    }

    /// The « Apps Craft » section of Settings › AI.
    pub(super) fn craft_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &super::settings::Look) {
        let ctx = ui.ctx().clone();
        self.craft_collect(&ctx);
        if self.craft.found.is_none() {
            self.craft_detect(&ctx);
        }
        super::settings::section(ui, crate::tr!("Apps Craft", "Crafting Apps"), t, l);
        super::settings::row(
            ui,
            crate::tr!("Outils des apps Craft", "Crafting Apps tools"),
            crate::tr!(
                "Elles permettent à une IA d'écrire des documents, des présentations, des tableurs ou des PDF. L'interrupteur d'une app vaut pour toutes les IA à la fois.",
                "They let an AI write documents, slides, spreadsheets or PDFs. An app's switch applies to all the AIs at once."
            ),
            t,
            |ui| {
                if self.craft.detecting {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if super::settings::button(ui, crate::tr!("Rechercher", "Look again"), t, l)
                    .clicked()
                {
                    self.craft_detect(&ctx);
                }
            },
        );
        super::settings::more(
            ui,
            "craft",
            crate::tr!(
                "WordCraft, DeckCraft, GridCraft, PdfCraft… ont chacune un outil en ligne de commande que les IA utilisent (par MCP). Un outil manquant s'installe depuis les versions publiées de l'app sur GitHub ; il n'est gardé que si son empreinte (SHA-256) est celle publiée avec la version.",
                "WordCraft, DeckCraft, GridCraft, PdfCraft… each have a command-line tool the AIs use (through MCP). A missing tool is installed from the app's releases on GitHub; it's only kept if its checksum (SHA-256) is the one published with the release."
            ),
            t,
        );
        let Some(found) = self.craft.found.clone() else {
            return;
        };
        // The apps on this computer first: those are the ones worth installing a tool for.
        let mut found = found;
        found.sort_by_key(|f| (f.cli.is_none(), f.app_dir.is_none()));
        let mut install = None;
        let mut toggled = None;
        for f in &found {
            let on = self.ws.settings.craft_enabled(f.app.id);
            // No folder limit: only sessions in auto mode get it, and the row says so.
            let open = crate::catalog::craft_server(f.app.id).is_some_and(|s| !s.confined);
            let open_note = if open {
                crate::tr!(
                    " Sans limite de dossier : seules les sessions en mode libre la reçoivent.",
                    " No folder limit: only sessions in free mode get it."
                )
            } else {
                ""
            };
            let desc = match (&f.cli, &f.app_dir) {
                (Some(p), _) if on => crate::trf!(
                    "Activée pour toutes les IA.{open_note} {}",
                    "On for all the AIs.{open_note} {}",
                    p.display()
                ),
                (Some(p), _) if open => format!("{}{open_note}", p.display()),
                (Some(p), _) => p.display().to_string(),
                (None, Some(_)) => crate::trf!(
                    "L'app est là, mais pas son outil {} : installez-le pour que les IA s'en servent.",
                    "The app is here, but not its {} tool: install it for the AIs to use it.",
                    f.app.cli_name()
                ),
                (None, None) => crate::trf!(
                    "{} absent.",
                    "{} not found.",
                    f.app.cli_name()
                ),
            };
            super::settings::row(ui, f.app.label, &desc, t, |ui| {
                if f.cli.is_some() {
                    // One switch per app, read by every AI's sessions alike.
                    let mut v = on;
                    if super::settings::switch(ui, &mut v, l)
                        .on_hover_text(crate::tr!(
                            "Activée : les sessions autonomes des projets dont le module « Apps Craft » est activé (menu « … » du projet) la reçoivent, limitée à leur copie quand l'app le permet. Elle est aussi inscrite dans Claude Code, Codex et Mistral Vibe pour les terminaux que vous ouvrez : là, elle n'a pas de limite de dossier et suit les permissions que vous donnez à l'IA. Antigravity CLI ne la reçoit pas.",
                            "On: autonomous sessions of projects whose “Crafting Apps” module is on (the project's “…” menu) get it, kept to their copy when the app allows it. It's also added to Claude Code, Codex and Mistral Vibe for the terminals you open: there it has no folder limit and follows the permissions you give the AI. Antigravity CLI doesn't get it."
                        ))
                        .changed()
                    {
                        toggled = Some((f.app.id, v));
                    }
                } else if self.craft.installing.contains(&f.app.id) {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if super::settings::button(ui, crate::tr!("Installer", "Install"), t, l)
                    .on_hover_text(crate::trf!(
                        "Télécharge {} depuis github.com/{}, vérifie son empreinte SHA-256 et le range dans {}.",
                        "Downloads {} from github.com/{}, checks its SHA-256 checksum and puts it in {}.",
                        f.app.cli_name(),
                        craft::repo(f.app),
                        craft::own_bin_dir().display()
                    ))
                    .clicked()
                {
                    install = Some(f.app);
                }
            });
        }
        if let Some(app) = install {
            self.craft_install(app, &ctx);
        }
        if let Some((id, v)) = toggled {
            if v
                && let Some(s) = crate::catalog::craft_server(id).filter(|s| !s.confined)
                && let Some(w) = crate::catalog::craft_unconfined_warning(&[s.app.label])
            {
                self.info(w);
            }
            self.ws.settings.set_craft_enabled(id, v);
            self.dirty_since.get_or_insert_with(std::time::Instant::now);
            self.craft_sync(&ctx);
        }
    }
}
