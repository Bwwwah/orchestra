//! Settings › Application › Mises à jour: Orchestra's version and its new versions (drawn
//! by `update_ui`).

use super::*;

impl NotesApp {
    pub(super) fn tab_updates(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Mises à jour", "Updates"),
            crate::tr!(
                "La version d'Orchestra et ses nouvelles versions",
                "Orchestra's version and its new versions"
            ),
            t,
        );
        self.update_settings(ui, t, l);
    }
}
