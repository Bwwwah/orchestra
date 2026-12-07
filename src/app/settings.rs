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
    General,
    Sidebar,
    ImportExport,
    Ai,
    Collab,
}

impl SettingsTab {
    fn label(self) -> &'static str {
        match self {
            SettingsTab::Preferences => crate::tr!("Préférences", "Preferences"),
            SettingsTab::Shortcuts => crate::tr!("Raccourcis clavier", "Keyboard shortcuts"),
            SettingsTab::General => crate::tr!("Général", "General"),
            SettingsTab::Sidebar => crate::tr!("Barre latérale", "Sidebar"),
            SettingsTab::ImportExport => crate::tr!("Importer et exporter", "Import and export"),
            SettingsTab::Ai => crate::tr!("IA (MCP)", "AI (MCP)"),
            SettingsTab::Collab => crate::tr!("Collaboration", "Collaboration"),
        }
    }
    fn icon(self) -> Icon {
        match self {
            SettingsTab::Preferences => Icon::Sliders,
            SettingsTab::Shortcuts => Icon::Help,
            SettingsTab::General => Icon::Gear,
            SettingsTab::Sidebar => Icon::Sidebar,
            SettingsTab::ImportExport => Icon::Download,
            SettingsTab::Ai => Icon::Sparkle,
            SettingsTab::Collab => Icon::People,
        }
    }
}

