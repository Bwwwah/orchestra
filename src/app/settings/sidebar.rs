//! Settings › Toi › Volet de gauche: whether the navigation column shows.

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
    }
}
