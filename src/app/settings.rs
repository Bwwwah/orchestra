//! Settings: a search box and grouped sections on the left; a big title, a subtitle and rows
//! of "setting / description / control" on the right.
//!
//! In the new interface (`Settings::new_ui`) they are a screen of the second level, in place of
//! the one behind (`settings_screen`), in the mockup's colours and typefaces (`screen_look`,
//! `style::skin`). In the old one they are a large window over the dimmed app
//! (`settings_window`), like the reference picture. Colours sampled on the reference (dark): window #191919, left column #202020, open item
//! #2C2C2C, 1 px border #383836, drop-down list border #30302E, switch off #4E4F4F, 44 % backdrop.
//!
//! The tabs are grouped in Toi, IA, Équipe and Application (`groups`); each tab's page is in
//! its own file under `settings/`, and the widgets they share are here.

use super::faces::Faces;
use super::icons::{self, Icon};
use super::parts::kit;
use super::style::{palette, typo};
use super::*;

mod about;
pub(super) mod ai;
mod ai_cards;
mod assistants;
mod collab;
mod craft;
mod import_export;
mod members;
mod preferences;
mod sessions;
mod shortcuts;
mod sidebar;
mod space;
pub(in crate::app) mod teams;
mod updates;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    Preferences,
    Shortcuts,
    About,
    /// « Espace et membres ».
    General,
    /// « Volet de gauche ».
    Sidebar,
    ImportExport,
    /// « IA et comptes ».
    Ai,
    Sessions,
    Assistants,
    Skills,
    Collab,
    Messaging,
    Craft,
    Updates,
}

impl SettingsTab {
    fn label(self) -> &'static str {
        match self {
            SettingsTab::Preferences => crate::tr!("Préférences", "Preferences"),
            SettingsTab::Shortcuts => crate::tr!("Raccourcis clavier", "Keyboard shortcuts"),
            SettingsTab::About => crate::tr!("À propos", "About"),
            SettingsTab::General => crate::tr!("Espace et membres", "Space and members"),
            SettingsTab::Sidebar => crate::tr!("Volet de gauche", "Left pane"),
            SettingsTab::ImportExport => crate::tr!("Importer et exporter", "Import and export"),
            SettingsTab::Ai => crate::tr!("IA et comptes", "AIs and accounts"),
            SettingsTab::Sessions => crate::tr!("Sessions autonomes", "Autonomous sessions"),
            SettingsTab::Assistants => crate::tr!("Assistants", "Assistants"),
            SettingsTab::Skills => crate::tr!("Skills", "Skills"),
            SettingsTab::Collab => crate::tr!("Collaboration", "Collaboration"),
            SettingsTab::Messaging => crate::tr!("Messagerie", "Messaging"),
            SettingsTab::Craft => crate::tr!("Apps Craft", "Crafting Apps"),
            SettingsTab::Updates => crate::tr!("Mises à jour", "Updates"),
        }
    }
    /// Other words the settings search finds the tab by.
    fn words(self) -> &'static str {
        match self {
            SettingsTab::Messaging => "telegram discord bot",
            SettingsTab::Skills => "skill compétence instructions catalogue pack github sécurité",
            SettingsTab::Ai => "mcp claude codex vibe copilot gemini antigravity",
            SettingsTab::Sessions => "autonome limite réserve quota",
            SettingsTab::General => "général",
            SettingsTab::Sidebar => "barre latérale",
            SettingsTab::Craft => "word excel powerpoint pdf document",
            _ => "",
        }
    }
    fn icon(self) -> Icon {
        match self {
            SettingsTab::Preferences => Icon::Sliders,
            SettingsTab::Shortcuts => Icon::Keyboard,
            SettingsTab::About => Icon::Help,
            SettingsTab::General => Icon::Gear,
            SettingsTab::Sidebar => Icon::Sidebar,
            SettingsTab::ImportExport => Icon::Transfer,
            SettingsTab::Ai => Icon::Sparkle,
            SettingsTab::Sessions => Icon::Board,
            SettingsTab::Assistants => Icon::Compose,
            SettingsTab::Skills => Icon::Library,
            SettingsTab::Collab => Icon::People,
            SettingsTab::Messaging => Icon::Callout,
            SettingsTab::Craft => Icon::Page,
            SettingsTab::Updates => Icon::Download,
        }
    }
    /// The settings of the tab the search finds, each as its title on the page (the row or
    /// section the search scrolls to) and other words it is found by. Kept next to the tabs:
    /// a title changed on a page must change here too (see `index_titles_are_on_their_pages`).
    fn index(self) -> Vec<(&'static str, &'static str)> {
        match self {
            SettingsTab::Preferences => vec![
                (tr!("Thème", "Theme"), "sombre clair dark light apparence couleur"),
                (tr!("Langue · Language", "Language · Langue"), "français anglais english"),
                (tr!("Zoom", "Zoom"), "taille agrandir police texte"),
                (
                    tr!("Nouvelle interface", "New interface"),
                    "refonte navigation design new ui",
                ),
                (
                    tr!("Rouvrir les onglets de la dernière fois", "Reopen last time's tabs"),
                    "démarrage lancement",
                ),
                (tr!("Tutoriel", "Tutorial"), "tuto visite guidée aide"),
            ],
            SettingsTab::Shortcuts => vec![
                (tr!("Fenêtre et onglets", "Window and tabs"), "clavier touche cmd ctrl"),
                (tr!("Pages", "Pages"), "recherche lien"),
                (tr!("Blocs", "Blocks"), "markdown titre liste"),
            ],
            SettingsTab::Updates => vec![
                (tr!("Mises à jour", "Updates"), "version nouvelle télécharger dépôt github"),
                (tr!("Notes de version", "Release notes"), "nouveautés changements"),
            ],
            SettingsTab::About => vec![
                (tr!("Licences tierces", "Third-party licences"), "rtk licence apache"),
                (
                    tr!("Avant de désinstaller", "Before uninstalling"),
                    "désinstaller supprimer débrancher",
                ),
            ],
            SettingsTab::General => vec![
                (tr!("Nom", "Name"), "espace"),
                (tr!("Dossier des données", "Data folder"), "chemin fichiers données"),
                (tr!("Sauvegardes", "Backups"), "restaurer copie récupérer"),
                (tr!("Changer de dossier", "Change folder"), "déplacer disque"),
                (tr!("Zone de danger", "Danger zone"), "supprimer l'espace effacer"),
                (
                    tr!("Membres", "Members"),
                    "inviter invitation lien rôle manager veto lecteur",
                ),
                (
                    tr!("Équipes", "Teams"),
                    "membres ia compte skills couleur design développement tests sécurité",
                ),
            ],
            SettingsTab::Sidebar => vec![
                (tr!("Afficher la barre latérale", "Show the sidebar"), "masquer cacher"),
                (
                    tr!("Carte « Brancher la collaboration »", "« Set up collaboration » card"),
                    "rappel",
                ),
                (tr!("Largeur", "Width"), "taille élargir"),
            ],
            SettingsTab::ImportExport => vec![
                (tr!("Toutes les pages en Markdown", "All pages as Markdown"), "exporter sauvegarde md"),
                (tr!("Un fichier Markdown", "A Markdown file"), "importer note md"),
            ],
            SettingsTab::Ai => vec![
                (tr!("Vos IA", "Your AIs"), "brancher installer débrancher se connecter ajouter plusieurs comptes perso travail client"),
                (tr!("Au démarrage", "At startup"), "brancher automatiquement"),
                (tr!("Chercher les IA installées", "Look for installed AIs"), "vérifier"),
                (
                    tr!("Abonnement ou clé API", "Subscription or API key"),
                    "clé api facturation dollars",
                ),
                (tr!("Abonnement Claude", "Claude subscription"), "utilisation consommation quota"),
                (tr!("Quota des autres IA", "Quota of the other AIs"), "utilisation consommation"),
                (tr!("Autre client MCP", "Other MCP client"), "json configuration cursor claude desktop"),
            ],
            SettingsTab::Craft => vec![(
                tr!("Outils des apps Craft", "Crafting Apps tools"),
                "word excel powerpoint pdf document installer",
            )],
            SettingsTab::Sessions => vec![
                (
                    tr!("Limites de chaque IA", "Each AI's limits"),
                    "réserve semaine 5 heures quota limite",
                ),
                (tr!("Limite par défaut", "Default limit"), "pourcentage fenêtre"),
                (
                    tr!("Enregistrements autorisés", "Saving allowed"),
                    "commit git branche github",
                ),
                (tr!("Pause quand l'IA attend", "Pause when the AI waits"), "question réponse"),
                (tr!("Reprise automatique", "Automatic restart"), "relancer"),
                (tr!("Bilan de la journée", "Daily summary"), "rapport heure"),
                (
                    tr!("Échanges au plus par session", "Exchanges at most per session"),
                    "tours",
                ),
                (tr!("Commandes autorisées", "Allowed commands"), "permissions outils bash"),
                (tr!("Calibration", "Calibration"), "calibrer exercices tests"),
            ],
            SettingsTab::Assistants => vec![
                (tr!("Remplir avec l'IA", "Fill in with the AI"), "état des lieux statut"),
                (tr!("Suggérer des tâches", "Suggest tasks"), "étapes"),
                (tr!("Discussion", "Chat"), "conversation questions"),
                (
                    tr!("Modèle par API (facultatif)", "Model through an API (optional)"),
                    "ollama mistral openai local clé api",
                ),
                (tr!("Petites tâches", "Small tasks"), "commit notes de version découpage"),
            ],
            SettingsTab::Skills => vec![],
            SettingsTab::Collab => vec![
                (tr!("Votre nom", "Your name"), "auteur"),
                (tr!("Partage", "Sharing"), "inviter rejoindre lien"),
                (tr!("Serveur d'espace d'équipe", "Team space server"), "port équipe membres"),
            ],
            SettingsTab::Messaging => vec![
                (tr!("Jeton du bot", "Bot token"), "token"),
                (tr!("Où le bot vous écrit", "Where the bot writes to you"), "conversation salon identifiant"),
                (tr!("Activation", "Switching on"), "envoyer notifications"),
                (tr!("Votre compte", "Your account"), "relier lier code liaison réponses"),
            ],
        }
    }
}