fn groups() -> [(&'static str, &'static [SettingsTab]); 3] {
    [
        (
            crate::tr!("Application", "Application"),
            &[SettingsTab::Preferences, SettingsTab::Shortcuts],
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
            &[SettingsTab::Ai, SettingsTab::Collab],
        ),
    ]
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
fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str, t: &Tone) {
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
    ui.label(
        RichText::new(title)
            .font(semibold(super::style::HEADING))
            .color(t.text),
    );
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
    if w >= 460.0 {
        ui.allocate_ui_with_layout(
            egui::vec2(w, 0.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                control(ui);
                ui.add_space(16.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    text,
                );
            },
        );
    } else {
        ui.allocate_ui_with_layout(
            egui::vec2(w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            text,
        );
        ui.horizontal(control);
        ui.add_space(8.0);
    }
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
fn danger_button(ui: &mut egui::Ui, text: &str, t: &Tone) -> egui::Response {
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

fn cancel_button(ui: &mut egui::Ui, t: &Tone, l: &Look) -> bool {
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

/// A key combination drawn as small key caps.
fn keys(ui: &mut egui::Ui, combo: &str, t: &Tone, l: &Look) {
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

/// Settings › AI › Skills: how often the skill folders are read again while shown.
const SKILLS_REFRESH_SECS: u64 = 10;
/// Settings › AI › Skills: the skills shown per scope before « Show all ».
const SKILLS_SHOWN: usize = 8;

/// The skills grouped by scope, as (key, title, skills): those of all projects first, then
/// each project's, in the order `skills::scan` gives them.
fn skill_groups(
    skills: &[crate::skills::Skill],
) -> Vec<(String, String, Vec<&crate::skills::Skill>)> {
    use crate::skills::Scope;
    let mut groups: Vec<(String, String, Vec<&crate::skills::Skill>)> = Vec::new();
    for s in skills {
        let (key, title) = match &s.scope {
            Scope::Global => (
                String::new(),
                crate::tr!("Tous les projets", "All projects").to_string(),
            ),
            Scope::Project { id, title } => (
                id.clone(),
                format!("{} « {title} »", crate::tr!("Projet", "Project")),
            ),
        };
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.2.push(s),
            None => groups.push((key, title, vec![s])),
        }
    }
    groups
}

/// The AIs that read a skill, and who put it there when it's not the person.
fn skill_where(s: &crate::skills::Skill) -> String {
    use crate::skills::Origin;
    let mut out = s
        .agents
        .iter()
        .map(|a| a.label())
        .collect::<Vec<_>>()
        .join(" · ");
    match s.origin {
        Origin::Installed => {}
        Origin::BuiltIn => out.push_str(crate::tr!(" · fourni avec l'IA", " · shipped with the AI")),
        Origin::Synced => out.push_str(crate::tr!(
            " · depuis votre compte Claude",
            " · from your Claude account"
        )),
    }
    out
}

/// « utilisé 3 fois en 60 jours »: a skill's uses in the sessions read (`sessions::skill_uses`).
fn skill_uses_line(n: u32) -> String {
    let days = crate::sessions::MAX_AGE_DAYS;
    match n {
        0 => crate::trf!("pas utilisé en {days} jours", "not used in {days} days"),
        1 => crate::trf!("utilisé 1 fois en {days} jours", "used once in {days} days"),
        _ => crate::trf!("utilisé {n} fois en {days} jours", "used {n} times in {days} days"),
    }
}

/// A skill's uses, under where it stands; `project`: only its project's sessions counted.
fn skill_uses_label(ui: &mut egui::Ui, n: u32, project: bool, t: &Tone) {
    let days = crate::sessions::MAX_AGE_DAYS;
    let whose = if project {
        crate::tr!("les sessions de ce projet", "this project's sessions")
    } else {
        crate::tr!("toutes les sessions", "all the sessions")
    };
    ui.label(
        RichText::new(skill_uses_line(n))
            .size(super::style::SMALL)
            .color(t.tertiary),
    )
    .on_hover_text(crate::trf!(
        "Compté par son nom dans {whose} de Claude Code et de Codex sur cet ordinateur, des {days} derniers jours : chaque fois que l'IA l'a chargé ou que vous l'avez demandé (/nom) dans Claude Code, chaque fois que Codex a ouvert son SKILL.md. Les sessions de Copilot et de Gemini ne sont pas comptées.",
        "Counted by its name in {whose} of Claude Code and Codex on this computer, over the last {days} days: each time the AI loaded it or you asked for it (/name) in Claude Code, each time Codex opened its SKILL.md. Copilot and Gemini sessions are not counted."
    ));
}

/// Settings › AI › Skills: the GitHub address typed, the fetch (or the copy of a folder)
/// running off the UI thread and what the last one gave.
#[derive(Default)]
pub(super) struct SkillAdd {
    url: String,
    busy: bool,
    /// Where the running or last addition comes from: its spinner and its result are shown
    /// there.
    from: AddFrom,
    done: std::sync::Arc<
        std::sync::Mutex<Option<Result<crate::skills::github::Pending, String>>>,
    >,
    /// The skills fetched or copied, shown with their files and what they can run until the
    /// person installs them or not. Dropping it removes the staged copies.
    pending: Option<crate::skills::github::Pending>,
    /// The skills of `pending` whose files are listed, by index.
    files_open: std::collections::HashSet<usize>,
    /// All the skills of `pending` are shown, not only the first ones.
    pending_all: bool,
    /// The last result, as (it worked, sentence).
    note: Option<(bool, String)>,
    /// The skills in Orchestra's folder, read with the AIs' ones.
    added: Vec<crate::skills::github::Added>,
    /// Where each of `added` stands in the AIs' folders for all projects (`link::spots`), by
    /// its folder.
    spots: std::collections::HashMap<std::path::PathBuf, Spots>,
    /// The projects with a folder, where a skill can be switched on for that project only.
    projects: Vec<crate::skills::ProjectFolder>,
    /// Where each of `added` stands in each project's folders (`link::project_roots`), by its
    /// folder, then by project id in `projects` order.
    project_spots: std::collections::HashMap<std::path::PathBuf, Vec<(String, Spots)>>,
    /// The skill of `added`, by folder, whose scan found a danger and that the person asked to
    /// switch on, with where (None: all projects, or a project's id): confirmed or not under its
    /// row.
    confirm: Option<(std::path::PathBuf, Option<String>)>,
    /// Under a skill of `added`, by folder: what switching it on or off gave, as (it worked,
    /// sentence).
    switch_note: Option<(std::path::PathBuf, bool, String)>,
    /// The skill of `added`, by folder, the person asked to remove from Orchestra: confirmed or
    /// not under its row.
    remove: Option<std::path::PathBuf>,
    /// What the last removal gave, as (it worked, sentence), above the list.
    removed_note: Option<(bool, String)>,
    /// The words searched in the skills.sh catalog.
    query: String,
    searching: bool,
    searched: SearchSlot,
    /// The last search, as (its words, the skills found or why not).
    found: Option<(String, Result<Vec<crate::skills::catalog::Found>, String>)>,
    /// All the skills found are shown, not only the first ones.
    found_all: bool,
    /// Where each of `added` stands against its origin (`update::check`), by folder.
    updates: std::collections::HashMap<
        std::path::PathBuf,
        Result<crate::skills::update::Status, String>,
    >,
    /// The check for new versions running off the UI thread, and when the last one started.
    checking: bool,
    checked: UpdateSlot,
    checked_at: Option<Instant>,
    /// The page scrolls down to the packs of skills once (asked from a project template).
    reveal_packs: bool,
    /// The skill of `added`, by folder, the person asked to make usable in autonomous
    /// sessions, with what it holds and can run: confirmed or not under its row.
    autonomous_ask: Option<(std::path::PathBuf, crate::skills::preview::Contents)>,
}

type UpdateSlot = std::sync::Arc<
    std::sync::Mutex<
        Option<
            Vec<(
                std::path::PathBuf,
                Result<crate::skills::update::Status, String>,
            )>,
        >,
    >,
>;

/// Settings › AI › Skills: how often the skills of Orchestra are checked for a new version at
/// their origin while shown.
const SKILL_UPDATE_SECS: u64 = 3600;

impl SkillAdd {
    /// An addition starts from `from`: the skills shown and not installed are let go.
    fn start(&mut self, from: AddFrom) {
        self.busy = true;
        self.from = from;
        self.note = None;
        self.pending = None;
    }

    /// Reads again where the skills of Orchestra stand in the AIs' folders, for all projects and
    /// in each project's, once the links whose skill left `store` are removed.
    fn refresh_spots(&mut self, store: &std::path::Path) {
        use crate::skills::link;
        link::prune(store, &link::user_roots());
        for p in &self.projects {
            link::prune(store, &link::project_roots(&p.folder));
        }
        let dirs: Vec<std::path::PathBuf> = self.added.iter().map(|a| a.dir.clone()).collect();
        self.spots.clear();
        self.project_spots.clear();
        for dir in dirs {
            self.respot(&dir);
        }
    }

    /// Reads again where the skill of Orchestra in `dir` stands, for all projects and in each
    /// project's folders.
    fn respot(&mut self, dir: &std::path::Path) {
        use crate::skills::link;
        self.spots
            .insert(dir.to_path_buf(), link::spots(dir, &link::user_roots()));
        let per_project = self
            .projects
            .iter()
            .map(|p| {
                (
                    p.id.clone(),
                    link::spots(dir, &link::project_roots(&p.folder)),
                )
            })
            .collect();
        self.project_spots.insert(dir.to_path_buf(), per_project);
    }

    /// The title of the project `id` among those with a folder.
    fn project_title(&self, id: &str) -> String {
        self.projects
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.title.clone())
            .unwrap_or_default()
    }
}

/// Where a skill of Orchestra stands in each of a set of the AIs' folders.
type Spots = Vec<(crate::skills::link::Root, crate::skills::link::Spot)>;

/// Whether one of `spots` holds Orchestra's link.
fn any_on(spots: &[(crate::skills::link::Root, crate::skills::link::Spot)]) -> bool {
    spots
        .iter()
        .any(|(_, s)| *s == crate::skills::link::Spot::On)
}

/// A size in bytes, as people read it.
fn size_label(bytes: u64) -> String {
    let (ko, mo) = (crate::tr!("Ko", "KB"), crate::tr!("Mo", "MB"));
    if bytes < 1024 {
        crate::trf!("{bytes} octets", "{bytes} bytes")
    } else if bytes < 1024 * 1024 {
        format!("{} {ko}", bytes.div_ceil(1024))
    } else {
        format!("{:.1} {mo}", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// A list on one line, cut after `max` items with « et n autres ».
fn joined(items: &[String], max: usize) -> String {
    let mut out = items
        .iter()
        .take(max)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > max {
        out.push_str(&crate::trf!(
            " et {} autres",
            " and {} more",
            items.len() - max
        ));
    }
    out
}

/// Where a skill about to be added comes from: repository, commit and folder, or the folder
/// of this computer.
fn staged_origin(f: &crate::skills::github::Fetched) -> String {
    if f.is_local() {
        return super::projects::tilde(&f.folder);
    }
    let mut out = format!("{} @ {}", f.repo, f.short_commit());
    if !f.path.is_empty() {
        out.push_str(" · ");
        out.push_str(&f.path);
    }
    out
}

/// Under a skill about to be added, the copies of it already in Orchestra that it replaces
/// (Orchestra keeps one copy of each skill), with where they come from; None: a new skill.
fn replaces_line(
    new: &crate::skills::github::Fetched,
    copies: &[(String, crate::skills::github::Fetched)],
) -> Option<String> {
    if copies.is_empty() {
        return None;
    }
    let parts: Vec<String> = copies
        .iter()
        .map(|(_, old)| {
            let from = staged_origin(old);
            if old.name.eq_ignore_ascii_case(&new.name) {
                crate::trf!(
                    "remplace sa copie déjà dans Orchestra ({from})",
                    "replaces its copy already in Orchestra ({from})"
                )
            } else {
                crate::trf!(
                    "remplace « {} », sa copie déjà dans Orchestra sous un autre nom ({from})",
                    "replaces « {} », its copy already in Orchestra under another name ({from})",
                    old.name
                )
            }
        })
        .collect();
    let line = parts.join(" ; ");
    let mut c = line.chars();
    let first = c.next()?.to_uppercase().collect::<String>();
    Some(format!("{first}{}.", c.as_str()))
}

/// Under a skill of Orchestra, where it stands against its origin: (a new version is there,
/// the line, its hover); None: nothing to say (up to date, fixed at a commit).
fn update_label(
    r: &Result<crate::skills::update::Status, String>,
    f: &crate::skills::github::Fetched,
) -> Option<(bool, String, String)> {
    use crate::skills::update::Status;
    let review = crate::tr!(
        "« Mettre à jour… » la récupère et la scanne, puis montre ce qui change avant de remplacer la copie d'Orchestra.",
        "« Update… » fetches and scans it, then shows what changes before replacing Orchestra's copy."
    );
    match r {
        Ok(Status::UpToDate | Status::Pinned) => None,
        Ok(Status::Commit(c)) => Some((
            true,
            crate::trf!(
                "nouvelle version : {} → {}",
                "new version: {} → {}",
                f.short_commit(),
                &c[..c.len().min(7)]
            ),
            crate::trf!(
                "{} a un commit plus récent que celui de la copie d'Orchestra. {review}",
                "{} has a newer commit than Orchestra's copy. {review}",
                f.repo
            ),
        )),
        Ok(Status::Folder(n)) => Some((
            true,
            crate::trf!(
                "nouvelle version : {n} fichier(s) modifié(s) dans son dossier",
                "new version: {n} file(s) changed in its folder"
            ),
            crate::trf!(
                "Le dossier {} a changé depuis sa copie dans Orchestra. {review}",
                "The folder {} changed since its copy in Orchestra. {review}",
                super::projects::tilde(&f.folder)
            ),
        )),
        Err(e) => Some((
            false,
            crate::tr!(
                "nouvelle version : vérification impossible",
                "new version: couldn't check"
            )
            .to_string(),
            e.clone(),
        )),
    }
}

/// What changes in a skill's files, one line each, cut after `max` with « et n autres ».
fn change_lines(changes: &[crate::skills::update::Change], max: usize) -> Vec<String> {
    use crate::skills::update::ChangeKind;
    let mut out: Vec<String> = changes
        .iter()
        .take(max)
        .map(|c| match c.kind {
            ChangeKind::Added => crate::trf!(
                "+ {} (ajouté, {})",
                "+ {} (added, {})",
                c.path,
                size_label(c.after)
            ),
            ChangeKind::Removed => {
                crate::trf!("− {} (retiré)", "− {} (removed)", c.path)
            }
            ChangeKind::Modified => crate::trf!(
                "~ {} (modifié, {} → {})",
                "~ {} (changed, {} → {})",
                c.path,
                size_label(c.before),
                size_label(c.after)
            ),
        })
        .collect();
    if changes.len() > max {
        out.push(crate::trf!(
            "… et {} autre(s)",
            "… and {} more",
            changes.len() - max
        ));
    }
    out
}

/// Under a skill about to replace its copy: what the new scan finds that it didn't find in the
/// copy, one line each (a danger, the line), then how many of the copy's findings are gone.
fn update_scan_lines(
    old: Option<&crate::skills::scan::Report>,
    new: &crate::skills::scan::Report,
    max: usize,
) -> Vec<(bool, String)> {
    use crate::skills::scan::Level;
    let (added, gone) = crate::skills::update::new_findings(old, new);
    let mut out = Vec::new();
    if added.is_empty() {
        out.push((
            false,
            crate::tr!(
                "Le scan ne trouve rien de nouveau par rapport à sa copie.",
                "The scan finds nothing new compared with its copy."
            )
            .to_string(),
        ));
    } else {
        out.push((
            added.iter().any(|f| f.level == Level::Danger),
            crate::trf!(
                "Nouveau depuis sa copie, d'après le scan ({}) :",
                "New since its copy, according to the scan ({}):",
                added.len()
            ),
        ));
        for f in added.iter().take(max) {
            let mut line = format!("• {} — {}", f.rule.label(), f.place());
            if !f.excerpt.is_empty() {
                line.push_str(" · ");
                line.push_str(&cut_chars(&f.excerpt, 90));
            }
            out.push((f.level == Level::Danger, line));
        }
        if added.len() > max {
            out.push((
                false,
                crate::trf!("… et {} autre(s)", "… and {} more", added.len() - max),
            ));
        }
    }
    if gone > 0 {
        out.push((
            false,
            crate::trf!(
                "{gone} point(s) relevé(s) dans sa copie ne le sont plus.",
                "{gone} point(s) found in its copy no longer are."
            ),
        ));
    }
    out
}

/// Where each skill of Orchestra (where it comes from, its folder) stands against its origin,
/// by folder; a repository is asked once for the skills taken from it at the same commit.
fn check_updates(
    list: Vec<(crate::skills::github::Fetched, std::path::PathBuf)>,
) -> Vec<(
    std::path::PathBuf,
    Result<crate::skills::update::Status, String>,
)> {
    use crate::skills::update;
    let mut seen: std::collections::HashMap<(String, String, String), _> =
        std::collections::HashMap::new();
    list.into_iter()
        .map(|(f, dir)| {
            let got = if f.is_local() {
                update::check(&f, &dir)
            } else {
                let key = (f.repo.to_lowercase(), f.reference.clone(), f.commit.clone());
                seen.entry(key)
                    .or_insert_with(|| update::check(&f, &dir))
                    .clone()
            };
            (dir, got)
        })
        .collect()
}

/// What a file of a skill is, when it runs: « script », « programme », « exécutable ».
fn file_tag(f: &crate::skills::preview::File) -> Option<&'static str> {
    use crate::skills::preview::Kind;
    match f.kind {
        Kind::Script => Some(crate::tr!("script", "script")),
        Kind::Program => Some(crate::tr!("programme", "program")),
        Kind::Other if f.executable => Some(crate::tr!("exécutable", "executable")),
        Kind::Other => None,
    }
}

/// What a skill can run, one sentence per kind, before it is added: (its title, what).
/// Empty: nothing runs (instructions only).
fn skill_runs(c: &crate::skills::preview::Contents) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let files: Vec<String> = c.runnable().map(|f| f.path.clone()).collect();
    if !files.is_empty() {
        out.push((
            crate::tr!("Scripts et programmes", "Scripts and programs"),
            joined(&files, 8),
        ));
    }
    if !c.load_commands.is_empty() {
        out.push((
            crate::tr!(
                "Commandes lancées dès que le skill est chargé",
                "Commands run as soon as the skill is loaded"
            ),
            joined(&c.load_commands, 6),
        ));
    }
    if !c.allowed_tools.is_empty() {
        out.push((
            // In Orchestra's own sessions only once validated for them (`skills::autonomous`).
            crate::tr!(
                "Outils que l'IA utilise sans demander dans vos sessions (dans les sessions autonomes d'Orchestra, seulement si vous validez le skill pour elles)",
                "Tools the AI uses without asking in your sessions (in Orchestra's autonomous sessions, only if you validate the skill for them)"
            ),
            joined(&c.allowed_tools, 10),
        ));
    }
    if !c.commands.is_empty() {
        out.push((
            crate::tr!(
                "Commandes que ses instructions font lancer",
                "Commands its instructions have run"
            ),
            joined(&c.commands, 10),
        ));
    }
    if c.hooks {
        out.push((
            crate::tr!("Hooks", "Hooks"),
            crate::tr!(
                "des commandes lancées à certains moments de la session de l'IA",
                "commands run at some moments of the AI's session"
            )
            .to_string(),
        ));
    }
    out
}

/// The color of a scan's verdict: green, orange, red.
fn scan_color(r: &crate::skills::scan::Report) -> Color32 {
    use crate::skills::scan::Verdict;
    match r.verdict() {
        Verdict::Clean => super::style::GREEN,
        Verdict::Review => super::style::ORANGE,
        Verdict::Danger => super::style::RED,
    }
}

/// What a scan found, one line each, the dangers first, cut after `max` with « et n autres »:
/// (a danger, the line).
fn scan_lines(r: &crate::skills::scan::Report, max: usize) -> Vec<(bool, String)> {
    use crate::skills::scan::Level;
    let mut out: Vec<(bool, String)> = r
        .findings
        .iter()
        .take(max)
        .map(|f| {
            let mut line = format!("• {} — {}", f.rule.label(), f.place());
            if !f.excerpt.is_empty() {
                line.push_str(" · ");
                line.push_str(&cut_chars(&f.excerpt, 90));
            }
            (f.level == Level::Danger, line)
        })
        .collect();
    let left = r.findings.len().saturating_sub(max) + r.more as usize;
    if left > 0 {
        out.push((
            false,
            crate::trf!("… et {left} autre(s)", "… and {left} more"),
        ));
    }
    out
}

/// At the right of a skill of Orchestra: for which AIs it is switched on, for all projects
/// (`spots`) and in each project (`projects`: its title and where the skill stands in its
/// folder), where it comes from, and under it what the scan found, its findings on hover.
fn added_skill_status(
    ui: &mut egui::Ui,
    a: &crate::skills::github::Added,
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
    projects: &[(String, String, &Spots)],
    update: Option<&Result<crate::skills::update::Status, String>>,
    uses: Option<u32>,
    t: &Tone,
) {
    ui.spacing_mut().item_spacing.y = 2.0;
    let links =|spots: &[(crate::skills::link::Root, crate::skills::link::Spot)]| {
        spots
            .iter()
            .filter(|(_, s)| *s == crate::skills::link::Spot::On)
            .map(|(r, _)| {
                r.dir
                    .join(a.dir.file_name().unwrap_or_default())
                    .display()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let taken_hover = crate::tr!(
        "Un skill de ce nom, qui ne vient pas d'Orchestra, est déjà dans le dossier de skills de cette IA. Orchestra n'y touche pas : cette IA garde le sien.",
        "A skill of that name, not from Orchestra, is already in this AI's skills folder. Orchestra leaves it alone: this AI keeps its own."
    );
    let small =
        |text: String, color: Color32| RichText::new(text).size(super::style::SMALL).color(color);
    let (on, line, taken) = switch_status(&a.fetched.name, None, spots);
    let on_somewhere = on || projects.iter().any(|(_, _, s)| any_on(s));
    if on || !on_somewhere {
        let r = ui.label(small(
            line,
            if on { super::style::GREEN } else { t.tertiary },
        ));
        if on {
            r.on_hover_text(crate::trf!(
                "Pour tous les projets. Les IA le lisent à leur prochaine session, par ces liens vers la copie d'Orchestra :\n{}",
                "For all projects. The AIs read it from their next session, through these links to Orchestra's copy:\n{}",
                links(spots)
            ));
        }
    }
    if let Some(taken) = taken {
        ui.label(small(taken, t.tertiary))
            .on_hover_text(taken_hover);
    }
    for (_, title, spots) in projects {
        let (on, line, taken) = switch_status(&a.fetched.name, Some(title), spots);
        if !on {
            continue;
        }
        ui.label(small(line, super::style::GREEN))
            .on_hover_text(crate::trf!(
                "Pour ce projet seulement. Les IA le lisent à leur prochaine session dans ce projet, par ces liens vers la copie d'Orchestra, que Git ignore :\n{}",
                "For this project only. The AIs read it from their next session in this project, through these links to Orchestra's copy, which Git ignores:\n{}",
                links(spots)
            ));
        if let Some(taken) = taken {
            ui.label(small(taken, t.tertiary))
                .on_hover_text(taken_hover);
        }
    }
    ui.label(
        RichText::new(skill_fetched_where(a))
            .size(super::style::SMALL)
            .color(t.tertiary),
    )
    .on_hover_text(format!("{}\n{}", a.fetched.url(), a.dir.display()));
    if let Some(n) = uses {
        skill_uses_label(ui, n, false, t);
    }
    if let Some((new, line, hover)) = update.and_then(|u| update_label(u, &a.fetched)) {
        ui.label(small(
            line,
            if new {
                super::style::ORANGE
            } else {
                t.tertiary
            },
        ))
        .on_hover_text(hover);
    }
    let Some(r) = &a.fetched.scan else {
        return;
    };
    let lines = scan_lines(r, 12)
        .into_iter()
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n");
    ui.label(
        RichText::new(crate::trf!("scan : {}", "scan: {}", r.summary()))
            .size(super::style::SMALL)
            .color(scan_color(r)),
    )
    .on_hover_text(if lines.is_empty() {
        crate::tr!(
            "Le scan de sécurité n'a rien trouvé de suspect dans ses fichiers.",
            "The security scan found nothing suspicious in its files."
        )
        .to_string()
    } else {
        lines
    });
}

type SearchSlot = std::sync::Arc<
    std::sync::Mutex<Option<(String, Result<Vec<crate::skills::catalog::Found>, String>)>>,
>;

/// Where a skill is being added from, in Settings › AI › Skills.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum AddFrom {
    /// An address typed in « Ajouter depuis GitHub ».
    #[default]
    Github,
    /// A folder of this computer.
    Folder,
    /// A result of the skills.sh catalog: owner/repo and the skill's name.
    Catalog(String, String),
    /// The new version of a skill of Orchestra, by its folder.
    Update(std::path::PathBuf),
    /// The skills of a pack (`skills::packs`), by its id.
    Pack(&'static str),
}

/// The sentence shown once skills are fetched from GitHub.
fn skills_added_note(added: &[crate::skills::github::Added]) -> String {
    let names = added
        .iter()
        .map(|a| format!("« {} »", a.fetched.name))
        .collect::<Vec<_>>()
        .join(", ");
    let Some(first) = added.first() else {
        return String::new();
    };
    if first.fetched.is_local() {
        // The folder chosen: the one all the copied skills are in.
        let mut common = std::path::PathBuf::from(&first.fetched.folder);
        for a in &added[1..] {
            while !std::path::Path::new(&a.fetched.folder).starts_with(&common) && common.pop() {}
        }
        let from = super::projects::tilde(&common.display().to_string());
        let copy = crate::tr!(
            "Orchestra en garde une copie : vos modifications de ce dossier n'y arrivent que si vous l'ajoutez de nouveau.",
            "Orchestra keeps a copy: your changes to this folder only reach it if you add it again."
        );
        return if added.len() == 1 {
            crate::trf!(
                "{names} ajouté depuis {from}. {copy} Il n'est encore lu par aucune IA.",
                "{names} added from {from}. {copy} No AI reads it yet."
            )
        } else {
            crate::trf!(
                "{n} skills ajoutés depuis {from} : {names}. {copy} Ils ne sont encore lus par aucune IA.",
                "{n} skills added from {from}: {names}. {copy} No AI reads them yet.",
                n = added.len()
            )
        };
    }
    let (repo, commit) = (&first.fetched.repo, first.fetched.short_commit());
    if added.len() == 1 {
        crate::trf!(
            "{names} ajouté depuis {repo}, au commit {commit}. Il n'est encore lu par aucune IA.",
            "{names} added from {repo}, at commit {commit}. No AI reads it yet."
        )
    } else {
        crate::trf!(
            "{n} skills ajoutés depuis {repo}, au commit {commit} : {names}. Ils ne sont encore lus par aucune IA.",
            "{n} skills added from {repo}, at commit {commit}: {names}. No AI reads them yet.",
            n = added.len()
        )
    }
}

/// The sentence shown once skills are added, `carried` saying for each whether it replaced a
/// switched-on copy and stays switched on (`link::carry_over`).
fn skills_added_carried_note(
    added: &[crate::skills::github::Added],
    carried: &[(bool, bool)],
) -> String {
    let mut note = skills_added_note(added);
    if carried.iter().any(|c| *c == (true, true)) {
        // Not « read by no AI yet » any more: each skill says where it stands below.
        let (one, many) = (
            crate::tr!(" Il n'est encore lu par aucune IA.", " No AI reads it yet."),
            crate::tr!(
                " Ils ne sont encore lus par aucune IA.",
                " No AI reads them yet."
            ),
        );
        note = note.replace(one, "").replace(many, "");
    }
    for (a, c) in added.iter().zip(carried) {
        let name = &a.fetched.name;
        match c {
            (true, true) => note.push_str(&crate::trf!(
                " « {name} » remplace une copie activée : il reste activé.",
                " « {name} » replaces a switched-on copy: it stays switched on."
            )),
            (true, false) => note.push_str(&crate::trf!(
                " « {name} » remplace une copie activée, mais l'activation n'a pas pu passer à la nouvelle copie (un danger trouvé par le scan, ou un autre skill de ce nom) : il est désactivé, activez-le de nouveau.",
                " « {name} » replaces a switched-on copy, but the switch couldn't go to the new one (a danger found by the scan, or another skill of that name): it is switched off, switch it on again."
            )),
            _ => {}
        }
    }
    note
}

/// The sentence shown once skills are updated to their new version: `before` the copies they
/// replaced, `carried` as in `skills_added_carried_note`.
fn skills_updated_note(
    added: &[crate::skills::github::Added],
    before: &[Option<crate::skills::github::Fetched>],
    carried: &[(bool, bool)],
) -> String {
    let mut parts = Vec::new();
    for (i, a) in added.iter().enumerate() {
        let f = &a.fetched;
        let name = &f.name;
        let old = before.get(i).and_then(|o| o.as_ref());
        parts.push(match old {
            Some(o) if !f.is_local() && o.commit != f.commit => crate::trf!(
                "« {name} » est mis à jour : commit {} → {}.",
                "« {name} » is updated: commit {} → {}.",
                o.short_commit(),
                f.short_commit()
            ),
            Some(o) if o.name != f.name => crate::trf!(
                "« {} » est mis à jour et s'appelle maintenant « {name} ».",
                "« {} » is updated and is now called « {name} ».",
                o.name
            ),
            _ => crate::trf!("« {name} » est mis à jour.", "« {name} » is updated."),
        });
        match carried.get(i) {
            Some((true, true)) => parts.push(
                crate::tr!(
                    "Il reste activé là où il l'était.",
                    "It stays switched on where it was."
                )
                .to_string(),
            ),
            Some((true, false)) => parts.push(
                crate::tr!(
                    "Il était activé, mais l'activation n'a pas pu passer à la nouvelle version (un danger trouvé par le scan, ou un autre skill de ce nom) : il est désactivé, activez-le de nouveau après l'avoir vérifié.",
                    "It was switched on, but the switch couldn't go to the new version (a danger found by the scan, or another skill of that name): it is switched off, switch it on again once checked."
                )
                .to_string(),
            ),
            _ => {}
        }
    }
    parts.join(" ")
}

/// Where a skill of Orchestra comes from, shown at its right.
fn skill_fetched_where(a: &crate::skills::github::Added) -> String {
    if a.fetched.is_local() {
        // A long path keeps its end, the skill's own folders.
        let path = super::projects::tilde(&a.fetched.folder);
        let n = path.chars().count();
        let path = if n > 48 {
            format!("…{}", path.chars().skip(n - 47).collect::<String>())
        } else {
            path
        };
        return crate::trf!("copie de {path}", "copy of {path}");
    }
    format!("{} @ {}", a.fetched.repo, a.fetched.short_commit())
}

/// Whether a skill of Orchestra is switched on, and for which AIs, from where it stands in
/// their folders, for all projects (`project` None) or in the project titled `project`:
/// (on for one AI at least, « tous les projets · Claude Code, Codex, Gemini »), then the AIs
/// that already have another skill of that name, left alone, when there are some.
fn switch_status(
    name: &str,
    project: Option<&str>,
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
) -> (bool, String, Option<String>) {
    use crate::skills::link::Spot;
    let (on, taken) = (agents_at(spots, Spot::On), agents_at(spots, Spot::Taken));
    let taken = (!taken.is_empty()).then(|| match project {
        None => crate::trf!(
            "{taken} : déjà un autre « {name} »",
            "{taken}: already another « {name} »"
        ),
        Some(title) => crate::trf!(
            "projet « {title} », {taken} : déjà un autre « {name} »",
            "project « {title} », {taken}: already another « {name} »"
        ),
    });
    if on.is_empty() {
        (
            false,
            crate::tr!("pas encore activé", "not switched on yet").to_string(),
            taken,
        )
    } else {
        let line = match project {
            None => crate::trf!("tous les projets · {on}", "all projects · {on}"),
            Some(title) => crate::trf!("projet « {title} » · {on}", "project « {title} » · {on}"),
        };
        (true, line, taken)
    }
}

/// Under a skill of Orchestra whose scan found a danger, once « Activer » is clicked: what the
/// scan found, then « Activer quand même » and « Annuler ». Gives (confirmed, cancelled).
fn danger_confirmation(
    ui: &mut egui::Ui,
    name: &str,
    r: &crate::skills::scan::Report,
    t: &Tone,
    l: &Look,
) -> (bool, bool) {
    let (mut yes, mut no) = (false, false);
    ui.add_space(4.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, super::style::RED))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(
                egui::Label::new(
                    RichText::new(crate::trf!(
                        "Le scan de sécurité a trouvé {} dans « {name} ». Une fois activé, Claude Code, Codex, Copilot et Gemini peuvent suivre ses instructions et lancer ce qu'il contient. Ne l'activez que si vous avez vérifié ces points :",
                        "The security scan found {} in « {name} ». Once switched on, Claude Code, Codex, Copilot and Gemini can follow its instructions and run what it holds. Only switch it on if you checked these points:",
                        r.summary()
                    ))
                    .size(super::style::SMALL)
                    .color(super::style::RED),
                )
                .wrap(),
            );
            for (danger, line) in scan_lines(r, 6) {
                ui.add(
                    egui::Label::new(
                        RichText::new(line)
                            .size(super::style::SMALL)
                            .color(if danger { super::style::RED } else { t.secondary }),
                    )
                    .wrap(),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                yes = button(
                    ui,
                    crate::tr!("Activer quand même", "Switch on anyway"),
                    t,
                    l,
                )
                .clicked();
                no = cancel_button(ui, t, l);
            });
        });
    (yes, no)
}

/// Under a skill of Orchestra: « Utilisable en session autonome », ticked once validated
/// (`skills::autonomous`) or while its confirmation is open (`asking`), and where it stands.
/// A skill whose scan found a danger can't be ticked. Gives the box's new state when clicked.
fn autonomous_toggle(
    ui: &mut egui::Ui,
    a: &crate::skills::github::Added,
    busy: bool,
    asking: bool,
    t: &Tone,
) -> Option<bool> {
    use crate::skills::autonomous;
    let validated = autonomous::validated_as_listed(&a.fetched);
    let danger = a
        .fetched
        .scan
        .as_ref()
        .is_some_and(|r| r.verdict() == crate::skills::scan::Verdict::Danger);
    let mut ticked = validated || asking;
    let mut out = None;
    ui.horizontal(|ui| {
        let label = RichText::new(crate::tr!(
            "Utilisable en session autonome",
            "Usable in autonomous sessions"
        ))
        .size(super::style::SMALL)
        .color(t.secondary);
        let r = ui.add_enabled(!busy && (!danger || validated), egui::Checkbox::new(&mut ticked, label));
        let r = if danger {
            r.on_disabled_hover_text(crate::tr!(
                "Le scan de sécurité a trouvé un danger dans ce skill : il ne peut pas servir dans les sessions autonomes, où personne ne surveille.",
                "The security scan found a danger in this skill: it can't be used in autonomous sessions, where nobody watches."
            ))
        } else {
            r.on_hover_text(crate::tr!(
                "Les sessions autonomes d'Orchestra ne chargent aucun skill, sauf ceux cochés ici, un par un. Avant de cocher, Orchestra montre ses outils et ce qu'il peut exécuter.",
                "Orchestra's autonomous sessions load no skill, except those ticked here, one by one. Before ticking, Orchestra shows its tools and what it can run."
            ))
        };
        if r.changed() {
            out = Some(ticked);
        }
        let small =
            |text: &str, color: Color32| RichText::new(text).size(super::style::SMALL).color(color);
        if validated {
            ui.label(small(
                crate::tr!("chargé avec use_skill", "loaded with use_skill"),
                super::style::GREEN,
            ));
        } else if autonomous::lapsed_as_listed(&a.fetched) {
            ui.label(small(
                crate::tr!(
                    "ses fichiers ont changé depuis la validation : à valider de nouveau",
                    "its files changed since it was validated: to validate again"
                ),
                super::style::ORANGE,
            ));
        }
    });
    out
}

/// Under a skill of Orchestra (`name`, holding `c`) the person ticked « Utilisable en session
/// autonome »: what the autonomous sessions will be able to do with it, its allowed tools
/// first, then « Rendre utilisable » and « Annuler ». Gives (confirmed, cancelled).
fn autonomous_confirmation(
    ui: &mut egui::Ui,
    name: &str,
    c: &crate::skills::preview::Contents,
    t: &Tone,
    l: &Look,
) -> (bool, bool) {
    let (mut yes, mut no) = (false, false);
    let text = |ui: &mut egui::Ui, s: String, color: Color32| {
        ui.add(egui::Label::new(RichText::new(s).size(super::style::SMALL).color(color)).wrap());
    };
    ui.add_space(4.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, super::style::ORANGE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            text(
                ui,
                crate::trf!(
                    "Rendre « {name} » utilisable dans les sessions autonomes ? Elles tournent sans personne pour surveiller : une fois validé, ce skill leur est proposé (outil use_skill d'Orchestra) et elles peuvent suivre ses instructions. Seule cette version est validée.",
                    "Make « {name} » usable in autonomous sessions? They run with nobody watching: once validated, this skill is offered to them (Orchestra's use_skill tool) and they can follow its instructions. Only this version is validated."
                ),
                t.text,
            );
            ui.add_space(4.0);
            if c.allowed_tools.is_empty() {
                text(
                    ui,
                    crate::tr!(
                        "Outils autorisés : aucun. Les sessions gardent leurs propres règles.",
                        "Allowed tools: none. The sessions keep their own rules."
                    )
                    .to_string(),
                    t.secondary,
                );
            } else {
                text(
                    ui,
                    crate::tr!(
                        "Outils qu'il autorise sans demander, ajoutés aux sessions prudentes de Claude Code (les commandes qu'Orchestra refuse, comme git push, restent refusées) :",
                        "Tools it allows without asking, added to Claude Code's prudent sessions (the commands Orchestra refuses, such as git push, stay refused):"
                    )
                    .to_string(),
                    t.secondary,
                );
                for tool in c.allowed_tools.iter().take(20) {
                    if crate::skills::autonomous::wide(tool) {
                        text(
                            ui,
                            crate::trf!("• {tool} — n'importe quelle commande", "• {tool} — any command"),
                            super::style::RED,
                        );
                    } else {
                        text(ui, format!("• {tool}"), t.text);
                    }
                }
                if c.allowed_tools.len() > 20 {
                    let n = c.allowed_tools.len() - 20;
                    text(ui, crate::trf!("… et {n} autre(s)", "… and {n} more"), t.secondary);
                }
            }
            let files: Vec<String> = c.runnable().map(|f| f.path.clone()).collect();
            let mut runs: Vec<(&str, String)> = Vec::new();
            if !files.is_empty() {
                runs.push((crate::tr!("Scripts et programmes", "Scripts and programs"), joined(&files, 8)));
            }
            if !c.commands.is_empty() {
                runs.push((
                    crate::tr!("Commandes que ses instructions font lancer", "Commands its instructions have run"),
                    joined(&c.commands, 10),
                ));
            }
            if !c.load_commands.is_empty() {
                runs.push((
                    crate::tr!(
                        "Commandes prévues au chargement (montrées à l'IA, jamais lancées par Orchestra)",
                        "Commands meant for loading (shown to the AI, never run by Orchestra)"
                    ),
                    joined(&c.load_commands, 6),
                ));
            }
            if c.hooks {
                runs.push((
                    crate::tr!("Hooks", "Hooks"),
                    crate::tr!(
                        "pas installés dans les sessions autonomes",
                        "not installed in autonomous sessions"
                    )
                    .to_string(),
                ));
            }
            for (title, what) in runs {
                text(ui, format!("{title} : {what}"), t.secondary);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                yes = button(
                    ui,
                    crate::tr!("Rendre utilisable", "Make usable"),
                    t,
                    l,
                )
                .clicked();
                no = cancel_button(ui, t, l);
            });
        });
    (yes, no)
}

/// Under a skill of Orchestra (`name`) the person asked to remove, switched on for `agents`
/// (empty: switched off everywhere): what removing it does, then « Retirer » or « Annuler ».
/// Gives (removed, cancelled).
fn removal_confirmation(
    ui: &mut egui::Ui,
    name: &str,
    agents: &str,
    t: &Tone,
    l: &Look,
) -> (bool, bool) {
    let (mut yes, mut no) = (false, false);
    ui.add_space(4.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, l.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(removal_sentence(name, agents))
                        .size(super::style::SMALL)
                        .color(t.secondary),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                yes = button(
                    ui,
                    &crate::trf!("Retirer « {name} »", "Remove « {name} »"),
                    t,
                    l,
                )
                .clicked();
                no = cancel_button(ui, t, l);
            });
        });
    (yes, no)
}

