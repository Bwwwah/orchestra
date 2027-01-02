//! Orchestra's own components, shared by several screens: the one-line field with its send
//! arrow, and the building blocks of every screen (`kit`).

use super::projects::BLUE;
use super::style::BODY;
use super::*;

/// Height of the one-line field (`ask_field`).
const FIELD_H: f32 = 34.0;

/// What a one-line field says: its hint, the name of its arrow, the longest text it takes.
pub(super) struct Ask<'a> {
    pub hint: &'a str,
    pub send: &'a str,
    pub max: usize,
    /// Something else is ready to go (an option ticked): the arrow works without any text.
    pub ready: bool,
}

/// A one-line field with its send arrow inside, blue once there is something to send. True
/// when it is sent, with the arrow or Enter.
pub(super) fn ask_field(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut String,
    ask: &Ask,
    t: &Tone,
) -> bool {
    let enabled = ui.is_enabled();
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), FIELD_H),
        egui::Sense::hover(),
    );
    let focused = ui.memory(|m| m.has_focus(id));
    let line = if focused { BLUE } else { t.border };
    ui.painter().rect(
        r,
        8.0,
        ui.visuals().panel_fill,
        egui::Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    );
    let inner =
        egui::Rect::from_min_max(r.min + egui::vec2(12.0, 1.0), r.max - egui::vec2(38.0, 1.0));
    let edit = ui.put(
        inner,
        egui::TextEdit::singleline(text)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(faces::Faces::OURS.text(BODY))
            .hint_text(faces::hint(ui, ask.hint).color(t.secondary))
            .char_limit(ask.max)
            .min_size(inner.size())
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(inner.width()),
    );
    let ready = enabled && (ask.ready || !text.trim().is_empty());
    let b = egui::Rect::from_center_size(
        egui::pos2(r.right() - 18.0, r.center().y),
        egui::vec2(24.0, 24.0),
    );
    let sense = if ready {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let arrow = ui.interact(b, id.with("send"), sense);
    let (fill, ink) = if ready {
        let lit = if arrow.hovered() { 0.12 } else { 0.0 };
        (BLUE.lerp_to_gamma(Color32::WHITE, lit), Color32::WHITE)
    } else {
        (t.fill, t.secondary)
    };
    ui.painter().rect_filled(b, 6.0, fill);
    let (c, s) = (b.center(), egui::Stroke::new(1.6, ink));
    for (from, to) in [
        ((0.0, 5.0), (0.0, -5.0)),
        ((0.0, -5.0), (-4.0, -1.0)),
        ((0.0, -5.0), (4.0, -1.0)),
    ] {
        ui.painter().line_segment(
            [c + egui::vec2(from.0, from.1), c + egui::vec2(to.0, to.1)],
            s,
        );
    }
    arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ready, ask.send));
    let arrow = arrow.on_hover_text(crate::trf!("{} (Entrée)", "{} (Enter)", ask.send));
    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    ready && (enter || arrow.clicked())
}

/// What a page leaves empty under its last line, so that the AI bubble never hides it once the
/// page is scrolled to its end.
pub(super) const BALL_ROOM: f32 = super::ai_bubble::SIZE + 36.0;

/// The interface's building blocks: a card, a state's dot, a counter's badge, a member's
/// chip, a tab bar, a segmented group, a setting's row, the teams' flow and the menu
/// (`kit::menu`).
/// Colours and typefaces come from `style::palette` and `style::typo`.
#[allow(dead_code)] // the redesign's screens use them as they land
pub(super) mod kit {
    use crate::app::style::{palette, typo};
    use eframe::egui::{self, Color32, InnerResponse, Response, Sense, Ui};

    pub mod menu;

    /// A card's corners, and the room between its border and what it holds.
    pub const CARD_ROUND: f32 = 14.0;
    pub const CARD_PAD: i8 = 16;

    /// A card's frame: dark fill, a 1 px border, 14 px corners.
    pub fn card_frame() -> egui::Frame {
        egui::Frame::new()
            .fill(palette::CARD)
            .stroke(egui::Stroke::new(1.0, palette::BORDER))
            .corner_radius(CARD_ROUND)
            .inner_margin(egui::Margin::same(CARD_PAD))
    }

