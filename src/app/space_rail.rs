//! The bar of spaces: 72 px down the window's left edge,
//! on every screen. One 44 px pastille per space (its initial on its colour, a white outline
//! for the space shown, a violet badge of what waits for the person there), then a dashed
//! « + » to make or join a space. The window buttons sit at its top.

use super::parts::kit;
use super::parts::kit::menu::{self, Item, Menu};
use super::style::{palette, typo};
use super::*;
use crate::space;

/// The bar's width.
pub(super) const RAIL_WIDTH: f32 = 72.0;
/// A space's pastille, and the « + » under them.
pub(super) const PASTILLE: f32 = 44.0;
/// The pastille's corners: a rounded square, like an AI's chip.
const ROUND: f32 = 12.0;
/// Between two pastilles.
const GAP: f32 = 10.0;

/// A space as the bar shows it.
pub(super) struct RailSpace {
    pub id: String,
    pub name: String,
    /// The space shown in the window.
    pub current: bool,
    /// What waits for the person there; 0: no badge.
    pub waiting: usize,
}

/// What the person chose in the bar.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum RailPick {
    /// Show another space.
    Open(String),
    /// Show it in a window of its own, beside this one.
    Window(String),
    New,
    Join,
}

/// The colours a space can take, all readable under dark ink.
const SPACE_COLORS: [Color32; 8] = [
    palette::ACCENT,
    palette::TEAM_DEV,
    palette::TEAM_DESIGN,
    palette::TEAM_TESTS,
    palette::TEAM_SECURITY,
    Color32::from_rgb(0x2D, 0xD4, 0xBF),
    Color32::from_rgb(0xF8, 0x71, 0x71),
    Color32::from_rgb(0xC0, 0x84, 0xFC),
];

