//! The window shown instead of the app when a workspace file is there but can't be read
//! (see `store::launch_problem`): it says which file and why, and that nothing was
//! changed. Opening anyway would start from an empty space, and its first save would go
//! over the person's pages.

use eframe::egui;
use std::path::PathBuf;

pub struct Unreadable {
    path: PathBuf,
    cause: String,
    /// ORCHESTRA_DRIVE: clicks, keys and screenshots read from a file (see drive.rs).
    drive: Option<crate::drive::Drive>,
}

impl Unreadable {
    pub fn new(cc: &eframe::CreationContext<'_>, path: PathBuf, cause: String) -> Self {
        // The settings are in the file that can't be read: the system's language.
        crate::i18n::set("auto");
        super::setup_fonts(&cc.egui_ctx);
        Unreadable {
            path,
            cause,
            drive: crate::drive::Drive::from_env(),
        }
    }
}

/// The message, as shown and as copied.
pub fn message(path: &std::path::Path, cause: &str) -> String {
    trf!(
        "Orchestra ne peut pas démarrer : le fichier de données\n{}\nne peut pas être lu.\n\nCause : {cause}\n\nOrchestra ne l'a pas modifié et ne s'ouvre pas, pour ne pas enregistrer un espace vide par-dessus vos pages. Remettez ce fichier depuis une sauvegarde (Time Machine…) ou corrigez-le, puis relancez Orchestra. S'il a été écrit par une version plus récente d'Orchestra, mettez Orchestra à jour.",
        "Orchestra can't start: the data file\n{}\ncan't be read.\n\nCause: {cause}\n\nOrchestra left it unchanged and doesn't open, so as not to save an empty space over your pages. Put this file back from a backup (Time Machine…) or fix it, then start Orchestra again. If a newer version of Orchestra wrote it, update Orchestra.",
        path.display()
    )
}

impl eframe::App for Unreadable {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin::same(28)))
            .show(ui, |ui| {
                ui.add_space(12.0);
                ui.heading(tr!(
                    "Orchestra ne peut pas démarrer",
                    "Orchestra can't start"
                ));
                ui.add_space(10.0);
                ui.label(tr!(
                    "Le fichier de données ne peut pas être lu :",
                    "The data file can't be read:"
                ));
                ui.add(
                    egui::Label::new(egui::RichText::new(self.path.display().to_string()).monospace().size(12.0))
                        .selectable(true),
                );
                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(trf!("Cause : {}", "Cause: {}", self.cause)).selectable(true),
                );
                ui.add_space(10.0);
                ui.label(tr!(
                    "Orchestra ne l'a pas modifié et ne s'ouvre pas, pour ne pas enregistrer un espace vide par-dessus vos pages. Remettez ce fichier depuis une sauvegarde (Time Machine…) ou corrigez-le, puis relancez Orchestra. S'il a été écrit par une version plus récente d'Orchestra, mettez Orchestra à jour.",
                    "Orchestra left it unchanged and doesn't open, so as not to save an empty space over your pages. Put this file back from a backup (Time Machine…) or fix it, then start Orchestra again. If a newer version of Orchestra wrote it, update Orchestra."
                ));
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui.button(tr!("Ouvrir le dossier", "Open the folder")).clicked()
                        && let Some(dir) = self.path.parent()
                        && let Err(e) = crate::opener::open_path(dir)
                    {
                        eprintln!("orchestra: folder not opened: {e}");
                    }
                    if ui.button(tr!("Copier le message", "Copy the message")).clicked() {
                        ctx.copy_text(message(&self.path, &self.cause));
                    }
                    if ui.button(tr!("Quitter", "Quit")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        if let Some(d) = self.drive.as_mut() {
            d.tick(&ctx);
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(d) = self.drive.as_mut() {
            d.feed(ctx, raw_input);
        }
    }
}

#[cfg(test)]
mod tests {
    /// The message names the file and gives the cause.
    #[test]
    fn the_message_names_the_file_and_the_cause() {
        let m = super::message(
            std::path::Path::new("/données/workspace.json"),
            "expected value at line 1 column 1",
        );
        assert!(m.contains("/données/workspace.json"), "{m}");
        assert!(m.contains("expected value at line 1 column 1"), "{m}");
    }
}