/// The tabs of the left column, under their group's name: Toi, IA, Équipe, Application.
fn groups() -> [(&'static str, &'static [SettingsTab]); 4] {
    [
        (
            crate::tr!("Toi", "You"),
            &[
                SettingsTab::Preferences,
                SettingsTab::Shortcuts,
                SettingsTab::Sidebar,
                SettingsTab::ImportExport,
            ],
        ),
        (
            crate::tr!("IA", "AI"),
            &[
                SettingsTab::Ai,
                SettingsTab::Craft,
                SettingsTab::Sessions,
                SettingsTab::Assistants,
                SettingsTab::Skills,
            ],
        ),
        (
            crate::tr!("Équipe", "Team"),
            &[
                SettingsTab::General,
                SettingsTab::Collab,
                SettingsTab::Messaging,
            ],
        ),
        (
            crate::tr!("Application", "Application"),
            &[SettingsTab::Updates, SettingsTab::About],
        ),
    ]
}

/// Lower case and without French accents, so that « theme » finds « Thème ».
pub(super) fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '’' => '\'',
            c => c,
        })
        .collect()
}

/// What the settings search finds for `q`: each tab whose name, group or words match, with
/// the titles of its settings that match (none when only the tab itself does). Every word
/// of `q` must be found.
fn search_settings(q: &str) -> Vec<(SettingsTab, Vec<&'static str>)> {
    let words: Vec<String> = fold(q).split_whitespace().map(str::to_string).collect();
    let has = |hay: &str| {
        let hay = fold(hay);
        words.iter().all(|w| hay.contains(w.as_str()))
    };
    let mut out = vec![];
    for (group, tabs) in groups() {
        for &tab in tabs {
            let entries: Vec<&'static str> = tab
                .index()
                .into_iter()
                .filter(|(title, more)| has(&format!("{title} {more}")))
                .map(|(title, _)| title)
                .collect();
            if !entries.is_empty() || has(&format!("{} {group} {}", tab.label(), tab.words())) {
                out.push((tab, entries));
            }
        }
    }
    out
}

/// The setting the search asked to show: its row (or section) scrolls into view, once.
fn focus_id() -> egui::Id {
    egui::Id::unique("settings-focus")
}

/// Scrolls to `resp` and marks it if it is the setting `title` the search asked for.
fn reveal_if_asked(ui: &egui::Ui, title: &str, rect: egui::Rect) {
    let asked: Option<String> = ui.ctx().data(|d| d.get_temp(focus_id()));
    if asked.as_deref() != Some(title) {
        return;
    }
    // Forgotten at the end of the frame (`settings_window`).
    ui.scroll_to_rect(rect, Some(egui::Align::TOP));
    // A soft blue tint over what was found, fading after a moment.
    let until = ui.ctx().input(|i| i.time) + 1.6;
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(("settings-found", title)), until));
}

/// The blue tint over a setting the search just showed, fading after a moment.
fn found_mark(ui: &egui::Ui, title: &str, rect: egui::Rect) {
    let key = egui::Id::unique(("settings-found", title));
    let Some(until) = ui.ctx().data(|d| d.get_temp::<f64>(key)) else {
        return;
    };
    let left = until - ui.ctx().input(|i| i.time);
    if left <= 0.0 {
        ui.ctx().data_mut(|d| d.remove::<f64>(key));
        return;
    }
    let a = (left / 0.6).min(1.0) as f32;
    ui.painter().rect_filled(
        rect.expand2(egui::vec2(10.0, 0.0)),
        6.0,
        super::style::hues(ui).accent.gamma_multiply(0.14 * a),
    );
    ui.ctx().request_repaint();
}

/// Colours of the settings window for the current theme.
pub(super) struct Look {
    pub(super) window: Color32,
    nav: Color32,
    nav_selected: Color32,
    pub(super) border: Color32,
    control_border: Color32,
    field: Color32,
    switch_off: Color32,
    /// The new interface's settings: its typefaces, its accent, its button.
    new_ui: bool,
}

/// The look of the settings as a screen of the new interface, dark whatever the theme. What
/// is drawn with it is in a `ui` that `style::skin` was put on.
pub(super) fn screen_look() -> (Tone, Look) {
    let t = Tone {
        text: palette::TEXT,
        secondary: palette::TEXT_SECOND,
        tertiary: palette::TEXT_FAINT,
        accent_text: palette::TEXT_SECOND,
        fill: palette::RAISED,
        border: palette::BORDER,
        hover: palette::CARD_HOVER,
        selected: palette::RAISED,
        card: palette::CARD,
    };
    let l = Look {
        window: palette::BG,
        nav: palette::SIDE,
        nav_selected: palette::RAISED,
        border: palette::BORDER,
        control_border: palette::BUTTON_BORDER,
        field: palette::CARD,
        switch_off: palette::BUTTON_BORDER,
        new_ui: true,
    };
    (t, l)
}

pub(super) fn look(dark: bool) -> Look {
    if dark {
        Look {
            new_ui: false,
            window: Color32::from_rgb(25, 25, 25),
            nav: Color32::from_rgb(32, 32, 32),
            nav_selected: Color32::from_rgb(44, 44, 44),
            border: Color32::from_rgb(56, 56, 54),
            control_border: Color32::from_rgb(48, 48, 46),
            field: Color32::from_rgb(39, 39, 39),
            switch_off: Color32::from_rgb(78, 79, 79),
        }
    } else {
        // Light values estimated from the design tokens.
        Look {
            new_ui: false,
            window: Color32::WHITE,
            nav: Color32::from_rgb(249, 248, 247),
            nav_selected: Color32::from_rgb(239, 238, 236),
            border: Color32::from_rgb(230, 229, 227),
            control_border: Color32::from_rgb(223, 222, 219),
            field: Color32::from_rgb(247, 246, 245),
            switch_off: Color32::from_rgb(214, 213, 210),
        }
    }
}

// ---------------------------------------------------------------- widgets

/// Title and subtitle at the top of a settings page.
pub(super) fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str, t: &Tone) {
    ui.add_space(40.0);
    let font = if super::style::skinned(ui) {
        typo::title(typo::SCREEN_TITLE)
    } else {
        bold(super::style::TITLE)
    };
    ui.label(RichText::new(title).font(font).color(t.text));
    ui.add_space(6.0);
    ui.label(
        RichText::new(subtitle)
            .size(super::style::BODY)
            .color(t.secondary),
    );
    ui.add_space(14.0);
}

/// The font of a section's title.
fn heading_font(ui: &egui::Ui) -> FontId {
    if super::style::skinned(ui) {
        typo::title(typo::CARD_TITLE)
    } else {
        semibold(super::style::HEADING)
    }
}

/// A section title with its line under it.
pub(super) fn section(ui: &mut egui::Ui, title: &str, t: &Tone, l: &Look) {
    ui.add_space(32.0);
    let font = heading_font(ui);
    let head = ui.label(RichText::new(title).font(font).color(t.text));
    reveal_if_asked(ui, title, head.rect);
    found_mark(ui, title, head.rect);
    ui.add_space(10.0);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, l.border));
    ui.add_space(12.0);
}

/// One setting: name and description on the left, its control on the right.
/// On a wide window the control sits at the right and the text wraps in the room left of it;
/// on a narrow one (half a screen) the control goes under the text. Both layouts grow with
/// their text so long descriptions aren't clipped.
pub(super) fn row(
    ui: &mut egui::Ui,
    name: &str,
    desc: &str,
    t: &Tone,
    control: impl FnOnce(&mut egui::Ui),
) {
    let w = ui.available_width();
    let name_font = if super::style::skinned(ui) {
        typo::medium(typo::TEXT)
    } else {
        semibold(super::style::BODY)
    };
    let text = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(RichText::new(name).font(name_font).color(t.text)).wrap(),
        );
        if !desc.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(desc)
                        .size(super::style::SMALL)
                        .color(t.secondary),
                )
                .wrap(),
            );
        }
        ui.add_space(8.0);
    };
    // The name the row's switch or menu is announced with (see `switch`, `dropdown`).
    ui.ctx()
        .data_mut(|d| d.insert_temp(row_name_id(), name.to_string()));
    let top = ui.cursor().top();
    if w >= 460.0 {
        // The control is centred on the text block, whose height is known once drawn: the
        // last frame's is used, and a change is drawn again at once.
        // Placed by hand: egui centres a box on the row from its first size, before it grows.
        let key = ui.next_auto_id().with(("settings-row", name));
        let h: f32 = ui.ctx().data(|d| d.get_temp(key)).unwrap_or(0.0);
        let full = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(w, h.max(30.0)));
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(key.with("control"))
                .max_rect(full)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        control(&mut c);
        let cw = c.min_rect().width();
        let gap = if cw > 0.0 { cw + 16.0 } else { 0.0 };
        let text_rect = egui::Rect::from_min_max(
            full.min,
            egui::pos2((full.right() - gap).max(full.left() + 120.0), full.bottom()),
        );
        let mut tx = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(key.with("text"))
                .max_rect(text_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        text(&mut tx);
        let text_h = tx.min_rect().height();
        ui.advance_cursor_after_rect(full.union(c.min_rect()).union(tx.min_rect()));
        if (text_h - h).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(key, text_h));
            ui.ctx().request_discard("settings row height");
        }
    } else {
        ui.allocate_ui_with_layout(
            egui::vec2(w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            text,
        );
        ui.horizontal(control);
        ui.add_space(8.0);
    }
    ui.ctx().data_mut(|d| d.remove::<String>(row_name_id()));
    let rect = egui::Rect::from_x_y_ranges(
        ui.max_rect().left()..=ui.max_rect().left() + w,
        top..=ui.cursor().top(),
    );
    reveal_if_asked(ui, name, rect);
    found_mark(ui, name, rect);
}

