//! Settings as a large window over the dimmed app, like the reference picture: a search box
//! and grouped sections on the left; a big title, a subtitle and rows of
//! "setting / description / control" on the right.
//! Colours sampled on the reference (dark): window #191919, left column #202020, open item
//! #2C2C2C, 1 px border #383836, drop-down list border #30302E, switch off #4E4F4F, 44 % backdrop.

use super::icons::{self, Icon};
use super::*;

/// The attributions and licences of the software shipped with Orchestra, shown in Settings ›
/// General: the same files the packages put next to the program.
const THIRD_PARTY_TEXTS: &[&str] = &[
    include_str!("../../packaging/licenses/LICENCES-TIERCES.txt"),
    include_str!("../../packaging/licenses/rtk-LICENSE.txt"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    Preferences,
    Shortcuts,
    About,
    General,
    Sidebar,
    ImportExport,
    Ai,
    Sessions,
    Assistants,
    Skills,
    Collab,
    Messaging,
}

impl SettingsTab {
    fn label(self) -> &'static str {
        match self {
            SettingsTab::Preferences => crate::tr!("Préférences", "Preferences"),
            SettingsTab::Shortcuts => crate::tr!("Raccourcis clavier", "Keyboard shortcuts"),
            SettingsTab::About => crate::tr!("À propos", "About"),
            SettingsTab::General => crate::tr!("Général", "General"),
            SettingsTab::Sidebar => crate::tr!("Barre latérale", "Sidebar"),
            SettingsTab::ImportExport => crate::tr!("Importer et exporter", "Import and export"),
            SettingsTab::Ai => crate::tr!("IA", "AI"),
            SettingsTab::Sessions => crate::tr!("Sessions autonomes", "Autonomous sessions"),
            SettingsTab::Assistants => crate::tr!("Assistants", "Assistants"),
            SettingsTab::Skills => crate::tr!("Skills", "Skills"),
            SettingsTab::Collab => crate::tr!("Collaboration", "Collaboration"),
            SettingsTab::Messaging => crate::tr!("Messagerie", "Messaging"),
        }
    }
    /// Other words the settings search finds the tab by.
    fn words(self) -> &'static str {
        match self {
            SettingsTab::Messaging => "telegram discord bot",
            SettingsTab::Skills => "skill compétence instructions catalogue pack github sécurité",
            SettingsTab::Ai => "mcp claude codex vibe copilot gemini antigravity",
            SettingsTab::Sessions => "autonome limite réserve quota",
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
            SettingsTab::About => vec![
                (tr!("Mises à jour", "Updates"), "version nouvelle télécharger dépôt github"),
                (tr!("Notes de version", "Release notes"), "nouveautés changements"),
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
                (tr!("Apps Craft", "Crafting Apps"), "word excel powerpoint pdf document"),
                (tr!("Autre client MCP", "Other MCP client"), "json configuration cursor claude desktop"),
            ],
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

fn groups() -> [(&'static str, &'static [SettingsTab]); 3] {
    [
        (
            crate::tr!("Application", "Application"),
            &[
                SettingsTab::Preferences,
                SettingsTab::Shortcuts,
                SettingsTab::About,
            ],
        ),
        (
            crate::tr!("Espace de travail", "Workspace"),
            &[
                SettingsTab::General,
                SettingsTab::Sidebar,
                SettingsTab::ImportExport,
            ],
        ),
        (
            crate::tr!("Fonctionnalités", "Features"),
            &[
                SettingsTab::Ai,
                SettingsTab::Sessions,
                SettingsTab::Assistants,
                SettingsTab::Skills,
                SettingsTab::Collab,
                SettingsTab::Messaging,
            ],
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
        super::style::BLUE.gamma_multiply(0.14 * a),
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
}

pub(super) fn look(dark: bool) -> Look {
    if dark {
        Look {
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
    ui.label(
        RichText::new(title)
            .font(bold(super::style::TITLE))
            .color(t.text),
    );
    ui.add_space(6.0);
    ui.label(
        RichText::new(subtitle)
            .size(super::style::BODY)
            .color(t.secondary),
    );
    ui.add_space(14.0);
}

/// A section title with its line under it.
pub(super) fn section(ui: &mut egui::Ui, title: &str, t: &Tone, l: &Look) {
    ui.add_space(32.0);
    let head = ui.label(
        RichText::new(title)
            .font(semibold(super::style::HEADING))
            .color(t.text),
    );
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
    let text = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(name)
                    .font(semibold(super::style::BODY))
                    .color(t.text),
            )
            .wrap(),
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
        semibold(super::style::HEADING),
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
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(14.0), t.text);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(g.size().x + 38.0, 30.0), egui::Sense::click());
    // Announced as the row's setting with its value: « Thème, Sombre ».
    let name = row_name(ui);
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), &name);
        info.current_text_value = Some(text.to_string());
        info
    });
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 6.0, t.hover);
    }
    p.rect_stroke(
        rect,
        6.0,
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
    egui::Popup::menu(&resp)
        .id(egui::Id::unique(("settings-dd", id)))
        .show(|ui| {
            ui.set_min_width(rect.width().max(200.0));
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
        FontId::proportional(MENU_TEXT),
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

/// On/off switch: grey when off, blue when on, white knob.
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
    let track = if *on {
        super::style::BLUE
    } else {
        l.switch_off
    };
    let track = if k > 0.0 && k < 1.0 {
        lerp_color(l.switch_off, super::style::BLUE, k)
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
    egui::TextEdit::singleline(text)
        // The hint has the typed text's size: otherwise the text moves down on the first letter.
        .hint_text(
            RichText::new(hint.to_string())
                .size(14.0)
                .color(t.tertiary),
        )
        .font(FontId::proportional(14.0))
        .text_color(t.text)
        .desired_width(width)
        .frame(
            egui::Frame::new()
                .fill(l.field)
                .stroke(egui::Stroke::new(1.0, l.control_border))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(10, 6)),
        )
}

/// Flat button with a border.
pub(super) fn button(ui: &mut egui::Ui, text: &str, t: &Tone, l: &Look) -> egui::Response {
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
    let red = super::style::RED.gamma_multiply(if ready { 1.0 } else { 0.4 });
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(14.0), red);
    let sense = if ready {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(g.size().x + 24.0, 30.0), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ready, text));
    if ready && resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.hover);
    }
    ui.painter().rect_stroke(
        rect,
        6.0,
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
                "Au prochain lancement d'Orchestra, les IA seront rebranchées (réglage « Au démarrage », onglet IA). Avant une désinstallation, ne le relancez pas.",
                "The next time Orchestra starts, the AIs are plugged in again (“At startup” setting, AI tab). Before uninstalling, don't start it again."
            )
        } else {
            crate::tr!(
                "Les IA restent débranchées jusqu'à ce que vous les rebranchiez (onglet IA).",
                "The AIs stay unplugged until you plug them in again (AI tab)."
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
    ui.label(
        RichText::new(crate::tr!("Zone de danger", "Danger zone"))
            .font(semibold(16.0))
            .color(super::style::RED),
    );
    ui.add_space(10.0);
    // The frame takes the page's width, its border and margins included.
    let inner = ui.available_width() - 2.0 * 15.0;
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, super::style::RED.gamma_multiply(0.45)))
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
        let g =
            ui.painter()
                .layout_no_wrap(part.to_string(), FontId::proportional(13.0), t.secondary);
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

