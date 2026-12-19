//! Settings › Toi › Raccourcis clavier: the shortcuts of tabs, pages and blocks.

use super::*;

impl NotesApp {
    pub(super) fn tab_shortcuts(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Raccourcis clavier", "Keyboard shortcuts"),
            crate::tr!(
                "Les raccourcis des onglets, des pages et des blocs",
                "The shortcuts of tabs, pages and blocks"
            ),
            t,
        );
        for (title, list) in [
            (
                crate::tr!("Fenêtre et onglets", "Window and tabs"),
                vec![
                    (
                        "Cmd/Ctrl + ,",
                        crate::tr!("Ouvrir les paramètres", "Open the settings"),
                    ),
                    ("Cmd/Ctrl + T", crate::tr!("Nouvel onglet", "New tab")),
                    (
                        "Cmd/Ctrl + W",
                        crate::tr!("Fermer l'onglet", "Close the tab"),
                    ),
                    (
                        crate::tr!("Cmd/Ctrl + Maj + T", "Cmd/Ctrl + Shift + T"),
                        crate::tr!(
                            "Rouvrir le dernier onglet fermé",
                            "Reopen the last closed tab"
                        ),
                    ),
                    ("Ctrl + Tab", crate::tr!("Onglet suivant", "Next tab")),
                    (
                        crate::tr!("Ctrl + Maj + Tab", "Ctrl + Shift + Tab"),
                        crate::tr!("Onglet précédent", "Previous tab"),
                    ),
                    (
                        "Cmd/Ctrl + 1…9",
                        crate::tr!("Aller à un onglet", "Go to a tab"),
                    ),
                    (
                        "Cmd/Ctrl + [",
                        crate::tr!("Page précédente", "Previous page"),
                    ),
                    ("Cmd/Ctrl + ]", crate::tr!("Page suivante", "Next page")),
                    (
                        "Cmd/Ctrl + \\",
                        crate::tr!(
                            "Afficher ou masquer la barre latérale",
                            "Show or hide the sidebar"
                        ),
                    ),
                    ("Cmd/Ctrl + =", crate::tr!("Zoom avant", "Zoom in")),
                    ("Cmd/Ctrl + -", crate::tr!("Zoom arrière", "Zoom out")),
                    ("Cmd/Ctrl + 0", crate::tr!("Taille réelle", "Actual size")),
                ],
            ),
            (
                crate::tr!("Pages", "Pages"),
                vec![
                    (
                        "Cmd/Ctrl + K | Cmd/Ctrl + P",
                        crate::tr!("Rechercher", "Search"),
                    ),
                    ("Cmd/Ctrl + N", crate::tr!("Nouvelle page", "New page")),
                    (
                        "Cmd/Ctrl + L",
                        crate::tr!("Copier le lien de la page", "Copy the page's link"),
                    ),
                    (
                        "Cmd/Ctrl + Alt + L",
                        crate::tr!(
                            "Copier le lien avec le titre",
                            "Copy the link with the title"
                        ),
                    ),
                ],
            ),
            (
                crate::tr!("Blocs", "Blocks"),
                vec![
                    (
                        crate::tr!("Entrée", "Enter"),
                        crate::tr!("Nouveau bloc", "New block"),
                    ),
                    (
                        crate::tr!("Maj + Entrée", "Shift + Enter"),
                        crate::tr!(
                            "Retour à la ligne dans le bloc",
                            "Line break inside the block"
                        ),
                    ),
                    (
                        "Tab",
                        crate::tr!("Décaler le bloc vers la droite", "Indent the block"),
                    ),
                    (
                        crate::tr!("Maj + Tab", "Shift + Tab"),
                        crate::tr!("Décaler le bloc vers la gauche", "Outdent the block"),
                    ),
                    (
                        "/",
                        crate::tr!("Choisir un type de bloc", "Choose a block type"),
                    ),
                    (
                        crate::tr!("# + espace", "# + space"),
                        crate::tr!(
                            "Titre 1 (## et ### pour les titres 2 et 3)",
                            "Heading 1 (## and ### for headings 2 and 3)"
                        ),
                    ),
                    (
                        crate::tr!("- + espace", "- + space"),
                        crate::tr!("Liste à puces", "Bulleted list"),
                    ),
                    (
                        crate::tr!("1. + espace", "1. + space"),
                        crate::tr!("Liste numérotée", "Numbered list"),
                    ),
                    (
                        crate::tr!("[] + espace", "[] + space"),
                        crate::tr!("Liste de tâches", "To-do list"),
                    ),
                    (
                        crate::tr!("> + espace", "> + space"),
                        crate::tr!("Menu dépliant", "Toggle list"),
                    ),
                    (
                        crate::tr!("\" + espace", "\" + space"),
                        crate::tr!("Citation", "Quote"),
                    ),
                    ("---", crate::tr!("Séparateur", "Divider")),
                    ("```", crate::tr!("Code", "Code")),
                ],
            ),
        ] {
            section(ui, title, t, l);
            for (combo, what) in list {
                ui.horizontal(|ui| {
                    ui.set_min_height(36.0);
                    ui.label(RichText::new(what).size(14.0).color(t.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        keys(ui, combo, t, l)
                    });
                });
            }
        }
    }
}