/// A control outside a row (next to a heading), announced with `name` as a row's is.
pub(super) fn named<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.ctx()
        .data_mut(|d| d.insert_temp(row_name_id(), name.to_string()));
    let out = add(ui);
    ui.ctx().data_mut(|d| d.remove::<String>(row_name_id()));
    out
}

fn row_name_id() -> egui::Id {
    egui::Id::unique("settings-row-name")
}

/// The title of the row being drawn, for a control that has no text of its own.
fn row_name(ui: &egui::Ui) -> String {
    ui.ctx()
        .data(|d| d.get_temp::<String>(row_name_id()))
        .unwrap_or_default()
}

/// The file or folder a row works on, under it in the secondary ink.
fn chosen_path_line(ui: &mut egui::Ui, text: &str, t: &Tone) {
    ui.add(egui::Label::new(RichText::new(text).size(super::style::SMALL).color(t.secondary)).wrap());
    ui.add_space(8.0);
}

/// A short explanation that opens under « En savoir plus » (closed by default), for what a
/// setting's one sentence leaves out.
pub(super) fn more(ui: &mut egui::Ui, key: &str, text: &str, t: &Tone) {
    let id = egui::Id::unique(("settings-more", key));
    let open: bool = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(false);
    let label = if open {
        crate::tr!("Masquer les détails", "Hide the details")
    } else {
        crate::tr!("En savoir plus", "Learn more")
    };
    if super::projects::quiet_link(ui, label, t).clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(id, !open));
    }
    if open {
        ui.add(
            egui::Label::new(RichText::new(text).size(super::style::SMALL).color(t.secondary))
                .wrap(),
        );
        ui.add_space(6.0);
    }
}

/// A section that stays folded until clicked: its title with a chevron, then its content.
/// `open_for`: titles inside it that the search may ask for, which unfold it.
pub(super) fn folded_section(
    ui: &mut egui::Ui,
    title: &str,
    open_for: &[&str],
    t: &Tone,
    l: &Look,
    content: impl FnOnce(&mut egui::Ui),
) {
    let id = egui::Id::unique(("settings-fold", title));
    let asked: Option<String> = ui.ctx().data(|d| d.get_temp(focus_id()));
    if asked.is_some_and(|a| a == title || open_for.contains(&a.as_str())) {
        ui.ctx().data_mut(|d| d.insert_temp(id, true));
    }
    let mut open: bool = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(false);
    ui.add_space(32.0);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, title));
    if resp.hovered() {
        ui.painter().rect_filled(rect.expand2(egui::vec2(6.0, 0.0)), 6.0, t.hover);
    }
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            egui::vec2(14.0, 14.0),
        ),
        if open { Icon::ChevronDown } else { Icon::ChevronRight },
        t.secondary,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        heading_font(ui),
        t.text,
    );
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        open = !open;
        ui.ctx().data_mut(|d| d.insert_temp(id, open));
    }
    reveal_if_asked(ui, title, rect);
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, l.border));
    if open {
        let inner = ui.available_width() - 24.0;
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 24,
                ..Default::default()
            })
            .show(ui, |ui| {
                ui.set_width(inner);
                content(ui);
            });
    }
}

/// A menu of numbers for a setting (`list`, with `current` added in its place when it
/// isn't one of them, so that it always shows as it is). The new value once picked.
pub(super) fn number_choice(
    ui: &mut egui::Ui,
    id: &str,
    list: &[u32],
    current: u32,
    suffix: &str,
    t: &Tone,
    l: &Look,
) -> Option<u32> {
    let values = number_choices(list, current);
    let labels: Vec<String> = values.iter().map(|v| format!("{v}{suffix}")).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let at = values.iter().position(|v| *v == current).unwrap_or(0);
    dropdown(ui, id, &refs, at, t, l)
        .filter(|i| *i != at)
        .map(|i| values[i])
}

fn number_choices(list: &[u32], current: u32) -> Vec<u32> {
    let mut values = list.to_vec();
    if !values.contains(&current) {
        values.push(current);
        values.sort_unstable();
    }
    values
}

/// Drop-down list: the current choice with a chevron; a menu of choices. Returns the new index.
pub(super) fn dropdown(
    ui: &mut egui::Ui,
    id: &str,
    choices: &[&str],
    current: usize,
    t: &Tone,
    l: &Look,
) -> Option<usize> {
    let text = choices.get(current).copied().unwrap_or("");
    let font = Faces::in_ui(ui).text(14.0);
    let g = ui.painter().layout_no_wrap(text.to_string(), font, t.text);
    let (h, round) = l.control();
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(g.size().x + 38.0, h), egui::Sense::click());
    // Announced as the row's setting with its value: « Thème, Sombre ».
    let name = row_name(ui);
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), &name);
        info.current_text_value = Some(text.to_string());
        info
    });
    let p = ui.painter();
    if l.new_ui {
        let lit = resp.hovered();
        let fill = if lit { palette::RAISED } else { palette::BUTTON };
        p.rect_filled(rect, round, fill);
    } else if resp.hovered() {
        p.rect_filled(rect, round, t.hover);
    }
    p.rect_stroke(
        rect,
        round,
        egui::Stroke::new(1.0, l.control_border),
        egui::StrokeKind::Inside,
    );
    p.galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0),
        g,
        t.text,
    );
    icons::paint(
        p,
        egui::Rect::from_center_size(
            rect.right_center() - egui::vec2(15.0, 0.0),
            egui::vec2(12.0, 12.0),
        ),
        Icon::ChevronDown,
        t.secondary,
    );
    let mut picked = None;
    let mut menu = egui::Popup::menu(&resp).id(egui::Id::unique(("settings-dd", id)));
    if l.new_ui {
        // A menu takes the theme's own frame, light in the light theme.
        let frame = egui::Frame::menu(ui.style()).fill(palette::CARD);
        menu = menu.frame(frame.stroke(egui::Stroke::new(1.0, l.control_border)));
    }
    menu.show(|ui| {
            let least = rect.width().max(200.0);
            if l.new_ui {
                super::style::skin(ui);
                // As wide as its longest choice, with its tick: a menu else takes 600 points.
                let font = Faces::in_ui(ui).text(MENU_TEXT);
                let words = choices.iter().map(|c| {
                    let g = ui
                        .painter()
                        .layout_no_wrap(c.to_string(), font.clone(), t.text);
                    g.size().x
                });
                ui.set_max_width(words.fold(least, |w, x| w.max(x + 48.0)));
            }
            ui.set_min_width(least);
            for (i, c) in choices.iter().enumerate() {
                if menu_item(ui, None, c, i == current, t).clicked() {
                    picked = Some(i);
                    ui.close();
                }
            }
        });
    picked
}

/// The size of a menu row's label, and its distance from the row's left edge.
pub(super) const MENU_TEXT: f32 = 14.0;
pub(super) const MENU_INDENT: i8 = 10;

/// A menu row like Notion's: optional icon, label, a tick when chosen, a rounded hover.
pub(super) fn menu_item(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    checked: bool,
    t: &Tone,
) -> egui::Response {
    let w = ui.available_width().max(160.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 30.0), egui::Sense::click());
    // Named for screen readers (and the tests); a row without a label names itself.
    if !label.is_empty() {
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, checked, label)
        });
    }
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 6.0, t.selected);
    }
    let mut x = rect.left() + f32::from(MENU_INDENT);
    if let Some(i) = icon {
        icons::paint(
            p,
            egui::Rect::from_center_size(
                // A point under the row's middle: the label's letters sit that low.
                egui::pos2(x + 9.0, rect.center().y + 1.0),
                egui::vec2(18.0, 18.0),
            ),
            i,
            t.text,
        );
        x += 28.0;
    }
    p.text(
        egui::pos2(x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        Faces::in_ui(ui).text(MENU_TEXT),
        t.text,
    );
    if checked {
        let c = egui::pos2(rect.right() - 16.0, rect.center().y);
        let s = egui::Stroke::new(1.6, t.text);
        p.line_segment([c + egui::vec2(-5.0, 0.0), c + egui::vec2(-1.5, 3.5)], s);
        p.line_segment([c + egui::vec2(-1.5, 3.5), c + egui::vec2(5.0, -4.0)], s);
    }
    resp
}

impl Look {
    /// The height of a button or a menu, and its corners.
    fn control(&self) -> (f32, f32) {
        if self.new_ui {
            (kit::BUTTON_H, 8.0)
        } else {
            (30.0, 6.0)
        }
    }

    /// A switch that is on.
    fn switch_on(&self) -> Color32 {
        if self.new_ui {
            palette::ACCENT
        } else {
            super::style::BLUE
        }
    }
}

