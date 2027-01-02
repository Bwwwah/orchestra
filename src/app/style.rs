//! The app's visual vocabulary in one place: the few colours that carry a meaning, the text
//! sizes, and the three kinds of button. Screens take them from here instead of writing
//! their own RGB values and button styles, so the same thing looks the same everywhere.
//!
//! Colours: one accent (blue) for the action that matters on a screen and for links; green
//! for what runs or is done; orange for what needs a look; red for errors and dangers. The
//! greys come from the theme (`Tone`).
//!
//! Buttons, by weight:
//! - `primary`: filled accent; one per screen or card at most, the action it is about.
//! - `secondary`: framed, neutral; the other actions.
//! - `quiet`: text only, grey; actions one rarely needs (clear, mark as read…).

use super::*;

/// The accent: the screen's main action, links, a selected choice.
pub const BLUE: Color32 = Color32::from_rgb(35, 131, 226);
/// Running, done, healthy.
pub const GREEN: Color32 = Color32::from_rgb(68, 131, 97);
/// Needs a look: a warning, a question waiting.
pub const ORANGE: Color32 = Color32::from_rgb(217, 115, 13);
/// Errors, dangers, destructive actions.
pub const RED: Color32 = Color32::from_rgb(224, 62, 62);
/// Height of the head's pills (branch, status): fixed, so they line up whatever the
/// platform's fonts (Segoe UI's lines are taller than SF's or the monospace font's).
pub const PILL_H: f32 = 24.0;

/// AI-made content (state of play, suggestions).
pub const PURPLE: Color32 = Color32::from_rgb(144, 101, 176);
/// Claude's own colour (its sessions, its tile).
pub const CORAL: Color32 = Color32::from_rgb(204, 120, 92);

/// Text sizes: page titles, card or section titles, body, small print.
pub const TITLE: f32 = 30.0;
pub const HEADING: f32 = 16.0;
pub const BODY: f32 = 14.0;
pub const SMALL: f32 = 12.5;

/// Height of a regular button.
pub const BUTTON_H: f32 = 30.0;

/// The typefaces, embedded in the program (SIL OFL
/// 1.1, licences in `assets/fonts`): Space Grotesk 600 for titles, Inter for text, JetBrains
/// Mono for code and the terminal. They are named families next to the system font's
/// (`semibold`, `bold`), which the windows without `skin` keep.
#[allow(dead_code)] // the redesign's screens use them as they land
pub mod typo {
    use eframe::egui::{
        FontData, FontDefinitions, FontFamily, FontId,
        epaint::text::{FontTweak, VariationCoords},
    };
    use std::sync::Arc;

    /// Sizes: a screen's title, a card's title (15 to 18), body text, a caption.
    pub const SCREEN_TITLE: f32 = 32.0;
    pub const CARD_TITLE: f32 = 16.0;
    pub const TEXT: f32 = 14.0;
    pub const CAPTION: f32 = 12.0;

    const TITLE_FAMILY: &str = "title";
    const REGULAR_FAMILY: &str = "text";
    const MEDIUM_FAMILY: &str = "text-medium";
    const SEMIBOLD_FAMILY: &str = "text-semibold";
    const CODE_FAMILY: &str = "code";

    static SPACE_GROTESK: &[u8] = include_bytes!("../../assets/fonts/SpaceGrotesk.ttf");
    static INTER: &[u8] = include_bytes!("../../assets/fonts/Inter.ttf");
    static JETBRAINS_MONO: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono.ttf");

