//! Settings › Toi › Préférences: the theme, language and zoom, the new interface, what
//! comes back at startup and the guided tour.

use super::*;

impl NotesApp {
    pub(super) fn tab_preferences(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Préférences", "Preferences"),
            crate::tr!(
                "Choisissez l'apparence et le comportement d'Orchestra",
                "Choose how Orchestra looks and behaves"
            ),
            t,
        );
        section(ui, crate::tr!("Apparence", "Appearance"), t, l);
        let cur = match self.ws.settings.theme.as_str() {
            "light" => 1,
            "dark" => 2,
            _ if self.ws.settings.dark => 2,
            _ => 0,
        };
        row(
            ui,
            crate::tr!("Thème", "Theme"),
            crate::tr!(
                "Choisissez un thème pour Orchestra sur cet appareil",
                "Choose a theme for Orchestra on this device"
            ),
            t,
            |ui| {
                if let Some(i) = dropdown(
                    ui,
                    "theme",
                    &[
                        crate::tr!("Paramètres du système", "System settings"),
                        crate::tr!("Clair", "Light"),
                        crate::tr!("Sombre", "Dark"),
                    ],
                    cur,
                    t,
                    l,
                ) {
                    self.ws.settings.theme = ["system", "light", "dark"][i].into();
                    self.ws.settings.dark = i == 2;
                }
            },
        );
        // Language: automatic (the system's), French or English.
        let sys = if crate::i18n::system_is_english() {
            "English"
        } else {
            "Français"
        };
        let auto_label = crate::trf!("Automatique ({sys})", "Automatic ({sys})");
        let cur_lang = match self.ws.settings.language.as_str() {
            "fr" => 1,
            "en" => 2,
            _ => 0,
        };
        row(
            ui,
            crate::tr!("Langue · Language", "Language · Langue"),
            crate::tr!(
                "Automatique : celle de votre système (anglais si elle n'est pas le français).",
                "Automatic: your system's (English unless it is French)."
            ),
            t,
            |ui| {
                if let Some(i) = dropdown(
                    ui,
                    "language",
                    &[auto_label.as_str(), "Français", "English"],
                    cur_lang,
                    t,
                    l,
                ) {
                    self.ws.settings.language = ["", "fr", "en"][i].into();
                    crate::i18n::set(&self.ws.settings.language);
                    self.dirty_since.get_or_insert_with(std::time::Instant::now);
                }
            },
        );
        let (zooms, zi) = zoom_choices(ui.ctx().zoom_factor());
        let labels: Vec<String> = zooms
            .iter()
            .map(|v| format!("{} %", (v * 100.0).round()))
            .collect();
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let cmd = platform_keys("Cmd/Ctrl", cfg!(target_os = "macos"));
        row(
            ui,
            crate::tr!("Zoom", "Zoom"),
            &crate::trf!(
                "Taille de l'interface, aussi avec {cmd} = et {cmd} - (de 50 % à 490 %), {cmd} 0 pour revenir à 100 %.",
                "Size of the interface, also with {cmd} = and {cmd} - (from 50 % to 490 %), {cmd} 0 to go back to 100 %."
            ),
            t,
            |ui| {
                if let Some(i) = dropdown(ui, "zoom", &label_refs, zi, t, l)
                    && i != zi
                {
                    let ctx = ui.ctx().clone();
                    self.set_zoom(&ctx, zooms[i]);
                }
            },
        );
        let mut new_ui = self.ws.settings.new_ui;
        row(
            ui,
            crate::tr!("Nouvelle interface", "New interface"),
            crate::tr!(
                "Essayer la navigation en cours de refonte. Désactivez-la pour revenir à l'interface habituelle.",
                "Try the navigation being redesigned. Switch it off to go back to the usual interface."
            ),
            t,
            |ui| {
                if switch(ui, &mut new_ui, l).changed() {
                    self.ws.settings.new_ui = new_ui;
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
            },
        );
        let mut auto_fold = self.ws.settings.nav_auto_fold;
        row(
            ui,
            crate::tr!("Repli automatique", "Automatic folding"),
            crate::tr!(
                "Nouvelle interface : la colonne de navigation ne garde que ses icônes sur une page, la corbeille et les réglages. Désactivé, elle reste dépliée partout, sauf dans une fenêtre étroite. Le bouton en haut de la colonne la déplie ou la replie à la main.",
                "New interface: the navigation column keeps only its icons on a page, the trash and the settings. Off, it stays unfolded everywhere, except in a narrow window. The button at the top of the column unfolds or folds it by hand."
            ),
            t,
            |ui| {
                if switch(ui, &mut auto_fold, l).changed() {
                    self.ws.settings.nav_auto_fold = auto_fold;
                    self.nav_fold_by_hand = None;
                    self.dirty_since.get_or_insert_with(Instant::now);
                }
            },
        );
        section(ui, crate::tr!("Démarrage", "Startup"), t, l);
        let mut reopen = !self.ws.settings.start_fresh;
        row(
            ui,
            crate::tr!(
                "Rouvrir les onglets de la dernière fois",
                "Reopen last time's tabs"
            ),
            crate::tr!(
                "Au lancement, les pages ouvertes à la fermeture reviennent dans leurs onglets.",
                "At launch, the pages open when you quit come back in their tabs."
            ),
            t,
            |ui| {
                if switch(ui, &mut reopen, l).changed() {
                    self.ws.settings.start_fresh = !reopen;
                }
            },
        );
        section(ui, crate::tr!("Aide", "Help"), t, l);
        let mut replay = false;
        row(
            ui,
            crate::tr!("Tutoriel", "Tutorial"),
            crate::tr!(
                "Refaire la visite guidée de l'application depuis le début.",
                "Take the guided tour of the app again from the start."
            ),
            t,
            |ui| {
                replay = button(ui, crate::tr!("Revoir le tutoriel", "Replay the tutorial"), t, l)
                    .clicked();
            },
        );
        if replay {
            self.settings_tab = None;
            self.start_tour();
        }
        // Not a setting: a sentence at the foot of the page.
        ui.add_space(32.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Sans compte ni abonnement : tout reste sur cet ordinateur, sans limite de pages, de blocs ou de fichiers.",
                    "No account, no subscription: everything stays on this computer, with no limit on pages, blocks or files."
                ))
                .size(crate::app::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
    }
}