/// On/off switch: grey when off, in the interface's accent when on, white knob.
pub(super) fn switch(ui: &mut egui::Ui, on: &mut bool, l: &Look) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(34.0, 20.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    // Announced with the row's title and whether it is on.
    let name = row_name(ui);
    let state = *on;
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), state, &name)
    });
    let k = ui.ctx().animate_bool(resp.id, *on);
    let lit = l.switch_on();
    let track = if *on { lit } else { l.switch_off };
    let track = if k > 0.0 && k < 1.0 {
        lerp_color(l.switch_off, lit, k)
    } else {
        track
    };
    ui.painter().rect_filled(rect, 10.0, track);
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, k);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp
}

fn lerp_color(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Text field with Notion's soft fill and border.
pub(super) fn field<'a>(
    text: &'a mut String,
    hint: &str,
    width: f32,
    t: &Tone,
    l: &Look,
) -> egui::TextEdit<'a> {
    let font = if l.new_ui {
        typo::text(typo::TEXT)
    } else {
        FontId::proportional(14.0)
    };
    // As high as the button beside it.
    let (round, pad) = if l.new_ui { (8.0, 9) } else { (6.0, 6) };
    egui::TextEdit::singleline(text)
        // The hint has the typed text's size: otherwise the text moves down on the first letter.
        .hint_text(
            RichText::new(hint.to_string())
                .size(14.0)
                .color(t.tertiary),
        )
        .font(font)
        .text_color(t.text)
        .desired_width(width)
        .frame(
            egui::Frame::new()
                .fill(l.field)
                .stroke(egui::Stroke::new(1.0, l.control_border))
                .corner_radius(round)
                .inner_margin(egui::Margin::symmetric(10, pad)),
        )
}

/// The main action of a settings page, or beside it another one that isn't in a row
/// (`main` false): the kit's button in the new interface.
pub(super) fn action_button(ui: &mut egui::Ui, text: &str, main: bool) -> egui::Response {
    if super::style::skinned(ui) {
        kit::button(ui, text, main)
    } else if main {
        super::style::primary(ui, text)
    } else {
        super::style::secondary(ui, text)
    }
}

/// Flat button with a border; the new interface's is the kit's.
pub(super) fn button(ui: &mut egui::Ui, text: &str, t: &Tone, l: &Look) -> egui::Response {
    if l.new_ui {
        return kit::button(ui, text, false);
    }
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(14.0), t.text);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(g.size().x + 24.0, 30.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.hover);
    }
    ui.painter().rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0, l.control_border),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0),
        g,
        t.text,
    );
    resp
}

/// The danger zone's button: the settings' button, written and framed in red.
pub(super) fn danger_button(ui: &mut egui::Ui, text: &str, t: &Tone) -> egui::Response {
    danger_button_if(ui, text, true, t)
}

/// The same, faded and deaf to clicks while not `ready`.
fn danger_button_if(ui: &mut egui::Ui, text: &str, ready: bool, t: &Tone) -> egui::Response {
    let red = super::style::hues(ui)
        .red
        .gamma_multiply(if ready { 1.0 } else { 0.4 });
    let (font, h, round) = if super::style::skinned(ui) {
        (typo::semibold(13.0), kit::BUTTON_H, 8.0)
    } else {
        (FontId::proportional(14.0), 30.0, 6.0)
    };
    let g = ui.painter().layout_no_wrap(text.to_string(), font, red);
    let sense = if ready {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(g.size().x + 24.0, h), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ready, text));
    if ready && resp.hovered() {
        ui.painter().rect_filled(rect, round, t.hover);
    }
    ui.painter().rect_stroke(
        rect,
        round,
        egui::Stroke::new(1.0, red.gamma_multiply(0.6)),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0),
        g,
        red,
    );
    resp
}

/// A danger zone row for what reaches further than it looks: `label` arms it (`armed` keeps
/// its `key`), then its `consequences` are listed under the row, with `confirm` and
/// « Annuler » below them (so that a double click can't do it). True on the confirming click
/// only. One action is armed at a time, and closing the page disarms it.
#[allow(clippy::too_many_arguments)]
fn explained_confirmation_row(
    ui: &mut egui::Ui,
    armed: &mut Option<String>,
    key: &str,
    (title, desc): (&str, &str),
    consequences: &[&str],
    (label, confirm): (&str, &str),
    t: &Tone,
    l: &Look,
) -> bool {
    let open = armed.as_deref() == Some(key);
    let mut arming = false;
    row(ui, title, desc, t, |ui| {
        if !open && danger_button(ui, label, t).clicked() {
            *armed = Some(key.to_string());
            arming = true;
        }
    });
    // The page scrolls down to what appears, once.
    let reveal = egui::Id::unique(("reveal-confirmation", key));
    if arming {
        ui.data_mut(|d| d.insert_temp(reveal, true));
        ui.ctx().request_repaint();
    }
    if !open {
        return false;
    }
    for line in consequences {
        ui.add(egui::Label::new(RichText::new(format!("• {line}")).size(13.0).color(t.text)).wrap());
        ui.add_space(4.0);
    }
    ui.add_space(4.0);
    let mut confirmed = false;
    let buttons = ui.horizontal_wrapped(|ui| {
        confirmed = danger_button(ui, confirm, t).clicked();
        if cancel_button(ui, t, l) || confirmed {
            *armed = None;
        }
    });
    ui.add_space(8.0);
    if ui.data_mut(|d| d.remove_temp::<bool>(reveal)).is_some() {
        buttons.response.scroll_to_me(None);
    }
    confirmed
}

/// What « Tout débrancher de cet ordinateur » does beyond the settings' page, told before the
/// confirming click. `replug_at_start`: the AIs are plugged in again when Orchestra starts
/// (« Au démarrage », see `setup::plug_all`).
fn unplug_consequences(replug_at_start: bool) -> [&'static str; 4] {
    [
        crate::tr!(
            "Toutes les IA installées sur cet ordinateur perdent le tableau de bord, les serveurs des apps Craft et les skills activés par Orchestra, dans tous vos projets. Les copies des skills restent dans le dossier des données.",
            "Every AI installed on this computer loses the dashboard, the Craft app servers and the skills Orchestra switched on, in all your projects. The skills' copies stay in the data folder."
        ),
        crate::tr!(
            "Les sessions ouvertes dans vos terminaux ou dans les apps des IA n'auront plus ces outils une fois relancées. Les sessions autonomes lancées par Orchestra ont leur propre configuration du tableau de bord, qui n'est pas retirée.",
            "The sessions open in your terminals or in the AIs' apps won't have these tools once restarted. The autonomous sessions Orchestra starts have their own dashboard configuration, which isn't removed."
        ),
        crate::tr!(
            "L'usage de Claude Code n'est plus suivi : arrêtez d'abord ses sessions autonomes en cours, leurs limites ne seraient plus vérifiées. En lancer une nouvelle réactive le suivi.",
            "Claude Code's usage is no longer tracked: first stop its running autonomous sessions, their limits would no longer be checked. Starting a new one turns tracking back on."
        ),
        if replug_at_start {
            crate::tr!(
                "Au prochain lancement d'Orchestra, les IA seront rebranchées (réglage « Au démarrage », onglet IA et comptes). Avant une désinstallation, ne le relancez pas.",
                "The next time Orchestra starts, the AIs are plugged in again (“At startup” setting, AIs and accounts tab). Before uninstalling, don't start it again."
            )
        } else {
            crate::tr!(
                "Les IA restent débranchées jusqu'à ce que vous les rebranchiez (onglet IA et comptes).",
                "The AIs stay unplugged until you plug them in again (AIs and accounts tab)."
            )
        },
    ]
}

/// A saved copy of workspace.json as the restore list shows it: what it is and when, then
/// its pages or why it can't be restored.
fn saved_copy_label(c: &store::SavedCopy) -> (String, String) {
    let local = c.at as i64 + crate::auto::local_offset_ms();
    let date = super::ai_ui::date_label(local.div_euclid(86_400_000));
    let minutes = local.rem_euclid(86_400_000) / 60_000;
    let hm = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    let title = match &c.kind {
        // The day of its name, whatever the file's time.
        store::SavedKind::Daily(day) => {
            let date =
                crate::auto::day_index(day).map_or_else(|| day.clone(), super::ai_ui::date_label);
            crate::trf!("Sauvegarde du {date}", "Backup of {date}")
        }
        store::SavedKind::Unreadable(_) => crate::trf!(
            "Mise de côté le {date} à {hm}, quand le fichier était illisible",
            "Kept aside on {date} at {hm}, when the file couldn't be read"
        ),
        store::SavedKind::BeforeRestore(_) => crate::trf!(
            "État d'avant la restauration du {date} à {hm}",
            "State before the restoration of {date} at {hm}"
        ),
    };
    let desc = match &c.pages {
        Ok(0) => crate::tr!("Aucune page", "No pages").to_string(),
        Ok(1) => crate::tr!("1 page", "1 page").to_string(),
        Ok(n) => crate::trf!("{n} pages", "{n} pages"),
        Err(e) => crate::trf!(
            "Illisible, elle ne peut pas être restaurée : {e}",
            "Unreadable, it can't be restored: {e}"
        ),
    };
    (title, desc)
}

/// What restoring a copy does, told before the confirming click. `local`: the space is
/// « Mon espace », whose file holds the person's settings too.
fn restore_consequences(local: bool) -> [&'static str; 2] {
    [
        if local {
            crate::tr!(
                "Les pages, les projets et les réglages redeviennent ceux de cette copie : ce qui a changé depuis disparaît de l'app.",
                "The pages, projects and settings go back to this copy's: what changed since disappears from the app."
            )
        } else {
            crate::tr!(
                "Les pages et les projets de cet espace redeviennent ceux de cette copie : ce qui a changé depuis disparaît de l'app. Vos réglages restent.",
                "This space's pages and projects go back to this copy's: what changed since disappears from the app. Your settings stay."
            )
        },
        crate::tr!(
            "L'état actuel est d'abord mis de côté dans le dossier recuperation. Il apparaît ensuite dans cette liste, pour revenir en arrière.",
            "The current state is first kept aside in the recuperation folder. It then shows in this list, to go back."
        ),
    ]
}