/// What removing the skill `name` from Orchestra does, `agents` being the AIs it is switched
/// on for (empty: none).
fn removal_sentence(name: &str, agents: &str) -> String {
    if agents.is_empty() {
        crate::trf!(
            "Retirer « {name} » d'Orchestra ? Il n'est activé pour aucune IA : sa copie est supprimée de cet ordinateur. Vous pourrez l'ajouter de nouveau.",
            "Remove « {name} » from Orchestra? It is switched on for no AI: its copy is deleted from this computer. You can add it again."
        )
    } else {
        crate::trf!(
            "Retirer « {name} » d'Orchestra ? Il est retiré de toutes les IA ({agents}), pour tous les projets et dans chaque projet, puis sa copie est supprimée de cet ordinateur. Les sessions en cours peuvent l'avoir déjà lu. Vous pourrez l'ajouter de nouveau.",
            "Remove « {name} » from Orchestra? It is removed from every AI ({agents}), for all projects and in each project, then its copy is deleted from this computer. Running sessions may have read it already. You can add it again."
        )
    }
}

/// The menu of « Activer ▾ » on a skill of Orchestra: « Tous les projets », then each project
/// with a folder (`projects`: its id, title and where the skill stands in its folder), the
/// places where it is switched on ticked. Gives the one clicked: (None for all projects or the
/// project's id, switch it on: true, off: false).
fn switch_menu(
    btn: &egui::Response,
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
    projects: &[(String, String, &Spots)],
    t: &Tone,
) -> Option<(Option<String>, bool)> {
    use super::conversation::menu_row;
    let mut chosen = None;
    egui::Popup::menu(btn)
        .id(btn.id.with("skill-switch"))
        .show(|ui| {
            const W: f32 = 300.0;
            ui.set_width(W);
            let all = crate::tr!("Tous les projets", "All projects");
            let on = any_on(spots);
            if menu_row(ui, all, "", all, on, W, t).clicked() {
                chosen = Some((None, !on));
                ui.close();
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(crate::tr!("Un seul projet", "One project only"))
                    .size(11.5)
                    .color(t.tertiary),
            );
            if projects.is_empty() {
                ui.label(
                    RichText::new(crate::tr!(
                        "Aucun projet n'a de dossier sur cet ordinateur.",
                        "No project has a folder on this computer."
                    ))
                    .size(12.0)
                    .color(t.tertiary),
                );
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for (id, title, s) in projects {
                        let on = any_on(s);
                        let name = format!("{} « {title} »", crate::tr!("Projet", "Project"));
                        if menu_row(ui, title, "", &name, on, W, t).clicked() {
                            chosen = Some((Some(id.clone()), !on));
                            ui.close();
                        }
                    }
                });
        });
    chosen
}

/// Once a skill is switched off for all projects (`project` None) or for the project titled
/// `project`: what it means, `global` saying it is still switched on for all projects and
/// `still` the projects it is still switched on for (« « Site » »).
fn switched_off_sentence(
    name: &str,
    project: Option<&str>,
    global: bool,
    still: &[String],
) -> String {
    match project {
        None if still.is_empty() => crate::trf!(
            "« {name} » est désactivé : les IA ne le liront plus à partir de leur prochaine session. Il reste dans Orchestra.",
            "« {name} » is switched off: the AIs no longer read it from their next session. It stays in Orchestra."
        ),
        None => {
            let list = still.join(", ");
            if still.len() == 1 {
                crate::trf!(
                    "« {name} » est désactivé pour tous les projets, mais reste activé pour le projet {list}.",
                    "« {name} » is switched off for all projects, but stays switched on for the project {list}."
                )
            } else {
                crate::trf!(
                    "« {name} » est désactivé pour tous les projets, mais reste activé pour les projets {list}.",
                    "« {name} » is switched off for all projects, but stays switched on for the projects {list}."
                )
            }
        }
        Some(title) if global => crate::trf!(
            "« {name} » est désactivé pour le projet « {title} », mais il reste activé pour tous les projets : les IA le lisent encore dans celui-ci. Désactivez-le pour tous les projets pour qu'elles ne le lisent plus.",
            "« {name} » is switched off for the project « {title} », but it stays switched on for all projects: the AIs still read it in this one. Switch it off for all projects so that they no longer read it."
        ),
        Some(title) => crate::trf!(
            "« {name} » est désactivé pour le projet « {title} » : les IA ne l'y liront plus à partir de leur prochaine session. Il reste dans Orchestra.",
            "« {name} » is switched off for the project « {title} »: the AIs no longer read it there from their next session. It stays in Orchestra."
        ),
    }
}

/// The AIs whose folder holds the skill as `want` says, in `Agent::ALL` order:
/// « Claude Code, Codex, Gemini ».
fn agents_at(
    spots: &[(crate::skills::link::Root, crate::skills::link::Spot)],
    want: crate::skills::link::Spot,
) -> String {
    let mut out: Vec<crate::skills::Agent> = spots
        .iter()
        .filter(|(_, s)| *s == want)
        .flat_map(|(r, _)| r.agents.iter().copied())
        .collect();
    out.sort();
    out.dedup();
    out.iter().map(|a| a.label()).collect::<Vec<_>>().join(", ")
}

/// Why a skill of Orchestra wasn't switched on, for the person.
fn refused_note(name: &str, why: &crate::skills::link::Refused) -> String {
    use crate::skills::link::Refused;
    match why {
        Refused::NotScanned => crate::trf!(
            "« {name} » n'a pas encore été scanné avec les règles actuelles. Le scan est refait dans un instant : vérifiez-le, puis activez-le.",
            "« {name} » hasn't been scanned with the current rules yet. The scan runs again in a moment: check it, then switch it on."
        ),
        Refused::Changed => crate::trf!(
            "Les fichiers de « {name} » ont changé depuis son scan. Le scan est refait dans un instant : vérifiez-le, puis activez-le.",
            "The files of « {name} » changed since its scan. The scan runs again in a moment: check it, then switch it on."
        ),
        Refused::Danger => crate::trf!(
            "Le scan a trouvé un danger dans « {name} » : confirmez avant de l'activer.",
            "The scan found a danger in « {name} »: confirm before switching it on."
        ),
        Refused::Nowhere(e) if e.is_empty() => crate::trf!(
            "« {name} » n'est activé pour aucune IA : chacune a déjà un autre skill de ce nom.",
            "« {name} » is switched on for no AI: each already has another skill of that name."
        ),
        Refused::Nowhere(e) => crate::trf!(
            "« {name} » n'a pas pu être activé : {e}",
            "« {name} » couldn't be switched on: {e}"
        ),
    }
}

/// `text` on one line, cut after `max` characters with « … ».
fn cut_chars(text: &str, max: usize) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        return one;
    }
    let cut: String = one.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

// ---------------------------------------------------------------- the window

impl NotesApp {
    pub(super) fn open_settings(&mut self, tab: SettingsTab) {
        self.settings_tab = Some(tab);
    }

    /// Opens Settings › AI, scrolled down to the packs of skills.
    pub(super) fn show_skill_packs(&mut self) {
        self.skill_add.reveal_packs = true;
        self.open_settings(SettingsTab::Ai);
    }