    /// A title: Space Grotesk, 600.
    pub fn title(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(TITLE_FAMILY.into()))
    }

    /// Body text: Inter, 400.
    pub fn text(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(REGULAR_FAMILY.into()))
    }

    /// Inter, 500: a label, a tab.
    pub fn medium(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(MEDIUM_FAMILY.into()))
    }

    /// Inter, 600: a name, a counter, a button.
    pub fn semibold(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(SEMIBOLD_FAMILY.into()))
    }

    /// Code and the terminal: JetBrains Mono, 400.
    pub fn code(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(CODE_FAMILY.into()))
    }

    /// Adds the five families to `fonts`. `fallback` (fonts already there) comes after each
    /// of them, for the symbols and scripts they lack.
    pub(in crate::app) fn install(fonts: &mut FontDefinitions, fallback: &[String]) {
        let weight = |w: f32| FontTweak {
            coords: VariationCoords::new([(b"wght", w)]),
            ..Default::default()
        };
        let faces: [(&str, &'static [u8], f32); 5] = [
            (TITLE_FAMILY, SPACE_GROTESK, 600.0),
            (REGULAR_FAMILY, INTER, 400.0),
            (MEDIUM_FAMILY, INTER, 500.0),
            (SEMIBOLD_FAMILY, INTER, 600.0),
            (CODE_FAMILY, JETBRAINS_MONO, 400.0),
        ];
        for (name, bytes, w) in faces {
            fonts.font_data.insert(
                name.into(),
                Arc::new(FontData::from_static(bytes).tweak(weight(w))),
            );
            let mut list = vec![name.to_string()];
            list.extend(fallback.iter().cloned());
            fonts.families.insert(FontFamily::Name(name.into()), list);
        }
    }
}

/// The app's colours, dark only. Its screens take
/// every colour from here; the constants above are for the windows without `skin`.
#[allow(dead_code)] // the redesign's screens use them as they land
pub mod palette {
    use eframe::egui::Color32;

