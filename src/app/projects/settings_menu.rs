//! The old interface's settings of a project in its page's « … » menu: read-only, code or not,
//! its modules, and who sees it. The new interface has one menu for all (`project_menu.rs`).

use super::*;

/// A module's name and what it shows, in the « Modules » menu.
pub(super) fn module_texts(module: Module) -> (&'static str, &'static str) {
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
pub(in crate::app) fn project_menu(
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