pub(super) fn cancel_button(ui: &mut egui::Ui, t: &Tone, l: &Look) -> bool {
    let cancel = crate::tr!("Annuler", "Cancel");
    let r = button(ui, cancel, t, l);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, cancel));
    r.clicked()
}

/// A danger zone row for what can't be undone: `label` arms it, then the name of what goes
/// must be typed before `confirm` answers (so that a double click can't do it). True on the
/// confirming click only.
#[allow(clippy::too_many_arguments)]
fn typed_confirmation_row(
    ui: &mut egui::Ui,
    armed: &mut Option<String>,
    typed: &mut String,
    key: &str,
    (title, desc, name): (&str, &str, &str),
    (label, confirm): (&str, &str),
    t: &Tone,
    l: &Look,
) -> bool {
    let open = armed.as_deref() == Some(key);
    row(ui, title, desc, t, |ui| {
        if !open && danger_button(ui, label, t).clicked() {
            *armed = Some(key.to_string());
            typed.clear();
        }
    });
    if !open {
        return false;
    }
    ui.add(
        egui::Label::new(
            RichText::new(crate::trf!(
                "Pour confirmer, tapez son nom : {name}",
                "To confirm, type its name: {name}"
            ))
            .size(13.0)
            .color(t.text),
        )
        .wrap(),
    );
    ui.add_space(6.0);
    let mut confirmed = false;
    ui.horizontal_wrapped(|ui| {
        // Not the name as a hint: the field would look already filled in.
        let hint = crate::tr!("Tapez le nom ici", "Type the name here");
        ui.add(field(typed, hint, 240.0, t, l));
        let ready = typed.trim() == name.trim();
        confirmed = danger_button_if(ui, confirm, ready, t).clicked() && ready;
        if cancel_button(ui, t, l) || confirmed {
            *armed = None;
            typed.clear();
        }
    });
    ui.add_space(8.0);
    confirmed
}

/// « Zone de danger »: the last section of a settings page, its rows framed in red.
fn danger_zone(ui: &mut egui::Ui, t: &Tone, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(32.0);
    let red = super::style::hues(ui).red;
    let font = heading_font(ui);
    ui.label(
        RichText::new(crate::tr!("Zone de danger", "Danger zone"))
            .font(font)
            .color(red),
    );
    ui.add_space(10.0);
    // The frame takes the page's width, its border and margins included.
    let inner = ui.available_width() - 2.0 * 15.0;
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, red.gamma_multiply(0.45)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(14, 6))
        .fill(t.card)
        .show(ui, |ui| {
            ui.set_width(inner);
            content(ui);
        });
}