/// A space's colour, from its id: the same on every computer, and unchanged by a new name.
pub(super) fn space_color(id: &str) -> Color32 {
    // FNV-1a; its high bits mix every byte, the low ones less.
    let h = id.bytes().fold(0x811C_9DC5u32, |a, b| {
        (a ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    SPACE_COLORS[(h >> 16) as usize % SPACE_COLORS.len()]
}

/// The first letter or digit of `name`, upper case; « ? » when there is none.
pub(super) fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

/// What a pastille says to a screen reader: the name, whether it is shown, what waits.
fn said(s: &RailSpace) -> String {
    let mut out = s.name.clone();
    if s.current {
        out += crate::tr!(", ouvert", ", open");
    }
    match s.waiting {
        0 => {}
        1 => out += crate::tr!(", une chose t'attend", ", one thing waits for you"),
        n => {
            out += &crate::trf!(", {n} choses t'attendent", ", {n} things wait for you");
        }
    }
    out
}

/// The outline of a rounded square, closed, for a dashed line.
fn rounded_outline(rect: egui::Rect, r: f32) -> Vec<egui::Pos2> {
    use std::f32::consts::FRAC_PI_2;
    let corners = [
        (egui::pos2(rect.right() - r, rect.top() + r), -FRAC_PI_2),
        (egui::pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (egui::pos2(rect.left() + r, rect.bottom() - r), FRAC_PI_2),
        (egui::pos2(rect.left() + r, rect.top() + r), 2.0 * FRAC_PI_2),
    ];
    let mut pts = Vec::new();
    for (c, start) in corners {
        for i in 0..=6 {
            let a = start + FRAC_PI_2 * i as f32 / 6.0;
            pts.push(c + r * egui::vec2(a.cos(), a.sin()));
        }
    }
    pts.push(pts[0]);
    pts
}

/// One space's pastille, centred in a row as wide as the bar.
fn pastille(ui: &mut egui::Ui, s: &RailSpace) -> egui::Response {
    let w = ui.available_width();
    let (row, resp) = ui.allocate_exact_size(egui::vec2(w, PASTILLE), egui::Sense::click());
    let rect = egui::Rect::from_center_size(row.center(), egui::Vec2::splat(PASTILLE));
    let p = ui.painter();
    p.rect_filled(rect, ROUND, space_color(&s.id));
    if s.current {
        p.rect_stroke(
            rect.expand(3.0),
            ROUND + 3.0,
            egui::Stroke::new(2.0, Color32::WHITE),
            egui::StrokeKind::Middle,
        );
    } else if resp.hovered() {
        p.rect_stroke(
            rect.expand(3.0),
            ROUND + 3.0,
            egui::Stroke::new(1.5, palette::TEXT_FAINT),
            egui::StrokeKind::Middle,
        );
    }
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial(&s.name),
        typo::title(18.0),
        palette::BG,
    );
    if s.waiting > 0 {
        // Over the top right corner, cut out of the pastille by a ring of the bar's colour.
        let g = p.layout_no_wrap(
            kit::badge_text(s.waiting),
            typo::semibold(11.0),
            Color32::WHITE,
        );
        let h = kit::BADGE_H;
        let size = egui::vec2((g.size().x + 10.0).max(h), h);
        let badge = egui::Rect::from_center_size(rect.right_top() + egui::vec2(-4.0, 4.0), size);
        p.rect_filled(badge.expand(2.0), h / 2.0 + 2.0, palette::BG);
        p.rect_filled(badge, h / 2.0, palette::ACCENT);
        p.galley(badge.center() - g.size() / 2.0, g, Color32::WHITE);
    }
    let label = said(s);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, s.current, &label));
    let resp = resp.on_hover_text(&label);
    if s.current {
        resp
    } else {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// The dashed « + » under the spaces; its menu makes or joins one.
fn add_button(ui: &mut egui::Ui) -> Option<RailPick> {
    let w = ui.available_width();
    let name = crate::tr!("Créer ou rejoindre un espace", "Make or join a space");
    let (row, resp) = ui.allocate_exact_size(egui::vec2(w, PASTILLE), egui::Sense::click());
    let rect = egui::Rect::from_center_size(row.center(), egui::Vec2::splat(PASTILLE));
    let hot = resp.hovered()
        || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let p = ui.painter();
    if hot {
        p.rect_filled(rect, ROUND, palette::CARD_HOVER);
    }
    let ink = if hot {
        palette::TEXT
    } else {
        palette::TEXT_SECOND
    };
    p.add(egui::Shape::dashed_line(
        &rounded_outline(rect.shrink(0.75), ROUND),
        egui::Stroke::new(1.5, palette::TEXT_FAINT),
        4.0,
        3.0,
    ));
    let c = rect.center();
    let arm = 8.0;
    let stroke = egui::Stroke::new(2.0, ink);
    p.line_segment([c - egui::vec2(arm, 0.0), c + egui::vec2(arm, 0.0)], stroke);
    p.line_segment([c - egui::vec2(0.0, arm), c + egui::vec2(0.0, arm)], stroke);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(name);
    let popup = egui::Popup::menu(&resp).align(egui::RectAlign::RIGHT_START);
    menu::show_in(popup, add_rows).and_then(|r| r.inner)
}

/// « Nouvel espace… » and « Rejoindre un espace… », here and in the space's own menu.
pub(super) fn add_rows(m: &mut Menu) -> Option<RailPick> {
    let new = Item::new(crate::tr!("Nouvel espace…", "New space…"));
    if m.item(new.icon(icons::Icon::Plus)) {
        return Some(RailPick::New);
    }
    let join = Item::new(crate::tr!("Rejoindre un espace…", "Join a space…"));
    m.item(join.icon(icons::Icon::Link)).then_some(RailPick::Join)
}

/// The menu of a space that isn't the one shown, under a right-click on its pastille.
fn space_rows(m: &mut Menu, id: &str) -> Option<RailPick> {
    if m.item(Item::new(crate::tr!("Ouvrir ici", "Open here"))) {
        return Some(RailPick::Open(id.to_string()));
    }
    m.item(Item::new(crate::tr!(
        "Ouvrir dans une nouvelle fenêtre",
        "Open in a new window"
    )))
    .then(|| RailPick::Window(id.to_string()))
}

/// The bar's content: `top` left empty for the window buttons, then the spaces and the « + »,
/// which scroll when the window is too short for them all.
pub(super) fn rail(ui: &mut egui::Ui, top: f32, spaces: &[RailSpace]) -> Option<RailPick> {
    ui.add_space(top);
    let mut pick = None;
    egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = GAP;
            // Room for the outline of the space shown and for a badge over the first one.
            ui.add_space(6.0);
            for s in spaces {
                let resp = pastille(ui, s);
                if s.current {
                    continue;
                }
                if resp.clicked() {
                    pick = Some(RailPick::Open(s.id.clone()));
                }
                let popup = egui::Popup::context_menu(&resp).align(egui::RectAlign::RIGHT_START);
                let shown = menu::show_in(popup, |m| space_rows(m, &s.id));
                if let Some(p) = shown.and_then(|r| r.inner) {
                    pick = Some(p);
                }
            }
            if let Some(p) = add_button(ui) {
                pick = Some(p);
            }
            ui.add_space(6.0);
        });
    pick
}

impl NotesApp {
    /// The bar of spaces down the window's left edge, before every other panel.
    pub(super) fn space_rail(&mut self, ui: &mut egui::Ui) {
        let here = store::space_id();
        // Only the space shown is read: the others' inboxes are in files not loaded.
        let waiting = if self.inbox_badges_visible() {
            self.ws.unread()
        } else {
            0
        };
        let spaces: Vec<RailSpace> = space::load()
            .spaces
            .iter()
            .map(|s| RailSpace {
                id: s.id.clone(),
                name: self.listed_name(s),
                current: s.id == here,
                waiting: if s.id == here { waiting } else { 0 },
            })
            .collect();
        let resp = egui::Panel::left("space-rail")
            .exact_size(RAIL_WIDTH)
            .resizable(false)
            .frame(egui::Frame::new().fill(palette::BG))
            .show(ui, |ui| {
                // The window buttons' row, which moves the window like the strip over the screen.
                let full = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
                let top = if cfg!(target_os = "macos") && !full {
                    let row = egui::Rect::from_min_size(
                        ui.max_rect().min,
                        egui::vec2(RAIL_WIDTH, original::TOP_STRIP_HEIGHT),
                    );
                    chrome::window_drag_area(ui, row, ui.scope_id().with("rail-drag"));
                    original::TOP_STRIP_HEIGHT
                } else {
                    8.0
                };
                rail(ui, top, &spaces)
            });
        let r = resp.response.rect;
        ui.painter().vline(
            r.right() - 0.5,
            r.y_range(),
            egui::Stroke::new(1.0, palette::BORDER),
        );
        if let Some(pick) = resp.inner {
            self.add_space(pick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn space(id: &str, name: &str, current: bool, waiting: usize) -> RailSpace {
        RailSpace {
            id: id.into(),
            name: name.into(),
            current,
            waiting,
        }
    }

    /// The bar alone, 72 px wide, its pick kept in the state.
    fn harness(
        spaces: Vec<RailSpace>,
    ) -> Harness<'static, (bool, Vec<RailSpace>, Option<RailPick>)> {
        let mut h = Harness::builder().with_size([400.0, 500.0]).build_ui_state(
            |ui, (ready, spaces, pick): &mut (bool, Vec<RailSpace>, Option<RailPick>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                egui::Panel::left("rail")
                    .exact_size(RAIL_WIDTH)
                    .resizable(false)
                    .show(ui, |ui| {
                        if let Some(p) = rail(ui, 36.0, spaces) {
                            *pick = Some(p);
                        }
                    });
            },
            (false, spaces, None),
        );
        h.run();
        h
    }

    #[test]
    fn a_space_shows_its_initial_and_keeps_its_colour() {
        assert_eq!(initial("orchestra"), "O");
        assert_eq!(initial("  « été » "), "É");
        assert_eq!(initial("—"), "?");
        assert_eq!(space_color("abc"), space_color("abc"));
        let colours: std::collections::HashSet<_> = ["local", "a1", "b2", "c3", "d4", "e5"]
            .iter()
            .map(|id| space_color(id))
            .collect();
        assert!(colours.len() > 2, "spaces don't all share a colour");
    }

    #[test]
    fn the_bar_shows_each_space_then_the_plus() {
        let mut h = harness(vec![
            space("local", "Mon espace", true, 3),
            space("team", "Équipe", false, 0),
        ]);
        let mine = h
            .get_by_label("Mon espace, ouvert, 3 choses t'attendent")
            .rect();
        assert_eq!(mine.height(), PASTILLE);
        assert!(mine.top() >= 36.0, "under the window buttons");
        let team = h.get_by_label("Équipe").rect();
        assert!(team.top() >= mine.bottom() + GAP - 0.5);
        let plus = h.get_by_label("Créer ou rejoindre un espace").rect();
        assert!(plus.top() > team.bottom());
        // The white outline of the space shown, and the badge's violet.
        let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
        assert!(shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r)
            if r.stroke.color == Color32::WHITE && r.stroke.width == 2.0)));
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == palette::ACCENT))
        );

        h.get_by_label("Équipe").click();
        h.run();
        assert_eq!(h.state().2, Some(RailPick::Open("team".into())));
    }

    #[test]
    fn clicking_the_space_shown_changes_nothing() {
        let mut h = harness(vec![space("local", "Mon espace", true, 0)]);
        h.get_by_label("Mon espace, ouvert").click();
        h.run();
        assert_eq!(h.state().2, None);
    }

    #[test]
    fn a_right_click_opens_another_space_in_a_window_of_its_own() {
        let beside = "Ouvrir dans une nouvelle fenêtre";
        let mut h = harness(vec![
            space("local", "Mon espace", true, 0),
            space("team", "Équipe", false, 0),
        ]);
        h.get_by_label("Mon espace, ouvert").click_secondary();
        h.run();
        assert!(h.query_by_label(beside).is_none(), "already here");
        h.get_by_label("Équipe").click_secondary();
        h.run();
        h.get_by_label(beside).click();
        h.run();
        assert_eq!(h.state().2, Some(RailPick::Window("team".into())));
    }

    #[test]
    fn the_plus_makes_or_joins_a_space() {
        let mut h = harness(vec![space("local", "Mon espace", true, 0)]);
        h.get_by_label("Créer ou rejoindre un espace").click();
        h.run();
        h.get_by_label("Rejoindre un espace…").click();
        h.run();
        assert_eq!(h.state().2, Some(RailPick::Join));
    }
}