    /// Behind everything.
    pub const BG: Color32 = Color32::from_rgb(0x0F, 0x10, 0x12);
    /// Behind the navigation column.
    pub const SIDE: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
    /// Behind the cards of a team's column.
    pub const COLUMN: Color32 = Color32::from_rgb(0x13, 0x14, 0x18);
    /// A card, a panel, a field.
    pub const CARD: Color32 = Color32::from_rgb(0x17, 0x18, 0x1C);
    /// A card under the pointer.
    pub const CARD_HOVER: Color32 = Color32::from_rgb(0x1A, 0x1B, 0x20);
    /// Card borders and separators.
    pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x27, 0x2D);
    /// Raised over a card: a person's chip, the chosen part of a segmented group.
    pub const RAISED: Color32 = Color32::from_rgb(0x2A, 0x2B, 0x31);
    /// A button that isn't the main action, and its border.
    pub const BUTTON: Color32 = Color32::from_rgb(0x1E, 0x1F, 0x24);
    pub const BUTTON_BORDER: Color32 = Color32::from_rgb(0x2E, 0x2F, 0x36);
    /// A menu's panel, its border and separators, and its row under the pointer.
    pub const MENU: Color32 = Color32::from_rgb(0x1C, 0x1D, 0x22);
    pub const MENU_BORDER: Color32 = Color32::from_rgb(0x34, 0x35, 0x3D);
    pub const MENU_HOVER: Color32 = Color32::from_rgb(0x2A, 0x2B, 0x32);

    /// Titles and body text.
    pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEF);
    /// Secondary text: descriptions, labels.
    pub const TEXT_SECOND: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xAA);
    /// Faint text: dates, hints, captions.
    pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x93);

    /// The accent: main action, selection, counters, AI content.
    pub const ACCENT: Color32 = Color32::from_rgb(0x8B, 0x7C, 0xF6);
    /// The words of the main button, on the accent.
    pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0F, 0x10, 0x12);
    /// The accent as text or an icon on a dark fill.
    pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0xB4, 0xA9, 0xFF);
    /// Behind the choice made among several, and behind the light accent.
    pub const ACCENT_FILL: Color32 = Color32::from_rgb(0x24, 0x1F, 0x3D);
    /// The border of a button filled so.
    pub const ACCENT_EDGE: Color32 = Color32::from_rgb(0x5B, 0x4D, 0xB0);
    /// Behind the chosen card among several full width ones, whose words stay readable.
    pub const CHOSEN_CARD: Color32 = Color32::from_rgb(0x1F, 0x1B, 0x33);
    /// Behind the row chosen among those of a card.
    pub const CHOSEN_ROW: Color32 = Color32::from_rgb(0x1C, 0x19, 0x30);
    /// Behind what an AI says or asks, full width: a question waiting, a recommendation.
    pub const AI_CARD: Color32 = Color32::from_rgb(0x1A, 0x17, 0x29);
    /// The border of such a card, and the rows of what it proposes.
    pub const AI_BORDER: Color32 = Color32::from_rgb(0x3A, 0x32, 0x60);
    /// The field of the dashboard's card.
    pub const AI_FIELD: Color32 = Color32::from_rgb(0x12, 0x11, 0x18);
    pub const AI_ROW: Color32 = Color32::from_rgb(0x22, 0x1E, 0x36);
    /// Behind a question of the person, in a conversation.
    pub const QUESTION: Color32 = Color32::from_rgb(0x24, 0x25, 0x2B);
    /// « Demander à l'IA » in the navigation column: its words, on `AI_CARD`, and what is
    /// behind them once its screen is open.
    pub const ASK: Color32 = Color32::from_rgb(0xD4, 0xCC, 0xFF);
    pub const ASK_ON: Color32 = Color32::from_rgb(0x2C, 0x26, 0x54);
    /// The border of the bar of the tasks selected, filled with `AI_ROW`.
    pub const SELECT_BORDER: Color32 = Color32::from_rgb(0x4A, 0x3F, 0x7A);

    /// The four teams, in the order of their flow.
    pub const TEAM_DESIGN: Color32 = Color32::from_rgb(0xF4, 0x72, 0xB6);
    pub const TEAM_DEV: Color32 = Color32::from_rgb(0x60, 0xA5, 0xFA);
    pub const TEAM_TESTS: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
    pub const TEAM_SECURITY: Color32 = Color32::from_rgb(0xF5, 0xA5, 0x24);

    /// A step's state: finished, blocked, sent back (by the Security team's veto).
    pub const DONE: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
    pub const BLOCKED: Color32 = Color32::from_rgb(0xF5, 0xA5, 0x24);
    pub const SENT_BACK: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);
    /// An action that deletes or stops something.
    pub const DANGER: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);
    /// Behind an orange icon, and behind a message saying something is done.
    pub const BLOCKED_FILL: Color32 = Color32::from_rgb(0x33, 0x27, 0x0F);
    pub const DONE_FILL: Color32 = Color32::from_rgb(0x14, 0x20, 0x1A);
    pub const DONE_BORDER: Color32 = Color32::from_rgb(0x1F, 0x3A, 0x2A);
    /// An alert's card, and its border.
    pub const ALERT_CARD: Color32 = Color32::from_rgb(0x21, 0x1B, 0x0E);
    pub const ALERT_BORDER: Color32 = Color32::from_rgb(0x4A, 0x3A, 0x14);
    /// Gone to an AI, which hasn't dealt with it yet.
    pub const SENT: Color32 = Color32::from_rgb(0x60, 0xA5, 0xFA);

    /// An AI's initials on its chip, and the dark fill of the same hue behind them. The mockup
    /// gives them for Claude and Codex; `ai` and `ai_fill` follow it for the others.
    pub const CLAUDE: Color32 = Color32::from_rgb(0xE8, 0x94, 0x6B);
    pub const CLAUDE_FILL: Color32 = Color32::from_rgb(0x2E, 0x21, 0x19);
    pub const CODEX: Color32 = Color32::from_rgb(0x60, 0xA5, 0xFA);
    pub const CODEX_FILL: Color32 = Color32::from_rgb(0x17, 0x23, 0x38);

    /// The colour of an AI's initials.
    pub fn ai(ai: crate::setup::Ai) -> Color32 {
        use crate::setup::Ai;
        match ai {
            Ai::ClaudeCode | Ai::ClaudeDesktop => CLAUDE,
            Ai::Codex => CODEX,
            // Its accent, lighter: too dark to be read on a dark fill.
            Ai::Copilot => Color32::from_rgb(0xA6, 0x81, 0xEC),
            other => {
                let (r, g, b) = other.accent();
                Color32::from_rgb(r, g, b)
            }
        }
    }

    /// What is behind initials in `ink`.
    pub fn ai_fill(ink: Color32) -> Color32 {
        match ink {
            CLAUDE => CLAUDE_FILL,
            CODEX => CODEX_FILL,
            other => BG.lerp_to_gamma(other, 0.16),
        }
    }
}