/// A key combination as this computer writes it: « Cmd/Ctrl + Maj + T » is « ⌘ + ⇧ + T » on
/// macOS (with ⌥ for Alt and ⌃ for Ctrl) and « Ctrl + Maj + T » elsewhere.
pub(super) fn platform_keys(combo: &str, mac: bool) -> String {
    combo
        .split(" + ")
        .map(|part| match (part, mac) {
            ("Cmd/Ctrl", true) => "⌘",
            ("Cmd/Ctrl", false) => "Ctrl",
            ("Maj" | "Shift", true) => "⇧",
            ("Alt", true) => "⌥",
            ("Ctrl", true) => "⌃",
            (other, _) => other,
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// A key combination drawn as small key caps, right to left; « a | b » draws both, with
/// « ou » between.
fn keys(ui: &mut egui::Ui, combo: &str, t: &Tone, l: &Look) {
    for (i, one) in combo.rsplit(" | ").enumerate() {
        if i > 0 {
            ui.label(
                RichText::new(crate::tr!("ou", "or"))
                    .size(13.0)
                    .color(t.tertiary),
            );
        }
        key_caps(ui, one, t, l);
    }
}

fn key_caps(ui: &mut egui::Ui, combo: &str, t: &Tone, l: &Look) {
    let combo = platform_keys(combo, cfg!(target_os = "macos"));
    for part in combo.split(" + ").collect::<Vec<_>>().into_iter().rev() {
        let font = Faces::in_ui(ui).text(13.0);
        let g = ui
            .painter()
            .layout_no_wrap(part.to_string(), font, t.secondary);
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(g.size().x + 12.0, 22.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, l.field);
        ui.painter().rect_stroke(
            rect,
            4.0,
            egui::Stroke::new(1.0, l.control_border),
            egui::StrokeKind::Inside,
        );
        ui.painter().galley(
            egui::pos2(rect.left() + 6.0, rect.center().y - g.size().y / 2.0),
            g,
            t.secondary,
        );
    }
}

/// The zooms of the Zoom menu, and the index of `now` in it: a zoom reached with the keys
/// that isn't in the list is added in its place, so the menu shows the real one.
fn zoom_choices(now: f32) -> (Vec<f32>, usize) {
    let mut zooms = vec![0.5f32, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
    if let Some(i) = zooms.iter().position(|v| (v - now).abs() < 0.03) {
        return (zooms, i);
    }
    let i = zooms.iter().position(|v| *v > now).unwrap_or(zooms.len());
    zooms.insert(i, now);
    (zooms, i)
}

/// The choices of « AI for small tasks » as (`Settings::small_tasks_ai`, label), automatic
/// first.
fn small_tasks_choices() -> Vec<(&'static str, &'static str)> {
    use crate::sessions::Tool;
    std::iter::once(("", crate::tr!("Automatique", "Automatic")))
        .chain(
            [Tool::ClaudeCode, Tool::Codex, Tool::Vibe, Tool::Copilot]
                .map(|tool| (tool.name(), tool.label())),
        )
        .collect()
}

// ---------------------------------------------------------------- the window, the screen

/// The left column of the settings' screen, where there is room.
const NAV_W: f32 = 250.0;

impl NotesApp {
    pub(super) fn open_settings(&mut self, tab: SettingsTab) {
        self.settings_tab = Some(tab);
    }

    pub(super) fn settings_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // Leaving a danger zone's page disarms what waited for a confirmation.
        if !matches!(
            self.settings_tab,
            Some(SettingsTab::General | SettingsTab::About)
        ) {
            self.danger_armed = None;
        }
        if self.settings_tab != Some(SettingsTab::General) {
            self.saved_copies = None;
        }
        let Some(tab) = self.settings_tab else { return };
        // The new interface's skills have their own screen: every way to this tab leads there.
        if tab == SettingsTab::Skills && self.ws.settings.new_ui {
            self.settings_tab = None;
            self.skills_screen_asked();
            ctx.request_repaint();
            return;
        }
        // Its other tabs are a screen (`settings_screen`).
        if self.ws.settings.new_ui {
            return;
        }
        let dark = ctx.global_style().visuals.dark_mode;
        let t = tone(dark);
        let l = look(dark);
        let screen = ctx.content_rect();
        // Measured on the reference: 66 px side margins, about 724 px high on an 857 px window.
        // Smaller windows (half a screen) keep small margins and never overflow.
        let mx = if screen.width() >= 1000.0 {
            66.0
        } else if screen.width() >= 600.0 {
            24.0
        } else {
            8.0
        };
        let my = if screen.height() >= 800.0 { 66.0 } else { 16.0 };
        let size = egui::vec2(
            (screen.width() - 2.0 * mx).clamp(240.0, 1190.0),
            (screen.height() - 2.0 * my).clamp(240.0, 725.0),
        );
        let mut close = false;
        let area = egui::Modal::default_area(egui::Id::unique("settings-modal"))
            .default_size(size)
            .anchor(
                egui::Align2::CENTER_CENTER,
                egui::vec2(0.0, if my > 20.0 { 18.0 } else { 0.0 }),
            );
        let resp = egui::Modal::new(egui::Id::unique("settings-modal"))
            .area(area)
            .backdrop_color(Color32::from_black_alpha(112))
            .frame(
                egui::Frame::new()
                    .fill(l.window)
                    .stroke(egui::Stroke::new(1.0, l.border))
                    .corner_radius(12.0),
            )
            .show(ctx, |ui| {
                ui.set_min_size(size);
                ui.set_max_size(size);
                let full = ui.max_rect();
                close = self.settings_inside(ui, full, tab, &t, &l, actions);
            });
        if resp.should_close() || close {
            self.settings_tab = None;
        }
    }

    /// Whether the settings are the screen shown, in place of the one behind them (new
    /// interface). Not the skills' tab, which has its own screen (`settings_window`).
    pub(super) fn settings_shown(&self) -> bool {
        self.ws.settings.new_ui
            && self
                .settings_tab
                .is_some_and(|tab| tab != SettingsTab::Skills)
    }

    /// Leaves the settings' screen for the one asked, which may be the very one behind it.
    pub(super) fn leave_settings(&mut self) {
        if self.ws.settings.new_ui {
            self.settings_tab = None;
        }
    }

    /// Before the screen is drawn: the settings go once another one was chosen since they
    /// opened (from the column, the palette, a message…).
    pub(super) fn settings_give_way(&mut self, ctx: &egui::Context) {
        if !self.settings_shown() {
            self.settings_over = None;
        } else if *self.settings_over.get_or_insert(self.view) != self.view {
            self.settings_over = None;
            self.settings_tab = None;
            ctx.request_repaint();
        }
    }

    /// The settings of the new interface: a screen of the second level, closed by its cross,
    /// by Escape, or by going elsewhere.
    pub(super) fn settings_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(tab) = self.settings_tab else { return };
        let ctx = ui.ctx().clone();
        // Read before the fields: the Escape that leaves one of them, a menu or a window
        // isn't for the screen.
        let busy = self.search_open
            || egui::Popup::is_any_open(&ctx)
            || ctx.memory(|m| m.focused().is_some() || m.top_modal_layer().is_some());
        let (t, l) = screen_look();
        let full = ui.available_rect_before_wrap();
        super::style::skin(ui);
        ui.painter().rect_filled(full, 0.0, l.window);
        // The frame takes no room of its own, so it does not paint the ground: it tells the
        // pages which colour to fade into as they scroll, else the theme's behind it.
        let close = egui::Frame::new()
            .fill(l.window)
            .show(ui, |ui| self.settings_inside(ui, full, tab, &t, &l, actions))
            .inner;
        if close || (!busy && ctx.input(|i| i.key_pressed(Key::Escape))) {
            self.settings_tab = None;
            ctx.request_repaint();
        }
    }

    /// The left column and the open tab's page, filling `full`: the same in the window and on
    /// the screen, in the look `t`, `l`. True when the cross was clicked.
    fn settings_inside(
        &mut self,
        ui: &mut egui::Ui,
        full: egui::Rect,
        tab: SettingsTab,
        t: &Tone,
        l: &Look,
        actions: &mut Vec<Action>,
    ) -> bool {
        let size = full.size();
        let compact = size.x < 720.0;
        let faces = Faces::in_ui(ui);
        // The window's corners; a screen has none.
        let round = if l.new_ui { 0 } else { 12 };
        // The new interface's column is wider, and its lines higher.
        let (nav_share, nav_most, line_h) = if l.new_ui {
            (0.28, NAV_W, 34.0)
        } else {
            (0.26, 240.0, 30.0)
        };
        let mut close = false;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(full),
            |ui| {
                ui.set_clip_rect(full);
                // Left column: narrower on smaller windows, icons only when very narrow.
                // There, the search opens from a magnifier and takes the whole window, with
                // the tabs' names, until a result is picked.
                let search_id = egui::Id::unique("settings-compact-search");
                let field_id = egui::Id::unique("settings-search-field");
                let searching = compact
                    && (!self.settings_search.is_empty()
                        || ui.ctx().data(|d| d.get_temp::<bool>(search_id).unwrap_or(false)));
                let icons_only = compact && !searching;
                let nav_w = if searching {
                    size.x
                } else if compact {
                    56.0
                } else {
                    (size.x * nav_share).clamp(200.0, nav_most)
                };
                let nav_rect = egui::Rect::from_min_size(full.min, egui::vec2(nav_w, size.y));
                ui.painter().rect_filled(
                    nav_rect,
                    if searching {
                        egui::CornerRadius::same(round)
                    } else {
                        egui::CornerRadius {
                            nw: round,
                            sw: round,
                            ne: 0,
                            se: 0,
                        }
                    },
                    l.nav,
                );
                let mut nav_inner = nav_rect.shrink2(egui::vec2(8.0, 10.0));
                if searching {
                    // Clear of the close button, top right.
                    nav_inner.set_right(nav_rect.right() - 48.0);
                }
                let mut nav = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(nav_inner)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                nav.spacing_mut().item_spacing.y = 2.0;
                if icons_only {
                    let name = crate::tr!("Chercher dans les paramètres", "Search the settings");
                    let w = nav.available_width();
                    let (rect, r) =
                        nav.allocate_exact_size(egui::vec2(w, 30.0), egui::Sense::click());
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, name)
                    });
                    if r.hovered() {
                        nav.painter().rect_filled(rect, 6.0, t.hover);
                    }
                    icons::paint(
                        nav.painter(),
                        egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0)),
                        Icon::Search,
                        t.secondary,
                    );
                    if r.on_hover_text(name).clicked() {
                        nav.ctx().data_mut(|d| d.insert_temp(search_id, true));
                        nav.ctx().memory_mut(|m| m.request_focus(field_id));
                    }
                } else {
                    let field = nav.add(
                        egui::TextEdit::singleline(&mut self.settings_search)
                            .id(field_id)
                            .hint_text(
                                RichText::new(crate::tr!(
                                    "Chercher dans les paramètres",
                                    "Search the settings"
                                ))
                                .color(t.tertiary),
                            )
                            .font(faces.text(14.0))
                            .desired_width(f32::INFINITY)
                            .frame(
                                egui::Frame::new()
                                    .fill(l.field)
                                    .stroke(egui::Stroke::new(1.0, l.control_border))
                                    .corner_radius(6.0)
                                    .inner_margin(egui::Margin {
                                        left: 30,
                                        right: 8,
                                        top: 6,
                                        bottom: 6,
                                    }),
                            ),
                    );
                    let sr = nav.min_rect();
                    icons::paint(
                        nav.painter(),
                        egui::Rect::from_center_size(
                            egui::pos2(sr.left() + 15.0, sr.top() + 15.0),
                            egui::vec2(14.0, 14.0),
                        ),
                        Icon::Search,
                        t.tertiary,
                    );
                    // Left empty: back to the icons and the page.
                    if searching && field.lost_focus() && self.settings_search.trim().is_empty() {
                        self.settings_search.clear();
                        nav.ctx().data_mut(|d| d.remove::<bool>(search_id));
                    }
                }
                // A result picked in the narrow window: the page comes back in place of the list.
                let mut picked = false;
                let q = self.settings_search.trim().to_string();
                // What the search finds: tabs, with the settings found in each.
                let hits = (!q.is_empty()).then(|| search_settings(&q));
                // A setting asked for is shown by the next frame's page, then forgotten.
                let mut asked_now = false;
                egui::ScrollArea::vertical()
                    .id_salt("settings-nav")
                    .show(&mut nav, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let mut found = false;
                        for (group, tabs) in groups() {
                            let shown: Vec<(SettingsTab, Vec<&str>)> = tabs
                                .iter()
                                .filter_map(|x| match &hits {
                                    None => Some((*x, vec![])),
                                    Some(h) => h.iter().find(|(y, _)| y == x).cloned(),
                                })
                                .collect();
                            if shown.is_empty() {
                                continue;
                            }
                            found = true;
                            ui.add_space(12.0);
                            if icons_only {
                                let w = ui.available_width();
                                let (r, _) = ui
                                    .allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                                ui.painter().hline(
                                    r.x_range(),
                                    r.center().y,
                                    egui::Stroke::new(1.0, l.border),
                                );
                            } else {
                                ui.label(RichText::new(group).size(13.0).color(t.tertiary));
                            }
                            ui.add_space(2.0);
                            for (x, entries) in shown {
                                let w = ui.available_width();
                                let (rect, r) = ui
                                    .allocate_exact_size(egui::vec2(w, line_h), egui::Sense::click());
                                r.widget_info(|| {
                                    let role = egui::Role::Button;
                                    egui::WidgetInfo::selected(role, true, x == tab, x.label())
                                });
                                if x == tab {
                                    ui.painter().rect_filled(rect, 6.0, l.nav_selected);
                                } else if r.hovered() {
                                    ui.painter().rect_filled(rect, 6.0, t.hover);
                                }
                                icons::paint(
                                    ui.painter(),
                                    egui::Rect::from_center_size(
                                        egui::pos2(rect.left() + 16.0, rect.center().y),
                                        egui::vec2(18.0, 18.0),
                                    ),
                                    x.icon(),
                                    if x == tab && l.new_ui {
                                        palette::ACCENT_LIGHT
                                    } else {
                                        t.secondary
                                    },
                                );
                                let r = if icons_only {
                                    r.on_hover_text(x.label())
                                } else {
                                    let font = if x == tab {
                                        faces.strong(14.0)
                                    } else {
                                        faces.text(14.0)
                                    };
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 36.0, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        x.label(),
                                        font,
                                        t.text,
                                    );
                                    r
                                };
                                if r.clicked() {
                                    self.settings_tab = Some(x);
                                    picked = true;
                                }
                                // The settings found in it: a click opens the tab on the one.
                                for title in entries {
                                    let w = ui.available_width();
                                    let (rect, r) = ui.allocate_exact_size(
                                        egui::vec2(w, 26.0),
                                        egui::Sense::click(),
                                    );
                                    r.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            format!("{} › {title}", x.label()),
                                        )
                                    });
                                    if r.hovered() {
                                        ui.painter().rect_filled(rect, 6.0, t.hover);
                                    }
                                    let left = rect.left() + 36.0;
                                    let g = ui.painter().layout_no_wrap(
                                        title.to_string(),
                                        faces.text(13.0),
                                        t.secondary,
                                    );
                                    // Cut to the column, with an ellipsis.
                                    let room = rect.right() - 8.0 - left;
                                    let shown = if g.size().x > room {
                                        let mut s: String = title.to_string();
                                        while !s.is_empty()
                                            && ui
                                                .painter()
                                                .layout_no_wrap(
                                                    format!("{s}…"),
                                                    faces.text(13.0),
                                                    t.secondary,
                                                )
                                                .size()
                                                .x
                                                > room
                                        {
                                            s.pop();
                                        }
                                        format!("{}…", s.trim_end())
                                    } else {
                                        title.to_string()
                                    };
                                    ui.painter().text(
                                        egui::pos2(left, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        shown,
                                        faces.text(13.0),
                                        t.secondary,
                                    );
                                    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    let r = if icons_only { r.on_hover_text(title) } else { r };
                                    if r.clicked() {
                                        self.settings_tab = Some(x);
                                        asked_now = true;
                                        picked = true;
                                        let ctx = ui.ctx().clone();
                                        ctx.data_mut(|d| {
                                            d.insert_temp(focus_id(), title.to_string())
                                        });
                                    }
                                }
                            }
                        }
                        if !found && !q.is_empty() {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(crate::tr!(
                                    "Aucun paramètre trouvé",
                                    "No settings found"
                                ))
                                .size(super::style::SMALL)
                                .color(t.tertiary),
                            );
                        }
                    });
                if searching && picked {
                    self.settings_search.clear();
                    ui.ctx().data_mut(|d| d.remove::<bool>(search_id));
                }
                // Content (hidden while the narrow window's search covers it).
                if !searching {
                    self.settings_content(ui, full, nav_rect, tab, t, l, actions);
                }
                // Kept through a pass drawn again (`row`'s heights): its scroll would be lost.
                if !asked_now && !ui.ctx().will_discard() {
                    ui.ctx().data_mut(|d| d.remove::<String>(focus_id()));
                }
                // Close button, top right.
                let cr = egui::Rect::from_center_size(
                    egui::pos2(full.right() - 26.0, full.top() + 26.0),
                    egui::vec2(26.0, 26.0),
                );
                let c = ui.interact(cr, egui::Id::unique("settings-close"), egui::Sense::click());
                if c.hovered() {
                    ui.painter().rect_filled(cr, 6.0, t.hover);
                }
                icons::paint(ui.painter(), cr.shrink(6.0), Icon::Close, t.secondary);
                if c.on_hover_text(crate::tr!("Fermer (Échap)", "Close (Esc)"))
                    .clicked()
                {
                    close = true;
                }
            },
        );
        close
    }

    /// The right side of the settings, beside the `nav` column: the open tab's page,
    /// in a column that never exceeds 800 px and always fits.
    #[allow(clippy::too_many_arguments)]
    fn settings_content(
        &mut self,
        ui: &mut egui::Ui,
        full: egui::Rect,
        nav: egui::Rect,
        tab: SettingsTab,
        t: &Tone,
        l: &Look,
        actions: &mut Vec<Action>,
    ) {
        let content_rect = egui::Rect::from_min_max(egui::pos2(nav.right(), full.top()), full.max);
        ui.painter()
            .vline(nav.right(), full.y_range(), egui::Stroke::new(1.0, l.border));
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        // 68 px of padding as on the reference, less on narrow windows.
        let cw = content_rect.width();
        let pad: i8 = if cw > 940.0 {
            68
        } else if cw > 560.0 {
            40
        } else {
            20
        };
        let inner_w = (cw - 2.0 * pad as f32 - 12.0).clamp(120.0, 800.0);
        egui::ScrollArea::vertical()
            .id_salt(("settings-content", tab as u8))
            .auto_shrink([false, false])
            .show(&mut content, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: pad,
                        right: pad,
                        top: 0,
                        bottom: 40,
                    })
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        match tab {
                            SettingsTab::Preferences => self.tab_preferences(ui, t, l),
                            SettingsTab::Shortcuts => self.tab_shortcuts(ui, t, l),
                            SettingsTab::General => self.tab_general(ui, t, l),
                            SettingsTab::Sidebar => self.tab_sidebar(ui, t, l),
                            SettingsTab::ImportExport => self.tab_import_export(ui, t, l, actions),
                            SettingsTab::About => self.tab_about(ui, t, l),
                            SettingsTab::Updates => self.tab_updates(ui, t, l),
                            SettingsTab::Ai => self.tab_ai(ui, t, l),
                            SettingsTab::Craft => self.tab_craft(ui, t, l),
                            SettingsTab::Sessions => self.tab_sessions(ui, t, l),
                            SettingsTab::Assistants => self.tab_assistants(ui, t, l),
                            SettingsTab::Skills => self.skills_settings(ui, t, l),
                            SettingsTab::Collab => self.tab_collab(ui, t, l),
                            SettingsTab::Messaging => self.tab_messaging(ui, t, l),
                        }
                    });
            });
    }
}