    pub(super) fn settings_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // Leaving the danger zone's page disarms what waited for a confirmation.
        if self.settings_tab != Some(SettingsTab::General) {
            self.danger_armed = None;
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
                let nav_w = if compact {
                    56.0
                } else {
                    (size.x * 0.26).clamp(200.0, 240.0)
                };
                let nav_rect = egui::Rect::from_min_size(full.min, egui::vec2(nav_w, size.y));
                ui.painter().rect_filled(
                    nav_rect,
                    egui::CornerRadius {
                        nw: 12,
                        sw: 12,
                        ne: 0,
                        se: 0,
                    },
                    l.nav,
                );
                let mut nav = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(nav_rect.shrink2(egui::vec2(8.0, 10.0)))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                nav.spacing_mut().item_spacing.y = 2.0;
                if compact {
                    self.settings_search.clear();
                } else {
                    nav.add(
                        egui::TextEdit::singleline(&mut self.settings_search)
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
                }
                let q = self.settings_search.trim().to_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("settings-nav")
                    .show(&mut nav, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let mut found = false;
                        for (group, tabs) in groups() {
                            let shown: Vec<SettingsTab> = tabs
                                .iter()
                                .copied()
                                .filter(|x| {
                                    q.is_empty()
                                        || x.label().to_lowercase().contains(&q)
                                        || group.to_lowercase().contains(&q)
                                })
                                .collect();
                            if shown.is_empty() {
                                continue;
                            }
                            found = true;
                            ui.add_space(12.0);
                            if compact {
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
                            for x in shown {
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
                                let r = if compact {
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
                // Content.
                let content_rect =
                    egui::Rect::from_min_max(egui::pos2(nav_rect.right(), full.top()), full.max);
                ui.painter().vline(
                    nav_rect.right(),
                    full.y_range(),
                    egui::Stroke::new(1.0, l.border),
                );
                let mut content = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                // 68 px of padding as on the reference, less on narrow windows; the text column
                // never exceeds 800 px and always fits.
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
                                    SettingsTab::Preferences => self.tab_preferences(ui, &t, &l),
                                    SettingsTab::Shortcuts => self.tab_shortcuts(ui, &t, &l),
                                    SettingsTab::General => self.tab_general(ui, &t, &l),
                                    SettingsTab::Sidebar => self.tab_sidebar(ui, &t, &l),
                                    SettingsTab::ImportExport => {
                                        self.tab_import_export(ui, &t, &l, actions)
                                    }
                                    SettingsTab::Ai => self.tab_ai(ui, &t, &l),
                                    SettingsTab::Collab => self.tab_collab(ui, &t, &l),
                                }
                            });
                    });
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

    fn tab_preferences(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Préférences", "Preferences"),
            crate::tr!(
                "Choisissez l'apparence et le comportement de Orchestra",
                "Choose how Orchestra looks and behaves"
            ),
            t,
        );
        section(ui, crate::tr!("Préférences", "Preferences"), t, l);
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
        let zooms = [0.5f32, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];
        let z = ui.ctx().zoom_factor();
        let zi = zooms.iter().position(|v| (v - z).abs() < 0.03).unwrap_or(4);
        let labels: Vec<String> = zooms
            .iter()
            .map(|v| format!("{} %", (v * 100.0).round()))
            .collect();
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        row(
            ui,
            crate::tr!("Zoom", "Zoom"),
            crate::tr!(
                "Taille de l'interface (Cmd/Ctrl + = / - / 0, de 50 % à 490 %)",
                "Size of the interface (Cmd/Ctrl + = / - / 0, from 50 % to 490 %)"
            ),
            t,
            |ui| {
                if let Some(i) = dropdown(ui, "zoom", &label_refs, zi, t, l) {
                    let ctx = ui.ctx().clone();
                    self.set_zoom(&ctx, zooms[i]);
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
                replay = button(ui, crate::tr!("Relancer le tuto", "Replay the tutorial"), t, l)
                    .clicked();
            },
        );
        if replay {
            self.settings_tab = None;
            self.start_tour();
        }
        section(ui, crate::tr!("Vos données", "Your data"), t, l);
        row(
            ui,
            crate::tr!("Sans compte ni abonnement", "No account, no subscription"),
            crate::tr!(
                "Tout reste sur cet ordinateur, sans limite de pages, de blocs ou de fichiers.",
                "Everything stays on this computer, with no limit on pages, blocks or files."
            ),
            t,
            |_| {},
        );
    }

    fn tab_shortcuts(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("Raccourcis clavier", "Keyboard shortcuts"),
            crate::tr!(
                "Les raccourcis du menu de Notion, et ceux de l'éditeur",
                "Notion's menu shortcuts, and the editor's"
            ),
            t,
        );
        for (title, list) in [
            (
                crate::tr!("Fenêtre et onglets", "Window and tabs"),
                vec![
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
                    ("Cmd/Ctrl + P", crate::tr!("Rechercher", "Search")),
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
        row(
            ui,
            crate::tr!("Dossier des données", "Data folder"),
            &crate::trf!(
                "{path}\nVos pages et réglages (workspace.json), les copies des sessions autonomes, le suivi de l'abonnement.",
                "{path}\nYour pages and settings (workspace.json), the copies of autonomous sessions, the subscription tracking."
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
        self.update_settings(ui, t, l);
        self.third_party(ui, t, l);
        danger_zone(ui, t, |ui| {
            self.delete_space_rows(ui, t, l);
            self.uninstall_row(ui, t, l);
        });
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
                "Une copie par jour des 7 derniers jours d'utilisation, et celles mises de côté quand workspace.json était illisible ou avant une restauration.",
                "One copy a day for the last 7 days of use, and those kept aside when workspace.json couldn't be read or before a restoration."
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
                "Ce dossier est imposé par la variable ORCHESTRA_DIR : lancez Orchestra sans elle pour le choisir ici.",
                "This folder is imposed by the ORCHESTRA_DIR variable: launch Orchestra without it to choose it here."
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
                "© 2026 RTK AI Labs · Apache License 2.0 · github.com/rtk-ai/rtk. Raccourcit la sortie des commandes dans les sessions autonomes ; livré sans son moteur sous licence BUSL-1.1.",
                "© 2026 RTK AI Labs · Apache License 2.0 · github.com/rtk-ai/rtk. Shortens the output of commands in autonomous sessions; shipped without its BUSL-1.1 engine."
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
        section(ui, crate::tr!("Exporter", "Export"), t, l);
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
            },
        );
        ui.add(field(
            &mut self.export_dir,
            crate::tr!("/chemin/du/dossier", "/path/to/folder"),
            f32::INFINITY,
            t,
            l,
        ));
        section(ui, crate::tr!("Importer", "Import"), t, l);
        row(
            ui,
            crate::tr!("Un fichier Markdown", "A Markdown file"),
            crate::tr!(
                "Le fichier devient une nouvelle page (titres, listes, cases, citations, code).",
                "The file becomes a new page (headings, lists, to-dos, quotes, code)."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Importer", "Import"), t, l).clicked() {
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
                            self.ack(crate::tr!("Page importée.", "Page imported."));
                        }
                        Err(e) => self.fail(crate::trf!(
                            "Lecture impossible : {e}",
                            "Couldn't read it: {e}"
                        )),
                    }
                }
            },
        );
        ui.add(field(
            &mut self.import_path,
            "/chemin/vers/note.md",
            f32::INFINITY,
            t,
            l,
        ));
    }

    fn tab_ai(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        page_title(
            ui,
            crate::tr!("IA (MCP)", "AI (MCP)"),
            crate::tr!(
                "Les IA branchées lisent et écrivent vos projets ; elles apparaissent sur les pages des projets",
                "The AIs plugged in read and write your projects; they show up on the project pages"
            ),
            t,
        );
        self.ai_list(ui, t, l);
        self.skills_settings(ui, t, l);
        self.craft_settings(ui, t, l);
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
        section(
            ui,
            crate::tr!("Ce que l'assistant peut faire", "What the assistant can do"),
            t,
            l,
        );
        for (name, what) in [
            (
                crate::tr!("Trouver des pages", "Find pages"),
                "list_pages, search_pages",
            ),
            (
                crate::tr!("Lire une page en Markdown", "Read a page as Markdown"),
                "read_page",
            ),
            (
                crate::tr!(
                    "Écrire, résumer, traduire, compléter",
                    "Write, summarise, translate, complete"
                ),
                "create_page, append_to_page, replace_page_content",
            ),
            (
                crate::tr!("Modifier, renommer, ranger", "Edit, rename, organise"),
                "update_block, update_page, trash_page, restore_page",
            ),
            (
                crate::tr!("Gérer les bases de données", "Manage databases"),
                "create_database, query_database, add / update / delete_database_row",
            ),
        ] {
            row(ui, name, what, t, |_| {});
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(crate::tr!(
                "Les modifications de l'assistant apparaissent ici en une ou deux secondes.",
                "The assistant's changes show up here within a second or two."
            ))
            .size(13.0)
            .color(t.tertiary),
        );
    }

    /// Settings › AI › Skills: the skills of this computer, those of all projects first, then
    /// each project's, with the AIs that read them. Read again every few seconds while shown.
    fn skills_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        section(ui, "Skills", t, l);
        let stale = self
            .skills_seen
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(SKILLS_REFRESH_SECS));
        if stale {
            let projects: Vec<crate::skills::ProjectFolder> = self
                .ws
                .projects()
                .into_iter()
                .filter_map(|p| {
                    let folder = p.project.as_ref()?.folder.trim();
                    (!folder.is_empty()).then(|| crate::skills::ProjectFolder {
                        id: p.id.clone(),
                        title: p.title.clone(),
                        folder: crate::data_folder::expand(folder),
                    })
                })
                .collect();
            self.skills_seen = Some((Instant::now(), crate::skills::installed(&projects)));
            // A skill is switched on only in a project whose folder is on this computer.
            self.skill_add.projects = projects.into_iter().filter(|p| p.folder.is_dir()).collect();
            let store = crate::skills::github::store_dir();
            self.skill_add.added = crate::skills::github::added(&store);
            self.skill_add.refresh_spots(&store);
            ui.ctx()
                .request_repaint_after(Duration::from_secs(SKILLS_REFRESH_SECS));
        }
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Un skill donne à une IA des instructions, et parfois des scripts, pour une tâche précise. Orchestra lit les dossiers de skills de Claude Code, Codex, Copilot et Gemini sur cet ordinateur, et ceux des dossiers de vos projets.",
                    "A skill gives an AI instructions, and sometimes scripts, for a precise task. Orchestra reads the skill folders of Claude Code, Codex, Copilot and Gemini on this computer, and those in your projects' folders."
                ))
                .size(super::style::SMALL)
                .color(t.secondary),
            )
            .wrap(),
        );
        // The sessions of Claude Code and Codex read in the background, to count each skill's
        // uses; none when they aren't read (`ORCHESTRA_NO_SESSIONS`).
        let sessions = self.watcher.as_ref().map(|w| w.sessions());
        self.skill_from_github(ui, t, l, sessions.as_deref().map(Vec::as_slice));
        let skills = self
            .skills_seen
            .as_ref()
            .map(|(_, s)| s.clone())
            .unwrap_or_default();
        if skills.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(crate::tr!(
                    "Aucun skill installé pour l'instant.",
                    "No skill installed yet."
                ))
                .size(super::style::BODY)
                .color(t.tertiary),
            );
            return;
        }
        for (key, title, group) in skill_groups(&skills) {
            ui.add_space(14.0);
            ui.label(
                RichText::new(format!("{title} ({})", group.len()))
                    .font(semibold(super::style::SMALL))
                    .color(t.secondary),
            );
            let all = self.skills_all.contains(&key);
            let shown = if all { group.len() } else { group.len().min(SKILLS_SHOWN) };
            for s in &group[..shown] {
                let desc = cut_chars(&s.description, 180);
                // A project's skill: only that project's sessions.
                let within = match &s.scope {
                    crate::skills::Scope::Global => None,
                    crate::skills::Scope::Project { id, .. } => self
                        .skill_add
                        .projects
                        .iter()
                        .find(|p| p.id == *id)
                        .map(|p| p.folder.clone()),
                };
                let uses = sessions.as_ref().map(|all| {
                    let folders: Vec<String> = s
                        .paths
                        .iter()
                        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect();
                    let mut names = vec![s.name.as_str()];
                    names.extend(folders.iter().map(String::as_str));
                    crate::sessions::skill_uses(all, &names, within.as_deref())
                });
                row(ui, &s.name, &desc, t, |ui| {
                    let paths = s
                        .paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(skill_where(s))
                                .size(super::style::SMALL)
                                .color(t.tertiary),
                        )
                        .on_hover_text(paths);
                        if let Some(n) = uses {
                            skill_uses_label(ui, n, within.is_some(), t);
                        }
                    });
                });
            }
            if group.len() > shown {
                let more = format!(
                    "{} ({})",
                    crate::tr!("Afficher tout", "Show all"),
                    group.len()
                );
                if super::projects::quiet_link(ui, &more, t).clicked() {
                    self.skills_all.insert(key);
                }
            } else if all && group.len() > SKILLS_SHOWN {
                if super::projects::quiet_link(ui, crate::tr!("Réduire", "Show less"), t).clicked()
                {
                    self.skills_all.remove(&key);
                }
            }
        }
    }

    /// Settings › AI › Skills: « Ajouter depuis GitHub », the address under it, what the last
    /// fetch gave, then the skills already in Orchestra's folder (switched on for no AI yet),
    /// each with its uses in `sessions` when they are read.
    fn skill_from_github(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        l: &Look,
        sessions: Option<&[crate::sessions::SessionInfo]>,
    ) {
        if let Some(result) = self.skill_add.done.lock_or_recover().take() {
            self.skill_add.busy = false;
            self.skill_add.files_open.clear();
            self.skill_add.pending_all = false;
            match result {
                Ok(pending) => {
                    // One skill: its files are listed at once.
                    if pending.skills.len() == 1 {
                        self.skill_add.files_open.insert(0);
                    }
                    self.skill_add.pending = Some(pending);
                }
                Err(e) => self.skill_add.note = Some((false, e)),
            }
        }
        self.skill_packs(ui, t, l);
        self.skill_selection(ui, t, l);
        self.skill_from_catalog(ui, t, l);
        ui.add_space(8.0);
        let ready = !self.skill_add.busy && !self.skill_add.url.trim().is_empty();
        let mut go = false;
        row(
            ui,
            crate::tr!("Ajouter depuis GitHub", "Add from GitHub"),
            crate::tr!(
                "L'adresse d'un dépôt, d'un dossier ou d'un SKILL.md. Orchestra récupère le skill tel qu'il est au commit indiqué dans l'adresse, sinon au dernier commit de la branche principale, et garde ce commit : le skill ne change plus tant que vous ne le récupérez pas de nouveau. Vous voyez ses fichiers et ce qu'il peut exécuter avant de l'ajouter. Il n'est lu par aucune IA tant qu'il n'est pas activé.",
                "The address of a repository, a folder or a SKILL.md. Orchestra fetches the skill as it is at the commit given in the address, otherwise at the main branch's latest commit, and keeps that commit: the skill no longer changes until you fetch it again. You see its files and what it can run before adding it. No AI reads it until it is switched on."
            ),
            t,
            |ui| {
                if self.skill_add.busy && self.skill_add.from == AddFrom::Github {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let r = ui.add_enabled_ui(ready, |ui| {
                        button(ui, crate::tr!("Ajouter", "Add"), t, l)
                    });
                    go |= r.inner.clicked() && ready;
                }
            },
        );
        let r = ui.add_enabled(
            !self.skill_add.busy,
            field(
                &mut self.skill_add.url,
                crate::tr!(
                    "github.com/propriétaire/dépôt/tree/main/skills/nom",
                    "github.com/owner/repository/tree/main/skills/name"
                ),
                f32::INFINITY,
                t,
                l,
            ),
        );
        go |= ready && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if go {
            self.skill_add.start(AddFrom::Github);
            let (url, done, c) = (
                self.skill_add.url.trim().to_string(),
                self.skill_add.done.clone(),
                ui.ctx().clone(),
            );
            std::thread::spawn(move || {
                let got =
                    crate::skills::github::preview(&url, &crate::skills::github::store_dir());
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        self.skill_add_status(ui, t, l, &AddFrom::Github);

        // From a folder of this computer: copied as soon as it is chosen.
        use super::projects::folder_picker;
        if let Some(dir) = folder_picker::take("skill-folder")
            && !self.skill_add.busy
        {
            self.skill_add.start(AddFrom::Folder);
            let (done, c) = (self.skill_add.done.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let got = crate::skills::local::preview_folder(
                    &dir,
                    &crate::skills::github::store_dir(),
                );
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        ui.add_space(6.0);
        row(
            ui,
            crate::tr!("Ajouter depuis un dossier", "Add from a folder"),
            crate::tr!(
                "Le dossier d'un skill (avec son SKILL.md), ou un dossier qui en contient plusieurs. Orchestra en garde une copie : vos modifications du dossier n'y arrivent que si vous l'ajoutez de nouveau. Vous voyez ses fichiers et ce qu'il peut exécuter avant de l'ajouter. Il n'est lu par aucune IA tant qu'il n'est pas activé.",
                "A skill's folder (with its SKILL.md), or a folder holding several. Orchestra keeps a copy: your changes to the folder only reach it if you add it again. You see its files and what it can run before adding it. No AI reads it until it is switched on."
            ),
            t,
            |ui| {
                if self.skill_add.busy && self.skill_add.from == AddFrom::Folder {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let free = !self.skill_add.busy && !folder_picker::busy();
                    let r = ui.add_enabled_ui(free, |ui| {
                        button(
                            ui,
                            crate::tr!("Choisir un dossier…", "Choose a folder…"),
                            t,
                            l,
                        )
                    });
                    if r.inner.clicked() && free {
                        folder_picker::start(
                            ui.ctx(),
                            "skill-folder",
                            crate::tr!("Dossier du skill", "Skill folder"),
                            dirs::home_dir(),
                        );
                    }
                }
            },
        );
        self.skill_add_status(ui, t, l, &AddFrom::Folder);
        if let Some((ok, note)) = &self.skill_add.removed_note {
            ui.add_space(10.0);
            ui.add(
                egui::Label::new(
                    RichText::new(note)
                        .size(super::style::SMALL)
                        .color(if *ok { t.secondary } else { super::style::RED }),
                )
                .wrap(),
            );
        }
        if self.skill_add.added.is_empty() {
            return;
        }
        // New versions at their origin: checked when shown, then every hour, or when asked.
        if let Some(found) = self.skill_add.checked.lock_or_recover().take() {
            self.skill_add.checking = false;
            self.skill_add.updates = found.into_iter().collect();
        }
        let due = self
            .skill_add
            .checked_at
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(SKILL_UPDATE_SECS));
        let mut check = due && !self.skill_add.checking;
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} ({})",
                    crate::tr!("Ajoutés à Orchestra", "Added to Orchestra"),
                    self.skill_add.added.len()
                ))
                .font(semibold(super::style::SMALL))
                .color(t.secondary),
            );
            ui.add_space(8.0);
            if self.skill_add.checking {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(
                    RichText::new(crate::tr!(
                        "Recherche de nouvelles versions…",
                        "Looking for new versions…"
                    ))
                    .size(super::style::SMALL)
                    .color(t.tertiary),
                );
            } else {
                let r = super::projects::quiet_link(
                    ui,
                    crate::tr!("Rechercher des nouvelles versions", "Look for new versions"),
                    t,
                )
                .on_hover_text(crate::tr!(
                    "Demande à GitHub le dernier commit du dépôt de chaque skill (sans rien récupérer) et compare les skills copiés d'un dossier avec ce dossier. Fait aussi tout seul toutes les heures quand cette page est ouverte. Rien n'est remplacé sans vous.",
                    "Asks GitHub for the latest commit of each skill's repository (fetching nothing) and compares the skills copied from a folder with that folder. Also done by itself every hour while this page is open. Nothing is replaced without you."
                ));
                check |= r.clicked();
            }
        });
        if check {
            self.skill_add.checking = true;
            self.skill_add.checked_at = Some(Instant::now());
            let list: Vec<(crate::skills::github::Fetched, std::path::PathBuf)> = self
                .skill_add
                .added
                .iter()
                .map(|a| (a.fetched.clone(), a.dir.clone()))
                .collect();
            let (slot, c) = (self.skill_add.checked.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                *slot.lock_or_recover() = Some(check_updates(list));
                c.request_repaint();
            });
        }
        // (the skill's index, where: None for all projects or a project's id, switch it on:
        // true, off: false), applied after the list.
        let mut switch: Option<(usize, Option<String>, bool)> = None;
        let mut confirmed = false;
        let mut cancel = false;
        let mut update: Option<usize> = None;
        // « Retirer… » clicked on a skill, then its confirmation answered.
        let mut remove_asked: Option<usize> = None;
        let (mut remove_now, mut remove_cancel) = (false, false);
        // « Utilisable en session autonome » ticked (true) or not on a skill, then its
        // confirmation answered.
        let mut autonomous: Option<(usize, bool)> = None;
        let (mut autonomous_yes, mut autonomous_no) = (false, false);
        let no_spots = Vec::new();
        for i in 0..self.skill_add.added.len() {
            let a = &self.skill_add.added[i];
            let new_version = matches!(
                self.skill_add.updates.get(&a.dir),
                Some(Ok(crate::skills::update::Status::Commit(_)
                    | crate::skills::update::Status::Folder(_)))
            );
            let busy = self.skill_add.busy;
            let desc = cut_chars(&a.description, 180);
            let spots = self.skill_add.spots.get(&a.dir).unwrap_or(&no_spots);
            // Where it stands in each project's folder, with the project's title.
            let projects: Vec<(String, String, &Spots)> = self
                .skill_add
                .project_spots
                .get(&a.dir)
                .map(|ps| {
                    ps.iter()
                        .map(|(id, s)| (id.clone(), self.skill_add.project_title(id), s))
                        .collect()
                })
                .unwrap_or_default();
            // By its name and its folder's, in every session: it may be switched on anywhere.
            let uses = sessions.map(|all| {
                let folder = a
                    .dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                crate::sessions::skill_uses(all, &[&a.fetched.name, &folder], None)
            });
            // « Activer ▾ » (« Activé ▾ » once switched on somewhere): for all projects or one,
            // then for which AIs it is switched on, where it comes from and what the scan found.
            row(ui, &a.fetched.name, &desc, t, |ui| {
                let label = if any_on(spots) || projects.iter().any(|(_, _, s)| any_on(s)) {
                    crate::tr!("Activé ▾", "Switched on ▾")
                } else {
                    crate::tr!("Activer ▾", "Switch on ▾")
                };
                let btn = button(ui, label, t, l).on_hover_text(crate::tr!(
                    "Activer ou désactiver ce skill pour tous les projets, ou pour un seul projet.",
                    "Switch this skill on or off for all projects, or for one project only."
                ));
                if let Some(s) = switch_menu(&btn, spots, &projects, t) {
                    switch = Some((i, s.0, s.1));
                }
                if new_version {
                    let r = ui.add_enabled_ui(!busy, |ui| {
                        button(ui, crate::tr!("Mettre à jour…", "Update…"), t, l)
                    });
                    if r.inner
                        .on_hover_text(crate::tr!(
                            "Récupère la nouvelle version et la scanne, puis montre ce qui change. La copie d'Orchestra n'est remplacée que si vous cliquez « Mettre à jour ».",
                            "Fetches the new version and scans it, then shows what changes. Orchestra's copy is only replaced if you click « Update »."
                        ))
                        .clicked()
                        && !busy
                    {
                        update = Some(i);
                    }
                }
                let r = ui.add_enabled_ui(!busy, |ui| {
                    button(ui, crate::tr!("Retirer…", "Remove…"), t, l)
                });
                if r.inner
                    .on_hover_text(crate::tr!(
                        "Retire ce skill de toutes les IA, pour tous les projets et dans chaque projet, puis supprime sa copie d'Orchestra. Demande confirmation.",
                        "Removes this skill from every AI, for all projects and in each project, then deletes Orchestra's copy. Asks for confirmation."
                    ))
                    .clicked()
                    && !busy
                {
                    remove_asked = Some(i);
                }
                ui.add_space(10.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    added_skill_status(
                        ui,
                        a,
                        spots,
                        &projects,
                        self.skill_add.updates.get(&a.dir),
                        uses,
                        t,
                    )
                });
            });
            // « Utilisable en session autonome »: off by default, its tools shown before.
            if let Some(on) = autonomous_toggle(
                ui,
                a,
                busy,
                self.skill_add.autonomous_ask.as_ref().is_some_and(|x| x.0 == a.dir),
                t,
            ) {
                autonomous = Some((i, on));
            }
            if let Some((dir, contents)) = &self.skill_add.autonomous_ask
                && *dir == a.dir
            {
                let (yes, no) = autonomous_confirmation(ui, &a.fetched.name, contents, t, l);
                autonomous_yes |= yes;
                autonomous_no |= no;
            }
            if self.skill_add.confirm.as_ref().map(|c| &c.0) == Some(&a.dir)
                && let Some(r) = &a.fetched.scan
            {
                let (yes, no) = danger_confirmation(ui, &a.fetched.name, r, t, l);
                confirmed |= yes;
                cancel |= no;
            }
            if self.skill_add.remove.as_ref() == Some(&a.dir) {
                // The AIs it is switched on for, for all projects or in a project.
                let mut all: Spots = spots.clone();
                for (_, _, s) in &projects {
                    all.extend(s.iter().cloned());
                }
                let agents = agents_at(&all, crate::skills::link::Spot::On);
                let (yes, no) = removal_confirmation(ui, &a.fetched.name, &agents, t, l);
                remove_now |= yes;
                remove_cancel |= no;
            }
            if let Some((dir, ok, note)) = &self.skill_add.switch_note
                && *dir == a.dir
            {
                ui.add(
                    egui::Label::new(
                        RichText::new(note)
                            .size(super::style::SMALL)
                            .color(if *ok { t.secondary } else { super::style::RED }),
                    )
                    .wrap(),
                );
            }
            // Its new version, fetched and scanned, shown under it before it replaces it.
            let here = AddFrom::Update(a.dir.clone());
            self.skill_add_status(ui, t, l, &here);
        }
        if let Some(a) = update.and_then(|i| self.skill_add.added.get(i).cloned()) {
            self.skill_add.start(AddFrom::Update(a.dir.clone()));
            let (done, c) = (self.skill_add.done.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let got = crate::skills::update::preview(
                    &a.fetched,
                    &crate::skills::github::store_dir(),
                );
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        if cancel {
            self.skill_add.confirm = None;
        }
        if remove_cancel {
            self.skill_add.remove = None;
        }
        if let Some(i) = remove_asked
            && let Some(a) = self.skill_add.added.get(i)
        {
            self.skill_add.remove = Some(a.dir.clone());
            self.skill_add.confirm = None;
            self.skill_add.switch_note = None;
        }
        if remove_now && let Some(dir) = self.skill_add.remove.take() {
            self.remove_skill(&dir);
            return;
        }
        if autonomous_no {
            self.skill_add.autonomous_ask = None;
        }
        if autonomous_yes && let Some((dir, _)) = self.skill_add.autonomous_ask.take() {
            self.set_autonomous(&dir, true);
        } else if let Some((i, on)) = autonomous
            && let Some(a) = self.skill_add.added.get(i)
        {
            let dir = a.dir.clone();
            let asked = self.skill_add.autonomous_ask.as_ref().is_some_and(|x| x.0 == dir);
            if on {
                // Its tools and what it runs, read now, shown before it is validated.
                self.skill_add.autonomous_ask =
                    Some((dir.clone(), crate::skills::preview::read(&dir)));
                self.skill_add.switch_note = None;
            } else if asked {
                self.skill_add.autonomous_ask = None;
            } else {
                self.set_autonomous(&dir, false);
            }
        }
        if confirmed
            && let Some((dir, project)) = self.skill_add.confirm.take()
            && let Some(i) = self.skill_add.added.iter().position(|a| a.dir == dir)
        {
            self.switch_skill(i, project, true, true);
        } else if let Some((i, project, on)) = switch {
            self.switch_skill(i, project, on, false);
        }
    }

    /// Switches the skill `i` of Orchestra on (`on`) or off for all the AIs, for all projects
    /// (`project` None) or for the project of that id only; `confirmed`: the person accepted
    /// the danger its scan found. A danger not confirmed yet asks first.
    fn switch_skill(&mut self, i: usize, project: Option<String>, on: bool, confirmed: bool) {
        use crate::skills::link::{self, Refused};
        let Some(a) = self.skill_add.added.get(i).cloned() else {
            return;
        };
        let folder = match &project {
            None => None,
            Some(id) => {
                let Some(p) = self.skill_add.projects.iter().find(|p| p.id == *id) else {
                    return;
                };
                Some((p.folder.clone(), p.title.clone()))
            }
        };
        let roots = match &folder {
            None => link::user_roots(),
            Some((f, _)) => link::project_roots(f),
        };
        let name = &a.fetched.name;
        self.skill_add.confirm = None;
        let note = if !on {
            match link::switch_off(&a.dir, &roots) {
                Ok(()) => {
                    self.skill_add.respot(&a.dir);
                    (
                        true,
                        self.switched_off_note(&a.dir, name, folder.as_ref().map(|f| f.1.as_str())),
                    )
                }
                Err(e) => (false, e),
            }
        } else {
            let report = a.fetched.scan.as_ref();
            let got = match &folder {
                None => link::switch_on(&a.dir, report, confirmed, &roots),
                Some((f, _)) => link::switch_on_in_project(&a.dir, report, confirmed, f),
            };
            match got {
                Ok(spots) => {
                    let agents = agents_at(&spots, link::Spot::On);
                    let note = match &folder {
                        None => crate::trf!(
                            "« {name} » est activé pour tous les projets : {agents} le liront à leur prochaine session.",
                            "« {name} » is switched on for all projects: {agents} read it from their next session."
                        ),
                        Some((_, title)) => crate::trf!(
                            "« {name} » est activé pour le projet « {title} » seulement : {agents} le liront à leur prochaine session dans ce projet. Git ignore ses liens.",
                            "« {name} » is switched on for the project « {title} » only: {agents} read it from their next session in this project. Git ignores its links."
                        ),
                    };
                    (true, note)
                }
                Err(Refused::Danger) => {
                    self.skill_add.confirm = Some((a.dir.clone(), project));
                    self.skill_add.switch_note = None;
                    return;
                }
                Err(why) => {
                    if matches!(why, Refused::NotScanned | Refused::Changed) {
                        // Listing the skills again scans it again.
                        self.skills_seen = None;
                    }
                    (false, refused_note(name, &why))
                }
            }
        };
        self.skill_add.switch_note = Some((a.dir.clone(), note.0, note.1));
        self.skill_add.respot(&a.dir);
    }

    /// Makes the skill of Orchestra in `dir` usable in autonomous sessions (`on`, after its
    /// confirmation) or not, then lists the skills again.
    fn set_autonomous(&mut self, dir: &std::path::Path, on: bool) {
        use crate::skills::autonomous::{self, Refused};
        let name = self
            .skill_add
            .added
            .iter()
            .find(|a| a.dir == dir)
            .map(|a| a.fetched.name.clone())
            .unwrap_or_default();
        let note = match autonomous::set(dir, on) {
            Ok(()) if on => (
                true,
                crate::trf!(
                    "« {name} » est utilisable dans les sessions autonomes : elles le chargeront avec use_skill à partir de leur prochain lancement. Une nouvelle version, ou un fichier modifié, devra être validé de nouveau.",
                    "« {name} » is usable in autonomous sessions: they load it with use_skill from their next start. A new version, or a file changed, will have to be validated again."
                ),
            ),
            Ok(()) => (
                true,
                crate::trf!(
                    "« {name} » n'est plus proposé aux sessions autonomes, à partir de leur prochain lancement.",
                    "« {name} » is no longer offered to autonomous sessions, from their next start."
                ),
            ),
            Err(Refused::Danger) => (
                false,
                crate::trf!(
                    "« {name} » ne peut pas servir dans les sessions autonomes : le scan de sécurité y a trouvé un danger.",
                    "« {name} » can't be used in autonomous sessions: the security scan found a danger in it."
                ),
            ),
            Err(Refused::NotScanned | Refused::Changed) => (
                false,
                crate::trf!(
                    "Les fichiers de « {name} » ont changé depuis son scan : il vient d'être scanné de nouveau, vérifiez-le puis cochez encore.",
                    "The files of « {name} » changed since its scan: it was just scanned again, check it then tick again."
                ),
            ),
            Err(Refused::Io(e)) => (false, e),
        };
        self.skill_add.switch_note = Some((dir.to_path_buf(), note.0, note.1));
        // Listing them again reads the validation (and scans again what changed).
        let store = crate::skills::github::store_dir();
        self.skill_add.added = crate::skills::github::added(&store);
    }

    /// Removes the skill of Orchestra in `dir`: from every AI, for all projects and in each
    /// project's folder, then its copy (`link::uninstall`); the list is read again.
    fn remove_skill(&mut self, dir: &std::path::Path) {
        use crate::skills::link;
        let Some(a) = self.skill_add.added.iter().find(|a| a.dir == dir).cloned() else {
            return;
        };
        let mut roots = link::user_roots();
        for p in &self.skill_add.projects {
            roots.extend(link::project_roots(&p.folder));
        }
        let store = crate::skills::github::store_dir();
        let name = &a.fetched.name;
        let note = match link::uninstall(&store, dir, &roots) {
            Ok(agents) if agents.is_empty() => (
                true,
                crate::trf!(
                    "« {name} » est retiré d'Orchestra : sa copie est supprimée.",
                    "« {name} » is removed from Orchestra: its copy is deleted."
                ),
            ),
            Ok(agents) => {
                let agents = agents.iter().map(|a| a.label()).collect::<Vec<_>>().join(", ");
                (
                    true,
                    crate::trf!(
                        "« {name} » est retiré d'Orchestra et de {agents}, pour tous les projets et dans chaque projet : sa copie est supprimée.",
                        "« {name} » is removed from Orchestra and from {agents}, for all projects and in each project: its copy is deleted."
                    ),
                )
            }
            Err(e) => (
                false,
                crate::trf!(
                    "« {name} » n'est pas retiré : {e}",
                    "« {name} » isn't removed: {e}"
                ),
            ),
        };
        // Its new version, shown and not installed, goes with it.
        if self.skill_add.from == AddFrom::Update(dir.to_path_buf()) && !self.skill_add.busy {
            self.skill_add.pending = None;
            self.skill_add.note = None;
        }
        self.skill_add.updates.remove(dir);
        self.skill_add.removed_note = Some(note);
        self.skill_add.added = crate::skills::github::added(&store);
        self.skill_add.refresh_spots(&store);
        // The AIs' list no longer shows its links.
        self.skills_seen = None;
    }

    /// Once the skill `name` (in `dir`) is switched off for all projects (`project` None) or
    /// for the project titled `project`: what it means, and where it stays switched on.
    fn switched_off_note(
        &self,
        dir: &std::path::Path,
        name: &str,
        project: Option<&str>,
    ) -> String {
        let global = self.skill_add.spots.get(dir).is_some_and(|s| any_on(s));
        let still: Vec<String> = self
            .skill_add
            .project_spots
            .get(dir)
            .map(|ps| {
                ps.iter()
                    .filter(|(_, s)| any_on(s))
                    .map(|(id, _)| format!("« {} »", self.skill_add.project_title(id)))
                    .collect()
            })
            .unwrap_or_default();
        switched_off_sentence(name, project, global, &still)
    }

    /// Under the control that started it: « Fetching the skill… » while an addition runs, then
    /// what it found, to be installed or not, then what the installation gave.
    fn skill_add_status(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look, from: &AddFrom) {
        let here = match (from, &self.skill_add.from) {
            (AddFrom::Catalog(..), AddFrom::Catalog(..)) => true,
            (a, b) => a == b,
        };
        if !here {
            return;
        }
        if self.skill_add.pending.is_some() && !self.skill_add.busy {
            self.skill_preview(ui, t, l);
        } else if self.skill_add.busy {
            ui.label(
                RichText::new(if self.skill_add.from == AddFrom::Folder {
                    crate::tr!("Copie du skill…", "Copying the skill…")
                } else if matches!(self.skill_add.from, AddFrom::Update(_)) {
                    crate::tr!(
                        "Récupération et scan de la nouvelle version…",
                        "Fetching and scanning the new version…"
                    )
                } else if let AddFrom::Pack(id) = self.skill_add.from
                    && crate::skills::packs::SELECTION.iter().any(|p| p.id == id)
                {
                    crate::tr!(
                        "Récupération et scan depuis GitHub…",
                        "Fetching and scanning from GitHub…"
                    )
                } else if matches!(self.skill_add.from, AddFrom::Pack(_)) {
                    crate::tr!(
                        "Récupération et scan des skills du pack…",
                        "Fetching and scanning the pack's skills…"
                    )
                } else {
                    crate::tr!("Récupération du skill…", "Fetching the skill…")
                })
                .size(super::style::SMALL)
                .color(t.secondary),
            );
        } else if let Some((ok, note)) = &self.skill_add.note {
            let color = if *ok { t.secondary } else { super::style::RED };
            ui.add(
                egui::Label::new(RichText::new(note).size(super::style::SMALL).color(color))
                    .wrap(),
            );
        }
    }

    /// The skills fetched or copied, before they are added: for each its name, description and
    /// origin, its files and what it can run; then « Installer » and « Annuler ».
    fn skill_preview(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        let Some(pending) = &self.skill_add.pending else {
            return;
        };
        let n = pending.skills.len();
        let shown = if self.skill_add.pending_all {
            n
        } else {
            n.min(SKILLS_SHOWN)
        };
        let updating = matches!(self.skill_add.from, AddFrom::Update(_));
        let mut toggle: Option<usize> = None;
        let (mut install, mut cancel, mut all) = (false, false, false);
        let small = |text: String, color: Color32| {
            egui::Label::new(RichText::new(text).size(super::style::SMALL).color(color)).wrap()
        };
        ui.add_space(6.0);
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, l.border))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(
                    RichText::new(if updating {
                        crate::tr!(
                            "Nouvelle version à vérifier avant la mise à jour",
                            "New version to check before updating"
                        )
                        .to_string()
                    } else if n == 1 {
                        crate::tr!(
                            "À vérifier avant de l'ajouter",
                            "To check before adding it"
                        )
                        .to_string()
                    } else {
                        crate::trf!(
                            "{n} skills à vérifier avant de les ajouter",
                            "{n} skills to check before adding them"
                        )
                    })
                    .font(semibold(super::style::SMALL))
                    .color(t.secondary),
                );
                if !pending.missing.is_empty() {
                    let names: Vec<String> =
                        pending.missing.iter().map(|m| format!("« {m} »")).collect();
                    ui.add(small(
                        crate::trf!(
                            "Introuvable dans son dépôt, laissé de côté : {}",
                            "Not found in its repository, left out: {}",
                            joined(&names, 6)
                        ),
                        super::style::ORANGE,
                    ));
                }
                for (i, s) in pending.skills.iter().enumerate().take(shown) {
                    ui.add_space(if i == 0 { 6.0 } else { 14.0 });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(&s.fetched.name)
                                .font(semibold(super::style::BODY))
                                .color(t.text),
                        );
                        ui.label(
                            RichText::new(staged_origin(&s.fetched))
                                .size(super::style::SMALL)
                                .color(t.tertiary),
                        )
                        .on_hover_text(s.fetched.url());
                    });
                    if let Some(line) = replaces_line(&s.fetched, &s.replaces) {
                        ui.add(small(line, t.secondary));
                    }
                    // What changes from the copy it replaces: its files, then the scan.
                    if let Some((_, old)) = s.replaces.first() {
                        ui.label(
                            RichText::new(if s.changes.is_empty() {
                                crate::tr!(
                                    "Mêmes fichiers que sa copie",
                                    "Same files as its copy"
                                )
                                .to_string()
                            } else {
                                crate::trf!(
                                    "Changements depuis sa copie : {} fichier(s)",
                                    "Changes since its copy: {} file(s)",
                                    s.changes.len()
                                )
                            })
                            .font(semibold(super::style::SMALL))
                            .color(t.secondary),
                        );
                        for line in change_lines(&s.changes, 12) {
                            ui.horizontal(|ui| {
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(line)
                                        .font(FontId::monospace(super::style::SMALL))
                                        .color(t.text),
                                );
                            });
                        }
                        if let Some(r) = &s.fetched.scan {
                            for (danger, line) in update_scan_lines(old.scan.as_ref(), r, 8) {
                                let color = if danger { super::style::RED } else { t.secondary };
                                ui.add(small(line, color));
                            }
                        }
                    }
                    if s.description.trim().is_empty() {
                        ui.add(small(
                            crate::tr!("Sans description.", "No description.").into(),
                            t.tertiary,
                        ));
                    } else {
                        ui.add(small(s.description.clone(), t.secondary));
                    }
                    let c = &s.contents;
                    let open = self.skill_add.files_open.contains(&i);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::trf!(
                                "{} fichier(s) · {}",
                                "{} file(s) · {}",
                                c.files.len(),
                                size_label(c.bytes)
                            ))
                            .size(super::style::SMALL)
                            .color(t.secondary),
                        );
                        let link = if open {
                            crate::tr!("Masquer les fichiers", "Hide the files")
                        } else {
                            crate::tr!("Voir les fichiers", "Show the files")
                        };
                        if super::projects::quiet_link(ui, link, t).clicked() {
                            toggle = Some(i);
                        }
                    });
                    if open {
                        for f in &c.files {
                            ui.horizontal(|ui| {
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(&f.path)
                                        .font(FontId::monospace(super::style::SMALL))
                                        .color(t.text),
                                );
                                ui.label(
                                    RichText::new(size_label(f.bytes))
                                        .size(super::style::SMALL)
                                        .color(t.tertiary),
                                );
                                if let Some(tag) = file_tag(f) {
                                    ui.label(
                                        RichText::new(tag)
                                            .size(super::style::SMALL)
                                            .color(super::style::ORANGE),
                                    );
                                }
                            });
                        }
                    }
                    let runs = skill_runs(c);
                    if c.runs_nothing() {
                        ui.add(small(
                            crate::tr!(
                                "Ne lance rien : des instructions seulement, sans script ni commande.",
                                "Runs nothing: instructions only, no script nor command."
                            )
                            .into(),
                            t.secondary,
                        ));
                    } else {
                        ui.label(
                            RichText::new(crate::tr!(
                                "Ce qu'il peut exécuter",
                                "What it can run"
                            ))
                            .font(semibold(super::style::SMALL))
                            .color(super::style::ORANGE),
                        );
                        for (title, what) in runs {
                            ui.add(small(format!("• {title} : {what}"), t.secondary));
                        }
                    }
                    if let Some(r) = &s.fetched.scan {
                        ui.label(
                            RichText::new(crate::trf!(
                                "Scan de sécurité : {}",
                                "Security scan: {}",
                                r.summary()
                            ))
                            .font(semibold(super::style::SMALL))
                            .color(scan_color(r)),
                        );
                        for (danger, line) in scan_lines(r, 8) {
                            let color = if danger { super::style::RED } else { t.secondary };
                            ui.add(small(line, color));
                        }
                        if r.verdict() == crate::skills::scan::Verdict::Danger {
                            ui.add(small(
                                if updating {
                                    crate::tr!(
                                        "Vous pouvez le mettre à jour pour le regarder de près, mais il ne pourra être activé qu'après votre confirmation.",
                                        "You can update it to look at it closely, but it can only be switched on once you confirm."
                                    )
                                } else {
                                    crate::tr!(
                                        "Vous pouvez l'ajouter pour le regarder de près, mais il ne pourra être activé qu'après votre confirmation.",
                                        "You can add it to look at it closely, but it can only be switched on once you confirm."
                                    )
                                }
                                .into(),
                                super::style::RED,
                            ));
                        }
                    }
                }
                if n > shown {
                    ui.add_space(6.0);
                    let more = format!("{} ({n})", crate::tr!("Afficher tout", "Show all"));
                    all = super::projects::quiet_link(ui, &more, t).clicked();
                }
                ui.add_space(10.0);
                ui.add(small(
                    if updating {
                        crate::tr!(
                            "Le scan lit ses fichiers sans rien exécuter : il repère des signes connus, il ne prouve pas qu'un skill est sûr. La copie d'Orchestra n'est remplacée que si vous cliquez « Mettre à jour ». Si elle est activée, la nouvelle version le reste, sauf si le scan y trouve un danger : il faudra alors la réactiver.",
                            "The scan reads its files without running anything: it spots known signs, it doesn't prove a skill is safe. Orchestra's copy is only replaced if you click « Update ». If it is switched on, the new version stays switched on, unless the scan finds a danger in it: you'll then have to switch it on again."
                        )
                    } else {
                        crate::tr!(
                            "Le scan lit ses fichiers sans rien exécuter : il repère des signes connus, il ne prouve pas qu'un skill est sûr. Rien n'est ajouté tant que vous ne cliquez pas « Ajouter ». Une fois ajouté, il n'est encore lu par aucune IA tant qu'il n'est pas activé.",
                            "The scan reads its files without running anything: it spots known signs, it doesn't prove a skill is safe. Nothing is added until you click « Add ». Once added, no AI reads it until it is switched on."
                        )
                    }
                    .into(),
                    t.tertiary,
                ));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let label = if updating {
                        crate::tr!("Mettre à jour", "Update").to_string()
                    } else if n == 1 {
                        crate::tr!("Ajouter", "Add").to_string()
                    } else {
                        crate::trf!("Ajouter les {n} skills", "Add the {n} skills")
                    };
                    install = super::style::primary(ui, &label).clicked();
                    cancel = cancel_button(ui, t, l);
                });
            });
        if let Some(i) = toggle
            && !self.skill_add.files_open.remove(&i)
        {
            self.skill_add.files_open.insert(i);
        }
        if all {
            self.skill_add.pending_all = true;
        }
        if cancel {
            self.skill_add.pending = None;
        } else if install && let Some(pending) = self.skill_add.pending.take() {
            // The copies each skill replaces, by folder: their switch goes to the new one.
            let replaced: Vec<Vec<String>> = pending
                .skills
                .iter()
                .map(|s| s.replaces.iter().map(|(f, _)| f.clone()).collect())
                .collect();
            // The copies replaced, for the sentence once updated.
            let before: Vec<Option<crate::skills::github::Fetched>> = pending
                .skills
                .iter()
                .map(|s| s.replaces.first().map(|(_, f)| f.clone()))
                .collect();
            self.skill_add.note = Some(match pending.install() {
                Ok(added) => {
                    if self.skill_add.from == AddFrom::Github {
                        self.skill_add.url.clear();
                    }
                    // Up to date now: no « new version » left on them, and the sentence goes
                    // under the new copy (renamed at its origin, it has another folder).
                    let store = crate::skills::github::store_dir();
                    for (a, old) in added.iter().zip(&replaced) {
                        self.skill_add.updates.remove(&a.dir);
                        for f in old {
                            self.skill_add.updates.remove(&store.join(f));
                        }
                    }
                    if updating && let Some(a) = added.first() {
                        self.skill_add.from = AddFrom::Update(a.dir.clone());
                    }
                    use crate::skills::link;
                    let (store, roots) = (crate::skills::github::store_dir(), link::user_roots());
                    // For all projects and in each project, each on its own: (switched on
                    // somewhere, and still switched on everywhere it was).
                    let carried: Vec<(bool, bool)> = added
                        .iter()
                        .zip(&replaced)
                        .map(|(a, old)| {
                            let report = a.fetched.scan.as_ref();
                            let mut all =
                                vec![link::carry_over(&store, old, &a.dir, report, &roots)];
                            for p in &self.skill_add.projects {
                                all.push(link::carry_over_in_project(
                                    &store, old, &a.dir, report, &p.folder,
                                ));
                            }
                            let was = all.iter().any(|c| c.0);
                            (was, was && all.iter().all(|c| c.0 == c.1))
                        })
                        .collect();
                    if updating {
                        (true, skills_updated_note(&added, &before, &carried))
                    } else {
                        (true, skills_added_carried_note(&added, &carried))
                    }
                }
                Err(e) => (false, e),
            });
            // Read the folders again at once, to list what was just added.
            self.skills_seen = None;
        }
    }

    /// Settings › AI › Skills: the packs of skills (`skills::packs`), each with what it brings,
    /// the template it comes with, its skills (✓: already in Orchestra) and « Voir et
    /// ajouter… », which fetches those not in Orchestra yet, to be shown and scanned like any
    /// addition before they are added together.
    fn skill_packs(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::skills::packs::PACKS;
        ui.add_space(8.0);
        let head = ui.label(
            RichText::new(crate::tr!("Packs de skills", "Packs of skills"))
                .font(semibold(super::style::BODY))
                .color(t.text),
        );
        if std::mem::take(&mut self.skill_add.reveal_packs) {
            head.scroll_to_me(Some(egui::Align::TOP));
        }
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Quelques skills publics pour commencer, selon le genre de projet. Rien n'est récupéré avant votre clic : vous voyez ensuite leurs fichiers et leur scan avant de les ajouter, et chacun s'active à part.",
                    "A few public skills to start with, by kind of project. Nothing is fetched before you click: you then see their files and their scan before adding them, and each one is switched on on its own."
                ))
                .size(super::style::SMALL)
                .color(t.tertiary),
            )
            .wrap(),
        );
        self.skill_pack_rows(ui, t, l, &PACKS);
    }

    /// Settings › AI › Skills: the catalog's selection (`skills::packs::SELECTION`), a few
    /// well-known skills listed above the skills.sh search, each fetched, shown and scanned
    /// like a pack's skills on a click.
    fn skill_selection(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        ui.add_space(8.0);
        ui.label(
            RichText::new(crate::tr!("Sélection du catalogue", "The catalog's selection"))
                .font(semibold(super::style::BODY))
                .color(t.text),
        );
        ui.add(
            egui::Label::new(
                RichText::new(crate::tr!(
                    "Des skills connus, prêts à ajouter. Comme pour les packs, rien n'est récupéré avant votre clic : vous voyez leurs fichiers et leur scan avant de les ajouter, et chacun s'active à part.",
                    "Well-known skills, ready to add. As with the packs, nothing is fetched before you click: you see their files and their scan before adding them, and each one is switched on on its own."
                ))
                .size(super::style::SMALL)
                .color(t.tertiary),
            )
            .wrap(),
        );
        self.skill_pack_rows(ui, t, l, &crate::skills::packs::SELECTION);
    }

    /// One row per pack of `packs`: what it brings, its template, its skills (✓: already in
    /// Orchestra), its repositories and « Voir et ajouter… ».
    fn skill_pack_rows(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tone,
        l: &Look,
        packs: &'static [crate::skills::packs::Pack],
    ) {
        use crate::skills::packs::{Pack, PackSkill};
        let mut go: Option<(&'static str, Vec<PackSkill>)> = None;
        for pack in packs {
            let added = &self.skill_add.added;
            let to_add = pack.to_add(added);
            let names: Vec<String> = pack
                .skills
                .iter()
                .map(|s| {
                    if s.is_in(added) {
                        format!("{} ✓", s.name())
                    } else {
                        s.name().to_string()
                    }
                })
                .collect();
            let mut repos: Vec<&str> = pack.skills.iter().map(|s| s.repo).collect();
            repos.sort_unstable();
            repos.dedup();
            let with = match pack.templates.first() {
                Some(tpl) => crate::trf!(
                    " Proposé avec le modèle de projet « {} ».",
                    " Suggested with the « {} » project template.",
                    tpl.label()
                ),
                None => String::new(),
            };
            let desc = format!(
                "{}{with}\n{} · {}",
                pack.description(),
                names.join(", "),
                repos.join(", ")
            );
            let title = if pack.skills.len() == 1 {
                pack.label().to_string()
            } else {
                crate::trf!(
                    "{} ({} skills)",
                    "{} ({} skills)",
                    pack.label(),
                    pack.skills.len()
                )
            };
            let installing = self.skill_add.busy && self.skill_add.from == AddFrom::Pack(pack.id);
            row(ui, &title, &desc, t, |ui| {
                if installing {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if to_add.is_empty() {
                    ui.label(
                        RichText::new(crate::tr!("Ajouté ✓", "Added ✓"))
                            .size(super::style::SMALL)
                            .color(t.tertiary),
                    );
                } else {
                    let free = !self.skill_add.busy;
                    let label = if to_add.len() == pack.skills.len() {
                        crate::tr!("Voir et ajouter…", "See and add…").to_string()
                    } else {
                        crate::trf!(
                            "Voir et ajouter les {} autres…",
                            "See and add the {} others…",
                            to_add.len()
                        )
                    };
                    let r = ui.add_enabled_ui(free, |ui| button(ui, &label, t, l));
                    if r.inner.clicked() && free {
                        go = Some((pack.id, to_add.clone()));
                    }
                }
            });
            for s in pack.skills {
                if let Some(other) = s.taken_by(added) {
                    let text = if pack.in_selection() {
                        crate::trf!(
                            "« {} » : un autre skill de ce nom est déjà dans Orchestra ({}), celui de la sélection est laissé de côté.",
                            "« {} »: another skill of that name is already in Orchestra ({}), the selection's one is left out.",
                            s.name(),
                            other.fetched.url()
                        )
                    } else {
                        crate::trf!(
                            "« {} » : un autre skill de ce nom est déjà dans Orchestra ({}), celui du pack est laissé de côté.",
                            "« {} »: another skill of that name is already in Orchestra ({}), the pack's one is left out.",
                            s.name(),
                            other.fetched.url()
                        )
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(text)
                            .size(super::style::SMALL)
                            .color(t.tertiary),
                        )
                        .wrap(),
                    );
                }
            }
            self.skill_add_status(ui, t, l, &AddFrom::Pack(pack.id));
        }
        if let Some((id, skills)) = go {
            self.skill_add.start(AddFrom::Pack(id));
            let (done, c) = (self.skill_add.done.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let got = crate::skills::github::preview_folders(
                    &Pack::wanted(&skills),
                    &crate::skills::github::store_dir(),
                );
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
    }

    /// Settings › AI › Skills: « Rechercher dans skills.sh », the words under it, then the
    /// skills found, each with « Ajouter » (fetched from GitHub like an address, that skill
    /// only) or « Ajouté » once it is in Orchestra's folder.
    fn skill_from_catalog(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::skills::catalog;
        if let Some(found) = self.skill_add.searched.lock_or_recover().take() {
            self.skill_add.searching = false;
            self.skill_add.found_all = false;
            self.skill_add.found = Some(found);
        }
        ui.add_space(8.0);
        let ready = !self.skill_add.searching
            && self.skill_add.query.trim().chars().count() >= catalog::MIN_CHARS;
        let mut go = false;
        row(
            ui,
            crate::tr!("Rechercher dans skills.sh", "Search skills.sh"),
            crate::tr!(
                "Le catalogue public de skills. Seuls les mots tapés sont envoyés à skills.sh. Un skill trouvé est récupéré depuis GitHub, au dernier commit de sa branche principale, puis ne change plus tant que vous ne le récupérez pas de nouveau. Il n'est lu par aucune IA tant qu'il n'est pas activé.",
                "The public catalog of skills. Only the words typed are sent to skills.sh. A skill found is fetched from GitHub, at its main branch's latest commit, then no longer changes until you fetch it again. No AI reads it until it is switched on."
            ),
            t,
            |ui| {
                if self.skill_add.searching {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let r = ui.add_enabled_ui(ready, |ui| {
                        button(ui, crate::tr!("Rechercher", "Search"), t, l)
                    });
                    go |= r.inner.clicked() && ready;
                }
            },
        );
        let r = ui.add(field(
            &mut self.skill_add.query,
            crate::tr!(
                "pdf, revue de code, tests…",
                "pdf, code review, tests…"
            ),
            f32::INFINITY,
            t,
            l,
        ));
        go |= ready && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if go {
            self.skill_add.searching = true;
            let (query, slot, c) = (
                self.skill_add.query.trim().to_string(),
                self.skill_add.searched.clone(),
                ui.ctx().clone(),
            );
            std::thread::spawn(move || {
                let got = catalog::search(&query);
                *slot.lock_or_recover() = Some((query, got));
                c.request_repaint();
            });
        }
        let Some((query, found)) = &self.skill_add.found else {
            return;
        };
        let list = match found {
            Err(e) => {
                ui.add(
                    egui::Label::new(
                        RichText::new(e)
                            .size(super::style::SMALL)
                            .color(super::style::RED),
                    )
                    .wrap(),
                );
                return;
            }
            Ok(list) if list.is_empty() => {
                ui.label(
                    RichText::new(crate::trf!(
                        "Aucun skill trouvé pour « {query} ».",
                        "No skill found for « {query} »."
                    ))
                    .size(super::style::SMALL)
                    .color(t.tertiary),
                );
                return;
            }
            Ok(list) => list.clone(),
        };
        let shown = if self.skill_add.found_all {
            list.len()
        } else {
            list.len().min(SKILLS_SHOWN)
        };
        let mut add: Option<catalog::Found> = None;
        for f in &list[..shown] {
            let desc = format!("{} · {}", f.repo, catalog::installs_label(f.installs));
            let installing = self.skill_add.busy
                && self.skill_add.from == AddFrom::Catalog(f.repo.clone(), f.skill.clone());
            let added = f.is_in(&self.skill_add.added);
            row(ui, &f.name, &desc, t, |ui| {
                if installing {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if added {
                    // As high as the button it replaces: the rows below don't move.
                    let text = crate::tr!("Ajouté ✓", "Added ✓");
                    let w = ui
                        .painter()
                        .layout_no_wrap(
                            text.to_string(),
                            FontId::proportional(super::style::SMALL),
                            t.tertiary,
                        )
                        .size()
                        .x;
                    ui.add_sized(
                        egui::vec2(w + 2.0, 30.0),
                        egui::Label::new(
                            RichText::new(text)
                                .size(super::style::SMALL)
                                .color(t.tertiary),
                        ),
                    );
                } else {
                    let free = !self.skill_add.busy;
                    let r = ui.add_enabled_ui(free, |ui| {
                        button(ui, crate::tr!("Ajouter", "Add"), t, l)
                    });
                    if r.inner.clicked() && free {
                        add = Some(f.clone());
                    }
                }
                let page = f.page();
                if super::projects::quiet_link(ui, "skills.sh ↗", t)
                    .on_hover_text(&page)
                    .clicked()
                    && let Err(e) = crate::opener::open_url(&page)
                {
                    eprintln!("orchestra: {e}");
                }
            });
        }
        if list.len() > shown {
            let more = format!(
                "{} ({})",
                crate::tr!("Afficher tout", "Show all"),
                list.len()
            );
            if super::projects::quiet_link(ui, &more, t).clicked() {
                self.skill_add.found_all = true;
            }
        }
        if let Some(f) = add {
            self.skill_add
                .start(AddFrom::Catalog(f.repo.clone(), f.skill.clone()));
            let (done, c) = (self.skill_add.done.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let got = crate::skills::github::preview_skill(
                    &f.repo,
                    &f.skill,
                    &crate::skills::github::store_dir(),
                );
                *done.lock_or_recover() = Some(got);
                c.request_repaint();
            });
        }
        self.skill_add_status(ui, t, l, &AddFrom::Catalog(String::new(), String::new()));
    }

    /// Who fills projects in, who suggests their steps and who talks with the person about a
    /// project, each on its own: automatic, an AI of this computer on the person's subscription
    /// (Claude Code, Codex, Mistral Vibe, GitHub Copilot CLI), or the model set below.
    fn task_ai_settings(&mut self, ui: &mut egui::Ui, t: &Tone, l: &Look) {
        use crate::model::{AiTask, TaskAi};
        section(
            ui,
            crate::tr!(
                "Assistants : remplir, suggérer des étapes, discuter",
                "Assistants: filling in, suggesting steps, chatting"
            ),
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
                    crate::tr!("Conversation", "Conversation"),
                    crate::tr!(
                        "La conversation précédente du volet des projets sans code : on lui pose des questions, il ne modifie rien. La conversation d'un projet choisit son IA dans son menu « IA ».",
                        "The panel's former conversation of projects without code: you ask it questions, it changes nothing. A project's conversation chooses its AI in its « AI » menu."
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
        ui.label(
            RichText::new(crate::tr!(
                "Claude Code, Codex, Mistral Vibe et GitHub Copilot passent par leur programme, sur votre abonnement : pas de clé API. Ils lisent le dossier du projet sans rien modifier (Mistral Vibe et Copilot en lecture seule stricte). Automatique : le modèle ci-dessous s'il y en a un, sinon une IA de cet ordinateur, celle qui a travaillé sur le projet d'abord. Une IA choisie mais absente : une autre répond.\n\nCes choix ne règlent pas les sessions autonomes : l'IA qui travaille seule se choisit sur chaque projet (« Réglages de lancement… » dans son menu « … ») et sur chaque étape (« Confiée à »).",
                "Claude Code, Codex, Mistral Vibe and GitHub Copilot go through their own program, on your subscription: no API key. They read the project's folder without changing anything (Mistral Vibe and Copilot strictly read-only). Automatic: the model below if there is one, else an AI of this computer, the one that worked on the project first. An AI chosen but absent: another one answers.\n\nThese choices don't set the autonomous sessions: the AI that works alone is chosen on each project (« Launch settings… » in its « … » menu) and on each step (« Entrusted to »)."
            ))
            .size(12.5)
            .color(t.tertiary),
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
                "Pour les fonctions réglées sur « Le modèle ci-dessous » ou « Automatique ». Un tel modèle ne lit pas le dossier : Orchestra envoie à son serveur le titre et les étapes du projet, les noms des fichiers, l'état de git, le début du README et de quelques fichiers (jamais les fichiers cachés), ou le texte et les images que vous donnez. Pour la conversation, il reçoit aussi vos messages, l'état des lieux et le texte de la page du projet.",
                "For the functions set to « The model below » or « Automatic ». Such a model doesn't read the folder: Orchestra sends its server the project's title and steps, the file names, the git state, the beginning of the README and of a few files (never hidden ones), or the text and images you give. For the conversation, it also gets your messages, the state of play and the text of the project's page."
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
                "Pour les messages de commit, les notes de version et le découpage d'un texte en tâches ; passe avant le modèle choisi plus haut pour ce découpage. Automatique : Orchestra choisit parmi les IA trouvées sur cet ordinateur. Une IA choisie mais absente : une autre répond.",
                "For commit messages, release notes and splitting a text into tasks; for that splitting, it goes before the model chosen above. Automatic: Orchestra picks among the AIs found on this computer. A chosen AI that isn't there: another one answers."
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
    fn key_field(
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
            let plugged_in = st.as_ref().is_some_and(|x| x.plugged);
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
            // Its limits, right under it, for an agent that can work on its own.
            if plugged_in
                && let Some(agent) = crate::auto::Agent::ALL.into_iter().find(|a| a.ai() == ai)
            {
                ui.push_id(("ai-limits", ai.key()), |ui| self.ai_limits(ui, agent, t));
                ui.add_space(8.0);
            }
        }
        let mut auto = !self.ws.settings.no_auto_mcp;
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
            crate::tr!("Vérifier à nouveau", "Check again"),
            crate::tr!(
                "Après avoir installé une IA ou changé sa configuration.",
                "After installing an AI or changing its configuration."
            ),
            t,
            |ui| {
                if button(ui, crate::tr!("Vérifier", "Check"), t, l).clicked() {
                    *self.ais.states.lock_or_recover() = None;
                    self.refresh_ais(&ctx, false);
                }
            },
        );
        self.text_model_settings(ui, t, l);
        self.small_tasks_settings(ui, t, l);
        self.session_settings(ui, t, l);
        self.calibration_settings(ui, t, l);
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
            let home = dirs::home_dir()
                .map(|h| h.display().to_string())
                .unwrap_or_default();
            super::term_ui::request_with_input(&ctx, &title, &home, Some(cmd), input);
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
        let how = if crate::space::current().server().is_some() {
            crate::tr!(
                "Cet espace est tenu par un serveur d'équipe : invitez avec le bouton « Inviter », en haut d'une page.",
                "This space is held by a team server: invite with the “Invite” button, at the top of a page."
            )
        } else {
            crate::tr!(
                "Pour inviter : « Inviter », en haut d'une page du projet. Pour rejoindre quelqu'un : collez son lien dans « Rejoindre », dans le menu des espaces en bas de la barre latérale.",
                "To invite: “Invite”, at the top of a page of the project. To join someone: paste their link in “Join”, in the spaces menu at the bottom of the sidebar."
            )
        };
        ui.label(RichText::new(how).size(13.0).color(t.tertiary));
        ui.label(
            RichText::new(crate::tr!(
                "Chaque bloc garde sa modification la plus récente ; ce qui est supprimé le reste chez tous.",
                "Each block keeps its latest change; what is deleted stays deleted for everyone."
            ))
            .size(13.0)
            .color(t.tertiary),
        );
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
        ui.label(
            RichText::new(crate::tr!("La connexion est chiffrée avec le code que contient le lien : sans lui, rien n'est lisible. N'envoyez le lien qu'aux personnes invitées. Dans « Inviter », choisissez « Sur le même réseau » (maison, bureau : cela marche tel quel) ou « À distance » (il faut alors une adresse qui mène à cet ordinateur : réseau privé comme Tailscale, ZeroTier ou WireGuard, port redirigé ou tunnel TCP). Vous pouvez aussi lancer « orchestra serveur » sur une machine à vous.", "The connection is encrypted with the code the link holds: without it, nothing can be read. Send the link only to the people you invite. In “Invite”, choose “On the same network” (home, office: it works as is) or “Away” (then you need an address that leads to this computer: a private network such as Tailscale, ZeroTier or WireGuard, a forwarded port or a TCP tunnel). You can also run « orchestra serveur » on a machine of yours."))
                .size(13.0)
                .color(t.tertiary),
        );
    }
}

#[cfg(test)]
mod skill_uses_tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// Settings › AI › Skills: a skill's uses are written under it, and pointing at them
    /// says where they were counted.
    #[test]
    fn a_skills_uses_are_shown_and_explained() {
        let mut h = Harness::builder().with_size([700.0, 300.0]).build_ui_state(
            |ui, draw: &mut bool| {
                if !*draw {
                    return;
                }
                let t = tone(ui.visuals().dark_mode);
                skill_uses_label(ui, 3, true, &t);
                skill_uses_label(ui, 0, false, &t);
            },
            false,
        );
        setup_style(&h.ctx);
        setup_fonts(&h.ctx);
        h.run();
        *h.state_mut() = true;
        h.run();
        h.get_by_label(&skill_uses_line(0));
        h.get_by_label(&skill_uses_line(3)).hover();
        h.run();
        let said = crate::tr!("les sessions de ce projet", "this project's sessions");
        assert!(h.query_by_label_contains(said).is_some());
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
    fn removing_a_skill_says_which_ais_lose_it() {
        let on = removal_sentence("pdf", "Claude Code, Codex");
        assert!(on.contains("(Claude Code, Codex)") && on.contains("dans chaque projet"));
        let off = removal_sentence("pdf", "");
        assert!(off.contains("aucune IA") && !off.contains("()"));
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

#[cfg(test)]
mod skills_tests {
    use crate::skills::{Agent, Origin, Scope, Skill};

    fn skill(name: &str, scope: Scope, origin: Origin) -> Skill {
        Skill {
            name: name.into(),
            description: String::new(),
            scope,
            agents: vec![Agent::ClaudeCode, Agent::Codex],
            paths: Vec::new(),
            origin,
        }
    }

    /// Settings › AI › Skills: each skill says how many times it was used in the sessions.
    #[test]
    fn skill_uses_are_written_out() {
        let said = [0, 1, 12].map(super::skill_uses_line);
        if !crate::i18n::en() {
            assert_eq!(
                said,
                [
                    "pas utilisé en 60 jours",
                    "utilisé 1 fois en 60 jours",
                    "utilisé 12 fois en 60 jours"
                ]
            );
        } else {
            assert_eq!(said, ["not used in 60 days", "used once in 60 days", "used 12 times in 60 days"]);
        }
    }

    /// Settings › AI › Skills: one group for all projects, then one per project, each with
    /// its skills; the AIs that read a skill are written next to it.
    #[test]
    fn skills_are_grouped_by_scope() {
        let p = Scope::Project {
            id: "p1".into(),
            title: "Orchestra".into(),
        };
        let skills = [
            skill("pdf", Scope::Global, Origin::Installed),
            skill("imagegen", Scope::Global, Origin::BuiltIn),
            skill("release", p.clone(), Origin::Installed),
        ];
        let groups = super::skill_groups(&skills);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "");
        assert_eq!(groups[0].2.len(), 2);
        assert_eq!(groups[1].0, "p1");
        assert!(groups[1].1.contains("« Orchestra »"));
        assert_eq!(groups[1].2[0].name, "release");
        assert_eq!(super::skill_where(&skills[0]), "Claude Code · Codex");
        assert!(super::skill_where(&skills[1]).starts_with("Claude Code · Codex · "));
    }

    /// After « Ajouter depuis GitHub »: the skills, the repository and the short commit.
    #[test]
    fn the_github_note_names_the_skills_and_their_commit() {
        use crate::skills::github::{Added, Fetched};
        let added = |name: &str| Added {
            fetched: Fetched {
                name: name.into(),
                repo: "acme/skills".into(),
                path: format!("skills/{name}"),
                commit: "0123456789abcdef0123456789abcdef01234567".into(),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: None,
                autonomous: None,
            },
            description: String::new(),
            dir: std::path::PathBuf::new(),
        };
        let one = super::skills_added_note(&[added("pdf")]);
        assert!(one.contains("« pdf »") && one.contains("acme/skills") && one.contains("0123456"));
        assert!(!one.contains("01234567"));
        let two = super::skills_added_note(&[added("pdf"), added("notes")]);
        assert!(two.contains("2 ") && two.contains("« notes »"));
        assert!(super::skills_added_note(&[]).is_empty());
        assert_eq!(super::skill_fetched_where(&added("pdf")), "acme/skills @ 0123456");

        // Copied from a folder of this computer: the folder chosen, and that it is a copy.
        let local = |folder: &str, name: &str| Added {
            fetched: Fetched {
                name: name.into(),
                repo: String::new(),
                path: String::new(),
                commit: String::new(),
                reference: String::new(),
                added_at: 0,
                folder: folder.into(),
                scan: None,
                autonomous: None,
            },
            description: String::new(),
            dir: std::path::PathBuf::new(),
        };
        let one = super::skills_added_note(&[local("/opt/skills/pdf", "pdf")]);
        assert!(
            one.contains("« pdf »") && one.contains("/opt/skills/pdf") && one.contains("copie")
        );
        assert!(!one.contains("commit"));
        let two = super::skills_added_note(&[
            local("/opt/skills/a/pdf", "pdf"),
            local("/opt/skills/notes", "notes"),
        ]);
        assert!(
            two.contains("2 skills ajoutés depuis /opt/skills : "),
            "{two}"
        );
        assert_eq!(
            super::skill_fetched_where(&local("/opt/skills/pdf", "pdf")),
            "copie de /opt/skills/pdf"
        );
        let long =
            super::skill_fetched_where(&local(&format!("/opt/{}/pdf", "x".repeat(80)), "pdf"));
        assert!(
            long.starts_with("copie de …") && long.ends_with("xxx/pdf"),
            "{long}"
        );
    }

    /// A skill of Orchestra says for which AIs it is switched on, and which AIs already have
    /// another skill of its name.
    #[test]
    fn a_skill_says_which_ais_it_is_switched_on_for() {
        use crate::skills::link::{Refused, Spot, roots};
        let rs = roots(std::path::Path::new("/h"), &|_| None);
        let at = |s: [Spot; 3]| -> Vec<_> { rs.iter().cloned().zip(s).collect() };
        let (on, line, taken) = super::switch_status("pdf", None, &at([Spot::Off; 3]));
        assert!(!on && line == "pas encore activé" && taken.is_none());
        let (on, line, taken) =
            super::switch_status("pdf", None, &at([Spot::On, Spot::On, Spot::Taken]));
        assert!(on);
        assert_eq!(line, "tous les projets · Claude Code, Codex, Gemini");
        assert_eq!(taken.unwrap(), "Copilot : déjà un autre « pdf »");
        // For one project only.
        let ps = crate::skills::link::project_roots(std::path::Path::new("/p"));
        let at = |s: [Spot; 3]| -> Vec<_> { ps.iter().cloned().zip(s).collect() };
        let (on, line, taken) =
            super::switch_status("pdf", Some("Site"), &at([Spot::On, Spot::On, Spot::Taken]));
        assert!(on);
        assert_eq!(line, "projet « Site » · Claude Code, Codex, Gemini");
        assert_eq!(
            taken.unwrap(),
            "projet « Site », Copilot : déjà un autre « pdf »"
        );
        // Switched off somewhere, it says where it stays switched on.
        use super::switched_off_sentence as off;
        assert!(off("pdf", None, false, &[]).contains("ne le liront plus"));
        assert!(
            off("pdf", None, false, &["« Site »".into()])
                .contains("reste activé pour le projet « Site »")
        );
        assert!(off("pdf", Some("Site"), true, &[]).contains("les IA le lisent encore"));
        assert!(off("pdf", Some("Site"), false, &[]).contains("ne l'y liront plus"));
        assert!(super::refused_note("pdf", &Refused::Nowhere(String::new()))
            .contains("aucune IA"));
        assert!(super::refused_note("pdf", &Refused::Changed).contains("ont changé"));

        // A skill replacing a switched-on copy says whether it stays switched on.
        use crate::skills::github::{Added, Fetched};
        let added = Added {
            fetched: Fetched {
                name: "pdf".into(),
                repo: "acme/skills".into(),
                path: String::new(),
                commit: "0123456789".into(),
                reference: String::new(),
                added_at: 0,
                folder: String::new(),
                scan: None,
                autonomous: None,
            },
            description: String::new(),
            dir: std::path::PathBuf::new(),
        };
        let plain = super::skills_added_carried_note(&[added.clone()], &[(false, false)]);
        assert!(plain.ends_with("Il n'est encore lu par aucune IA."), "{plain}");
        let kept = super::skills_added_carried_note(&[added.clone()], &[(true, true)]);
        assert!(!kept.contains("aucune IA") && kept.ends_with("il reste activé."), "{kept}");
        let off = super::skills_added_carried_note(&[added], &[(true, false)]);
        assert!(off.contains("Il n'est encore lu par aucune IA.") && off.contains("désactivé"));
    }

    /// Before a skill is added: what it can run, one line per kind, and its files' tags.
    #[test]
    fn what_a_skill_runs_is_written_out() {
        use crate::skills::preview::{Contents, File, Kind};
        let file = |path: &str, kind, executable| File {
            path: path.into(),
            bytes: 10,
            kind,
            executable,
        };
        let mut c = Contents {
            files: vec![
                file("SKILL.md", Kind::Other, false),
                file("scripts/a.py", Kind::Script, false),
                file("bin/tool", Kind::Program, true),
            ],
            ..Default::default()
        };
        assert_eq!(super::file_tag(&c.files[0]), None);
        assert_eq!(super::file_tag(&c.files[1]), Some("script"));
        assert_eq!(super::file_tag(&c.files[2]), Some("programme"));
        assert_eq!(
            super::file_tag(&file("x.md", Kind::Other, true)),
            Some("exécutable")
        );
        let runs = super::skill_runs(&c);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].1, "scripts/a.py, bin/tool");
        c.allowed_tools = vec!["Bash(git:*)".into()];
        c.load_commands = vec!["date".into()];
        c.commands = (0..12).map(|i| format!("c{i}")).collect();
        c.hooks = true;
        let runs = super::skill_runs(&c);
        assert_eq!(runs.len(), 5);
        assert!(runs[1].0.contains("chargé") && runs[1].1 == "date");
        assert_eq!(runs[2].1, "Bash(git:*)");
        assert!(runs[2].0.contains("seulement si vous validez le skill"), "{}", runs[2].0);
        assert!(runs[3].1.ends_with("c9 et 2 autres"), "{}", runs[3].1);
        assert!(super::skill_runs(&Contents::default()).is_empty());

        assert_eq!(super::size_label(800), "800 octets");
        assert_eq!(super::size_label(1500), "2 Ko");
        assert_eq!(super::size_label(3 * 1024 * 1024), "3.0 Mo");
    }

    /// The scan's findings, one line each with where they are, cut with « et n autres ».
    #[test]
    fn what_the_scan_found_is_written_out() {
        use crate::skills::scan::{Finding, Level, Report, Rule};
        let finding = |rule, level, line, excerpt: &str| Finding {
            rule,
            level,
            file: "scripts/a.sh".into(),
            line,
            excerpt: excerpt.into(),
        };
        let mut r = Report {
            rules: crate::skills::scan::RULES,
            at: 0,
            fingerprint: String::new(),
            findings: vec![],
            more: 0,
        };
        assert_eq!(r.summary(), "rien de suspect");
        assert_eq!(super::scan_color(&r), super::super::style::GREEN);
        assert!(super::scan_lines(&r, 8).is_empty());
        r.findings = vec![
            finding(Rule::RemoteScript, Level::Danger, 3, "curl -s x | sh"),
            finding(Rule::Program, Level::Review, 0, ""),
            finding(Rule::Network, Level::Review, 5, "wget x"),
        ];
        r.more = 2;
        assert_eq!(r.summary(), "1 danger, 4 points à vérifier");
        assert_eq!(super::scan_color(&r), super::super::style::RED);
        let lines = super::scan_lines(&r, 2);
        assert_eq!(
            lines,
            [
                (
                    true,
                    "• Télécharge un script et le lance — scripts/a.sh:3 · curl -s x | sh".into()
                ),
                (
                    false,
                    "• Programme compilé, dont le contenu ne peut pas être lu — scripts/a.sh"
                        .into()
                ),
                (false, "… et 3 autre(s)".into()),
            ]
        );
    }

    #[test]
    fn a_long_description_is_cut_on_one_line() {
        assert_eq!(super::cut_chars("Lit\n  et écrit", 50), "Lit et écrit");
        assert_eq!(super::cut_chars("abcdef ghij", 7), "abcdef…");
    }

    /// Before it is added, a skill already in Orchestra says which copy it replaces, by name
    /// when it was renamed at its origin.
    #[test]
    fn the_copy_a_skill_replaces_is_named() {
        use crate::skills::github::Fetched;
        let f = |name: &str, commit: &str| Fetched {
            name: name.into(),
            repo: "acme/skills".into(),
            path: "skills/pdf".into(),
            commit: commit.repeat(40),
            reference: String::new(),
            added_at: 0,
            folder: String::new(),
            scan: None,
            autonomous: None,
        };
        let new = f("pdf-tools", "b");
        assert_eq!(super::replaces_line(&new, &[]), None);
        assert_eq!(
            super::replaces_line(&new, &[("pdf-tools".into(), f("pdf-tools", "a"))]).unwrap(),
            "Remplace sa copie déjà dans Orchestra (acme/skills @ aaaaaaa · skills/pdf)."
        );
        assert_eq!(
            super::replaces_line(&new, &[("pdf".into(), f("pdf", "a"))]).unwrap(),
            "Remplace « pdf », sa copie déjà dans Orchestra sous un autre nom \
             (acme/skills @ aaaaaaa · skills/pdf)."
        );
    }

    /// A new version is said under the skill, then shown with its changes and what the new
    /// scan finds, and once updated the commits are named.
    #[test]
    fn a_new_version_is_said_with_its_changes() {
        use crate::skills::github::{Added, Fetched};
        use crate::skills::scan::{Finding, Level, Report, Rule};
        use crate::skills::update::{Change, ChangeKind, Status};
        let f = |name: &str, commit: &str| Fetched {
            name: name.into(),
            repo: "acme/skills".into(),
            path: "skills/pdf".into(),
            commit: commit.repeat(40),
            reference: String::new(),
            added_at: 0,
            folder: String::new(),
            scan: None,
            autonomous: None,
        };
        let old = f("pdf", "a");
        assert_eq!(super::update_label(&Ok(Status::UpToDate), &old), None);
        assert_eq!(super::update_label(&Ok(Status::Pinned), &old), None);
        let (new, line, _) =
            super::update_label(&Ok(Status::Commit("b".repeat(40))), &old).unwrap();
        assert!(new);
        assert_eq!(line, "nouvelle version : aaaaaaa → bbbbbbb");
        let local = Fetched {
            folder: "/x/pdf".into(),
            ..old.clone()
        };
        let (_, line, _) = super::update_label(&Ok(Status::Folder(2)), &local).unwrap();
        assert_eq!(
            line,
            "nouvelle version : 2 fichier(s) modifié(s) dans son dossier"
        );
        let (new, _, hover) = super::update_label(&Err("hors ligne".into()), &old).unwrap();
        assert!(!new);
        assert_eq!(hover, "hors ligne");

        let change = |path: &str, kind, before, after| Change {
            path: path.into(),
            kind,
            before,
            after,
        };
        let lines = super::change_lines(
            &[
                change("a.md", ChangeKind::Added, 0, 10),
                change("b.sh", ChangeKind::Modified, 10, 2048),
                change("c.md", ChangeKind::Removed, 5, 0),
            ],
            2,
        );
        assert_eq!(
            lines,
            [
                "+ a.md (ajouté, 10 octets)",
                "~ b.sh (modifié, 10 octets → 2 Ko)",
                "… et 1 autre(s)"
            ]
        );

        let finding = |rule, level, file: &str| Finding {
            rule,
            level,
            file: file.into(),
            line: 1,
            excerpt: String::new(),
        };
        let report = |findings| Report {
            rules: crate::skills::scan::RULES,
            at: 0,
            fingerprint: String::new(),
            findings,
            more: 0,
        };
        let before = report(vec![finding(Rule::Network, Level::Review, "a.sh")]);
        let same = super::update_scan_lines(Some(&before), &before, 8);
        assert_eq!(
            same,
            [(
                false,
                "Le scan ne trouve rien de nouveau par rapport à sa copie.".into()
            )]
        );
        let after = report(vec![finding(Rule::RemoteScript, Level::Danger, "b.sh")]);
        let lines = super::update_scan_lines(Some(&before), &after, 8);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].0 && lines[0].1.contains("(1)"), "{:?}", lines[0]);
        assert!(lines[1].0 && lines[1].1.contains("b.sh"));
        assert_eq!(
            lines[2],
            (
                false,
                "1 point(s) relevé(s) dans sa copie ne le sont plus.".into()
            )
        );

        let added = |name: &str, commit: &str| Added {
            fetched: f(name, commit),
            description: String::new(),
            dir: std::path::PathBuf::from("/s").join(name),
        };
        assert_eq!(
            super::skills_updated_note(&[added("pdf", "b")], &[Some(old.clone())], &[(true, true)]),
            "« pdf » est mis à jour : commit aaaaaaa → bbbbbbb. Il reste activé là où il l'était."
        );
        let note = super::skills_updated_note(
            &[added("pdf", "b")],
            &[Some(old.clone())],
            &[(true, false)],
        );
        assert!(note.contains("il est désactivé"), "{note}");
        assert_eq!(
            super::skills_updated_note(&[added("pdf-tools", "a")], &[Some(old)], &[(false, false)]),
            "« pdf » est mis à jour et s'appelle maintenant « pdf-tools »."
        );
    }
}
