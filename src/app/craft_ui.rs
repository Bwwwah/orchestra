//! Settings › AI › Crafting Apps: which tools are on this computer, a switch per installed one
//! (common to all the AIs, `Settings::craft_on`), and an « Installer » button for a missing one (downloaded from the app's GitHub releases, checked against SHA256SUMS).

use super::*;
use crate::craft::{self, CraftApp, Found};
use crate::project::Module;
use std::sync::{Arc, Mutex};

type Slot<T> = Arc<Mutex<Option<T>>>;

#[derive(Default)]
pub struct CraftUi {
    /// What was found, once the detection came back.
    found: Option<Vec<Found>>,
    detect: Slot<Vec<Found>>,
    detecting: bool,
    /// Asked for while a detection was running: what it brings may be out of date.
    detect_again: bool,
    /// The apps whose tool is being installed.
    installing: Vec<&'static str>,
    /// The apps chosen together, being installed one after the other.
    batch: Option<Batch>,
    /// Why the last install of an app failed.
    failed: HashMap<&'static str, String>,
    installed: Slot<Vec<(CraftApp, Result<std::path::PathBuf, String>)>>,
    /// What the AIs' settings said once a switch moved (`setup::sync_craft_all`).
    synced: Slot<crate::setup::Report>,
}

/// Apps installed together, then switched on.
struct Batch {
    /// Those not installed yet, the first one at work.
    left: Vec<&'static str>,
    /// How many there were.
    of: usize,
    /// The projects whose module « Apps Craft » goes on with the first one installed.
    projects: Vec<String>,
}

/// Where the install of an app stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Install {
    /// At work: its rank among those chosen together, and how many they are.
    Now(usize, usize),
    /// After others.
    Next,
}

impl CraftUi {
    /// Where the install of the app `id` stands, None when it isn't being installed.
    pub(super) fn install_of(&self, id: &str) -> Option<Install> {
        if let Some(b) = &self.batch
            && let Some(at) = b.left.iter().position(|x| *x == id)
        {
            return Some(match at {
                0 => Install::Now(b.of + 1 - b.left.len(), b.of),
                _ => Install::Next,
            });
        }
        let alone = self.installing.iter().any(|x| *x == id);
        alone.then_some(Install::Now(1, 1))
    }

    /// Why its last install failed.
    pub(super) fn failure_of(&self, id: &str) -> Option<&str> {
        self.failed.get(id).map(String::as_str)
    }

    /// What was found on this computer, None: not known yet.
    pub(super) fn found(&self) -> Option<&[Found]> {
        self.found.as_deref()
    }
}

/// Switches the module « Apps Craft » on in those of `projects` that can be changed; whether
/// one did.
fn module_on(ws: &mut Workspace, projects: &[String]) -> bool {
    let mut changed = false;
    for id in projects {
        let page = ws.page_mut(id).filter(|p| !p.trashed);
        let pr = page.and_then(|p| p.project.as_mut());
        if let Some(pr) = pr.filter(|pr| !pr.read_only && !pr.has_module(Module::Craft)) {
            pr.set_module(Module::Craft, Some(true));
            changed = true;
        }
    }
    changed
}