#[cfg(test)]
mod danger_zone_tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[derive(Default)]
    struct S {
        armed: Option<String>,
        typed: String,
        done: u32,
        /// Drawn only once the app's fonts are in.
        draw: bool,
    }

    #[test]
    fn a_dangerous_action_runs_only_once_confirmed() {
        let mut h = Harness::builder().with_size([600.0, 200.0]).build_ui_state(
            |ui, s: &mut S| {
                if !s.draw {
                    return;
                }
                let dark = ui.visuals().dark_mode;
                let (t, l) = (tone(dark), look(dark));
                danger_zone(ui, &t, |ui| {
                    if explained_confirmation_row(
                        ui,
                        &mut s.armed,
                        "a",
                        ("Débrancher", "Description"),
                        &["Première conséquence"],
                        ("Effacer…", "Oui"),
                        &t,
                        &l,
                    ) {
                        s.done += 1;
                    }
                });
            },
            S::default(),
        );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().draw = true;
        h.run();
        let cancel = crate::tr!("Annuler", "Cancel");
        let press = |h: &mut Harness<'static, S>, label: &str| {
            h.get_by_label(label).click();
            h.run();
        };
        // The consequences are told only once asked for.
        let told = "• Première conséquence";
        assert!(h.query_by_label(told).is_none());
        press(&mut h, "Effacer…");
        let at = |h: &Harness<'static, S>| (h.state().armed.clone(), h.state().done);
        assert_eq!(at(&h), (Some("a".into()), 0));
        h.get_by_label(told);
        press(&mut h, cancel);
        assert_eq!(at(&h), (None, 0));
        assert!(h.query_by_label(told).is_none());
        press(&mut h, "Effacer…");
        press(&mut h, "Oui");
        assert_eq!(at(&h), (None, 1));
        // Back to the first button: nothing left to confirm.
        assert!(h.query_by_label("Oui").is_none());
        h.get_by_label("Effacer…");
    }

    #[test]
    fn unplugging_says_whether_the_ais_come_back_at_startup() {
        let (back, stay) = (unplug_consequences(true), unplug_consequences(false));
        assert_eq!(back[..3], stay[..3]);
        assert_ne!(back[3], stay[3]);
    }

    #[test]
    fn what_cant_be_undone_waits_for_the_name_to_be_typed() {
        let mut h = Harness::builder().with_size([700.0, 300.0]).build_ui_state(
            |ui, s: &mut S| {
                if !s.draw {
                    return;
                }
                let dark = ui.visuals().dark_mode;
                let (t, l) = (tone(dark), look(dark));
                danger_zone(ui, &t, |ui| {
                    if typed_confirmation_row(
                        ui,
                        &mut s.armed,
                        &mut s.typed,
                        "a",
                        ("Supprimer", "Description", "Projet X"),
                        ("Effacer…", "Oui"),
                        &t,
                        &l,
                    ) {
                        s.done += 1;
                    }
                });
            },
            S::default(),
        );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        h.state_mut().draw = true;
        h.run();
        let press = |h: &mut Harness<'static, S>, label: &str| {
            h.get_by_label(label).click();
            h.run();
        };
        let type_in = |h: &mut Harness<'static, S>, text: &str| {
            h.get_by_role(egui::accesskit::Role::TextInput).focus();
            h.run();
            h.event(egui::Event::Text(text.to_string()));
            h.run();
        };
        assert!(h.query_by_label("Oui").is_none());
        press(&mut h, "Effacer…");
        // A second click lands on nothing that deletes.
        press(&mut h, "Oui");
        assert_eq!(h.state().done, 0);
        type_in(&mut h, "Projet");
        press(&mut h, "Oui");
        assert_eq!(h.state().done, 0);
        // Cancelling forgets what was typed.
        press(&mut h, crate::tr!("Annuler", "Cancel"));
        assert_eq!((h.state().armed.clone(), h.state().typed.as_str()), (None, ""));
        press(&mut h, "Effacer…");
        type_in(&mut h, "Projet X");
        press(&mut h, "Oui");
        assert_eq!((h.state().armed.clone(), h.state().done), (None, 1));
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;
    use egui_kittest::Harness;

    /// What a page with every shared widget draws, in one interface or the other: the font
    /// families of its texts, and its colours.
    fn drawn(new_ui: bool) -> (Vec<(String, FontId)>, Vec<Color32>) {
        let mut h = Harness::builder()
            .with_size([900.0, 700.0])
            // The bare field has no name to tell: not what is looked at here.
            .with_accessibility_check(false)
            .build_ui_state(
                move |ui, ready: &mut bool| {
                    if !*ready {
                        setup_fonts(ui.ctx());
                        // The new interface is dark in the light theme too.
                        ui.ctx().set_theme(egui::Theme::Light);
                        *ready = true;
                        return;
                    }
                    let (t, l) = if new_ui {
                        super::super::style::skin(ui);
                        screen_look()
                    } else {
                        (tone(true), look(true))
                    };
                    page_title(ui, "Titre", "Sous-titre", &t);
                    section(ui, "Section", &t, &l);
                    row(ui, "Interrupteur", "Aide", &t, |ui| {
                        switch(ui, &mut true, &l);
                    });
                    row(ui, "Menu", "", &t, |ui| {
                        dropdown(ui, "essai", &["Sombre"], 0, &t, &l);
                    });
                    button(ui, "Bouton", &t, &l);
                    ui.add(field(&mut "Champ".to_string(), "", 200.0, &t, &l));
                    key_caps(ui, "Maj", &t, &l);
                    menu_item(ui, None, "Choix", false, &t);
                    super::super::projects::action_link(ui, "Lien");
                    danger_zone(ui, &t, |ui| {
                        danger_button(ui, "Effacer", &t);
                    });
                },
                false,
            );
        setup_style(&h.ctx);
        h.run_steps(20);
        let (mut texts, mut colours) = (vec![], vec![]);
        for s in &h.output().shapes {
            read(&s.shape, &mut texts, &mut colours);
        }
        (texts, colours)
    }

    fn read(shape: &egui::Shape, texts: &mut Vec<(String, FontId)>, colours: &mut Vec<Color32>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| read(s, texts, colours)),
            egui::Shape::Rect(r) => colours.extend([r.fill, r.stroke.color]),
            egui::Shape::Text(t) => {
                for s in &t.galley.job.sections {
                    texts.push((t.galley.job.text.clone(), s.format.font_id.clone()));
                    colours.push(s.format.color);
                }
            }
            _ => {}
        }
    }

    fn is_system(f: &FontId) -> bool {
        let ours = [FontId::proportional(1.0), semibold(1.0), bold(1.0)];
        ours.iter().any(|o| o.family == f.family)
    }

    #[test]
    fn the_new_interface_has_its_own_faces_and_accent() {
        let (texts, colours) = drawn(true);
        assert!(texts.len() >= 12, "{texts:?}");
        for (text, f) in &texts {
            assert!(!is_system(f), "« {text} » is in {f:?}");
        }
        let font = |text: &str| texts.iter().find(|(t, _)| t == text).unwrap().1.clone();
        assert_eq!(font("Titre"), typo::title(typo::SCREEN_TITLE));
        assert_eq!(font("Section"), typo::title(typo::CARD_TITLE));
        assert!(colours.contains(&palette::ACCENT));
        assert!(!colours.contains(&super::super::style::BLUE));
        // Nothing of the old window's greys.
        let old = look(true);
        for c in [old.window, old.nav, old.field, old.switch_off] {
            assert!(!colours.contains(&c), "{c:?}");
        }
    }

    #[test]
    fn the_old_interface_keeps_its_own() {
        let (texts, colours) = drawn(false);
        for (text, f) in &texts {
            assert!(is_system(f), "« {text} » is in {f:?}");
        }
        assert!(colours.contains(&super::super::style::BLUE));
        assert!(!colours.contains(&palette::ACCENT));
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    fn found(q: &str) -> Vec<(SettingsTab, Vec<&'static str>)> {
        search_settings(q)
    }

    /// The search finds settings, not only tabs: « limite » leads to the sessions' limit,
    /// with or without accents and capitals.
    #[test]
    fn the_search_finds_the_settings_inside_the_tabs() {
        let in_tab = |q: &str, tab: SettingsTab| {
            found(q)
                .into_iter()
                .find(|(t, _)| *t == tab)
                .map(|(_, e)| e)
                .unwrap_or_else(|| panic!("« {q} » doesn't find {tab:?}"))
        };
        assert!(in_tab("limite", SettingsTab::Sessions).contains(&SettingsTab::Sessions.index()[1].0));
        assert!(in_tab("LANGUE", SettingsTab::Preferences).contains(&SettingsTab::Preferences.index()[1].0));
        assert!(in_tab("theme", SettingsTab::Preferences).contains(&SettingsTab::Preferences.index()[0].0));
        assert!(in_tab("sauvegarde", SettingsTab::General).contains(&SettingsTab::General.index()[2].0));
        assert!(in_tab("commit", SettingsTab::Sessions).contains(&SettingsTab::Sessions.index()[2].0));
        // Two words: both must be found in the same setting.
        assert_eq!(
            in_tab("clé api", SettingsTab::Ai),
            vec![SettingsTab::Ai.index()[3].0]
        );
        // A tab's own name still finds it, without listing all its settings.
        assert!(in_tab("messagerie", SettingsTab::Messaging).is_empty());
        assert!(found("zzz introuvable").is_empty());
    }

    /// Every tab is in exactly one group, in the order the left column shows them: Toi
    /// (Préférences, Raccourcis clavier, Volet de gauche, Importer et exporter), IA (IA et
    /// comptes, Apps Craft, Sessions autonomes, Assistants, and Skills), Équipe (Espace et
    /// membres, Collaboration, Messagerie), Application (Mises à jour, À propos).
    #[test]
    fn the_tabs_are_grouped_as_you_ai_team_and_application() {
        use SettingsTab::*;
        let shown: Vec<(&str, Vec<&str>)> = groups()
            .iter()
            .map(|(g, tabs)| (*g, tabs.iter().map(|t| t.label()).collect()))
            .collect();
        let (you, ai, team, app) = (
            crate::tr!("Toi", "You"),
            crate::tr!("IA", "AI"),
            crate::tr!("Équipe", "Team"),
            crate::tr!("Application", "Application"),
        );
        let labels = |tabs: &[SettingsTab]| tabs.iter().map(|t| t.label()).collect::<Vec<_>>();
        assert_eq!(
            shown,
            vec![
                (you, labels(&[Preferences, Shortcuts, Sidebar, ImportExport])),
                (ai, labels(&[Ai, Craft, Sessions, Assistants, Skills])),
                (team, labels(&[General, Collab, Messaging])),
                (app, labels(&[Updates, About])),
            ]
        );
        let all = [
            Preferences, Shortcuts, About, General, Sidebar, ImportExport, Ai, Sessions,
            Assistants, Skills, Collab, Messaging, Craft, Updates,
        ];
        for tab in all {
            let n = groups().iter().filter(|(_, tabs)| tabs.contains(&tab)).count();
            assert_eq!(n, 1, "{tab:?} is in {n} groups");
        }
        // The new names are found, and so are the old ones.
        assert!(found("volet").iter().any(|(t, _)| *t == Sidebar));
        assert!(found("barre latérale").iter().any(|(t, _)| *t == Sidebar));
        assert!(found("general").iter().any(|(t, _)| *t == General));
        assert!(in_tab_has(&found("licence"), About));
        assert!(in_tab_has(&found("notes de version"), Updates));
        assert!(in_tab_has(&found("powerpoint"), Craft));
        assert!(!in_tab_has(&found("powerpoint"), Ai));
    }

    fn in_tab_has(hits: &[(SettingsTab, Vec<&'static str>)], tab: SettingsTab) -> bool {
        hits.iter().any(|(t, _)| *t == tab)
    }

    /// Each title of the index is a row or section of its page: the search scrolls to it.
    /// Its text is written once in the index, and at least once more where it is drawn.
    #[test]
    fn index_titles_are_on_their_pages() {
        let own = include_str!("settings.rs");
        let (before, rest) = own.split_once("fn index(self)").unwrap();
        let (_, after) = rest.split_once("fn groups()").unwrap();
        let pages = [
            before,
            after,
            include_str!("settings/preferences.rs"),
            include_str!("settings/shortcuts.rs"),
            include_str!("settings/sidebar.rs"),
            include_str!("settings/import_export.rs"),
            include_str!("settings/ai.rs"),
            include_str!("settings/craft.rs"),
            include_str!("settings/sessions.rs"),
            include_str!("settings/assistants.rs"),
            include_str!("settings/space.rs"),
            include_str!("settings/teams.rs"),
            include_str!("settings/collab.rs"),
            include_str!("settings/updates.rs"),
            include_str!("settings/about.rs"),
            include_str!("orch_ui/overview.rs"),
            include_str!("orch_ui/calibrate.rs"),
            include_str!("update_ui.rs"),
            include_str!("craft_ui.rs"),
            include_str!("host_ui.rs"),
            include_str!("messaging_ui.rs"),
        ]
        .concat();
        for (group, tabs) in groups() {
            for tab in tabs {
                for (title, _) in tab.index() {
                    assert!(
                        pages.contains(&format!("\"{title}\"")),
                        "{group} › {} › « {title} » is drawn nowhere",
                        tab.label()
                    );
                }
            }
        }
    }

    #[test]
    fn a_zoom_off_the_list_shows_as_it_is() {
        let (list, i) = zoom_choices(1.0);
        assert_eq!((list.len(), list[i]), (10, 1.0));
        let (list, i) = zoom_choices(2.5);
        assert_eq!((list.len(), list[i], i), (11, 2.5, 10));
        let (list, i) = zoom_choices(0.6);
        assert_eq!((list[i], list[i + 1]), (0.6, 0.67));
    }

    #[test]
    fn a_number_off_the_list_is_added_in_its_place() {
        assert_eq!(number_choices(&[20, 40, 60], 40), [20, 40, 60]);
        assert_eq!(number_choices(&[20, 40, 60], 45), [20, 40, 45, 60]);
    }

    #[test]
    fn shortcuts_are_written_as_the_computer_writes_them() {
        assert_eq!(platform_keys("Cmd/Ctrl + Maj + T", true), "⌘ + ⇧ + T");
        assert_eq!(platform_keys("Cmd/Ctrl + Alt + L", true), "⌘ + ⌥ + L");
        assert_eq!(platform_keys("Ctrl + Tab", true), "⌃ + Tab");
        assert_eq!(platform_keys("Cmd/Ctrl + Maj + T", false), "Ctrl + Maj + T");
    }
}

#[cfg(test)]
mod small_tasks_tests {
    use crate::model::Settings;

    #[test]
    fn automatic_is_the_default_and_a_choice_is_kept() {
        let choices = super::small_tasks_choices();
        let ids: Vec<&str> = choices.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["", "claude-code", "codex", "vibe", "copilot"]);
        // A file from before this setting: automatic, and nothing new written for it.
        let mut s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.small_tasks_ai, choices[0].0);
        assert!(!serde_json::to_string(&s).unwrap().contains("small_tasks_ai"));
        s.small_tasks_ai = "codex".into();
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.small_tasks_ai, "codex");
    }
}
