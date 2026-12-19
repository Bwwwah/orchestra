//! Settings › IA › Apps Craft: the apps that let an AI write documents, slides,
//! spreadsheets or PDFs (drawn by `craft_ui`).

use super::*;

impl NotesApp {
    pub(super) fn tab_craft(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Apps Craft", "Crafting Apps"),
            crate::tr!(
                "Les apps qui permettent aux IA d'écrire des documents, des présentations, des tableurs ou des PDF",
                "The apps that let the AIs write documents, slides, spreadsheets or PDFs"
            ),
            t,
        );
        if self.ws.settings.new_ui {
            self.craft_grid(ui, t);
        } else {
            self.craft_settings(ui, t, l);
        }
    }
}