impl NotesApp {
    /// Switches the apps `ids` on, and the module of the `projects`. Those whose tool is
    /// missing are first installed, one after the other, and only switched on once there.
    pub(super) fn craft_prepare(
        &mut self,
        ctx: &egui::Context,
        ids: &[&'static str],
        projects: Vec<String>,
    ) {
        if self.craft.batch.is_some() {
            return;
        }
        let found = self.craft.found.as_deref().unwrap_or_default();
        let there = |id: &str| found.iter().any(|f| f.app.id == id && f.cli.is_some());
        let (ready, missing): (Vec<&'static str>, Vec<&'static str>) =
            ids.iter().copied().partition(|id| there(id));
        if !ready.is_empty() {
            for id in &ready {
                self.ws.settings.set_craft_enabled(id, true);
            }
            self.dirty_since.get_or_insert_with(Instant::now);
            self.craft_sync(ctx);
        }
        // With only apps to install, the module waits for one: alone, it gives nothing.
        let now = missing.is_empty() || !ready.is_empty();
        if now && module_on(&mut self.ws, &projects) {
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        let apps: Vec<CraftApp> = missing
            .iter()
            .filter(|id| !self.craft.installing.contains(id))
            .filter_map(|id| craft::app(id))
            .collect();
        if apps.is_empty() {
            return;
        }
        let left: Vec<&'static str> = apps.iter().map(|a| a.id).collect();
        self.craft.failed.retain(|id, _| !left.contains(id));
        self.craft.installing.extend(&left);
        self.craft.batch = Some(Batch { of: left.len(), left, projects });
        let (slot, c) = (self.craft.installed.clone(), ctx.clone());
        std::thread::spawn(move || {
            craft::install_each(&apps, craft::install, |app, r| {
                slot.lock_or_recover().get_or_insert_with(Vec::new).push((app, r));
                c.request_repaint();
            });
        });
    }

    /// An app came back from its install, which `worked` or not: one of those chosen together
    /// is switched on, with the module of the projects chosen. Whether it was one of them.
    fn craft_batch_told(&mut self, ctx: &egui::Context, id: &str, worked: bool) -> bool {
        let batch = self.craft.batch.as_mut();
        let Some(b) = batch.filter(|b| b.left.iter().any(|x| *x == id)) else {
            return false;
        };
        b.left.retain(|x| *x != id);
        let over = b.left.is_empty();
        if worked {
            self.ws.settings.set_craft_enabled(id, true);
            module_on(&mut self.ws, &b.projects);
            self.dirty_since.get_or_insert_with(Instant::now);
        }
        // Once for them all: two at a time would write the same files.
        if over {
            self.craft.batch = None;
            self.craft_sync(ctx);
        }
        true
    }

    fn craft_detect(&mut self, ctx: &egui::Context) {
        if self.craft.detecting {
            self.craft.detect_again = true;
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
        self.craft.failed.remove(app.id);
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

    /// Collect what the threads brought back. Each frame, whatever the screen: the apps chosen
    /// together are switched on even once their screen is left.
    pub(super) fn craft_collect(&mut self, ctx: &egui::Context) {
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
        let detected = self.craft.detect.lock_or_recover().take();
        if let Some(f) = detected {
            self.craft.detecting = false;
            self.craft.found = Some(f);
            if std::mem::take(&mut self.craft.detect_again) {
                self.craft_detect(ctx);
            }
        }
        let done = self.craft.installed.lock_or_recover().take();
        for (app, r) in done.unwrap_or_default() {
            self.craft.installing.retain(|id| *id != app.id);
            // Known at once, without waiting for the next detection.
            let mut found = self.craft.found.iter_mut().flatten();
            if let (Ok(p), Some(f)) = (&r, found.find(|f| f.app == app)) {
                f.cli = Some(p.clone());
            }
            if let Err(e) = &r {
                self.craft.failed.insert(app.id, e.clone());
            }
            let together = self.craft_batch_told(ctx, app.id, r.is_ok());
            // The Design team's screen says it on the app's line.
            if together && self.view == View::DesignTeam && !self.settings_shown() {
                self.craft_detect(ctx);
                continue;
            }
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

    /// What is on this computer, looked for the first time it is asked; None: not known yet.
    pub(super) fn craft_seen(&mut self, ctx: &egui::Context) -> Option<&[Found]> {
        if self.craft.found.is_none() {
            self.craft_detect(ctx);
        }
        self.craft.found.as_deref()
    }

    /// Settings › IA › Apps Craft: a grid of cards, each with the app's name, what it is for,
    /// where it stands (« Installé · actif » or « coupé »), its switch, or « Installer » for a
    /// missing tool.
    pub(super) fn craft_grid(&mut self, ui: &mut egui::Ui, t: &Tone) {
        use super::parts::kit;
        const GAP: f32 = 12.0;
        const CARD_MIN_W: f32 = 230.0;
        let ctx = ui.ctx().clone();
        if self.craft.found.is_none() {
            self.craft_detect(&ctx);
        }
        let mut look_again = false;
        let detecting = self.craft.detecting;
        kit::setting_row(
            ui,
            crate::tr!("Outils des apps Craft", "Crafting Apps tools"),
            Some(crate::tr!(
                "L'interrupteur d'une app vaut pour toutes les IA à la fois.",
                "An app's switch applies to all the AIs at once."
            )),
            |ui| {
                if detecting {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if kit::button(ui, crate::tr!("Rechercher", "Look again"), false).clicked() {
                    look_again = true;
                }
            },
        );
        super::settings::more(ui, "craft", more_text(), t);
        if look_again {
            self.craft_detect(&ctx);
        }
        let Some(found) = self.craft.found.clone() else {
            return;
        };
        let found = sorted(found);
        // The cards are dark whatever the theme: their switch takes the dark colours.
        let l = super::settings::look(true);
        let w = ui.available_width();
        let cols = ((w + GAP) / (CARD_MIN_W + GAP)).floor().clamp(1.0, 3.0);
        let card_w = (w - GAP * (cols - 1.0)) / cols;
        let mut install = None;
        let mut toggled = None;
        ui.add_space(12.0);
        for (i, line) in found.chunks(cols as usize).enumerate() {
            // The tallest card of the line last frame: they are all drawn as tall.
            let id = egui::Id::unique(("craft-grid-line", i));
            let height: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
            let mut tallest = 0.0_f32;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for f in line {
                    let on = self.ws.settings.craft_enabled(f.app.id);
                    let installing = self.craft.installing.contains(&f.app.id);
                    // Top down: the line's left-to-right layout would put the card's parts
                    // side by side and let it grow past its width.
                    let down = egui::Layout::top_down(egui::Align::Min);
                    ui.allocate_ui_with_layout(egui::vec2(card_w, 0.0), down, |ui| {
                        ui.set_width(card_w);
                        let (click, h) = craft_card(ui, f, on, installing, height, &l);
                        tallest = tallest.max(h);
                        match click {
                            Some(CraftClick::Install) => install = Some(f.app),
                            Some(CraftClick::Switch(v)) => toggled = Some((f.app.id, v)),
                            None => {}
                        }
                    });
                }
            });
            if (tallest - height).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(id, tallest));
                ui.ctx().request_repaint();
            }
            ui.add_space(GAP);
        }
        self.craft_apply(&ctx, install, toggled);
    }

    /// Installs the tool asked for, and keeps a switch moved, then inscribes it in the AIs.
    fn craft_apply(
        &mut self,
        ctx: &egui::Context,
        install: Option<CraftApp>,
        toggled: Option<(&'static str, bool)>,
    ) {
        if let Some(app) = install {
            self.craft_install(app, ctx);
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
            self.craft_sync(ctx);
        }
    }
}

/// The apps on this computer first: those are the ones worth installing a tool for.
fn sorted(mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by_key(|f| (f.cli.is_none(), f.app_dir.is_none()));
    found
}

/// What the Crafting Apps are, under « Rechercher ».
fn more_text() -> &'static str {
    crate::tr!(
        "WordCraft, DeckCraft, GridCraft, PdfCraft… ont chacune un outil en ligne de commande que les IA utilisent (par MCP). Un outil manquant s'installe depuis les versions publiées de l'app sur GitHub ; il n'est gardé que si son empreinte (SHA-256) est celle publiée avec la version.",
        "WordCraft, DeckCraft, GridCraft, PdfCraft… each have a command-line tool the AIs use (through MCP). A missing tool is installed from the app's releases on GitHub; it's only kept if its checksum (SHA-256) is the one published with the release."
    )
}

/// Where an app stands, in a sentence: on or not, its tool's path, its folder limit, or what
/// is missing.
fn craft_desc(f: &Found, on: bool) -> String {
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
    match (&f.cli, &f.app_dir) {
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
        (None, None) => crate::trf!("{} absent.", "{} not found.", f.app.cli_name()),
    }
}

/// What an app's switch does.
fn switch_hover() -> &'static str {
    crate::tr!(
        "Activée : les sessions autonomes des projets dont le module « Apps Craft » est activé (menu « … » du projet) la reçoivent, limitée à leur copie quand l'app le permet. Elle est aussi inscrite dans Claude Code, Codex et Mistral Vibe pour les terminaux que vous ouvrez : là, elle n'a pas de limite de dossier et suit les permissions que vous donnez à l'IA. Antigravity CLI ne la reçoit pas.",
        "On: autonomous sessions of projects whose “Crafting Apps” module is on (the project's “…” menu) get it, kept to their copy when the app allows it. It's also added to Claude Code, Codex and Mistral Vibe for the terminals you open: there it has no folder limit and follows the permissions you give the AI. Antigravity CLI doesn't get it."
    )
}

/// What « Installer » does for `app`.
fn install_hover(app: CraftApp) -> String {
    crate::trf!(
        "Télécharge {} depuis github.com/{}, vérifie son empreinte SHA-256 et le range dans {}.",
        "Downloads {} from github.com/{}, checks its SHA-256 checksum and puts it in {}.",
        app.cli_name(),
        craft::repo(app),
        craft::own_bin_dir().display()
    )
}

/// What an app is for, in a few words, on its card. Only the first four are told by the
/// apps' own words (documents, slides, spreadsheets, PDFs); the others come from their names.
fn craft_usage(id: &str) -> &'static str {
    match id {
        "wordcraft" => crate::tr!("Documents texte", "Text documents"),
        "deckcraft" => crate::tr!("Présentations", "Slides"),
        "gridcraft" => crate::tr!("Tableurs", "Spreadsheets"),
        "pdfcraft" => crate::tr!("PDF", "PDFs"),
        "designcraft" => crate::tr!("Graphisme et mise en page", "Graphic design and layout"),
        "figcraft" => crate::tr!("Maquettes d'interface", "Interface mockups"),
        "photocraft" => crate::tr!("Retouche photo", "Photo editing"),
        "vectorcraft" => crate::tr!("Dessin vectoriel", "Vector drawing"),
        "filmcraft" => crate::tr!("Montage vidéo", "Video editing"),
        "lightcraft" => crate::tr!("Lumière et couleurs", "Light and colour"),
        "effectcraft" => crate::tr!("Effets visuels", "Visual effects"),
        "soundcraft" => crate::tr!("Son et audio", "Sound and audio"),
        "cadcraft" => crate::tr!("Conception 3D (CAO)", "3D design (CAD)"),
        "texturecraft" => crate::tr!("Textures", "Textures"),
        _ => "",
    }
}

/// What was clicked on an app's card.
#[derive(Debug, PartialEq)]
enum CraftClick {
    Install,
    /// The switch, and where it was put.
    Switch(bool),
}

/// Where an app stands on its card, in words and in colour.
fn craft_state(f: &Found, on: bool) -> (&'static str, Color32) {
    use super::style::palette;
    match (&f.cli, &f.app_dir) {
        (Some(_), _) if on => (crate::tr!("Installé · actif", "Installed · on"), palette::DONE),
        (Some(_), _) => (crate::tr!("Installé · coupé", "Installed · off"), palette::TEXT_FAINT),
        (None, Some(_)) => (crate::tr!("Outil à installer", "Tool to install"), palette::BLOCKED),
        (None, None) => (crate::tr!("Pas installé", "Not installed"), palette::TEXT_FAINT),
    }
}

/// One app's card, at least `height` tall: its name and what it is for, its switch (`on`)
/// or « Installer » (a spinner while `installing`), then where it stands. Gives what was
/// clicked and the height its content takes.
fn craft_card(
    ui: &mut egui::Ui,
    f: &Found,
    on: bool,
    installing: bool,
    height: f32,
    l: &super::settings::Look,
) -> (Option<CraftClick>, f32) {
    use super::parts::kit;
    use super::style::{palette, typo};
    let mut click = None;
    let h = kit::card(ui, |ui| {
        let top = ui.cursor().top();
        // Before the content: egui counts a minimum height from the cursor.
        ui.set_min_height(height);
        let usage = craft_usage(f.app.id);
        let help = (!usage.is_empty()).then_some(usage);
        kit::setting_row(ui, f.app.label, help, |ui| {
            if f.cli.is_some() {
                let mut v = on;
                let r = super::settings::named(ui, f.app.label, |ui| {
                    super::settings::switch(ui, &mut v, l)
                });
                if r.on_hover_text(switch_hover()).changed() {
                    click = Some(CraftClick::Switch(v));
                }
            } else if installing {
                ui.add(egui::Spinner::new().size(16.0));
            } else if kit::button(ui, crate::tr!("Installer", "Install"), false)
                .on_hover_text(install_hover(f.app))
                .clicked()
            {
                click = Some(CraftClick::Install);
            }
        });
        let (word, color) = craft_state(f, on);
        let desc = craft_desc(f, on);
        ui.horizontal(|ui| {
            kit::status_dot(ui, color, word);
            ui.label(
                RichText::new(word)
                    .font(typo::medium(typo::CAPTION))
                    .color(if color == palette::TEXT_FAINT { palette::TEXT_SECOND } else { color }),
            )
            .on_hover_text(desc);
        });
        ui.cursor().top() - ui.spacing().item_spacing.y - top
    })
    .inner;
    (click, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::path::PathBuf;

    #[test]
    fn apps_chosen_together_say_which_one_is_at_work() {
        let mut c = CraftUi {
            installing: vec!["figcraft", "vectorcraft", "pdfcraft"],
            batch: Some(Batch {
                left: vec!["figcraft", "vectorcraft"],
                of: 2,
                projects: vec![],
            }),
            ..Default::default()
        };
        assert_eq!(c.install_of("figcraft"), Some(Install::Now(1, 2)));
        assert_eq!(c.install_of("vectorcraft"), Some(Install::Next));
        // Installed on its own from the settings meanwhile.
        assert_eq!(c.install_of("pdfcraft"), Some(Install::Now(1, 1)));
        assert_eq!(c.install_of("photocraft"), None);
        c.batch.as_mut().unwrap().left.remove(0);
        assert_eq!(c.install_of("vectorcraft"), Some(Install::Now(2, 2)));
    }

    #[test]
    fn the_module_goes_on_only_in_the_projects_chosen() {
        let mut ws = Workspace::default();
        let mut add = |read_only: bool| {
            let id = ws.create_project("Projet", "");
            let pr = ws.page_mut(&id).unwrap().project.as_mut().unwrap();
            pr.set_module(Module::Craft, Some(false));
            pr.read_only = read_only;
            id
        };
        let (chosen, other, locked) = (add(false), add(false), add(true));
        let asked = [chosen.clone(), locked.clone(), "gone".to_string()];
        assert!(module_on(&mut ws, &asked));
        let on = |id: &str| {
            let pr = ws.page(id).unwrap().project.as_ref().unwrap();
            pr.has_module(Module::Craft)
        };
        assert!(on(&chosen) && !on(&other) && !on(&locked));
        assert!(!module_on(&mut ws, &asked), "nothing left to change");
    }

    fn found(cli: bool, app: bool) -> Found {
        Found {
            app: craft::APPS[0],
            cli: cli.then(|| PathBuf::from("/x/wordcraft-cli")),
            app_dir: app.then(|| PathBuf::from("/Applications/WordCraft.app")),
        }
    }

    #[test]
    fn a_craft_card_says_where_its_app_stands() {
        let word = |f: &Found, on| craft_state(f, on).0;
        assert_eq!(word(&found(true, true), true), crate::tr!("Installé · actif", "Installed · on"));
        assert_eq!(word(&found(true, false), false), crate::tr!("Installé · coupé", "Installed · off"));
        assert_eq!(word(&found(false, true), false), crate::tr!("Outil à installer", "Tool to install"));
        assert_eq!(word(&found(false, false), false), crate::tr!("Pas installé", "Not installed"));
        // Every app has its use.
        assert!(craft::APPS.iter().all(|a| !craft_usage(a.id).is_empty()));
    }

    /// What a click on the card of `f` gives: on its switch when its tool is there, else on
    /// « Installer ».
    fn clicked(f: Found, on: bool) -> Option<CraftClick> {
        let has_tool = f.cli.is_some();
        let mut ready = false;
        let mut h = Harness::builder().with_size([320.0, 200.0]).build_ui_state(
            move |ui, got: &mut Option<CraftClick>| {
                if !std::mem::replace(&mut ready, true) {
                    super::super::setup_fonts(ui.ctx());
                    return;
                }
                let l = super::super::settings::look(true);
                if let (Some(c), _) = craft_card(ui, &f, on, false, 0.0, &l) {
                    *got = Some(c);
                }
            },
            None,
        );
        h.run();
        if has_tool {
            h.get_by_role(egui::accesskit::Role::Switch).click();
        } else {
            h.get_by_label(crate::tr!("Installer", "Install")).click();
        }
        h.run();
        h.state_mut().take()
    }

    #[test]
    fn a_craft_card_switches_its_app_or_installs_its_tool() {
        assert_eq!(clicked(found(true, true), false), Some(CraftClick::Switch(true)));
        assert_eq!(clicked(found(true, true), true), Some(CraftClick::Switch(false)));
        assert_eq!(clicked(found(false, true), false), Some(CraftClick::Install));
    }
}