/// Gives `ui` and what is drawn in it our colours and typefaces, dark
/// whatever the theme: for a screen whose widgets also serve windows in the theme's colours (the
/// settings). They ask `skinned`, `hues` and `Faces::in_ui` which one they are in.
pub(super) fn skin(ui: &mut egui::Ui) {
    ui.set_style(ui.ctx().style_of(egui::Theme::Dark));
    let v = ui.visuals_mut();
    v.override_text_color = Some(palette::TEXT);
    v.weak_text_color = Some(palette::TEXT_SECOND);
    v.hyperlink_color = palette::ACCENT_LIGHT;
    v.selection.bg_fill = palette::ACCENT.gamma_multiply(0.35);
    v.panel_fill = palette::BG;
    v.window_fill = palette::CARD;
    v.window_stroke = egui::Stroke::new(1.0, palette::BORDER);
    v.extreme_bg_color = palette::CARD;
    v.faint_bg_color = palette::CARD;
    v.text_cursor.stroke.color = palette::TEXT;
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke.color = palette::BORDER;
    w.noninteractive.fg_stroke.color = palette::TEXT;
    for (state, fill) in [
        (&mut w.inactive, palette::BUTTON),
        (&mut w.hovered, palette::RAISED),
        (&mut w.active, palette::RAISED),
        (&mut w.open, palette::RAISED),
    ] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.bg_stroke = egui::Stroke::new(1.0, palette::BUTTON_BORDER);
        state.fg_stroke.color = palette::TEXT;
        state.corner_radius = egui::CornerRadius::same(8);
    }
    faces::Faces::in_ui(ui).apply(ui);
}

/// Whether `ui` was given our look by `skin`.
pub(super) fn skinned(ui: &egui::Ui) -> bool {
    ui.visuals().hyperlink_color == palette::ACCENT_LIGHT
}

/// The colours that carry a meaning, in the interface `ui` is drawn in.
pub(super) struct Hues {
    pub accent: Color32,
    pub green: Color32,
    pub orange: Color32,
    pub red: Color32,
}

pub(super) fn hues(ui: &egui::Ui) -> Hues {
    if skinned(ui) {
        Hues {
            accent: palette::ACCENT,
            green: palette::DONE,
            orange: palette::BLOCKED,
            red: palette::SENT_BACK,
        }
    } else {
        Hues {
            accent: BLUE,
            green: GREEN,
            orange: ORANGE,
            red: RED,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Primary,
    Secondary,
    Quiet,
}

/// The frame of a window asking or showing something over the page: a light veil behind it,
/// the theme's window colour and border, 12 px corners. `id` names the window; its content
/// sets its own width, then starts with `modal_title`.
pub(super) fn modal(id: &str, l: &super::settings::Look) -> egui::Modal {
    egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(Color32::from_black_alpha(100))
        .frame(
            egui::Frame::new()
                .fill(l.window)
                .stroke(egui::Stroke::new(1.0, l.border))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(22)),
        )
}

/// The title at the top of a `modal`.
pub(super) fn modal_title(ui: &mut egui::Ui, text: &str, t: &Tone) {
    ui.label(
        RichText::new(text)
            .font(semibold(HEADING + 2.0))
            .color(t.text),
    );
}

/// The screen's main action: filled accent, white text.
pub fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    button(ui, Kind::Primary, text)
}

/// Any other action: a neutral frame.
pub fn secondary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    button(ui, Kind::Secondary, text)
}

/// A rarely needed action: grey text, a soft background under the pointer.
pub fn quiet(ui: &mut egui::Ui, text: &str) -> egui::Response {
    button(ui, Kind::Quiet, text)
}

/// One button of the given kind; greyed out when the `ui` is disabled.
pub fn button(ui: &mut egui::Ui, kind: Kind, text: &str) -> egui::Response {
    button_min(ui, kind, text, 0.0)
}

