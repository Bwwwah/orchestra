//! Settings › Toi › Volet de gauche: whether the sidebar shows, its reminder card and its
//! width.

use super::*;

impl NotesApp {
    pub(super) fn tab_sidebar(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Volet de gauche", "Left pane"),
            crate::tr!("Ce qu'affiche le volet de gauche", "What the left pane shows"),
            t,
        );
        section(ui, crate::tr!("Affichage", "Display"), t, l);
        let mut shown = !self.ws.settings.sidebar_hidden;
        row(
            ui,
            crate::tr!("Afficher la barre latérale", "Show the sidebar"),
            crate::tr!("Aussi avec Cmd/Ctrl + \\.", "Also with Cmd/Ctrl + \\."),
            t,
            |ui| {
                if switch(ui, &mut shown, l).changed() {
                    self.ws.settings.sidebar_hidden = !shown;
                }
            },
        );
        let mut card = !self.ws.settings.hide_connect_card;
        row(
            ui,
            crate::tr!(
                "Carte « Brancher la collaboration »",
                "« Set up collaboration » card"
            ),
            crate::tr!(
                "Rappel en bas de la barre latérale tant qu'aucun branchement n'est choisi.",
                "Reminder at the bottom of the sidebar while no collaboration is chosen."
            ),
            t,
            |ui| {
                if switch(ui, &mut card, l).changed() {
                    self.ws.settings.hide_connect_card = !card;
                }
            },
        );
        row(
            ui,
            crate::tr!("Largeur", "Width"),
            crate::tr!(
                "Glissez le bord de la barre latérale pour l'élargir.",
                "Drag the sidebar's edge to widen it."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Rétablir", "Reset"), t, l).clicked() {
                    self.ws.settings.sidebar_width = 0.0;
                }
            },
        );
    }
}
