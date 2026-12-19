//! Settings › Toi › Importer et exporter: the pages as Markdown, both ways.

use super::*;

impl NotesApp {
    pub(super) fn tab_import_export(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        l: &Look,
        actions: &mut Vec<Action>,
    ) {
        page_title(
            ui,
            crate::tr!("Importer et exporter", "Import and export"),
            crate::tr!(
                "Vos pages en Markdown, dans les deux sens",
                "Your pages as Markdown, both ways"
            ),
            t,
        );
        use crate::app::projects::folder_picker;
        if let Some(dir) = folder_picker::take("export-folder") {
            self.export_dir = dir.display().to_string();
        }
        if let Some(file) = folder_picker::take("import-file") {
            self.import_path = file.display().to_string();
        }
        let picking = folder_picker::busy();
        section(ui, crate::tr!("Exporter", "Export"), t, l);
        let export_dir = self.export_dir.clone();
        row(
            ui,
            crate::tr!("Toutes les pages en Markdown", "All pages as Markdown"),
            crate::tr!(
                "Un fichier .md par page, les sous-pages dans des sous-dossiers. Rien n'est écrasé.",
                "One .md file per page, sub-pages in subfolders. Nothing is overwritten."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Exporter", "Export"), t, l).clicked() {
                    self.export_space();
                }
                let choose = ui
                    .add_enabled_ui(!picking, |ui| {
                        button(ui, crate::tr!("Choisir un dossier…", "Choose a folder…"), t, l)
                    })
                    .inner;
                if choose.clicked() {
                    let from = std::path::Path::new(&export_dir)
                        .parent()
                        .map(std::path::Path::to_path_buf)
                        .or_else(dirs::document_dir);
                    folder_picker::start(
                        ui.ctx(),
                        "export-folder",
                        crate::tr!("Dossier de l'export", "Export folder"),
                        from,
                    );
                }
            },
        );
        chosen_path_line(
            ui,
            &crate::trf!("Dans : {export_dir}", "Into: {export_dir}"),
            t,
        );
        section(ui, crate::tr!("Importer", "Import"), t, l);
        let chosen = !self.import_path.trim().is_empty();
        row(
            ui,
            crate::tr!("Un fichier Markdown", "A Markdown file"),
            crate::tr!(
                "Le fichier devient une nouvelle page (titres, listes, cases, citations, code).",
                "The file becomes a new page (headings, lists, to-dos, quotes, code)."
            ),
            t,
            |ui| {
                let import = ui
                    .add_enabled_ui(chosen, |ui| {
                        button(ui, crate::tr!("Importer", "Import"), t, l)
                    })
                    .inner;
                let choose = ui
                    .add_enabled_ui(!picking, |ui| {
                        button(ui, crate::tr!("Choisir un fichier…", "Choose a file…"), t, l)
                    })
                    .inner;
                if choose.clicked() {
                    folder_picker::start_markdown_file(
                        ui.ctx(),
                        "import-file",
                        crate::tr!("Fichier Markdown à importer", "Markdown file to import"),
                        dirs::document_dir(),
                    );
                }
                if chosen && import.clicked() {
                    let path = std::path::PathBuf::from(self.import_path.trim());
                    match std::fs::read_to_string(&path) {
                        Ok(md) => {
                            let stem = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or(crate::tr!("Import", "Import"))
                                .to_string();
                            let p = store::page_from_markdown(&md, &stem);
                            let id = p.id.clone();
                            self.ws.pages.push(p);
                            actions.push(Action::Open(id));
                            self.settings_tab = None;
                            self.import_path.clear();
                            self.ack(crate::tr!("Page importée.", "Page imported."));
                        }
                        Err(e) => self.fail(crate::trf!(
                            "Impossible de lire ce fichier : {e}",
                            "Couldn't read this file: {e}"
                        )),
                    }
                }
            },
        );
        if chosen {
            chosen_path_line(
                ui,
                &crate::trf!("Fichier : {}", "File: {}", self.import_path.trim()),
                t,
            );
        }
    }
}