    /// `add` drawn in a card as wide as the room.
    pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
    }

    /// A card that opens something: the whole of it is one button named `name`, lighter under
    /// the pointer, while the buttons inside it keep their own clicks. `name` also tells it
    /// apart from the other cards of the same `ui`.
    pub fn card_button<R>(
        ui: &mut Ui,
        name: &str,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        // The scope's sense sits under the widgets it holds: they get their clicks first.
        let r = ui.scope_builder(
            egui::UiBuilder::new().id_salt(name).sense(Sense::click()),
            |ui| {
                let mut frame = card_frame();
                if ui.response().contains_pointer() {
                    frame.fill = palette::CARD_HOVER;
                }
                frame
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        add(ui)
                    })
                    .inner
            },
        );
        r.response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let response = r.response.on_hover_cursor(egui::CursorIcon::PointingHand);
        InnerResponse::new(r.inner, response)
    }

    /// A state's dot.
    pub const DOT: f32 = 8.0;

    /// An 8 px dot of a state's colour; `says` gives the state in words, on hover and to
    /// screen readers, since a colour alone says nothing to some.
    pub fn status_dot(ui: &mut Ui, color: Color32, says: &str) -> Response {
        let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(DOT), Sense::hover());
        ui.painter().circle_filled(rect.center(), DOT / 2.0, color);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, says));
        resp.on_hover_text(says)
    }

    /// A badge's height: as wide at least, so one digit makes a round.
    pub const BADGE_H: f32 = 18.0;

    /// What a badge shows: past 99, « 99+ ».
    pub fn badge_text(n: usize) -> String {
        if n > 99 { "99+".into() } else { n.to_string() }
    }

    /// A violet pill with a count, « 3 », white; `says` is what it counts, for screen
    /// readers (« 3 choses t'attendent »).
    pub fn count_badge(ui: &mut Ui, n: usize, says: &str) -> Response {
        let g = ui
            .painter()
            .layout_no_wrap(badge_text(n), typo::semibold(11.0), Color32::WHITE);
        let w = (g.size().x + 10.0).max(BADGE_H);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, BADGE_H), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, BADGE_H / 2.0, palette::ACCENT);
        p.galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, says));
        resp
    }

    /// Someone on a project or a team: a person, or an AI with its colour.
    pub struct Member<'a> {
        pub name: &'a str,
        /// The AI's colour (`palette::ai`); None for a person.
        pub ai: Option<Color32>,
    }

    /// « DB » for « Damien Brocard », « C » for « Claude », « ? » for no name.
    fn initials(name: &str) -> String {
        let s: String = name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .flat_map(char::to_uppercase)
            .collect();
        if s.is_empty() { "?".into() } else { s }
    }

    /// A member's initials, `size` wide: round and grey for a person, in its colour on a dark
    /// rounded square for an AI. Its name shows on hover.
    pub fn member_chip(ui: &mut Ui, m: &Member, size: f32) -> Response {
        let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(size), Sense::hover());
        let p = ui.painter();
        let ink = match m.ai {
            Some(color) => {
                p.rect_filled(rect, size * 0.28, palette::ai_fill(color));
                color
            }
            None => {
                p.circle_filled(rect.center(), size / 2.0, palette::RAISED);
                palette::TEXT
            }
        };
        let g = p.layout_no_wrap(initials(m.name), typo::semibold(size * 0.42), ink);
        p.galley(rect.center() - g.size() / 2.0, g, ink);
        let said = match m.ai {
            Some(_) => crate::trf!("{} (IA)", "{} (AI)", m.name),
            None => m.name.to_string(),
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &said));
        resp.on_hover_text(said)
    }

    /// A tab bar's height, the room between two tabs and the chosen tab's underline.
    pub const TAB_H: f32 = 40.0;
    pub const TAB_GAP: f32 = 24.0;
    /// The least room between two tabs, before they go on a second line.
    const TAB_GAP_MIN: f32 = 12.0;
    pub const UNDERLINE: f32 = 2.0;

    /// One tab of a `tabs` bar: what choosing it gives, its name, and an optional counter
    /// beside it (« 12 », « 4/7 »).
    pub struct Tab<'a, T> {
        pub value: T,
        pub label: &'a str,
        pub count: Option<&'a str>,
    }

    /// A counter's pill: its height and the room on each side of its text.
    const PILL_H: f32 = 18.0;
    const PILL_PAD: f32 = 6.0;

    /// A row of tabs over a 1 px line as wide as the room; the chosen one is in full text
    /// colour and underlined in violet, 2 px. A click on another tab puts its value in
    /// `current` and marks the response changed. Short of room, the tabs come closer, then
    /// wrap: they never widen what they are in.
    pub fn tabs<T: PartialEq + Copy>(
        ui: &mut Ui,
        current: &mut T,
        items: &[Tab<'_, T>],
    ) -> Response {
        tabs_alerting(ui, current, items, None)
    }

    /// `tabs`, the counter of the tab `alert` in red.
    pub fn tabs_alerting<T: PartialEq + Copy>(
        ui: &mut Ui,
        current: &mut T,
        items: &[Tab<'_, T>],
        alert: Option<T>,
    ) -> Response {
        let left = ui.available_rect_before_wrap().left();
        let room = ui.available_width();
        let right = left + room;
        let taken: f32 = items.iter().map(|t| tab_width(ui, t)).sum();
        let gaps = items.len().saturating_sub(1).max(1) as f32;
        let gap = ((room - taken) / gaps).clamp(TAB_GAP_MIN, TAB_GAP);
        let wraps = taken + gaps * gap > room + 0.5;
        // Painted under the tabs, so the chosen one's underline covers it.
        let line = ui.painter().add(egui::Shape::Noop);
        let layout = egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(wraps);
        let r = ui.allocate_ui_with_layout(egui::vec2(room, TAB_H), layout, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
            let mut picked = None;
            for t in items {
                let red = alert == Some(t.value);
                if tab(ui, t, *current == t.value, red).clicked() && *current != t.value {
                    picked = Some(t.value);
                }
            }
            picked
        });
        let bottom = r.response.rect.bottom() - 0.5;
        ui.painter().set(
            line,
            egui::Shape::hline(left..=right, bottom, (1.0, palette::BORDER)),
        );
        let mut resp = r.response;
        if let Some(v) = r.inner {
            *current = v;
            resp.mark_changed();
        }
        resp
    }

    /// The width of a tab: its name, and its counter's pill.
    fn tab_width<T>(ui: &Ui, t: &Tab<'_, T>) -> f32 {
        let w = |text: &str, font| {
            let g = ui.painter().layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
            g.size().x
        };
        let pill = |c| (w(c, typo::semibold(11.0)) + 2.0 * PILL_PAD).max(PILL_H);
        w(t.label, typo::medium(typo::TEXT)) + t.count.map_or(0.0, |c| 6.0 + pill(c))
    }

    fn tab<T>(ui: &mut Ui, t: &Tab<'_, T>, on: bool, red: bool) -> Response {
        let p = ui.painter();
        let g = p.layout_no_wrap(
            t.label.into(),
            typo::medium(typo::TEXT),
            Color32::PLACEHOLDER,
        );
        let count = t
            .count
            .map(|c| p.layout_no_wrap(c.into(), typo::semibold(11.0), Color32::PLACEHOLDER));
        let pill_w = count
            .as_ref()
            .map(|c| (c.size().x + 2.0 * PILL_PAD).max(PILL_H));
        let w = g.size().x + pill_w.map_or(0.0, |w| 6.0 + w);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, TAB_H), Sense::click());
        let ink = if on || resp.hovered() {
            palette::TEXT
        } else {
            palette::TEXT_SECOND
        };
        let p = ui.painter();
        let mid = rect.center().y;
        p.galley(egui::pos2(rect.left(), mid - g.size().y / 2.0), g, ink);
        if let (Some(c), Some(pw)) = (count, pill_w) {
            let pill = egui::Rect::from_center_size(
                egui::pos2(rect.right() - pw / 2.0, mid),
                egui::vec2(pw, PILL_H),
            );
            let (fill, c_ink) = if red {
                let ink = crate::app::style::RED;
                (ink.gamma_multiply(0.16), ink)
            } else if on {
                (palette::RAISED, palette::ACCENT_LIGHT)
            } else {
                (palette::RAISED, palette::TEXT_FAINT)
            };
            p.rect_filled(pill, PILL_H / 2.0, fill);
            p.galley(pill.center() - c.size() / 2.0, c, c_ink);
        }
        if on {
            let under = egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - UNDERLINE),
                rect.right_bottom(),
            );
            p.rect_filled(under, 1.0, palette::ACCENT);
        }
        let said = match t.count {
            Some(c) => format!("{} {c}", t.label),
            None => t.label.to_string(),
        };
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, &said));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    /// A segmented group's height, and the room between its border and its choices.
    pub const SEGMENT_H: f32 = 30.0;
    const SEGMENT_PAD: f32 = 3.0;

    /// Side by side choices in one dark pill (Kanban, Tableau, Liste); the chosen one is
    /// raised on a lighter fill. A click on another puts its value in `current` and marks
    /// the response changed.
    pub fn segmented<T: PartialEq + Copy>(
        ui: &mut Ui,
        current: &mut T,
        items: &[(T, &str)],
    ) -> Response {
        let galleys: Vec<_> = items
            .iter()
            .map(|(_, l)| {
                ui.painter()
                    .layout_no_wrap((*l).into(), typo::medium(13.0), Color32::PLACEHOLDER)
            })
            .collect();
        let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 24.0).collect();
        let w = widths.iter().sum::<f32>() + 2.0 * SEGMENT_PAD;
        let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(w, SEGMENT_H), Sense::hover());
        ui.painter().rect(
            rect,
            8.0,
            palette::CARD,
            (1.0, palette::BORDER),
            egui::StrokeKind::Inside,
        );
        let mut x = rect.left() + SEGMENT_PAD;
        let mut picked = None;
        for (i, ((value, label), g)) in items.iter().zip(galleys).enumerate() {
            let seg = egui::Rect::from_min_size(
                egui::pos2(x, rect.top() + SEGMENT_PAD),
                egui::vec2(widths[i], SEGMENT_H - 2.0 * SEGMENT_PAD),
            );
            x += widths[i];
            let on = *current == *value;
            let r = ui.interact(seg, resp.id.with(i), Sense::click());
            if on {
                ui.painter().rect_filled(seg, 6.0, palette::RAISED);
            }
            let ink = if on || r.hovered() {
                palette::TEXT
            } else {
                palette::TEXT_SECOND
            };
            ui.painter().galley(seg.center() - g.size() / 2.0, g, ink);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *label));
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                picked = Some(*value);
            }
        }
        if let Some(v) = picked {
            *current = v;
            resp.mark_changed();
        }
        resp
    }

    /// A button's height.
    pub const BUTTON_H: f32 = 36.0;

    /// A button: the screen's main action filled violet with dark words (`main`), any
    /// other a little lighter than a card, with a 1 px border.
    pub fn button(ui: &mut Ui, text: &str, main: bool) -> Response {
        let (fill, ink, stroke) = if main {
            (palette::ACCENT, palette::ON_ACCENT, Color32::TRANSPARENT)
        } else {
            (palette::BUTTON, palette::TEXT, palette::BUTTON_BORDER)
        };
        filled_button(ui, text, fill, ink, stroke)
    }

    /// A button a step under the main action, in faint violet with a violet border.
    pub fn accent_button(ui: &mut Ui, text: &str) -> Response {
        filled_button(ui, text, palette::ACCENT_FILL, palette::ACCENT_LIGHT, palette::ACCENT)
    }

    /// The room a button keeps for the dot before its words, the space after it included.
    const DOT_ROOM: f32 = 16.0;

    /// A faint violet button that opens a choice, with what is chosen: a dot of its colour
    /// (none: an empty ring), then its name.
    pub fn choice_button(ui: &mut Ui, text: &str, dot: Option<Color32>) -> Response {
        let (fill, ink, edge) = (palette::ACCENT_FILL, palette::ACCENT_LIGHT, palette::ACCENT_EDGE);
        let left = ui.spacing().button_padding.x;
        let r = button_after(ui, text, fill, ink, edge, DOT_ROOM);
        mark(ui, egui::pos2(r.rect.left() + left + 4.0, r.rect.center().y), dot);
        r
    }

    /// The dot of a project, centred on `at`: of its colour, or an empty ring for none.
    pub fn mark(ui: &Ui, at: egui::Pos2, dot: Option<Color32>) {
        match dot {
            Some(color) => ui.painter().circle_filled(at, 4.0, color),
            None => {
                let line = egui::Stroke::new(1.5, palette::TEXT_FAINT);
                ui.painter().circle_stroke(at, 3.5, line)
            }
        };
    }

    /// The green message after an action, `said`, with « Annuler »; whether it was clicked.
    pub fn done_message(ui: &mut Ui, said: &str) -> bool {
        message(ui, said, true)
    }

    /// The message of an action that changed nothing: grey, without « Annuler ».
    pub fn plain_message(ui: &mut Ui, said: &str) {
        message(ui, said, false);
    }

    fn message(ui: &mut Ui, said: &str, done: bool) -> bool {
        let (fill, border, ink) = if done {
            (palette::DONE_FILL, palette::DONE_BORDER, palette::DONE)
        } else {
            (palette::MENU, palette::MENU_BORDER, palette::TEXT)
        };
        let frame = egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(12, 8));
        let row = |ui: &mut Ui| {
            ui.set_width(ui.available_width());
            let undo = done && button(ui, crate::tr!("Annuler", "Undo"), false).clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let said = egui::RichText::new(said).font(typo::text(13.0)).color(ink);
                ui.add(egui::Label::new(said).wrap());
            });
            undo
        };
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        frame
            .show(ui, |ui| {
                let size = egui::vec2(ui.available_width(), BUTTON_H);
                ui.allocate_ui_with_layout(size, layout, row).inner
            })
            .inner
    }

    /// `button` in colours of its own: its fill, its words and its border.
    fn filled_button(
        ui: &mut Ui,
        text: &str,
        fill: Color32,
        ink: Color32,
        stroke: Color32,
    ) -> Response {
        button_after(ui, text, fill, ink, stroke, 0.0)
    }

    /// `filled_button`, its words after `room` left empty.
    fn button_after(
        ui: &mut Ui,
        text: &str,
        fill: Color32,
        ink: Color32,
        stroke: Color32,
        room: f32,
    ) -> Response {
        let words = egui::RichText::new(text)
            .font(typo::semibold(13.0))
            .color(ink);
        // egui lays the words like the row around the button: at its top in a row aligned on
        // its top. An empty atom as high as the button's inside keeps them in the middle.
        // Its margin is egui's: the padding, less the theme's border, plus this one's.
        let border = 1.0;
        let theme_border = ui.visuals().widgets.inactive.bg_stroke.width;
        let margin = ui.spacing().button_padding.y - theme_border + border;
        let inside = BUTTON_H - 2.0 * margin;
        let strut = egui::Atom {
            size: Some(egui::vec2(room, inside)),
            ..Default::default()
        };
        ui.add(
            egui::Button::new((strut, words))
                .gap(0.0)
                .fill(fill)
                .stroke(egui::Stroke::new(border, stroke))
                .corner_radius(8.0)
                .min_size(egui::vec2(0.0, BUTTON_H)),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    /// The room above and below a setting's row, and between its words and its value.
    pub const ROW_PAD: i8 = 12;
    const ROW_GAP: f32 = 16.0;

    /// A setting on one row as wide as the room: its name, a small help under it if any, and
    /// `value` (a switch, a menu, a button…) on the right, centred on the words. Long words
    /// wrap before the value instead of running under it.
    pub fn setting_row<R>(
        ui: &mut Ui,
        label: &str,
        help: Option<&str>,
        value: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        // The words' height on one line each: the value is centred on it.
        let line = |text: &str, font| {
            ui.painter()
                .layout_no_wrap(text.into(), font, Color32::PLACEHOLDER)
                .size()
                .y
        };
        let mut h = line(label, typo::medium(typo::TEXT));
        if let Some(help) = help {
            h += 2.0 + line(help, typo::text(typo::CAPTION));
        }
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(0, ROW_PAD))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), h),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let out = value(ui);
                        ui.add_space(ROW_GAP);
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(label)
                                        .font(typo::medium(typo::TEXT))
                                        .color(palette::TEXT),
                                )
                                .wrap(),
                            );
                            if let Some(help) = help {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(help)
                                            .font(typo::text(typo::CAPTION))
                                            .color(palette::TEXT_FAINT),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                        out
                    },
                )
                .inner
            })
            .inner
    }

    /// One stage of a `team_flow`: a team (or the merge), its colour, who works in it
    /// (« Claude », « Claude +1 », empty for nobody) and how many tasks it holds.
    pub struct Stage<'a> {
        pub name: &'a str,
        pub color: Color32,
        pub who: &'a str,
        pub tasks: usize,
    }

    /// A stage's pill: its height, the room inside it, and the arrow between two pills.
    pub const STAGE_H: f32 = 32.0;
    const STAGE_PAD: f32 = 12.0;
    pub const ARROW_W: f32 = 28.0;

    /// The teams' flow, Design → Développement → Tests → Sécurité → Fusion: one rounded pill
    /// per stage, tinted with its colour, with its name, who works in it and its task count,
    /// joined by grey arrows. On a narrow page it wraps, an arrow starting the next line.
    /// `fill`: on one line, the pills share the whole width, in equal parts when the words
    /// of each fit in its part.
    pub fn team_flow(ui: &mut Ui, stages: &[Stage], fill: bool) -> Response {
        let mut widths: Vec<f32> = stages.iter().map(|s| stage_width(ui, s)).collect();
        let n = widths.len().max(1) as f32;
        let room = ui.available_width() - (n - 1.0) * ARROW_W;
        let left = room - widths.iter().sum::<f32>();
        if fill && left > 0.0 {
            let part = (room / n).floor();
            let equal = widths.iter().all(|w| *w <= part);
            for w in &mut widths {
                *w = if equal { part } else { *w + (left / n).floor() };
            }
            // What the rounding left, so the last pill ends with the page.
            let rest = (room - widths.iter().sum::<f32>()).floor();
            if let Some(last) = widths.last_mut() {
                *last += rest;
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 8.0);
            for (i, (s, w)) in stages.iter().zip(widths).enumerate() {
                stage(ui, s, w, i > 0);
            }
        })
        .response
    }

    /// The width of a stage's pill around its words.
    fn stage_width(ui: &Ui, s: &Stage) -> f32 {
        let w = |text: &str, font| {
            let g = ui.painter().layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
            g.size().x
        };
        let who = if s.who.is_empty() { 0.0 } else { 8.0 + w(s.who, typo::text(typo::CAPTION)) };
        let count = (w(&s.tasks.to_string(), typo::semibold(11.0)) + 2.0 * PILL_PAD).max(PILL_H);
        2.0 * STAGE_PAD + w(s.name, typo::medium(13.0)) + who + 8.0 + count
    }

    /// A stage in a pill `pill_w` wide: its words at the left, its count at the right end.
    fn stage(ui: &mut Ui, s: &Stage, pill_w: f32, arrow: bool) -> Response {
        let p = ui.painter();
        let name = p.layout_no_wrap(s.name.into(), typo::medium(13.0), Color32::PLACEHOLDER);
        let who = (!s.who.is_empty()).then(|| {
            p.layout_no_wrap(
                s.who.into(),
                typo::text(typo::CAPTION),
                Color32::PLACEHOLDER,
            )
        });
        let count = p.layout_no_wrap(
            s.tasks.to_string(),
            typo::semibold(11.0),
            Color32::PLACEHOLDER,
        );
        let count_w = (count.size().x + 2.0 * PILL_PAD).max(PILL_H);
        let lead = if arrow { ARROW_W } else { 0.0 };
        // The arrow and its pill are one piece, so a wrap never leaves an arrow pointing at
        // nothing at the end of a line.
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(lead + pill_w, STAGE_H), Sense::hover());
        let p = ui.painter();
        let mid = rect.center().y;
        if arrow {
            let (from, to) = (rect.left() + 6.0, rect.left() + lead - 6.0);
            let ink = egui::Stroke::new(1.5, palette::TEXT_FAINT);
            p.hline(from..=to, mid, ink);
            p.line_segment([egui::pos2(to - 4.0, mid - 4.0), egui::pos2(to, mid)], ink);
            p.line_segment([egui::pos2(to - 4.0, mid + 4.0), egui::pos2(to, mid)], ink);
        }
        let pill = egui::Rect::from_min_max(egui::pos2(rect.left() + lead, rect.top()), rect.max);
        p.rect(
            pill,
            STAGE_H / 2.0,
            s.color.gamma_multiply(0.14),
            (1.0, s.color.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
        let mut x = pill.left() + STAGE_PAD;
        let w = name.size().x;
        p.galley(egui::pos2(x, mid - name.size().y / 2.0), name, s.color);
        x += w;
        if let Some(g) = who {
            x += 8.0;
            p.galley(
                egui::pos2(x, mid - g.size().y / 2.0),
                g,
                palette::TEXT_SECOND,
            );
        }
        let c = egui::Rect::from_min_size(
            egui::pos2(pill.right() - STAGE_PAD - count_w, mid - PILL_H / 2.0),
            egui::vec2(count_w, PILL_H),
        );
        p.rect_filled(c, PILL_H / 2.0, palette::RAISED);
        p.galley(c.center() - count.size() / 2.0, count, palette::TEXT);
        let n = s.tasks;
        let tasks = crate::trf!("{n} tâche{s}", "{n} task{s}", s = crate::i18n::plural(n));
        let what = if s.who.is_empty() {
            tasks
        } else {
            format!("{}, {tasks}", s.who)
        };
        let said = crate::trf!("{} : {what}", "{}: {what}", s.name);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
        resp
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;

        /// A harness whose first frame only loads the app's fonts (the redesign's are named
        /// families, unknown to a bare egui).
        pub(super) fn harness<S: 'static>(
            state: S,
            draw: impl Fn(&mut Ui, &mut S) + 'static,
        ) -> Harness<'static, (bool, S)> {
            let mut h = Harness::builder().with_size([400.0, 300.0]).build_ui_state(
                move |ui, (ready, s): &mut (bool, S)| {
                    if !*ready {
                        crate::app::setup_fonts(ui.ctx());
                        *ready = true;
                        return;
                    }
                    draw(ui, s);
                },
                (false, state),
            );
            h.run();
            h
        }

        #[test]
        fn initials_take_the_first_letters_of_two_words() {
            assert_eq!(initials("Damien Brocard"), "DB");
            assert_eq!(initials("claude"), "C");
            assert_eq!(initials("élodie de la Tour"), "ÉD");
            assert_eq!(initials("  "), "?");
        }

        #[test]
        fn a_badge_stops_at_99() {
            assert_eq!(badge_text(7), "7");
            assert_eq!(badge_text(99), "99");
            assert_eq!(badge_text(100), "99+");
        }

        /// A click on the card opens it; a click on a button inside it goes to the button
        /// only.
        #[test]
        fn a_card_button_leaves_its_buttons_their_clicks() {
            let mut h = harness((0, 0), |ui, (card, inner): &mut (usize, usize)| {
                let r = card_button(ui, "Projet Orchestra", |ui| {
                    ui.label("Objectif");
                    crate::app::style::secondary(ui, "Dedans").clicked()
                });
                if r.inner {
                    *inner += 1;
                }
                if r.response.clicked() {
                    *card += 1;
                }
            });
            h.get_by_label("Dedans").click();
            h.run();
            assert_eq!(h.state().1, (0, 1));
            h.get_by_label("Projet Orchestra").click();
            h.run();
            assert_eq!(h.state().1, (1, 1));
        }

        /// A card is as wide as the room, with its border and corners; its content sits
        /// inside the padding.
        #[test]
        fn a_card_takes_the_width_and_pads_its_content() {
            let mut h = harness(egui::Rect::NOTHING, |ui, inner: &mut egui::Rect| {
                let r = card(ui, |ui| ui.label("Dedans").rect);
                *inner = r.inner;
            });
            h.run();
            let inner = h.state().1;
            let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
            let frame = shapes
                .iter()
                .find_map(|s| match s {
                    egui::Shape::Rect(r) if r.fill == palette::CARD => Some(r.clone()),
                    _ => None,
                })
                .expect("the card's fill");
            assert_eq!(frame.stroke.color, palette::BORDER);
            assert_eq!(frame.corner_radius, egui::CornerRadius::same(14));
            assert!(frame.rect.width() > 380.0, "{:?}", frame.rect);
            assert!(
                inner.left() - frame.rect.left() >= f32::from(CARD_PAD),
                "{inner:?}"
            );
        }

        /// A person is a grey round, an AI its colour on a dark rounded square; both say who
        /// they are.
        #[test]
        fn a_member_chip_tells_a_person_from_an_ai() {
            let mut h = harness((), move |ui, _: &mut ()| {
                ui.horizontal(|ui| {
                    member_chip(
                        ui,
                        &Member {
                            name: "Damien Brocard",
                            ai: None,
                        },
                        24.0,
                    );
                    member_chip(
                        ui,
                        &Member {
                            name: "Claude",
                            ai: Some(palette::CLAUDE),
                        },
                        24.0,
                    );
                    status_dot(ui, palette::BLOCKED, "Bloquée");
                    count_badge(ui, 3, "3 choses t'attendent");
                });
            });
            h.run();
            assert_eq!(
                h.get_by_label("Damien Brocard").rect().size(),
                egui::vec2(24.0, 24.0)
            );
            h.get_by_label("Claude (IA)");
            assert_eq!(
                h.get_by_label("Bloquée").rect().size(),
                egui::Vec2::splat(DOT)
            );
            let badge = h.get_by_label("3 choses t'attendent").rect();
            assert_eq!(
                badge.size(),
                egui::Vec2::splat(BADGE_H),
                "one digit: a round"
            );
            let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
            let round = |c: Color32| {
                shapes
                    .iter()
                    .any(|s| matches!(s, egui::Shape::Circle(k) if k.fill == c))
            };
            let square = |c: Color32| {
                shapes
                    .iter()
                    .any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == c))
            };
            assert!(round(palette::RAISED) && !square(palette::RAISED));
            assert!(square(palette::CLAUDE_FILL) && !round(palette::CLAUDE_FILL));
            assert!(!square(palette::CLAUDE));
            let ink = |text: &str| {
                shapes.iter().find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.text() == text => {
                        Some(t.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
            };
            assert_eq!(ink("C"), Some(palette::CLAUDE));
            assert_eq!(ink("DB"), Some(palette::TEXT));
            assert!(round(palette::BLOCKED));
            assert!(square(palette::ACCENT));
        }

        fn filled_rects(h: &Harness<'_, impl Sized>, fill: Color32) -> Vec<egui::Rect> {
            h.output()
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r) if r.fill == fill => Some(r.rect),
                    _ => None,
                })
                .collect()
        }

        /// A click on a tab chooses it; only the chosen one is underlined, 2 px of violet,
        /// and its counter is read with its name.
        #[test]
        fn a_tab_bar_underlines_the_chosen_tab() {
            let mut h = harness((0, 0), |ui, (current, changes): &mut (u8, usize)| {
                let r = tabs(
                    ui,
                    current,
                    &[
                        Tab {
                            value: 0,
                            label: "Vue d'ensemble",
                            count: None,
                        },
                        Tab {
                            value: 1,
                            label: "Étapes",
                            count: Some("4/7"),
                        },
                    ],
                );
                if r.changed() {
                    *changes += 1;
                }
            });
            let under = |h: &Harness<'_, _>, label: &str| {
                let tab = h.get_by_label(label).rect();
                filled_rects(h, palette::ACCENT)
                    .into_iter()
                    .filter(|r| r.height() == UNDERLINE && r.bottom() == tab.bottom())
                    .filter(|r| r.left() == tab.left() && r.right() == tab.right())
                    .count()
            };
            assert_eq!(under(&h, "Vue d'ensemble"), 1);
            assert_eq!(under(&h, "Étapes 4/7"), 0);
            h.get_by_label("Étapes 4/7").click();
            h.run();
            assert_eq!(h.state().1, (1, 1));
            assert_eq!(under(&h, "Vue d'ensemble"), 0);
            assert_eq!(under(&h, "Étapes 4/7"), 1);
            // A click on the chosen tab changes nothing.
            h.get_by_label("Étapes 4/7").click();
            h.run();
            assert_eq!(h.state().1, (1, 1));
            assert_eq!(h.get_by_label("Étapes 4/7").rect().height(), TAB_H);
        }

        /// The group sits on the card's fill; the chosen choice is raised, and a click
        /// moves it.
        #[test]
        fn a_segmented_group_raises_the_chosen_choice() {
            let mut h = harness((0, 0), |ui, (current, changes): &mut (u8, usize)| {
                let r = segmented(ui, current, &[(0, "Kanban"), (1, "Tableau"), (2, "Liste")]);
                if r.changed() {
                    *changes += 1;
                }
            });
            let raised = |h: &Harness<'_, _>, label: &str| {
                let choice = h.get_by_label(label).rect();
                filled_rects(h, palette::RAISED).contains(&choice)
            };
            assert!(raised(&h, "Kanban") && !raised(&h, "Liste"));
            let group = filled_rects(&h, palette::CARD);
            assert_eq!(group.len(), 1);
            assert_eq!(group[0].height(), SEGMENT_H);
            h.get_by_label("Liste").click();
            h.run();
            assert_eq!(h.state().1, (2, 1));
            assert!(!raised(&h, "Kanban") && raised(&h, "Liste"));
        }

        /// The main button is violet with dark words, any other dark with a border; both are
        /// as high.
        #[test]
        fn a_button_has_the_mockups_height_and_colours() {
            let mut h = harness((), |ui, _: &mut ()| {
                ui.horizontal(|ui| {
                    button(ui, "Lancer", true);
                    button(ui, "Annuler", false);
                });
            });
            h.run();
            for (label, fill, edge, ink) in [
                (
                    "Lancer",
                    palette::ACCENT,
                    Color32::TRANSPARENT,
                    palette::ON_ACCENT,
                ),
                (
                    "Annuler",
                    palette::BUTTON,
                    palette::BUTTON_BORDER,
                    palette::TEXT,
                ),
            ] {
                let rect = h.get_by_label(label).rect();
                assert_eq!(rect.height(), 36.0, "{label}");
                let shapes = &h.output().shapes;
                let back = shapes
                    .iter()
                    .find_map(|c| match &c.shape {
                        egui::Shape::Rect(r) if r.fill == fill => Some(r.clone()),
                        _ => None,
                    })
                    .expect(label);
                assert_eq!(back.stroke.color, edge, "{label}");
                assert_eq!(back.corner_radius, egui::CornerRadius::same(8), "{label}");
                let words = shapes
                    .iter()
                    .find_map(|c| match &c.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => Some(t.clone()),
                        _ => None,
                    })
                    .expect(label);
                assert_eq!(words.galley.job.sections[0].format.color, ink, "{label}");
            }
        }

        /// The words stay in the middle of the button's height wherever it is laid: in a row
        /// aligned on its top too, where egui would put them at the button's top.
        #[test]
        fn a_buttons_words_are_centred_in_any_row() {
            let mut h = harness((), |ui, _: &mut ()| {
                ui.horizontal(|ui| button(ui, "Milieu", true));
                ui.horizontal_top(|ui| button(ui, "Haut", true));
                ui.vertical(|ui| button(ui, "Colonne", true));
                let to_the_right = egui::Layout::right_to_left(egui::Align::Min);
                ui.with_layout(to_the_right, |ui| button(ui, "Droite", true));
            });
            h.run();
            for label in ["Milieu", "Haut", "Colonne", "Droite"] {
                let rect = h.get_by_label(label).rect();
                assert_eq!(rect.height(), BUTTON_H, "{label}");
                let words = h
                    .output()
                    .shapes
                    .iter()
                    .find_map(|c| match &c.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.galley.rect.translate(t.pos.to_vec2()))
                        }
                        _ => None,
                    })
                    .expect(label);
                let off = words.center() - rect.center();
                assert!(off.x.abs() <= 1.0 && off.y.abs() <= 1.0, "{label}: {off:?}");
            }
        }

        /// The value sits at the right edge; the name and its help stay left of it, a long
        /// help wrapping instead of running under it.
        #[test]
        fn a_setting_row_puts_its_value_on_the_right() {
            let help = "Replie la colonne de navigation en icônes sur la page d'un projet, \
                        d'une session, du wiki, d'une base ou d'un débat.";
            let mut h = harness(0, move |ui, clicks: &mut usize| {
                if setting_row(ui, "Repli automatique", Some(help), |ui| {
                    ui.button("Activé").clicked()
                }) {
                    *clicks += 1;
                }
                setting_row(ui, "Langue", None, |ui| ui.label("Français"));
            });
            let value = h.get_by_label("Activé").rect();
            let name = h.get_by_label("Repli automatique").rect();
            let words = h.get_by_label(help).rect();
            assert!(value.right() > 390.0, "{value:?}");
            assert!(words.right() < value.left(), "{words:?} {value:?}");
            assert!(words.height() > name.height() * 1.5, "the help wraps");
            assert!(name.bottom() <= words.top(), "the help is under the name");
            let lang = h.get_by_label("Langue").rect();
            let fr = h.get_by_label("Français").rect();
            assert!(lang.top() > words.bottom(), "one row after the other");
            assert!((lang.center().y - fr.center().y).abs() < 1.0, "same line");
            h.get_by_label("Activé").click();
            h.run();
            assert_eq!(h.state().1, 1);
        }

        fn flow() -> [Stage<'static>; 5] {
            let s = |name, color, who, tasks| Stage {
                name,
                color,
                who,
                tasks,
            };
            [
                s("Design", palette::TEAM_DESIGN, "Claude", 2),
                s("Développement", palette::TEAM_DEV, "Claude +1", 4),
                s("Tests", palette::TEAM_TESTS, "Codex", 1),
                s("Sécurité", palette::TEAM_SECURITY, "", 0),
                s("Fusion", palette::ACCENT, "Damien", 3),
            ]
        }

        /// Each stage says its team, who works in it and its tasks; its pill is tinted with
        /// its colour, and the stages after the first come with an arrow.
        #[test]
        fn the_team_flow_reads_each_stage() {
            let h = harness((), |ui, _: &mut ()| {
                ui.set_width(1200.0);
                team_flow(ui, &flow(), false);
            });
            let design = h.get_by_label("Design : Claude, 2 tâches").rect();
            let dev = h.get_by_label("Développement : Claude +1, 4 tâches").rect();
            let tests = h.get_by_label("Tests : Codex, 1 tâche").rect();
            let sec = h.get_by_label("Sécurité : 0 tâche").rect();
            let merge = h.get_by_label("Fusion : Damien, 3 tâches").rect();
            for r in [design, dev, tests, sec, merge] {
                assert_eq!(r.height(), STAGE_H);
            }
            assert!(design.right() <= dev.left() && dev.right() <= tests.left());
            assert_eq!(design.top(), merge.top(), "one line when there is room");
            let pills: Vec<_> = h
                .output()
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r)
                        if r.rect.height() == STAGE_H
                            && r.corner_radius == egui::CornerRadius::same(16) =>
                    {
                        Some(r.clone())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(pills.len(), 5);
            for (pill, s) in pills.iter().zip(flow()) {
                assert_eq!(pill.fill, s.color.gamma_multiply(0.14));
            }
            assert_eq!(pills[0].rect, design, "no arrow before the first stage");
            assert_eq!(pills[1].rect.left() - dev.left(), ARROW_W);
        }

        /// On a project's page the pills share the whole width: in equal parts with room
        /// for each one's words, else each a little wider than its words.
        #[test]
        fn a_filling_team_flow_takes_the_whole_width() {
            for (width, equal) in [(1856.0, true), (1376.0, true), (900.0, false)] {
                let h = harness((), move |ui, _: &mut ()| {
                    ui.set_width(width);
                    let room = ui.max_rect();
                    let r = team_flow(ui, &flow(), true).rect;
                    assert_eq!(r.height(), STAGE_H, "one line at {width}");
                    assert!(room.right() - r.right() <= 1.0, "{width}: {r:?} in {room:?}");
                    assert!(r.right() <= room.right() + 0.5, "{width}: {r:?} in {room:?}");
                });
                let design = h.get_by_label("Design : Claude, 2 tâches").rect().width();
                let dev = h.get_by_label("Développement : Claude +1, 4 tâches").rect().width();
                assert_eq!((dev - ARROW_W - design).abs() < 0.5, equal, "{width}");
            }
        }

        /// Short of room, the tabs come closer then wrap: all are seen, and none widens the
        /// page.
        #[test]
        fn tabs_short_of_room_stay_in_it() {
            const NAMES: [&str; 6] =
                ["Vue d'ensemble", "Étapes", "Versions", "Veille CVE", "Pages", "Regard extérieur"];
            let drawn = |width: f32| {
                let h = harness(0, move |ui, on: &mut usize| {
                    ui.set_width(width);
                    let items: Vec<Tab<usize>> = NAMES
                        .iter()
                        .enumerate()
                        .map(|(value, label)| Tab { value, label, count: None })
                        .collect();
                    let r = tabs(ui, on, &items).rect;
                    assert!(r.width() <= width + 0.5, "{r:?} in {width}");
                });
                NAMES.map(|n| h.get_by_label(n).rect())
            };
            let wide = drawn(1000.0);
            assert_eq!(wide[1].left() - wide[0].right(), TAB_GAP);
            assert_eq!(wide[0].top(), wide[5].top());
            let taken: f32 = wide.iter().map(|r| r.width()).sum();
            // Closer together, still on one line.
            let closer = drawn(taken + 5.0 * 16.0);
            assert_eq!(closer[0].top(), closer[5].top());
            assert!((closer[1].left() - closer[0].right() - 16.0).abs() < 1.0);
            // Then on a second line.
            let narrow = drawn(300.0);
            assert_eq!(narrow[0].top(), narrow[1].top());
            assert!(narrow[5].top() >= narrow[0].bottom());
            assert!(narrow.iter().all(|r| r.right() <= narrow[0].left() + 300.5), "{narrow:?}");
        }

        /// On a narrow page the flow wraps, and a line never ends on an arrow: the stage
        /// starting the next line brings its arrow along.
        #[test]
        fn a_narrow_team_flow_wraps_with_its_arrows() {
            let h = harness((), |ui, _: &mut ()| {
                team_flow(ui, &flow(), true);
            });
            let design = h.get_by_label("Design : Claude, 2 tâches").rect();
            let merge = h.get_by_label("Fusion : Damien, 3 tâches").rect();
            assert!(merge.top() > design.bottom(), "wrapped");
            let ui_right = 400.0;
            for label in [
                "Développement : Claude +1, 4 tâches",
                "Tests : Codex, 1 tâche",
                "Sécurité : 0 tâche",
                "Fusion : Damien, 3 tâches",
            ] {
                let r = h.get_by_label(label).rect();
                assert!(r.right() <= ui_right, "{label} {r:?}");
                if r.left() < design.left() + 1.0 {
                    assert!(r.width() > ARROW_W + 40.0, "{label} starts with its arrow");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// The arrow sends only once there is something to send.
    #[test]
    fn the_field_sends_with_enter_or_its_arrow() {
        let id = egui::Id::unique("field-test");
        let mut h = Harness::builder().with_size([300.0, 60.0]).build_ui_state(
            move |ui, s: &mut (String, usize)| {
                if !fonts_ready(ui) {
                    return;
                }
                let ask = Ask {
                    hint: "Demander",
                    send: "Envoyer",
                    max: 100,
                    ready: false,
                };
                if ask_field(ui, id, &mut s.0, &ask, &tone(true)) {
                    s.1 += 1;
                }
            },
            (String::new(), 0),
        );
        h.run();
        h.get_by_label("Envoyer").click();
        h.run();
        assert_eq!(h.state().1, 0, "nothing to send");
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.run();
        h.event(egui::Event::Text("Oui".into()));
        h.run();
        h.get_by_label("Envoyer").click();
        h.run();
        assert_eq!(h.state().1, 1);
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.run();
        h.key_press(Key::Enter);
        h.run();
        assert_eq!(h.state().1, 2);
    }
}