/// `button`, at least `min_width` wide: buttons of a column that line up whatever they say.
pub fn button_min(ui: &mut egui::Ui, kind: Kind, text: &str, min_width: f32) -> egui::Response {
    let t = if skinned(ui) {
        super::settings::screen_look().0
    } else {
        tone(ui.visuals().dark_mode)
    };
    let enabled = ui.is_enabled();
    let faces = faces::Faces::in_ui(ui);
    let font = match kind {
        Kind::Primary => faces.strong(13.5),
        _ => faces.text(13.5),
    };
    let g = ui.painter().layout_no_wrap(text.to_string(), font, t.text);
    let pad = if kind == Kind::Quiet { 10.0 } else { 14.0 };
    let size = egui::vec2((g.size().x + 2.0 * pad).max(min_width), BUTTON_H);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let a = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered() && enabled, 0.14);
    let down = resp.is_pointer_button_down_on() && enabled;
    let r = if down { rect.shrink(1.0) } else { rect };
    let p = ui.painter();
    let (fill, stroke, color) = match (kind, enabled) {
        (Kind::Primary, true) => (
            BLUE.lerp_to_gamma(Color32::WHITE, 0.12 * a),
            egui::Stroke::NONE,
            Color32::WHITE,
        ),
        (Kind::Primary, false) => (t.fill, egui::Stroke::NONE, t.tertiary),
        (Kind::Secondary, en) => (
            t.hover.gamma_multiply(0.6 + 0.8 * a),
            egui::Stroke::new(1.0, t.border.lerp_to_gamma(t.tertiary, 0.5 * a)),
            if en { t.text } else { t.tertiary },
        ),
        (Kind::Quiet, en) => (
            t.hover.gamma_multiply(a),
            egui::Stroke::NONE,
            if en {
                t.secondary.lerp_to_gamma(t.text, a)
            } else {
                t.tertiary
            },
        ),
    };
    p.rect_filled(r, 8.0, fill);
    if stroke.width > 0.0 {
        p.rect_stroke(r, 8.0, stroke, egui::StrokeKind::Inside);
    }
    p.galley_with_override_text_color(r.center() - g.size() / 2.0, g, color);
    // Screen readers (and the tests) find it by its text.
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[cfg(test)]
mod palette_tests {
    use super::palette::*;
    use eframe::egui::Color32;

    fn hex(c: Color32) -> String {
        format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
    }

    #[test]
    fn the_palette_matches_the_mockup() {
        let want = [
            (BG, "#0F1012"),
            (SIDE, "#121316"),
            (CARD, "#17181C"),
            (CARD_HOVER, "#1A1B20"),
            (BORDER, "#26272D"),
            (RAISED, "#2A2B31"),
            (BUTTON, "#1E1F24"),
            (BUTTON_BORDER, "#2E2F36"),
            (MENU, "#1C1D22"),
            (MENU_BORDER, "#34353D"),
            (MENU_HOVER, "#2A2B32"),
            (DANGER, "#F87171"),
            (ON_ACCENT, "#0F1012"),
            (TEXT, "#ECECEF"),
            (TEXT_SECOND, "#A1A1AA"),
            (TEXT_FAINT, "#8A8A93"),
            (ACCENT, "#8B7CF6"),
            (ACCENT_LIGHT, "#B4A9FF"),
            (ACCENT_FILL, "#241F3D"),
            (ACCENT_EDGE, "#5B4DB0"),
            (CHOSEN_CARD, "#1F1B33"),
            (CHOSEN_ROW, "#1C1930"),
            (TEAM_DESIGN, "#F472B6"),
            (TEAM_DEV, "#60A5FA"),
            (TEAM_TESTS, "#4ADE80"),
            (TEAM_SECURITY, "#F5A524"),
            (DONE, "#4ADE80"),
            (BLOCKED, "#F5A524"),
            (SENT_BACK, "#F87171"),
            (SENT, "#60A5FA"),
            (CLAUDE, "#E8946B"),
            (CLAUDE_FILL, "#2E2119"),
            (CODEX, "#60A5FA"),
            (CODEX_FILL, "#172338"),
        ];
        for (c, h) in want {
            assert_eq!(hex(c), h);
        }
    }