// ---------------------------------------------------------------- the window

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
        let compact = size.x < 720.0;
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
                ui.set_clip_rect(full);
                // Left column: 240 px, narrower on smaller windows, icons only when very narrow.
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
                    (size.x * 0.26).clamp(200.0, 240.0)
                };
                let nav_rect = egui::Rect::from_min_size(full.min, egui::vec2(nav_w, size.y));
                ui.painter().rect_filled(
                    nav_rect,
                    if searching {
                        egui::CornerRadius::same(12)
                    } else {
                        egui::CornerRadius {
                            nw: 12,
                            sw: 12,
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
                            .font(FontId::proportional(14.0))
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
                                    .allocate_exact_size(egui::vec2(w, 30.0), egui::Sense::click());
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
                                    t.secondary,
                                );
                                let r = if icons_only {
                                    r.on_hover_text(x.label())
                                } else {
                                    let font = if x == tab {
                                        semibold(14.0)
                                    } else {
                                        FontId::proportional(14.0)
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
                                        FontId::proportional(13.0),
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
                                                    FontId::proportional(13.0),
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
                                        FontId::proportional(13.0),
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
                    self.settings_content(ui, full, nav_rect, tab, &t, &l, actions);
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
            });
        if resp.should_close() || close {
            self.settings_tab = None;
        }
    }

    /// The right side of the settings window, beside the `nav` column: the open tab's page,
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
                            SettingsTab::Ai => self.tab_ai(ui, t, l),
                            SettingsTab::Sessions => self.tab_sessions(ui, t, l),
                            SettingsTab::Assistants => self.tab_assistants(ui, t, l),
                            SettingsTab::Skills => self.skills_settings(ui, t, l),
                            SettingsTab::Collab => self.tab_collab(ui, t, l),
                            SettingsTab::Messaging => self.tab_messaging(ui, t, l),
                        }
                    });
            });
    }

    fn tab_preferences(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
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
        let mut auto_fold = !self.ws.settings.nav_keep_unfolded;
        row(
            ui,
            crate::tr!("Repli automatique", "Automatic folding"),
            crate::tr!(
                "Nouvelle interface : la colonne de navigation ne garde que ses icônes sur une page, la corbeille et les réglages. Le bouton en haut de la colonne la déplie ou la replie à la main.",
                "New interface: the navigation column keeps only its icons on a page, the trash and the settings. The button at the top of the column unfolds or folds it by hand."
            ),
            t,
            |ui| {
                if switch(ui, &mut auto_fold, l).changed() {
                    self.ws.settings.nav_keep_unfolded = !auto_fold;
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
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
    }

    fn tab_shortcuts(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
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

    fn tab_general(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Général", "General"),
            crate::tr!(
                "Le nom de votre espace et l'endroit où il est enregistré",
                "Your workspace's name and where it is saved"
            ),
            t,
        );
        section(ui, crate::tr!("Espace de travail", "Workspace"), t, l);
        row(
            ui,
            crate::tr!("Nom", "Name"),
            crate::tr!(
                "Affiché en haut et en bas de la barre latérale.",
                "Shown at the top and bottom of the sidebar."
            ),
            t,
            |ui| self.space_name_field(ui, t, l),
        );
        section(ui, crate::tr!("Données", "Data"), t, l);
        let dir = store::data_dir();
        let path = dir.display().to_string();
        // What it holds first; the path from the home folder (« ~/… »), without the
        // account's name. « Copier le chemin » gives it whole.
        let shown = super::projects::tilde(&path);
        row(
            ui,
            crate::tr!("Dossier des données", "Data folder"),
            &crate::trf!(
                "Vos pages et réglages, les copies des sessions autonomes, le suivi de l'abonnement.\n{shown}",
                "Your pages and settings, the copies of autonomous sessions, the subscription tracking.\n{shown}"
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Copier le chemin", "Copy the path"), t, l).clicked() {
                    ui.ctx().copy_text(path.clone());
                    self.ack(crate::tr!("Chemin copié.", "Path copied."));
                }
                if button(ui, crate::tr!("Ouvrir le dossier", "Open the folder"), t, l).clicked() {
                    let _ = std::fs::create_dir_all(&dir);
                    if let Err(e) = crate::opener::open_path(&dir) {
                        self.fail(crate::trf!(
                            "Impossible d'ouvrir le dossier : {e}",
                            "Couldn't open the folder: {e}"
                        ));
                    }
                }
            },
        );
        self.restore_rows(ui, t, l);
        self.data_folder_choice(ui, t, l);
        // « Mon espace » can't be deleted: no danger zone there.
        let here = store::space_id();
        if crate::space::load()
            .spaces
            .iter()
            .any(|s| !s.is_local() && s.id == here)
        {
            danger_zone(ui, t, |ui| self.delete_space_rows(ui, t, l));
        }
    }

    /// « À propos »: Orchestra itself, for every space of this computer: its version and
    /// updates, the software shipped with it, and what to do before uninstalling.
    fn tab_about(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("À propos", "About"),
            crate::tr!(
                "La version d'Orchestra, ses mises à jour et ce qu'il contient",
                "Orchestra's version, its updates and what it contains"
            ),
            t,
        );
        self.update_settings(ui, t, l);
        self.third_party(ui, t, l);
        danger_zone(ui, t, |ui| self.uninstall_row(ui, t, l));
    }

    /// « Sauvegardes »: puts a daily backup, or a copy set aside, in place of the space's
    /// workspace.json once confirmed. The file as it was is kept aside first and shows in
    /// the same list, so a restoration can be undone. Not in a team space, whose common
    /// copy is the server's: a restored file would only be merged back into it.
    fn restore_rows(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let team = crate::space::current().server().is_some();
        let open = self.saved_copies.is_some();
        let desc = if team {
            crate::tr!(
                "Dans un espace d'équipe, le serveur garde la copie commune : la restauration n'est pas proposée ici.",
                "In a team space, the server keeps the common copy: restoring isn't offered here."
            )
        } else {
            crate::tr!(
                "Une copie par jour des 7 derniers jours d'utilisation, et celles mises de côté quand le fichier de vos pages était illisible ou avant une restauration.",
                "One copy a day for the last 7 days of use, and those kept aside when the file of your pages couldn't be read or before a restoration."
            )
        };
        row(ui, crate::tr!("Sauvegardes", "Backups"), desc, t, |ui| {
            if team {
                return;
            }
            let label = if open {
                crate::tr!("Fermer", "Close")
            } else {
                crate::tr!("Restaurer…", "Restore…")
            };
            if button(ui, label, t, l).clicked() {
                self.saved_copies = if open {
                    None
                } else {
                    Some(store::saved_copies(&store::workspace_path()))
                };
            }
        });
        let Some(copies) = self.saved_copies.clone() else {
            if self
                .danger_armed
                .as_deref()
                .is_some_and(|k| k.starts_with("restore:"))
            {
                self.danger_armed = None;
            }
            return;
        };
        if copies.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::tr!(
                        "Aucune copie pour l'instant : une sauvegarde est faite chaque jour où Orchestra est utilisé.",
                        "No copy yet: a backup is made each day Orchestra is used."
                    ))
                    .size(13.0)
                    .color(t.secondary),
                )
                .wrap(),
            );
            return;
        }
        let local = store::space_id() == crate::space::LOCAL;
        let mut chosen = None;
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 16,
                ..Default::default()
            })
            .show(ui, |ui| {
                for c in &copies {
                    let key = format!("restore:{}", c.path.display());
                    let armed = self.danger_armed.as_deref() == Some(key.as_str());
                    let (title, desc) = saved_copy_label(c);
                    row(ui, &title, &desc, t, |ui| {
                        if c.pages.is_ok()
                            && !armed
                            && button(ui, crate::tr!("Restaurer…", "Restore…"), t, l).clicked()
                        {
                            self.danger_armed = Some(key.clone());
                        }
                    });
                    if !armed {
                        continue;
                    }
                    for line in restore_consequences(local) {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("• {line}")).size(13.0).color(t.text),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let confirm = crate::tr!(
                            "Confirmer : restaurer cette copie",
                            "Confirm: restore this copy"
                        );
                        if danger_button(ui, confirm, t).clicked() {
                            chosen = Some(c.path.clone());
                        }
                        if cancel_button(ui, t, l) {
                            self.danger_armed = None;
                        }
                    });
                    ui.add_space(8.0);
                }
            });
        if let Some(from) = chosen {
            self.danger_armed = None;
            self.restore_copy(&from);
        }
    }

    /// Puts the copy at `from` in place of the space's workspace.json (see `restore_rows`),
    /// then shows it. The changes not saved yet are saved first, so that the copy kept
    /// aside holds them. Away from « Mon espace », the person's own settings stay.
    fn restore_copy(&mut self, from: &std::path::Path) {
        self.detect_changes();
        self.history.flush(&crate::history::dir(), &self.ws);
        if self.dirty_since.is_some() {
            self.save_now();
        }
        let path = store::workspace_path();
        let restored = {
            let _lock = store::lock_workspace();
            store::restore(&path, from)
        };
        let kept = match restored {
            Ok(kept) => kept,
            Err(e) => {
                self.fail(crate::trf!(
                    "Restauration impossible : {e}",
                    "Couldn't restore: {e}"
                ));
                return;
            }
        };
        let mut ws = store::load();
        if store::space_id() != crate::space::LOCAL {
            ws.settings = self.ws.settings.clone();
        }
        self.ws = ws;
        self.known_mtime = store::modified(&path);
        self.dirty_since = None;
        self.take_snapshot();
        if let Some(c) = &self.current
            && self.ws.page(c).is_none()
        {
            self.current = None;
        }
        if self.ws.newer_format() {
            self.warn_newer_data();
        }
        self.saved_copies = Some(store::saved_copies(&path));
        self.ack(if kept.is_some() {
            crate::tr!(
                "Copie restaurée. L'état d'avant est en tête de la liste, pour revenir en arrière.",
                "Copy restored. The state before is at the top of the list, to go back."
            )
        } else {
            crate::tr!("Copie restaurée.", "Copy restored.")
        });
    }

    /// The name of the space shown, as the sidebar and the list of spaces give it. Only
    /// « Mon espace » keeps it in its settings (every other workspace.json holds a « Mon
    /// espace » nobody reads); a team space is named by its server.
    fn space_name_field(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let here = store::space_id();
        let mut list = crate::space::load();
        let Some(i) = list.spaces.iter().position(|s| s.id == here) else {
            return;
        };
        let local = list.spaces[i].is_local();
        let mut name = if local {
            self.ws.settings.workspace_name.clone()
        } else {
            list.spaces[i].name.clone()
        };
        let from_server = list.spaces[i].server().is_some();
        let hint = if local {
            crate::tr!("Mon espace", "My workspace")
        } else {
            crate::tr!("Espace", "Space")
        };
        let r = ui.add_enabled(!from_server, field(&mut name, hint, 240.0, t, l));
        if !r.changed() {
            return;
        }
        if local {
            self.ws.settings.workspace_name = name.clone();
        }
        // The list keeps it too: the space menu reads it while another space is shown.
        if !name.trim().is_empty() {
            list.spaces[i].name = name.trim().to_string();
            if let Err(e) = crate::space::save(&list) {
                self.fail(crate::trf!(
                    "Impossible d'enregistrer le nom : {e}",
                    "Couldn't save the name: {e}"
                ));
            }
        }
    }

    /// « Supprimer l'espace »: the space shown, as the settings are its own. None in « Mon
    /// espace », which is the data folder itself and stays.
    fn delete_space_rows(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let mut delete = None;
        let here = store::space_id();
        for s in crate::space::load().spaces {
            if s.is_local() || s.id != here {
                continue;
            }
            let name = if s.name.trim().is_empty() {
                crate::tr!("Espace", "Space").to_string()
            } else {
                s.name.trim().to_string()
            };
            let desc = if s.server().is_some() {
                crate::tr!(
                    "Efface la copie de cet ordinateur, avec les modifications pas encore envoyées. Le serveur et les autres membres gardent l'espace ; pour y revenir, il faudra un lien d'invitation. Impossible à annuler.",
                    "Deletes this computer's copy, with the changes not sent yet. The server and the other members keep the space; coming back will take an invitation link. Can't be undone."
                )
            } else {
                crate::tr!(
                    "Efface de cet ordinateur ses pages, ses projets et leur historique. Impossible à annuler. Pour garder les fichiers, utilisez plutôt « Retirer cet espace » dans le menu des espaces.",
                    "Deletes its pages, projects and their history from this computer. Can't be undone. To keep the files, use « Remove this space » in the space menu instead."
                )
            };
            if typed_confirmation_row(
                ui,
                &mut self.danger_armed,
                &mut self.danger_typed,
                &format!("delete-space:{}", s.id),
                (
                    &crate::trf!("Supprimer l'espace « {name} »", "Delete the space « {name} »"),
                    desc,
                    &name,
                ),
                (
                    crate::tr!("Supprimer…", "Delete…"),
                    crate::tr!("Supprimer définitivement", "Delete for good"),
                ),
                t,
                l,
            ) {
                delete = Some(s.id.clone());
            }
        }
        if let Some(id) = delete {
            self.delete_space(&id);
        }
    }

    /// « Avant de désinstaller »: on macOS the app goes to the Trash with no uninstaller, so
    /// this undoes, first, what Orchestra set up outside its folder (Windows' uninstaller
    /// runs it by itself).
    fn uninstall_row(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        if explained_confirmation_row(
            ui,
            &mut self.danger_armed,
            "unplug",
            (
                crate::tr!("Avant de désinstaller", "Before uninstalling"),
                crate::tr!(
                    "Remet la ligne d'état de Claude Code comme avant, débranche Orchestra des IA et retire de leurs dossiers les skills qu'il a activés, pour que rien ne tente de le relancer une fois supprimé. Vos pages restent dans le dossier des données.",
                    "Puts Claude Code's status line back as before, unplugs Orchestra from the AIs and removes the skills it switched on from their folders, so that nothing tries to start it once removed. Your pages stay in the data folder."
                ),
            ),
            &unplug_consequences(!self.ws.settings.no_auto_mcp),
            (
                crate::tr!(
                    "Tout débrancher de cet ordinateur…",
                    "Unplug everything from this computer…"
                ),
                crate::tr!(
                    "Confirmer : tout débrancher de cet ordinateur",
                    "Confirm: unplug everything from this computer"
                ),
            ),
            t,
            l,
        ) {
            // Runs the AIs' CLIs: off the UI thread, the result comes back as a message.
            let (done, c) = (self.uninstall_report.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                *done.lock_or_recover() = Some(crate::setup::clean_up_for_uninstall());
                c.request_repaint();
            });
        }
    }

    /// « Changer de dossier »: pick another data folder, used from the next launch (see
    /// data_folder.rs).
    fn data_folder_choice(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::data_folder;
        use super::projects::folder_picker;
        let title = crate::tr!("Changer de dossier", "Change folder");
        if store::forced_data_dir().is_some() {
            let desc = crate::tr!(
                "Ce dossier est imposé par la façon dont Orchestra a été lancé (variable ORCHESTRA_DIR) : lancez-le normalement pour le choisir ici.",
                "This folder is imposed by the way Orchestra was started (ORCHESTRA_DIR variable): start it the usual way to choose it here."
            );
            row(ui, title, desc, t, |_| {});
            return;
        }
        let (base, usual) = (data_folder::base_dir(), store::usual_data_dir());
        let current = store::data_dir();
        let chosen = data_folder::chosen_in(&base);
        if let Some(dir) = folder_picker::take("data-folder") {
            self.data_dir_draft = dir.display().to_string();
        }
        if let Some(wanted) = data_folder::wanted_in(&base) {
            let to = wanted.display().to_string();
            let what = match data_folder::check(&current, &wanted, &usual) {
                Ok(data_folder::Plan::Copy) => crate::tr!(
                    "Vos données d'aujourd'hui y seront copiées.",
                    "Today's data will be copied there."
                )
                .to_string(),
                Ok(data_folder::Plan::UseExisting) => crate::tr!(
                    "Il contient déjà des données : elles seront utilisées telles quelles, rien n'y sera copié.",
                    "It already holds data: it will be used as it is, nothing will be copied there."
                )
                .to_string(),
                Err(e) => crate::trf!("Impossible en l'état : {e}.", "Not possible as it is: {e}."),
            };
            row(
                ui,
                crate::tr!("Nouveau dossier au prochain lancement", "New folder at the next launch"),
                &crate::trf!(
                    "{to}\n{what} Fermez les sessions d'IA en cours (elles écriraient encore dans l'ancien dossier), puis quittez et rouvrez Orchestra.",
                    "{to}\n{what} Close the running AI sessions (they would still write to the old folder), then quit and reopen Orchestra."
                ),
                t,
                |ui| {
                    if button(ui, crate::tr!("Annuler", "Cancel"), t, l).clicked() {
                        data_folder::cancel_in(&base);
                    }
                },
            );
            return;
        }
        let missing = chosen.as_ref().filter(|c| **c != current);
        let desc = match missing {
            Some(c) => crate::trf!(
                "Le dossier choisi ({}) était introuvable au lancement : le dossier habituel est utilisé. Rebranchez son disque puis relancez Orchestra.",
                "The chosen folder ({}) wasn't found at launch: the usual folder is in use. Plug its disk back in, then relaunch Orchestra.",
                c.display()
            ),
            None => crate::tr!(
                "Pris en compte au prochain lancement. Un dossier vide reçoit une copie de vos données ; un dossier de données d'Orchestra est utilisé tel quel. Rien n'est effacé de l'ancien, qui garde aussi les copies des sessions autonomes.",
                "Takes effect at the next launch. An empty folder gets a copy of your data; an Orchestra data folder is used as it is. Nothing is deleted from the old one, which also keeps the copies of autonomous sessions."
            )
            .to_string(),
        };
        row(ui, title, &desc, t, |ui| {
            if missing.is_some() {
                if button(ui, crate::tr!("Oublier ce dossier", "Forget this folder"), t, l).clicked() {
                    data_folder::forget_in(&base);
                }
            } else if chosen.is_some()
                && button(ui, crate::tr!("Revenir au dossier habituel", "Back to the usual folder"), t, l).clicked()
                && let Err(e) = data_folder::request_in(&base, &current, &usual, &usual)
            {
                self.fail(crate::trf!(
                    "Impossible de changer de dossier : {e}",
                    "Couldn't change the folder: {e}"
                ));
            }
        });
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let typed = !self.data_dir_draft.trim().is_empty();
                let apply = ui
                    .add_enabled_ui(typed, |ui| {
                        button(ui, crate::tr!("Utiliser ce dossier", "Use this folder"), t, l)
                    })
                    .inner;
                if apply.clicked() {
                    let target = data_folder::expand(&self.data_dir_draft);
                    match data_folder::request_in(&base, &current, &target, &usual) {
                        Ok(()) => self.data_dir_draft.clear(),
                        Err(e) => self.fail(crate::trf!(
                            "Impossible de changer de dossier : {e}",
                            "Couldn't change the folder: {e}"
                        )),
                    }
                }
                let browse = ui
                    .add_enabled_ui(!folder_picker::busy(), |ui| {
                        button(ui, crate::tr!("Parcourir…", "Browse…"), t, l)
                    })
                    .inner;
                if browse.clicked() {
                    folder_picker::start(
                        ui.ctx(),
                        "data-folder",
                        crate::tr!("Dossier des données", "Data folder"),
                        dirs::home_dir(),
                    );
                }
                ui.add(field(
                    &mut self.data_dir_draft,
                    crate::tr!("/chemin/du/nouveau/dossier", "/path/to/the/new/folder"),
                    f32::INFINITY,
                    t,
                    l,
                ));
            });
        });
    }

    /// « Licences tierces »: the software shipped with Orchestra, its licence and where it
    /// comes from (packaging/licenses, the same text shipped next to the program).
    fn third_party(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(ui, crate::tr!("Licences tierces", "Third-party licences"), t, l);
        let open_key = egui::Id::unique("third-party-open");
        let mut open: bool = ui.ctx().data(|d| d.get_temp(open_key)).unwrap_or(false);
        row(
            ui,
            "RTK (rtk-oss) 0.49.0",
            crate::tr!(
                "© 2026 RTK AI Labs · Apache License 2.0 · github.com/rtk-ai/rtk. Raccourcit la sortie des commandes dans les sessions autonomes ; livré sans son moteur, qui a une licence restrictive.",
                "© 2026 RTK AI Labs · Apache License 2.0 · github.com/rtk-ai/rtk. Shortens the output of commands in autonomous sessions; shipped without its engine, which has a restrictive licence."
            ),
            t,
            |ui| {
                let label = if open {
                    crate::tr!("Masquer la licence", "Hide the licence")
                } else {
                    crate::tr!("Lire la licence", "Read the licence")
                };
                if button(ui, label, t, l).clicked() {
                    open = !open;
                    ui.ctx().data_mut(|d| d.insert_temp(open_key, open));
                }
            },
        );
        if open {
            egui::ScrollArea::vertical()
                .id_salt("third-party-text")
                .max_height(320.0)
                .show(ui, |ui| {
                    ui.style_mut().interaction.selectable_labels = true;
                    for text in THIRD_PARTY_TEXTS {
                        ui.label(RichText::new(*text).monospace().size(11.5).color(t.secondary));
                        ui.add_space(12.0);
                    }
                });
        }
    }

    fn tab_sidebar(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Barre latérale", "Sidebar"),
            crate::tr!("Ce qu'affiche la barre latérale", "What the sidebar shows"),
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

    fn tab_import_export(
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
        use super::projects::folder_picker;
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

    fn tab_ai(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("IA", "AI"),
            crate::tr!(
                "Les IA branchées lisent et écrivent vos projets ; elles apparaissent sur les pages des projets",
                "The AIs plugged in read and write your projects; they show up on the project pages"
            ),
            t,
        );
        self.ai_list(ui, t, l);
        let craft = crate::tr!("Apps Craft", "Crafting Apps");
        let mcp = crate::tr!("Autre client MCP", "Other MCP client");
        folded_section(ui, crate::tr!("Avancé", "Advanced"), &[craft, mcp], t, l, |ui| {
            self.craft_settings(ui, t, l);
            self.mcp_client_settings(ui, t, l);
        });
    }

    /// « Assistants »: who fills projects in, suggests their steps and chats about them, the
    /// model behind an API they may use, and the AI of the small tasks.
    fn tab_assistants(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Assistants", "Assistants"),
            crate::tr!(
                "Les IA qui remplissent vos projets, suggèrent leurs étapes et en discutent avec vous",
                "The AIs that fill your projects in, suggest their steps and chat about them with you"
            ),
            t,
        );
        self.text_model_settings(ui, t, l);
        self.small_tasks_settings(ui, t, l);
    }

    /// « Sessions autonomes »: the reserve kept for the person, each AI's limits, what every
    /// session may do, and the calibration.
    fn tab_sessions(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Sessions autonomes", "Autonomous sessions"),
            crate::tr!(
                "Quand les IA qui travaillent seules s'arrêtent, et ce qu'elles ont le droit de faire",
                "When the AIs that work alone stop, and what they are allowed to do"
            ),
            t,
        );
        // The reserve of the week, asked once, first.
        if !self.ws.settings.orch.reserve_asked {
            ui.add_space(8.0);
            self.reserve_card(ui, t);
        }
        self.limits_of_each_ai(ui, t, l);
        self.session_settings(ui, t, l);
        self.calibration_settings(ui, t, l);
    }

    /// Each plugged AI that works alone: its windows as bars, with where its sessions stop.
    fn limits_of_each_ai(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::setup::Ai;
        section(ui, crate::tr!("Limites de chaque IA", "Each AI's limits"), t, l);
        let states = self.ais.states.lock_or_recover().clone();
        let Some(states) = states else {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "Recherche des IA installées…",
                        "Checking for installed AIs…"
                    ))
                    .size(super::style::SMALL)
                    .color(t.secondary),
                );
            });
            return;
        };
        let agents: Vec<crate::auto::Agent> = Ai::ALL
            .into_iter()
            .filter(|ai| states.iter().any(|s| s.ai == *ai && s.plugged))
            .filter_map(|ai| crate::auto::Agent::ALL.into_iter().find(|a| a.ai() == ai))
            .collect();
        if agents.is_empty() {
            let mut go = false;
            row(
                ui,
                crate::tr!("Aucune IA branchée", "No AI plugged in"),
                crate::tr!(
                    "Les limites d'une IA s'affichent ici une fois qu'elle est branchée.",
                    "An AI's limits show here once it is plugged in."
                ),
                t,
                |ui| go = button(ui, crate::tr!("Brancher une IA…", "Plug in an AI…"), t, l).clicked(),
            );
            if go {
                self.settings_tab = Some(SettingsTab::Ai);
            }
            return;
        }
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Glissez la poignée d'une barre pour changer où ses sessions s'arrêtent.",
                    "Drag a bar's handle to change where its sessions stop."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        for agent in agents {
            ui.add_space(10.0);
            ui.label(
                RichText::new(agent.label())
                    .font(semibold(super::style::BODY))
                    .color(t.text),
            );
            ui.add_space(4.0);
            ui.push_id(("ai-limits", agent.ai().key()), |ui| self.ai_limits(ui, agent, t));
        }
    }

    /// « Autre client MCP »: what another app needs to start Orchestra's server itself.
    fn mcp_client_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "orchestra".into());
        let mut server = serde_json::json!({"command": exe, "args": ["mcp"]});
        if let Ok(d) = std::env::var("ORCHESTRA_DIR") {
            server["env"] = serde_json::json!({"ORCHESTRA_DIR": d});
        }
        let config =
            serde_json::to_string_pretty(&serde_json::json!({"mcpServers": {"orchestra": server}}))
                .unwrap_or_default();
        section(ui, crate::tr!("Autre client MCP", "Other MCP client"), t, l);
        let cmd = format!("{exe} mcp");
        row(
            ui,
            crate::tr!("Commande du serveur MCP", "MCP server command"),
            crate::tr!(
                "À donner à votre client MCP (Claude Desktop, Cursor, un modèle local…).",
                "To give to your MCP client (Claude Desktop, Cursor, a local model…)."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Copier", "Copy"), t, l).clicked() {
                    ui.ctx().copy_text(cmd.clone());
                    self.ack(crate::tr!("Commande copiée.", "Command copied."));
                }
            },
        );
        let mut c = cmd.clone();
        ui.add(field(&mut c, "", f32::INFINITY, t, l).font(FontId::monospace(13.0)));
        ui.add_space(8.0);
        row(
            ui,
            crate::tr!("Bloc de configuration", "Configuration block"),
            crate::tr!(
                "Le format attendu par la plupart des clients.",
                "The format most clients expect."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Copier", "Copy"), t, l).clicked() {
                    ui.ctx().copy_text(config.clone());
                    self.ack(crate::tr!("Configuration copiée.", "Configuration copied."));
                }
            },
        );
        let mut cfg = config.clone();
        ui.add(
            egui::TextEdit::multiline(&mut cfg)
                .font(FontId::monospace(13.0))
                .desired_width(f32::INFINITY)
                .desired_rows(8)
                .frame(
                    egui::Frame::new()
                        .fill(l.field)
                        .stroke(egui::Stroke::new(1.0, l.control_border))
                        .corner_radius(6.0)
                        .inner_margin(10.0),
                ),
        );
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Branchée ainsi, une app peut trouver, lire, écrire, modifier et ranger vos pages et vos bases de données. Ses modifications apparaissent dans Orchestra en une ou deux secondes.",
                    "Plugged in this way, an app can find, read, write, edit and organise your pages and databases. Its changes show up in Orchestra within a second or two."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
    }

    /// Who fills projects in, who suggests their steps and who talks with the person about a
    /// project, each on its own: automatic, an AI of this computer on the person's subscription
    /// (Claude Code, Codex, Mistral Vibe, GitHub Copilot CLI), or the model set below.
    fn task_ai_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::model::{AiTask, TaskAi};
        section(
            ui,
            crate::tr!("Qui fait quoi", "Who does what"),
            t,
            l,
        );
        let options = TaskAi::all();
        let labels: Vec<&str> = options
            .iter()
            .map(|o| match o {
                TaskAi::Auto => crate::tr!("Automatique", "Automatic"),
                TaskAi::Agent(tool) => tool.label(),
                TaskAi::Model => crate::tr!("Le modèle ci-dessous", "The model below"),
            })
            .collect();
        for task in AiTask::ALL {
            let (title, help) = match task {
                AiTask::Fill => (
                    crate::tr!("Remplir avec l'IA", "Fill in with the AI"),
                    crate::tr!(
                        "Écrit l'état des lieux, le statut et le regard extérieur, aussi à l'ajout d'un projet.",
                        "Writes the state of play, the status and the outside view, also when a project is added."
                    ),
                ),
                AiTask::Steps => (
                    crate::tr!("Suggérer des tâches", "Suggest tasks"),
                    crate::tr!(
                        "Propose des étapes depuis le dossier du projet, ou depuis un texte collé.",
                        "Proposes steps from the project's folder, or from a pasted text."
                    ),
                ),
                AiTask::Chat => (
                    crate::tr!("Discussion", "Chat"),
                    crate::tr!(
                        "Répond à vos questions sur un projet sans code, sans rien modifier. La discussion d'un projet choisit son IA dans son menu « IA ».",
                        "Answers your questions about a project without code, changing nothing. A project's chat chooses its AI in its « AI » menu."
                    ),
                ),
            };
            let current = options
                .iter()
                .position(|o| *o == self.ws.settings.task_ai(task))
                .unwrap_or(0);
            let mut picked = None;
            row(ui, title, help, t, |ui| {
                let id = match task {
                    AiTask::Fill => "task-ai-fill",
                    AiTask::Steps => "task-ai-steps",
                    AiTask::Chat => "task-ai-chat",
                };
                picked = dropdown(ui, id, &labels, current, t, l)
            });
            if let Some(i) = picked
                && i != current
            {
                self.ws.settings.set_task_ai(task, options[i]);
                self.dirty_since.get_or_insert_with(Instant::now);
            }
        }
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Les IA de cet ordinateur passent par votre abonnement et lisent le dossier du projet sans rien modifier.",
                    "This computer's AIs go through your subscription and read the project's folder without changing anything."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        more(
            ui,
            "assistants",
            crate::tr!(
                "Claude Code, Codex, Mistral Vibe et GitHub Copilot passent par leur programme, sur votre abonnement : pas de clé API. Mistral Vibe et Copilot restent en lecture seule stricte. Automatique : le modèle ci-dessous s'il y en a un, sinon une IA de cet ordinateur, celle qui a travaillé sur le projet d'abord. Une IA choisie mais absente : une autre répond.\n\nCes choix ne règlent pas les sessions autonomes : l'IA qui travaille seule se choisit sur chaque projet (« Réglages de lancement… » dans son menu « … ») et sur chaque étape (« Confiée à »).",
                "Claude Code, Codex, Mistral Vibe and GitHub Copilot go through their own program, on your subscription: no API key. Mistral Vibe and Copilot stay strictly read-only. Automatic: the model below if there is one, else an AI of this computer, the one that worked on the project first. An AI chosen but absent: another one answers.\n\nThese choices don't set the autonomous sessions: the AI that works alone is chosen on each project (« Launch settings… » in its « … » menu) and on each step (« Entrusted to »)."
            ),
            t,
        );
    }

    /// The model behind an OpenAI-compatible address (Ollama, Mistral's API…) that the tasks
    /// set to it (or to automatic) use, with its name, address and key.
    fn text_model_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::sync::openai::{OpenAi, Service};
        self.task_ai_settings(ui, t, l);
        section(
            ui,
            crate::tr!(
                "Modèle par API (facultatif)",
                "Model through an API (optional)"
            ),
            t,
            l,
        );
        let before = self.ws.settings.text_model.clone();
        let mut choice = before.clone();
        let service = Service::from_id(&choice.service);
        let mut choices = vec![crate::tr!("Aucun", "None")];
        choices.extend(Service::ALL.map(|s| match s {
            Service::Ollama => crate::tr!("Ollama (modèle local)", "Ollama (local model)"),
            Service::Mistral => crate::tr!("Mistral (clé API)", "Mistral (API key)"),
            Service::Other => crate::tr!("Autre serveur compatible OpenAI", "Other OpenAI-compatible server"),
        }));
        let current = service
            .and_then(|s| Service::ALL.iter().position(|x| *x == s))
            .map_or(0, |i| i + 1);
        row(
            ui,
            crate::tr!("Service", "Service"),
            crate::tr!(
                "Pour les fonctions réglées sur « Le modèle ci-dessous » ou « Automatique ». Orchestra envoie à son serveur un résumé du projet.",
                "For the functions set to « The model below » or « Automatic ». Orchestra sends its server a summary of the project."
            ),
            t,
            |ui| {
                if let Some(i) = dropdown(ui, "text-model", &choices, current, t, l)
                    && i != current
                {
                    // The model and address typed were the other service's.
                    choice = crate::model::TextModel {
                        service: i
                            .checked_sub(1)
                            .map(|i| Service::ALL[i].id().to_string())
                            .unwrap_or_default(),
                        ..Default::default()
                    };
                }
            },
        );
        more(
            ui,
            "text-model",
            crate::tr!(
                "Un tel modèle ne lit pas le dossier : Orchestra envoie à son serveur le titre et les étapes du projet, les noms des fichiers, l'état de git, le début du README et de quelques fichiers (jamais les fichiers cachés), ou le texte et les images que vous donnez. Pour la discussion, il reçoit aussi vos messages, l'état des lieux et le texte de la page du projet.",
                "Such a model doesn't read the folder: Orchestra sends its server the project's title and steps, the file names, the git state, the beginning of the README and of a few files (never hidden ones), or the text and images you give. For the chat, it also gets your messages, the state of play and the text of the project's page."
            ),
            t,
        );
        if let Some(service) = service.filter(|_| choice.service == before.service) {
            row(
                ui,
                crate::tr!("Modèle", "Model"),
                match service {
                    Service::Ollama => crate::tr!(
                        "Son nom, tel que « ollama list » l'affiche. Pour une image jointe, il doit savoir les lire. Sa fenêtre de contexte est souvent petite : Orchestra ne lui envoie qu'un court résumé du projet.",
                        "Its name, as « ollama list » shows it. For a joined image, it has to be able to read them. Its context window is often small: Orchestra only sends it a short summary of the project."
                    ),
                    _ => crate::tr!(
                        "Son nom, tel que le serveur l'attend.",
                        "Its name, as the server expects it."
                    ),
                },
                t,
                |ui| {
                    let hint = match service {
                        Service::Ollama => "qwen3",
                        Service::Mistral => "mistral-small-latest",
                        Service::Other => "",
                    };
                    ui.add(field(&mut choice.model, hint, 240.0, t, l));
                },
            );
            if service != Service::Mistral {
                row(
                    ui,
                    crate::tr!("Adresse", "Address"),
                    match service {
                        Service::Ollama => crate::tr!(
                            "Vide : Ollama sur cet ordinateur.",
                            "Empty: Ollama on this computer."
                        ),
                        _ => crate::tr!(
                            "L'adresse qui précède « /chat/completions ».",
                            "The address that comes before « /chat/completions »."
                        ),
                    },
                    t,
                    |ui| {
                        let hint = match service.default_url() {
                            "" => "http://localhost:1234/v1",
                            url => url,
                        };
                        ui.add(field(&mut choice.url, hint, 240.0, t, l));
                    },
                );
            }
            if let Some(var) = service.key_var() {
                self.model_key_row(ui, var, service, t, l);
            }
            // What would stop a request, said here rather than at the first one.
            if let Some(model) = OpenAi::chosen(&choice)
                && let Err(why) = model.check()
            {
                ui.label(RichText::new(why).size(13.0).color(super::style::ORANGE));
            }
        }
        if choice != before {
            self.ws.settings.text_model = choice;
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// Which AI does the small tasks: Orchestra's own choice, or one the person names.
    fn small_tasks_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(ui, crate::tr!("Petites tâches", "Small tasks"), t, l);
        let choices = small_tasks_choices();
        let labels: Vec<&str> = choices.iter().map(|(_, label)| *label).collect();
        // An id this version doesn't know reads as automatic, and stays until another choice.
        let current = choices
            .iter()
            .position(|(id, _)| *id == self.ws.settings.small_tasks_ai)
            .unwrap_or(0);
        let mut picked = None;
        row(
            ui,
            crate::tr!("IA pour les petites tâches", "AI for small tasks"),
            crate::tr!(
                "Pour décrire un enregistrement du code (commit), écrire les notes de version, comparer des skills et découper un texte en tâches, avant le modèle par API. Automatique : Orchestra choisit parmi les IA de cet ordinateur ; une IA choisie mais absente est remplacée.",
                "To describe a saving of the code (commit), write release notes, compare skills and split a text into tasks, before the API model. Automatic: Orchestra picks among this computer's AIs; a chosen AI that isn't there is replaced."
            ),
            t,
            |ui| picked = dropdown(ui, "small-tasks-ai", &labels, current, t, l),
        );
        if let Some(i) = picked {
            self.ws.settings.small_tasks_ai = choices[i].0.to_string();
            self.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    /// The API key of a model's service: typed once, then kept out of sight in the Keychain.
    fn model_key_row(
        &mut self,
        ui: &mut egui::Ui,
        var: &str,
        service: crate::sync::openai::Service,
        t: &Tone,
        l: &Look,
    ) {
        use crate::sync::openai::Service;
        let kept = !crate::secret::api_key(var).is_empty();
        let desc = match (service, kept) {
            (_, false) if service == Service::Mistral => crate::tr!(
                "Gardée dans le trousseau, jamais dans vos données.",
                "Kept in the Keychain, never in your data."
            ),
            (_, false) => crate::tr!(
                "Seulement si le serveur en demande une. Gardée dans le trousseau.",
                "Only if the server asks for one. Kept in the Keychain."
            ),
            (Service::Mistral, true) => crate::tr!(
                "Une clé est enregistrée. Elle n'est envoyée qu'à Mistral.",
                "A key is saved. It is only sent to Mistral."
            ),
            (_, true) => crate::tr!(
                "Une clé est enregistrée. Elle est envoyée à l'adresse ci-dessus.",
                "A key is saved. It is sent to the address above."
            ),
        };
        self.key_field(ui, var, kept, crate::tr!("Clé API", "API key"), desc, t, l);
    }

    /// The field that types the API key `var` into the Keychain, or removes the one kept there.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn key_field(
        &mut self,
        ui: &mut egui::Ui,
        var: &str,
        kept: bool,
        name: &str,
        desc: &str,
        t: &Tone,
        l: &Look,
    ) {
        let id = egui::Id::unique(("model-key", var));
        let mut typed: String = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        let mut done = None;
        row(ui, name, desc, t, |ui| {
            if kept {
                if button(ui, crate::tr!("Retirer la clé", "Remove the key"), t, l).clicked() {
                    done = Some(crate::secret::remove_api_key(var));
                }
            } else {
                // In a narrow window the row runs left to right: the field stays first.
                let save = |ui: &mut egui::Ui| {
                    button(ui, crate::tr!("Enregistrer", "Save"), t, l).clicked()
                };
                let input = |ui: &mut egui::Ui, typed: &mut String| {
                    ui.add(field(typed, "", 200.0, t, l).password(true));
                };
                let clicked = if ui.layout().main_dir() == egui::Direction::RightToLeft {
                    let clicked = save(ui);
                    input(ui, &mut typed);
                    clicked
                } else {
                    input(ui, &mut typed);
                    save(ui)
                };
                if clicked && !typed.trim().is_empty() {
                    done = Some(crate::secret::set_api_key(var, &typed));
                }
            }
        });
        match done {
            Some(Ok(())) => typed.clear(),
            Some(Err(e)) => self.fail(crate::trf!(
                "Clé API non enregistrée dans le trousseau : {e}",
                "The API key couldn't be changed in the Keychain: {e}"
            )),
            None => {}
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, typed));
    }

    /// One row per known AI: where it stands, and the button that plugs it in.
    fn ai_list(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::setup::Ai;
        section(ui, crate::tr!("Vos IA", "Your AIs"), t, l);
        let states = self.ais.states.lock_or_recover().clone();
        let busy = self.ais.busy.lock_or_recover().clone();
        let ctx = ui.ctx().clone();
        let mut toggle: Option<(Ai, bool)> = None;
        let mut term: Option<(String, String, Option<String>)> = None;
        let mut install: Option<Ai> = None;
        let installing = self.ais.installing.map(|(a, ..)| a);
        let signing_in = self.ais.signing_in.is_some();
        let mut sign_in = false;
        let checking = states.is_none();
        if checking {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "Recherche des IA installées…",
                        "Checking for installed AIs…"
                    ))
                    .size(super::style::SMALL)
                    .color(t.secondary),
                );
            });
        }
        for ai in Ai::ALL {
            if checking {
                continue;
            }
            let st = states
                .as_ref()
                .and_then(|s| s.iter().find(|x| x.ai == ai).cloned());
            let state = match &st {
                None => crate::tr!("vérification…", "checking…").to_string(),
                Some(x) if x.plugged => match &x.elsewhere {
                    Some(c) => crate::trf!(
                        "branchée sur un autre programme Orchestra que cette app ({c})",
                        "plugged into another Orchestra program than this app ({c})"
                    ),
                    None => crate::tr!("branchée", "plugged in").to_string(),
                },
                Some(x) if x.installed => {
                    crate::tr!("installée, pas branchée", "installed, not plugged in").to_string()
                }
                Some(_) if installing == Some(ai) => crate::tr!(
                    "installation en cours dans le terminal ; branchée dès qu'elle est là",
                    "installing in the terminal; plugged in as soon as it is there"
                )
                .to_string(),
                Some(_) => crate::tr!(
                    "pas installée sur cette machine",
                    "not installed on this computer"
                )
                .to_string(),
            };
            let mut desc = format!("{} · {state}", ai.what());
            if let Some(account) = st.as_ref().and_then(|x| x.account.as_ref()) {
                desc.push_str(" · ");
                if ai == Ai::ClaudeCode && signing_in {
                    desc.push_str(crate::tr!(
                        "connexion en cours : terminez-la dans votre navigateur",
                        "signing in: finish in your browser"
                    ));
                } else {
                    desc.push_str(&account.describe());
                }
            }
            // An older Claude Code can't tell its account, nor sign in to one by a command.
            let more_accounts = st
                .as_ref()
                .is_some_and(|x| x.installed && (ai != Ai::ClaudeCode || x.account.is_some()));
            row(ui, ai.label(), &desc, t, |ui| {
                if busy.as_deref() == Some(ai.key()) {
                    ui.add(egui::Spinner::new().size(16.0));
                    return;
                }
                let Some(x) = st else { return };
                if x.installed {
                    if x.plugged {
                        if x.elsewhere.is_some()
                            && button(ui, crate::tr!("Rebrancher ici", "Plug in here"), t, l)
                                .on_hover_text(crate::tr!(
                                    "Fait lancer à cette IA le serveur MCP de cette app",
                                    "Makes this AI start this app's MCP server"
                                ))
                                .clicked()
                        {
                            toggle = Some((ai, true));
                        }
                        if button(ui, crate::tr!("Débrancher", "Unplug"), t, l)
                            .on_hover_text(crate::tr!(
                                "Retire seulement l'entrée « orchestra » de sa configuration",
                                "Only removes the « orchestra » entry from its configuration"
                            ))
                            .clicked()
                        {
                            toggle = Some((ai, false));
                        }
                    } else if button(ui, crate::tr!("Brancher", "Plug in"), t, l).clicked() {
                        toggle = Some((ai, true));
                    }
                    if let Some((cmd, input)) = x.login() {
                        let label = if x.account.as_ref().is_some_and(|a| a.signed_in()) {
                            crate::tr!("Changer de compte", "Switch account")
                        } else {
                            crate::tr!("Se connecter", "Sign in")
                        };
                        let hover = if x.account.is_some() {
                            crate::trf!("Lance « {cmd} » dans le terminal intégré : la connexion à votre compte se fait dans votre navigateur. Orchestra ne voit ni mot de passe ni jeton.", "Runs « {cmd} » in the built-in terminal: you sign in to your account in your browser. Orchestra sees no password or token.")
                        } else {
                            crate::tr!("Ouvre l'IA dans le terminal intégré pour vous connecter à votre compte", "Opens the AI in the built-in terminal so you can sign in to your account").to_string()
                        };
                        if button(ui, label, t, l).on_hover_text(hover).clicked() {
                            sign_in = x.account.is_some();
                            term = Some((ai.label().to_string(), cmd.to_string(), (!input.is_empty()).then(|| input.to_string())));
                        }
                    }
                } else {
                    match &x.install {
                        Some(crate::setup::Install::Run(cmd, how)) => {
                            let label = if installing == Some(ai) {
                                crate::tr!("Relancer l'installation", "Run the install again")
                            } else {
                                crate::tr!("Installer", "Install")
                            };
                            if button(ui, label, t, l)
                                .on_hover_text({
                                    let mut hover = crate::trf!("Lance « {cmd} » dans le terminal intégré ({how}). Orchestra la branche dès qu'elle est installée.", "Runs « {cmd} » in the built-in terminal ({how}). Orchestra plugs it in as soon as it is installed.");
                                    if ai == Ai::ClaudeCode {
                                        hover.push(' ');
                                        hover.push_str(crate::tr!("La connexion à votre compte s'ouvre ensuite dans votre navigateur.", "Signing in to your account then opens in your browser."));
                                    }
                                    hover
                                })
                                .clicked()
                            {
                                term = Some((crate::trf!("Installation · {}", "Installing · {}", ai.label()), cmd.clone(), None));
                                install = Some(ai);
                            }
                        }
                        Some(crate::setup::Install::Download(url, why))
                            if button(ui, crate::tr!("Télécharger", "Download"), t, l)
                                .on_hover_text(format!("{why} · {url}"))
                                .clicked() =>
                        {
                            let _ = crate::opener::open_url(url);
                        }
                        _ => {}
                    }
                }
            });
            self.added_accounts(ui, ai, more_accounts, t, l);
        }
        let mut auto =!self.ws.settings.no_auto_mcp;
        row(
            ui,
            crate::tr!("Au démarrage", "At startup"),
            crate::tr!(
                "Brancher les IA installées depuis la dernière fois (sauf celles que vous avez débranchées).",
                "Plug in the AIs installed since last time (except those you unplugged)."
            ),
            t,
            |ui| {
                if switch(ui, &mut auto, l).changed() {
                    self.ws.settings.no_auto_mcp = !auto;
                }
            },
        );
        row(
            ui,
            crate::tr!("Chercher les IA installées", "Look for installed AIs"),
            crate::tr!(
                "Après avoir installé une IA ou changé sa configuration.",
                "After installing an AI or changing its configuration."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Chercher les IA", "Look for AIs"), t, l).clicked() {
                    *self.ais.states.lock_or_recover() = None;
                    self.refresh_ais(&ctx, false);
                }
            },
        );
        // Subscription or API key, for each AI that bills by key.
        section(ui, crate::tr!("Abonnement ou clé API", "Subscription or API key"), t, l);
        for agent in crate::auto::Agent::ALL {
            if !crate::sync::API_KEY_AGENTS.contains(&agent) {
                continue;
            }
            let key = agent.ai().key();
            let mut api = self.ws.settings.api_mode(key);
            row(
                ui,
                &crate::trf!("{} : clé API", "{}: API key", agent.label()),
                crate::tr!(
                    "Désactivé : l'IA utilise votre abonnement. Activé : elle utilise la clé API gardée dans le trousseau et la dépense est facturée en dollars.",
                    "Off: the AI uses your subscription. On: it uses the API key kept in the Keychain and the spend is billed in dollars."
                ),
                t,
                |ui| {
                    if switch(ui, &mut api, l).changed() {
                        self.ws.settings.set_api_mode(key, api);
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                },
            );
            // The key that mode uses: the variable `sync::api_env` hands to this AI.
            let var = match agent {
                crate::auto::Agent::ClaudeCode => "ANTHROPIC_API_KEY",
                _ => "OPENAI_API_KEY",
            };
            let kept = !crate::secret::api_key(var).is_empty();
            let desc = if kept {
                crate::tr!(
                    "Une clé est enregistrée. Elle n'est utilisée que si le mode clé API est activé.",
                    "A key is saved. It is only used when the API key mode is on."
                )
            } else {
                crate::tr!(
                    "Utilisée seulement si le mode clé API est activé. Gardée dans le trousseau.",
                    "Used only when the API key mode is on. Kept in the Keychain."
                )
            };
            self.key_field(ui, var, kept, crate::tr!("Clé API", "API key"), desc, t, l);
        }
        // The Claude subscription.
        section(
            ui,
            crate::tr!("Abonnement Claude", "Claude subscription"),
            t,
            l,
        );
        let mut on = self.ais.tracking;
        row(
            ui,
            crate::tr!("Afficher l'utilisation", "Show the use"),
            crate::tr!(
                "Session de 5 h et semaine, telles que Claude Code les reçoit. Orchestra devient la ligne d'état de Claude Code (la vôtre continue de s'afficher) ; aucun jeton n'est lu.",
                "5-hour session and week, as Claude Code receives them. Orchestra becomes Claude Code's status line (yours keeps showing); no token is read."
            ),
            t,
            |ui| {
                if switch(ui, &mut on, l).changed() {
                    self.set_tracking(on);
                }
            },
        );
        match &self.ais.usage {
            Some(u) => {
                ui.add_space(4.0);
                super::ai_ui::usage_strip(
                    ui,
                    crate::tr!("Abonnement Claude", "Claude subscription"),
                    u,
                    t,
                );
            }
            None if self.ais.tracking => {
                ui.label(RichText::new(crate::tr!("Les chiffres arrivent à la prochaine réponse de Claude Code (lancez-le depuis un projet).", "The figures arrive with Claude Code's next answer (start it from a project).")).size(13.0).color(t.tertiary));
            }
            None => {}
        }
        // The quota of the other plugged AIs: read when they tell it, else why not.
        let others = self.ais.others.clone();
        if !others.is_empty() {
            section(ui, crate::tr!("Quota des autres IA", "Quota of the other AIs"), t, l);
            for (agent, usage) in &others {
                let title = super::ai_ui::quota_title(*agent);
                match (usage, crate::usage::unreadable_reason(*agent)) {
                    (Some(u), _) => {
                        super::ai_ui::usage_strip(ui, &title, u, t);
                        if *agent == crate::auto::Agent::Vibe
                            && let Some(v) = &self.ais.vibe
                        {
                            super::ai_ui::vibe_details(ui, v, t);
                        }
                    }
                    (None, None)
                        if *agent == crate::auto::Agent::Vibe && self.ais.vibe.is_some() =>
                    {
                        ui.label(RichText::new(&title).size(13.0).color(t.tertiary));
                        if let Some(v) = &self.ais.vibe {
                            super::ai_ui::vibe_details(ui, v, t);
                            super::ai_ui::vibe_budget_note(ui, v, t);
                        }
                    }
                    (None, why) => {
                        let why = why.map(str::to_string).or_else(|| {
                            (*agent == crate::auto::Agent::Copilot)
                                .then(crate::usage::copilot_quota_problem)
                                .flatten()
                        });
                        let why = why.unwrap_or_else(|| {
                            crate::trf!(
                                "Les chiffres arrivent à la prochaine réponse de {}.",
                                "The figures arrive with {}'s next answer.",
                                agent.label()
                            )
                        });
                        ui.label(
                            RichText::new(format!("{title} — {why}"))
                                .size(13.0)
                                .color(t.tertiary),
                        );
                    }
                }
                ui.add_space(4.0);
            }
        }
        // The RTK line of the sidebar's usage details sends here for how it is calculated.
        let rtk_shown = std::iter::once(crate::auto::Agent::ClaudeCode)
            .chain(others.iter().map(|(a, _)| *a))
            .any(|a| self.rtk_line_of(a).is_some());
        if rtk_shown {
            section(ui, crate::tr!("Économies RTK", "RTK savings"), t, l);
            super::ai_ui::rtk_explanation(ui, t);
        }
        if let Some((ai, on)) = toggle {
            self.set_ai(&ctx, ai, on);
        }
        if let Some(ai) = install {
            self.watch_install(ai);
        }
        if sign_in {
            self.watch_sign_in();
        }
        if let Some((title, cmd, input)) = term {
            super::term_ui::request_usual(&ctx, &title, cmd, input);
            self.settings_tab = None;
        }
    }

    fn tab_collab(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Collaboration", "Collaboration"),
            crate::tr!(
                "Votre propre branchement, sans serveur imposé",
                "Your own connection, no server imposed"
            ),
            t,
        );
        section(ui, crate::tr!("Vous", "You"), t, l);
        row(
            ui,
            crate::tr!("Votre nom", "Your name"),
            crate::tr!(
                "Vu par les autres à côté des pages que vous regardez.",
                "Seen by the others next to the pages you are looking at."
            ),
            t,
            |ui| {
                ui.add(field(
                    &mut self.ws.settings.collab.author,
                    crate::tr!("ex. Camille", "e.g. Camille"),
                    220.0,
                    t,
                    l,
                ));
            },
        );
        section(ui, crate::tr!("Partage", "Sharing"), t, l);
        let here = crate::space::current();
        let team_admin = here.server().is_some()
            && crate::team::Role::from_key(&here.role) == Some(crate::team::Role::Admin);
        let (mut invite, mut join) = (false, false);
        if here.server().is_none() || team_admin {
            let (desc, label) = if team_admin {
                (
                    crate::tr!(
                        "Dans cet espace d'équipe, une invitation se fait depuis la liste des membres : un lien qui ne sert qu'une fois.",
                        "In this team space, an invitation is made from the list of members: a link that works once."
                    ),
                    crate::tr!("Gérer les membres…", "Manage members…"),
                )
            } else {
                (
                    crate::tr!(
                        "Une invitation donne accès à un projet : ouvrez sa page, puis « Inviter » en haut à droite.",
                        "An invitation gives access to a project: open its page, then « Invite » at the top right."
                    ),
                    crate::tr!("Choisir un projet…", "Choose a project…"),
                )
            };
            row(ui, crate::tr!("Inviter quelqu'un", "Invite someone"), desc, t, |ui| {
                invite = button(ui, label, t, l).clicked();
            });
        }
        row(
            ui,
            crate::tr!("Rejoindre un espace", "Join a space"),
            crate::tr!(
                "Avec le lien d'invitation qu'on vous a envoyé.",
                "With the invitation link you were sent."
            ),
            t,
            |ui| {
                join = button(ui, crate::tr!("Rejoindre un espace…", "Join a space…"), t, l)
                    .clicked();
            },
        );
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(if here.server().is_some() && !team_admin {
                    crate::tr!(
                        "Dans cet espace d'équipe, seul un administrateur peut inviter. Chaque bloc garde sa modification la plus récente ; ce qui est supprimé le reste chez tous.",
                        "In this team space, only an administrator can invite. Each block keeps its latest change; what is deleted stays deleted for everyone."
                    )
                } else {
                    crate::tr!(
                        "Chaque bloc garde sa modification la plus récente ; ce qui est supprimé le reste chez tous.",
                        "Each block keeps its latest change; what is deleted stays deleted for everyone."
                    )
                })
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        if invite {
            self.settings_tab = None;
            if team_admin {
                self.admin_open = true;
                self.send_admin(crate::team::AdminOp::List);
            } else {
                self.view = View::Projects;
            }
        }
        if join {
            self.settings_tab = None;
            self.space_dialog = Some(super::spaces_ui::SpaceDialog::Join(String::new()));
        }
        if crate::space::current().server().is_none()
            && self.ws.settings.collab.connector == ConnectorKind::Live
        {
            self.live_settings(ui, t, l);
        }
        self.server_settings(ui, t, l);
    }

    /// The live sharing once set up: where it stands, stop or resume, the invitation link,
    /// and who is connected.
    fn live_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        ui.add_space(8.0);
        let running = self.live.is_some();
        let status = self.live.as_ref().map(|x| x.status());
        let line = self.live_line();
        let resumable = self.can_resume_live();
        let mut toggle = false;
        row(
            ui,
            if running {
                crate::tr!("En marche", "On")
            } else {
                crate::tr!("Arrêté", "Stopped")
            },
            &line,
            t,
            |ui| {
                let label = if running {
                    crate::tr!("Arrêter", "Stop")
                } else {
                    crate::tr!("Reprendre", "Resume")
                };
                if (running || resumable) && button(ui, label, t, l).clicked() {
                    toggle = true;
                }
            },
        );
        if toggle {
            if running {
                self.stop_live();
            } else {
                self.start_live();
            }
        }
        if let Some(s) = &status
            && s.hosting
        {
            let address = s.address.clone();
            row(
                ui,
                crate::tr!("Lien d'invitation", "Invitation link"),
                crate::tr!(
                    "Il donne accès à tous vos projets partagés, tant que cet ordinateur héberge.",
                    "It gives access to all your shared projects, while this computer hosts."
                ),
                t,
                |ui| {
                    if button(ui, crate::tr!("Copier", "Copy"), t, l).clicked() {
                        self.copy_live_invitation(&address);
                    }
                },
            );
        }
        if self.ws.settings.collab.live_host {
            let mut port = super::invite_ui::host_port(&self.ws.settings.collab).to_string();
            row(
                ui,
                crate::tr!("Port", "Port"),
                crate::tr!(
                    "7878 par défaut. À ouvrir dans le pare-feu si on vous le demande. Tant que vous hébergez, le réseau local voit votre nom et ce port.",
                    "7878 by default. Allow it in the firewall if asked. While you host, the local network sees your name and this port."
                ),
                t,
                |ui| {
                    if ui
                        .add_enabled(!running, field(&mut port, "7878", 90.0, t, l))
                        .changed()
                    {
                        self.ws.settings.collab.live_port = port.trim().parse().unwrap_or(0);
                    }
                },
            );
            let mut renew = false;
            row(
                ui,
                crate::tr!("Annuler les anciens liens", "Cancel the old links"),
                crate::tr!(
                    "Change le code : les liens déjà envoyés ne marchent plus. À faire le partage arrêté.",
                    "Changes the code: the links already sent stop working. To do while sharing is stopped."
                ),
                t,
                |ui| {
                    ui.add_enabled_ui(!running, |ui| {
                        renew = button(ui, crate::tr!("Nouveau code", "New code"), t, l).clicked();
                    });
                },
            );
            if renew {
                self.ws.settings.collab.live_code = super::invite_ui::new_code();
                self.dirty_since.get_or_insert_with(Instant::now);
                self.ack(crate::tr!(
                    "Nouveau code : les anciens liens ne marchent plus.",
                    "New code: the old links no longer work."
                ));
            }
        }
        if !self.peers.is_empty() {
            section(ui, crate::tr!("Connectés", "Connected"), t, l);
            let titles: Vec<(String, String)> = self
                .peers
                .iter()
                .map(|(n, p)| {
                    (
                        n.clone(),
                        p.page
                            .as_ref()
                            .and_then(|id| self.ws.page(id))
                            .map(|pg| crate::trf!("sur « {} »", "on « {} »", pg.display_title()))
                            .unwrap_or_default(),
                    )
                })
                .collect();
            for (name, where_) in titles {
                row(ui, &name, &where_, t, |_| {});
            }
        }
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "La connexion est chiffrée avec le code que contient le lien : n'envoyez le lien qu'aux personnes invitées.",
                    "The connection is encrypted with the code the link holds: send the link only to the people you invite."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        more(
            ui,
            "live-sharing",
            crate::tr!(
                "Sans le code du lien, rien n'est lisible. Dans « Inviter », choisissez « Sur le même réseau » (maison, bureau : cela marche tel quel) ou « À distance » (il faut alors une adresse qui mène à cet ordinateur : réseau privé comme Tailscale, ZeroTier ou WireGuard, port redirigé ou tunnel TCP). Vous pouvez aussi lancer « orchestra serveur » sur une machine à vous.",
                "Without the link's code, nothing can be read. In “Invite”, choose “On the same network” (home, office: it works as is) or “Away” (then you need an address that leads to this computer: a private network such as Tailscale, ZeroTier or WireGuard, a forwarded port or a TCP tunnel). You can also run « orchestra serveur » on a machine of yours."
            ),
            t,
        );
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

#[cfg(test)]
mod third_party_tests {
    /// The licences shown in Settings › General are those shipped: RTK's Apache-2.0 text, and
    /// an attribution naming the very version packaging/build-rtk.sh builds, without its engine.
    #[test]
    fn the_shipped_rtk_is_attributed() {
        let [notes, licence] = super::THIRD_PARTY_TEXTS else { panic!() };
        assert!(licence.trim_start().starts_with("Apache License"));
        assert!(licence.contains("Version 2.0, January 2004"));
        let script = include_str!("../../packaging/build-rtk.sh");
        let rev = script
            .lines()
            .find_map(|l| l.strip_prefix("RTK_REV=\""))
            .and_then(|r| r.strip_suffix('"'))
            .unwrap();
        assert!(notes.contains(rev), "attribution for another RTK version than {rev}");
        assert!(script.contains("--no-default-features"));
        for w in ["Apache License 2.0", "RTK AI Labs", "rtk-LICENSE.txt", "BUSL-1.1"] {
            assert!(notes.contains(w), "{w}");
        }
    }
}