    /// Relative luminance, as WCAG counts it.
    fn light(c: Color32) -> f32 {
        let part = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
    }

    /// Every AI's initials can be read on their dark fill.
    #[test]
    fn an_ai_is_readable_on_its_dark_fill() {
        use crate::setup::Ai;
        assert_eq!(ai_fill(ai(Ai::ClaudeCode)), CLAUDE_FILL);
        assert_eq!(ai_fill(ai(Ai::Codex)), CODEX_FILL);
        let inks = Ai::ALL.into_iter().map(ai).chain([ACCENT, TEXT_FAINT]);
        for ink in inks {
            let fill = ai_fill(ink);
            let contrast = (light(ink) + 0.05) / (light(fill) + 0.05);
            assert!(contrast >= 4.5, "{} on {}: {contrast}", hex(ink), hex(fill));
            assert!(light(fill) < 0.03, "{} isn't dark", hex(fill));
        }
    }
}

#[cfg(test)]
mod typo_tests {
    use super::typo;
    use eframe::egui::{self, Color32, FontId};

    /// The width of `text` in each of `fonts`, laid out by an egui that has the app's fonts.
    fn widths(text: &str, fonts: &[FontId]) -> Vec<f32> {
        let ctx = egui::Context::default();
        crate::app::setup_fonts(&ctx);
        let mut out = vec![];
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            ..Default::default()
        };
        // Two frames: the first one only loads the fonts.
        for _ in 0..2 {
            let mut full = ctx.run_ui(raw.clone(), |ui| {
                out = fonts
                    .iter()
                    .map(|f| {
                        ui.painter()
                            .layout_no_wrap(text.to_string(), f.clone(), Color32::WHITE)
                            .size()
                            .x
                    })
                    .collect();
            });
            full.textures_delta.clear();
        }
        out
    }

    #[test]
    fn the_three_typefaces_are_embedded_and_each_weight_is_its_own() {
        let text = "Sur quoi tu travailles ce matin ? Éàœ « 12 »";
        let w = widths(
            text,
            &[
                typo::text(14.0),
                typo::medium(14.0),
                typo::semibold(14.0),
                typo::title(14.0),
                typo::code(14.0),
                FontId::proportional(14.0),
            ],
        );
        let [regular, medium, semibold, title, code, system] = w[..] else {
            panic!()
        };
        // Heavier Inter is wider: the weight axis is applied, not one face three times.
        assert!(
            regular < medium && medium < semibold,
            "{regular} {medium} {semibold}"
        );
        // Each typeface has its own metrics, and none is the system font.
        for (a, b) in [
            (regular, title),
            (regular, code),
            (title, code),
            (regular, system),
        ] {
            assert!((a - b).abs() > 0.5, "{a} {b}");
        }
    }

    #[test]
    fn the_code_font_is_monospaced() {
        let w = widths("iiiiiiiiii", &[typo::code(14.0)])[0];
        let wide = widths("WWWWWWWWWW", &[typo::code(14.0)])[0];
        assert!((w - wide).abs() < 0.01, "{w} {wide}");
    }

    #[test]
    fn the_licences_of_the_fonts_ship_with_them() {
        for (file, who) in [
            (
                include_str!("../../assets/fonts/OFL-SpaceGrotesk.txt"),
                "Space Grotesk",
            ),
            (include_str!("../../assets/fonts/OFL-Inter.txt"), "Inter"),
            (
                include_str!("../../assets/fonts/OFL-JetBrainsMono.txt"),
                "JetBrains Mono",
            ),
        ] {
            assert!(file.contains("SIL OPEN FONT LICENSE Version 1.1"), "{who}");
            assert!(file.contains(who), "{who}");
        }
        let notes = include_str!("../../packaging/licenses/LICENCES-TIERCES.txt");
        for w in [
            "Space Grotesk",
            "Inter",
            "JetBrains Mono",
            "SIL Open Font License",
        ] {
            assert!(notes.contains(w), "{w}");
        }
    }
}
