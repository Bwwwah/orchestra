//! The menu: one panel of 36 px rows under a button. A submenu takes the
//! place of the menu, under its own title and an arrow to go back: never a second panel
//! beside the first. Up and down move between the rows, Enter picks one, left goes back,
//! Escape closes.
//!
//! ```ignore
//! menu::show(&more, |m| {
//!     if m.item(Item::new("Relire le code").icon(Icon::Search)) { … }
//!     m.separator();
//!     m.sub(Item::new("Visibilité").value("Privé"), |m| {
//!         if m.choice(Item::new("Partagé"), shared) { … }
//!     });
//!     if m.confirm(Item::new("Mettre à la corbeille").danger(), "…", "Supprimer") { … }
//! });
//! ```

use super::{Color32, InnerResponse, Response, Sense, Ui, egui, palette, typo};
use crate::app::icons::{self, Icon};
use egui::{Id, Key, Modifiers};

/// The panel's width, border included, its corners and the room around its rows.
pub const WIDTH: f32 = 292.0;
pub const ROUND: f32 = 12.0;
const PAD: i8 = 6;
/// The room between the button and the panel, and between the panel and the window's edges.
const GAP: f32 = 6.0;

/// A row's height and corners, the room at its two ends, its icon and what follows it.
pub const ROW_H: f32 = 36.0;
const ROW_ROUND: f32 = 8.0;
const ROW_PAD: f32 = 10.0;
const ICON: f32 = 16.0;
const ICON_GAP: f32 = 10.0;
/// The most a value takes of its row, so that a long one leaves room for the label.
const VALUE_SHARE: f32 = 0.45;

/// What a row shows.
pub struct Item<'a> {
    label: &'a str,
    icon: Option<Icon>,
    value: &'a str,
    help: &'a str,
    dot: Option<Color32>,
    enabled: bool,
    danger: bool,
}

impl<'a> Item<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            value: "",
            help: "",
            dot: None,
            enabled: true,
            danger: false,
        }
    }

    /// A dot of this colour at the row's right end: a team's, a highlight's.
    pub fn dot(mut self, color: Color32) -> Self {
        self.dot = Some(color);
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// What is chosen now, in grey on the right (« Privé »).
    pub fn value(mut self, value: &'a str) -> Self {
        self.value = value;
        self
    }

    /// More about it, under the pointer; why it is greyed out when it is.
    pub fn help(mut self, help: &'a str) -> Self {
        self.help = help;
        self
    }

    /// Greyed out, without a click, unless `on`.
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    /// Red: it deletes or stops something.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

/// What a row does, which says how it is drawn and read aloud.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Action,
    Sub,
    Check(bool),
    Choice(bool),
}

/// The row to give the keyboard to once a page has changed.
#[derive(Clone, Copy, PartialEq)]
enum Land {
    /// The page's first row.
    First,
    /// The row of this submenu, just left.
    Sub(Id),
}

/// Where the person is in an open menu, kept from one frame to the next.
#[derive(Clone, Default)]
struct Trail {
    /// The submenus gone through, the one shown last; empty at the menu itself.
    open: Vec<Id>,
    land: Option<Land>,
    /// The page has just changed: its height isn't known yet.
    moved: bool,
}

impl Trail {
    fn enter(&mut self, sub: Id, keyboard: bool) {
        self.open.push(sub);
        self.land = keyboard.then_some(Land::First);
        self.moved = true;
    }

    fn back(&mut self, keyboard: bool) {
        let left = self.open.pop();
        self.land = left.filter(|_| keyboard).map(Land::Sub);
        self.moved = true;
    }
}

/// Where a click leads, applied once the whole page is drawn.
enum Go {
    Enter(Id, bool),
    Back(bool),
}

/// An open menu being filled in: every row is given at each frame, submenus included, and
/// only those of the page shown are drawn. The others answer false.
pub struct Menu<'u> {
    ui: &'u mut Ui,
    id: Id,
    trail: Trail,
    /// How many submenus the rows being given are in, and the deepest one met on the trail.
    depth: usize,
    met: usize,
    /// The page shown has just been opened: its field takes the keyboard.
    fresh: bool,
    go: Option<Go>,
    /// Rows drawn so far, and whether a separator waits for the next one.
    rows: usize,
    split: bool,
}

/// The menu of `button`: a click on it opens and closes the menu. None while it is closed.
pub fn show<R>(button: &Response, add: impl FnOnce(&mut Menu) -> R) -> Option<InnerResponse<R>> {
    show_in(egui::Popup::menu(button), add)
}

/// `show`, the panel `width` wide.
pub fn show_wide<R>(
    button: &Response,
    width: f32,
    add: impl FnOnce(&mut Menu) -> R,
) -> Option<InnerResponse<R>> {
    show_as(egui::Popup::menu(button), width, add)
}

/// The same menu in a popup opened another way (`egui::Popup::context_menu`).
pub fn show_in<R>(
    popup: egui::Popup<'_>,
    add: impl FnOnce(&mut Menu) -> R,
) -> Option<InnerResponse<R>> {
    show_as(popup, WIDTH, add)
}

fn show_as<R>(
    popup: egui::Popup<'_>,
    width: f32,
    add: impl FnOnce(&mut Menu) -> R,
) -> Option<InnerResponse<R>> {
    let (ctx, id) = (popup.ctx().clone(), popup.get_id());
    let key = id.with("trail");
    // A menu always opens on its first page.
    let mut trail: Trail = if popup.is_open() {
        ctx.data(|d| d.get_temp(key)).unwrap_or_default()
    } else {
        Trail::default()
    };
    let frame = egui::Frame::new()
        .fill(palette::MENU)
        .stroke(egui::Stroke::new(1.0, palette::MENU_BORDER))
        .corner_radius(ROUND)
        .inner_margin(egui::Margin::same(PAD))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(120),
        });
    let around = 2.0 * (f32::from(PAD) + 1.0);
    let tallest = ctx.content_rect().height() - around - 2.0 * GAP;
    let shown = popup
        .gap(GAP)
        .frame(frame)
        // Not egui's own menu look: it justifies the words and squeezes the buttons.
        .layout(egui::Layout::top_down(egui::Align::Min))
        .style(egui::style::StyleModifier::default())
        // The rows close it themselves: a box or a submenu leaves it open.
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            // Before egui reads the arrow, which would leave the menu for its button. In a
            // field, it moves the caret.
            let typing = ui.ctx().text_edit_focused();
            if !typing && !trail.open.is_empty() && take_key(ui, Key::ArrowLeft) {
                trail.back(true);
            }
            let moved = std::mem::take(&mut trail.moved);
            ui.set_width(width - around);
            // egui offers the room of the page before, which may have been shorter.
            ui.set_max_height(tallest);
            let r = egui::ScrollArea::vertical()
                .id_salt(&trail.open)
                .max_height(tallest)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    let mut m = Menu {
                        ui,
                        id,
                        trail: trail.clone(),
                        depth: 0,
                        met: 0,
                        fresh: moved,
                        go: None,
                        rows: 0,
                        split: false,
                    };
                    let r = add(&mut m);
                    (r, m.met, m.go)
                });
            let (r, met, go) = r.inner;
            trail.land = None;
            // The submenu shown isn't offered any more: back to the one it was in.
            if met < trail.open.len() {
                trail.open.truncate(met);
                trail.moved = true;
            }
            match go {
                Some(Go::Enter(sub, keyboard)) => trail.enter(sub, keyboard),
                Some(Go::Back(keyboard)) => trail.back(keyboard),
                None => {}
            }
            if moved {
                // Placed for the page before: placed again before anything is seen.
                ui.ctx().request_discard("a menu's page changed");
            }
            if trail.moved {
                ui.ctx().request_repaint();
            }
            r
        });
    ctx.data_mut(|d| {
        if shown.is_some() {
            d.insert_temp(key, trail);
        } else {
            d.remove::<Trail>(key);
        }
    });
    shown
}

/// Whether `key` was pressed; egui no longer moves the focus with it.
fn take_key(ui: &Ui, key: Key) -> bool {
    let pressed = ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    if pressed {
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    }
    pressed
}

/// `text` on one line at most `room` wide, cut with « … ».
fn line(ui: &Ui, text: &str, font: egui::FontId, ink: Color32, room: f32) -> Galley {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(1.0));
    ui.painter().layout_job(job)
}

type Galley = std::sync::Arc<egui::Galley>;

impl Menu<'_> {
    /// Whether the rows being given are those of the page shown.
    fn here(&self) -> bool {
        self.trail.open.len() == self.depth
    }

    /// An action: true once picked, and the menu closes.
    pub fn item(&mut self, item: Item) -> bool {
        self.pick(&item, Kind::Action)
    }

    /// One choice among several, `on` for the current one: true once picked, and the menu
    /// closes.
    pub fn choice(&mut self, item: Item, on: bool) -> bool {
        self.pick(&item, Kind::Choice(on))
    }

    fn pick(&mut self, item: &Item, kind: Kind) -> bool {
        let picked = self.row(item, kind).is_some_and(|r| r.clicked());
        if picked {
            self.ui.close();
        }
        picked
    }

    /// A box to tick: true when `on` has just changed. The menu stays open, to set several
    /// in a row.
    pub fn check(&mut self, item: Item, on: &mut bool) -> bool {
        let changed = self
            .row(&item, Kind::Check(*on))
            .is_some_and(|r| r.clicked());
        if changed {
            *on = !*on;
        }
        changed
    }

    /// A row opening a submenu, filled in by `add`, whose title is the row's label: two
    /// submenus of the same page can't share it. None while the submenu isn't open.
    pub fn sub<R>(&mut self, item: Item, add: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let key = self.id.with(("sub", self.depth, item.label));
        if self.here() {
            let r = self.row(&item, Kind::Sub)?;
            if self.trail.land == Some(Land::Sub(key)) {
                self.land(&r);
            }
            let focus = r.has_focus();
            if r.clicked() || (item.enabled && focus && take_key(self.ui, Key::ArrowRight)) {
                self.go = Some(Go::Enter(key, focus));
            }
            return None;
        }
        if self.trail.open.get(self.depth) != Some(&key) {
            return None;
        }
        self.depth += 1;
        self.met = self.met.max(self.depth);
        if self.here() {
            self.header(item.label);
        }
        let r = add(self);
        self.depth -= 1;
        Some(r)
    }

    /// An action to confirm first: its row opens `question`, over a button that says `yes`
    /// and one that goes back. True once confirmed, and the menu closes.
    pub fn confirm(&mut self, item: Item, question: &str, yes: &str) -> bool {
        let danger = item.danger;
        self.sub(item, |m| m.ask(question, yes, danger))
            .unwrap_or(false)
    }

    /// `question`, over a button that says `yes` and « Annuler », which goes back, or closes
    /// the menu when the question is all it holds. True once confirmed, and the menu closes.
    pub fn ask(&mut self, question: &str, yes: &str, danger: bool) -> bool {
        if !self.here() {
            return false;
        }
        self.words(question, typo::text(13.0), palette::TEXT_SECOND);
        let (yes, no) = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(ROW_PAD as i8, PAD))
            .show(self.ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::splat(8.0);
                    let yes = if danger {
                        let edge = palette::DANGER.gamma_multiply(0.45);
                        super::filled_button(ui, yes, palette::BUTTON, palette::DANGER, edge)
                    } else {
                        super::button(ui, yes, true)
                    };
                    (
                        yes,
                        super::button(ui, crate::tr!("Annuler", "Cancel"), false),
                    )
                })
                .inner
            })
            .inner;
        // Enter pressed twice must not confirm: the keyboard starts on « Annuler ».
        if self.trail.land == Some(Land::First) {
            self.land(&no);
        }
        for r in [&yes, &no] {
            if r.has_focus() {
                let ring = egui::Stroke::new(1.5, palette::ACCENT_LIGHT);
                let (rect, inside) = (r.rect, egui::StrokeKind::Inside);
                self.ui.painter().rect_stroke(rect, 8.0, ring, inside);
            }
        }
        if no.clicked() && self.depth == 0 {
            self.ui.close();
        } else if no.clicked() {
            self.go = Some(Go::Back(no.has_focus()));
        }
        if yes.clicked() {
            self.ui.close();
        }
        yes.clicked()
    }

    /// A line between two groups of rows. Nothing at the top, at the bottom, or beside
    /// another one, so a group can be left out without a thought for its separator.
    pub fn separator(&mut self) {
        if self.here() {
            self.split = self.rows > 0;
        }
    }

    /// A few words in small, on as many lines as needed: why a row is greyed out, where the
    /// project stands.
    pub fn note(&mut self, text: &str) {
        if self.here() {
            self.words(text, typo::text(typo::CAPTION), palette::TEXT_FAINT);
        }
    }

    pub fn ctx(&self) -> &egui::Context {
        self.ui.ctx()
    }

    /// Closes the menu, after a box whose effect shows elsewhere.
    pub fn close(&mut self) {
        self.ui.close();
    }

    /// A text field named `name`, whose text changes as it is typed. True when it has.
    pub fn text(&mut self, text: &mut String, name: &str) -> bool {
        if !self.here() {
            return false;
        }
        self.next();
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(ROW_PAD as i8, PAD))
            .show(self.ui, |ui| {
                let w = ui.available_width();
                entry(ui, text, name, w).changed()
            })
            .inner
    }

    /// A text field and the button `send`, greyed out until the text is `ready`: true once it
    /// is sent, with the button or Enter, and the menu closes. In a submenu, the field takes
    /// the keyboard as the page opens.
    pub fn field(&mut self, text: &mut String, name: &str, send: &str, ready: bool) -> bool {
        if !self.here() {
            return false;
        }
        self.next();
        let take = self.trail.land == Some(Land::First) || (self.fresh && self.depth > 0);
        if take {
            self.trail.land = None;
        }
        let sent = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(ROW_PAD as i8, PAD))
            .show(self.ui, |ui| {
                let row = egui::vec2(ui.available_width(), super::BUTTON_H);
                let ends = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, ends, |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let button = ui
                        .add_enabled_ui(ready, |ui| super::button(ui, send, ready))
                        .inner;
                    let w = ui.available_width();
                    let r = entry(ui, text, name, w);
                    if take {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ready && (button.clicked() || enter)
                })
                .inner
            })
            .inner;
        if sent {
            self.ui.close();
        }
        sent
    }

    fn words(&mut self, text: &str, font: egui::FontId, ink: Color32) {
        self.next();
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(ROW_PAD as i8, PAD))
            .show(self.ui, |ui| {
                let text = egui::RichText::new(text).font(font).color(ink);
                ui.add(egui::Label::new(text).wrap().selectable(false));
            });
    }

    /// Counts what is about to be drawn, after the separator waiting for it.
    fn next(&mut self) {
        if std::mem::take(&mut self.split) {
            let size = egui::vec2(self.ui.available_width(), 2.0 * f32::from(PAD) + 1.0);
            let (_, rect) = self.ui.allocate_space(size);
            self.ui.painter().hline(
                rect.x_range(),
                rect.center().y,
                egui::Stroke::new(1.0, palette::MENU_BORDER),
            );
        }
        self.rows += 1;
    }

    /// Gives the keyboard to `r`.
    fn land(&mut self, r: &Response) {
        self.trail.land = None;
        r.request_focus();
        r.scroll_to_me(None);
    }

    /// A row's place, its id and its background when the pointer or the keyboard is on it.
    fn place(&mut self, label: &str, enabled: bool) -> Response {
        self.next();
        let size = egui::vec2(self.ui.available_width(), ROW_H);
        let (_, rect) = self.ui.allocate_space(size);
        // Its own id on each page: egui's would hand the focus over to the row that takes
        // its place.
        let id = self.id.with((&self.trail.open, self.rows, label));
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let r = self.ui.interact(rect, id, sense);
        if r.gained_focus() {
            r.scroll_to_me(None);
        }
        let p = self.ui.painter();
        if enabled && (r.hovered() || r.has_focus()) {
            p.rect_filled(rect, ROW_ROUND, palette::MENU_HOVER);
        }
        if r.has_focus() {
            let edge = egui::Stroke::new(1.0, palette::ACCENT);
            p.rect_stroke(rect, ROW_ROUND, edge, egui::StrokeKind::Inside);
        }
        r
    }

    /// The submenu's title, which goes back to the page before.
    fn header(&mut self, title: &str) {
        let r = self.place(title, true);
        let rect = r.rect.shrink2(egui::vec2(ROW_PAD, 0.0));
        let p = self.ui.painter();
        icons::paint(p, slot(rect), Icon::ChevronLeft, palette::TEXT_SECOND);
        let left = rect.left() + ICON + ICON_GAP;
        let room = rect.right() - left;
        let g = line(
            self.ui,
            title,
            typo::semibold(typo::TEXT),
            palette::TEXT,
            room,
        );
        let at = egui::pos2(left, rect.center().y - g.size().y / 2.0);
        p.galley(at, g, palette::TEXT);
        let said = crate::trf!("Retour : {title}", "Back: {title}");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
        if r.clicked() {
            self.go = Some(Go::Back(r.has_focus()));
        }
        r.on_hover_cursor(egui::CursorIcon::PointingHand);
        self.split = true;
    }

    /// One row; None when its page isn't the one shown.
    fn row(&mut self, item: &Item, kind: Kind) -> Option<Response> {
        if !self.here() {
            return None;
        }
        let enabled = item.enabled && self.ui.is_enabled();
        let r = self.place(item.label, enabled);
        if enabled && self.trail.land == Some(Land::First) {
            self.land(&r);
        }
        let (ink, icon_ink) = match (enabled, item.danger) {
            (false, _) => {
                let faint = palette::TEXT_FAINT.gamma_multiply(0.6);
                (faint, faint)
            }
            (true, true) => (palette::DANGER, palette::DANGER),
            (true, false) => (palette::TEXT, palette::TEXT_SECOND),
        };
        let rect = r.rect.shrink2(egui::vec2(ROW_PAD, 0.0));
        let (mut left, mut right) = (rect.left(), rect.right());
        let mid = rect.center().y;
        let p = self.ui.painter();
        // The box or the round takes the icon's place.
        match kind {
            Kind::Check(on) => paint_box(p, slot(rect), on, icon_ink),
            Kind::Choice(on) => paint_round(p, slot(rect), on, icon_ink),
            _ => {
                if let Some(icon) = item.icon {
                    icons::paint(p, slot(rect), icon, icon_ink);
                }
            }
        }
        if item.icon.is_some() || matches!(kind, Kind::Check(_) | Kind::Choice(_)) {
            left += ICON + ICON_GAP;
        }
        if kind == Kind::Sub {
            let arrow = egui::Rect::from_center_size(
                egui::pos2(right - ICON / 2.0, mid),
                egui::Vec2::splat(ICON),
            );
            icons::paint(p, arrow, Icon::ChevronRight, palette::TEXT_FAINT);
            right -= ICON + 4.0;
        }
        if let Some(color) = item.dot {
            p.circle_filled(egui::pos2(right - 4.0, mid), 4.0, color);
            right -= 8.0 + ICON_GAP;
        }
        if !item.value.is_empty() {
            let room = rect.width() * VALUE_SHARE;
            let font = typo::text(13.0);
            let g = line(self.ui, item.value, font, palette::TEXT_FAINT, room);
            let at = egui::pos2(right - g.size().x, mid - g.size().y / 2.0);
            right = at.x - ICON_GAP;
            p.galley(at, g, palette::TEXT_FAINT);
        }
        let font = typo::text(typo::TEXT);
        let g = line(self.ui, item.label, font, ink, right - left);
        let cut = g.elided;
        p.galley(egui::pos2(left, mid - g.size().y / 2.0), g, ink);
        let said = if item.value.is_empty() {
            item.label.to_string()
        } else {
            crate::trf!("{} : {}", "{}: {}", item.label, item.value)
        };
        r.widget_info(|| match kind {
            Kind::Check(on) => {
                egui::WidgetInfo::selected(egui::Role::MenuItemCheckBox, enabled, on, &said)
            }
            Kind::Choice(on) => {
                egui::WidgetInfo::selected(egui::Role::MenuItemRadio, enabled, on, &said)
            }
            _ => egui::WidgetInfo::labeled(egui::Role::MenuItem, enabled, &said),
        });
        let r = if enabled {
            r.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            r
        };
        Some(match (item.help, cut) {
            ("", false) => r,
            ("", true) => r.on_hover_text(item.label),
            (help, _) => r.on_hover_text(help),
        })
    }
}

/// A field `width` wide, named and hinted `name`.
fn entry(ui: &mut Ui, text: &mut String, name: &str, width: f32) -> Response {
    let hint = egui::RichText::new(name).color(palette::TEXT_FAINT);
    let frame = egui::Frame::new()
        .fill(palette::CARD)
        .stroke(egui::Stroke::new(1.0, palette::BUTTON_BORDER))
        .corner_radius(ROW_ROUND)
        .inner_margin(egui::Margin::symmetric(10, 8));
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint.font(typo::text(typo::TEXT)))
            .font(typo::text(typo::TEXT))
            .text_color(palette::TEXT)
            .frame(frame)
            .desired_width(width),
    );
    let (enabled, typed) = (ui.is_enabled(), text.clone());
    r.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(enabled, &typed, &typed, name);
        info.label = Some(name.to_string());
        info
    });
    r
}

/// The icon's place at the start of a row.
fn slot(row: egui::Rect) -> egui::Rect {
    egui::Rect::from_center_size(
        egui::pos2(row.left() + ICON / 2.0, row.center().y),
        egui::Vec2::splat(ICON),
    )
}

fn paint_box(p: &egui::Painter, r: egui::Rect, on: bool, ink: Color32) {
    if !on {
        let edge = egui::Stroke::new(1.4, ink);
        p.rect_stroke(r.shrink(1.0), 4.0, edge, egui::StrokeKind::Inside);
        return;
    }
    p.rect_filled(r.shrink(1.0), 4.0, palette::ACCENT);
    let c = r.center();
    let tick = vec![
        c + egui::vec2(-3.2, 0.2),
        c + egui::vec2(-0.9, 2.5),
        c + egui::vec2(3.4, -2.3),
    ];
    let pen = egui::Stroke::new(1.6, palette::ON_ACCENT);
    p.add(egui::Shape::line(tick, pen));
}

fn paint_round(p: &egui::Painter, r: egui::Rect, on: bool, ink: Color32) {
    let edge = if on { palette::ACCENT } else { ink };
    p.circle_stroke(r.center(), ICON / 2.0 - 1.7, egui::Stroke::new(1.4, edge));
    if on {
        p.circle_filled(r.center(), 3.5, palette::ACCENT);
    }
}

/// For the tests of a screen's menu: its rows, open under a button.
#[cfg(test)]
pub(in crate::app) mod testing {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    pub type Opened<S> = Harness<'static, (bool, S)>;

    pub fn opened<S: 'static>(state: S, rows: fn(&mut Menu, &mut S)) -> Opened<S> {
        let mut h = Harness::builder().with_size([600.0, 800.0]).build_ui_state(
            move |ui, (ready, state): &mut (bool, S)| {
                if !std::mem::replace(ready, true) {
                    crate::app::setup_fonts(ui.ctx());
                    return;
                }
                let more = ui.button("Plus");
                show(&more, |m| rows(m, state));
            },
            (false, state),
        );
        h.run();
        click(&mut h, "Plus");
        h
    }

    /// Clicks the row `label`, then waits: two quick clicks would make a double one.
    pub fn click<S>(h: &mut Opened<S>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(24);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::harness;
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// What the menu under test did.
    #[derive(Default)]
    struct Did {
        read: usize,
        trashed: usize,
        shared: bool,
        git: bool,
        /// Leaves « Visibilité » out of the menu.
        no_sub: bool,
        /// More pages to move to, for a menu taller than the window.
        pages: usize,
    }

    type Tested = Harness<'static, (bool, Did)>;

    fn project_menu(ui: &mut Ui, did: &mut Did) {
        let more = ui.button("Plus");
        show(&more, |m| {
            m.separator();
            if m.item(Item::new("Relire le code").icon(Icon::Search)) {
                did.read += 1;
            }
            m.item(Item::new("Remplir").enabled(false));
            m.separator();
            m.separator();
            if !did.no_sub {
                let now = if did.shared { "Partagé" } else { "Privé" };
                m.sub(Item::new("Visibilité").value(now), |m| {
                    if m.choice(Item::new("Privé"), !did.shared) {
                        did.shared = false;
                    }
                    if m.choice(Item::new("Partagé"), did.shared) {
                        did.shared = true;
                    }
                    m.sub(Item::new("Modules"), |m| {
                        m.check(Item::new("Git"), &mut did.git);
                    });
                });
            }
            for i in 0..did.pages {
                m.item(Item::new(&format!("Page {i}")));
            }
            if m.confirm(
                Item::new("Corbeille").icon(Icon::Trash).danger(),
                "Mettre le projet à la corbeille ?",
                "Supprimer",
            ) {
                did.trashed += 1;
            }
            m.separator();
        });
    }

    fn opened(did: Did) -> Tested {
        let mut h = harness(did, project_menu);
        click(&mut h, "Plus");
        h
    }

    fn click(h: &mut Tested, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    fn press(h: &mut Tested, key: Key) {
        h.key_press(key);
        h.run();
    }

    fn seen(h: &Tested, label: &str) -> bool {
        h.query_by_label(label).is_some()
    }

    fn focused(h: &Tested, label: &str) -> bool {
        h.get_by_label(label).is_focused()
    }

    /// The menu's panel, alone on screen.
    fn panel(h: &Tested) -> egui::epaint::RectShape {
        let all: Vec<_> = h
            .output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill == palette::MENU => Some(r.clone()),
                egui::Shape::Vec(v) => v.iter().find_map(|s| match s {
                    egui::Shape::Rect(r) if r.fill == palette::MENU => Some(r.clone()),
                    _ => None,
                }),
                _ => None,
            })
            .collect();
        assert_eq!(all.len(), 1, "one panel, never a cascade");
        all[0].clone()
    }

    fn splits(h: &Tested) -> usize {
        let line = |s: &egui::Shape| matches!(s, egui::Shape::LineSegment { stroke, .. } if stroke.color == palette::MENU_BORDER);
        h.output().shapes.iter().filter(|c| line(&c.shape)).count()
    }

    #[test]
    fn the_panel_and_its_rows_have_the_mockups_sizes() {
        let h = opened(Did::default());
        let back = panel(&h);
        assert_eq!(back.rect.width(), WIDTH);
        assert_eq!(back.corner_radius, egui::CornerRadius::same(12));
        assert_eq!(back.stroke.color, palette::MENU_BORDER);
        for label in ["Relire le code", "Visibilité : Privé", "Corbeille"] {
            assert_eq!(h.get_by_label(label).rect().height(), ROW_H, "{label}");
        }
        assert_eq!(splits(&h), 1, "none at the ends, one between two groups");
    }

    /// A submenu takes the menu's place, under its title; the title goes back.
    #[test]
    fn a_submenu_replaces_the_menu_and_goes_back() {
        let mut h = opened(Did::default());
        let tall = panel(&h).rect;
        click(&mut h, "Visibilité : Privé");
        assert!(seen(&h, "Retour : Visibilité") && seen(&h, "Partagé"));
        assert!(!seen(&h, "Relire le code") && !seen(&h, "Corbeille"));
        let page = panel(&h).rect;
        assert_eq!((page.min, page.width()), (tall.min, tall.width()));
        click(&mut h, "Modules");
        assert!(seen(&h, "Retour : Modules") && !seen(&h, "Partagé"));
        click(&mut h, "Retour : Modules");
        assert!(seen(&h, "Retour : Visibilité"), "one page at a time");
        click(&mut h, "Retour : Visibilité");
        assert!(seen(&h, "Relire le code") && !seen(&h, "Partagé"));
        assert_eq!(panel(&h).rect, tall, "as before");
    }

    /// An action or a choice closes the menu, which opens again on its first page; a box
    /// leaves it open, and a greyed out row does nothing.
    #[test]
    fn a_pick_closes_the_menu_and_a_box_does_not() {
        let mut h = opened(Did::default());
        click(&mut h, "Remplir");
        assert!(seen(&h, "Relire le code"), "greyed out");
        click(&mut h, "Relire le code");
        assert_eq!(h.state().1.read, 1);
        assert!(!seen(&h, "Relire le code"));

        click(&mut h, "Plus");
        click(&mut h, "Visibilité : Privé");
        click(&mut h, "Partagé");
        assert!(h.state().1.shared && !seen(&h, "Partagé"));

        click(&mut h, "Plus");
        assert!(seen(&h, "Relire le code"), "on its first page");
        click(&mut h, "Visibilité : Partagé");
        click(&mut h, "Modules");
        click(&mut h, "Git");
        assert!(h.state().1.git && seen(&h, "Git"));
        click(&mut h, "Git");
        assert!(!h.state().1.git && seen(&h, "Git"));
    }

    #[test]
    fn the_keyboard_goes_through_the_menu() {
        let mut h = opened(Did::default());
        press(&mut h, Key::ArrowDown);
        assert!(focused(&h, "Relire le code"));
        press(&mut h, Key::ArrowDown);
        assert!(focused(&h, "Visibilité : Privé"), "past the greyed out row");
        press(&mut h, Key::ArrowDown);
        press(&mut h, Key::ArrowDown);
        assert!(focused(&h, "Relire le code"), "round to the first");
        press(&mut h, Key::ArrowUp);
        assert!(focused(&h, "Corbeille"));
        press(&mut h, Key::ArrowUp);
        press(&mut h, Key::Enter);
        assert!(seen(&h, "Retour : Visibilité") && focused(&h, "Privé"));
        press(&mut h, Key::ArrowLeft);
        assert!(focused(&h, "Visibilité : Privé"), "back where it was");
        press(&mut h, Key::ArrowRight);
        press(&mut h, Key::ArrowDown);
        press(&mut h, Key::Enter);
        assert!(h.state().1.shared && !seen(&h, "Partagé"), "picked");

        click(&mut h, "Plus");
        click(&mut h, "Visibilité : Partagé");
        press(&mut h, Key::Escape);
        assert!(!seen(&h, "Partagé") && !seen(&h, "Relire le code"));
    }

    /// Nothing is done before « Supprimer », and Enter pressed twice doesn't reach it.
    #[test]
    fn a_dangerous_action_is_confirmed_first() {
        let mut h = opened(Did::default());
        press(&mut h, Key::ArrowUp);
        press(&mut h, Key::Enter);
        assert!(seen(&h, "Mettre le projet à la corbeille ?"));
        assert!(focused(&h, "Annuler"));
        let no = h.get_by_label("Annuler").rect();
        let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
        let ringed =
            |r: &egui::epaint::RectShape| r.rect == no && r.stroke.color == palette::ACCENT_LIGHT;
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Rect(r) if ringed(r))),
            "the keyboard shows"
        );
        let texts = |what: &str| {
            shapes.iter().find_map(|s| match s {
                egui::Shape::Text(t) if t.galley.text() == what => Some(t.galley.clone()),
                _ => None,
            })
        };
        let room = no.width() - texts("Annuler").unwrap().size().x;
        assert!(room >= 8.0, "words away from the border: {room}");
        let question = texts("Mettre le projet à la corbeille ?").unwrap();
        assert!(!question.job.justify, "no stretched words");
        press(&mut h, Key::Enter);
        assert!(focused(&h, "Corbeille"), "back in the menu");
        assert_eq!(h.state().1.trashed, 0);
        click(&mut h, "Corbeille");
        click(&mut h, "Supprimer");
        assert_eq!(h.state().1.trashed, 1);
        assert!(!seen(&h, "Corbeille") && !seen(&h, "Supprimer"));
    }

    /// A field takes the keyboard as its page opens, the left arrow stays in it, and Enter
    /// sends the text once it is ready.
    #[test]
    fn a_field_is_typed_in_and_sent() {
        #[derive(Default)]
        struct Typed {
            text: String,
            sent: Vec<String>,
        }
        let mut h = harness(Typed::default(), |ui, did: &mut Typed| {
            let more = ui.button("Plus");
            show(&more, |m| {
                m.item(Item::new("Design").dot(palette::TEAM_DESIGN));
                m.sub(Item::new("Renommer"), |m| {
                    let ready = !did.text.is_empty();
                    if m.field(&mut did.text, "Nom", "Valider", ready) {
                        did.sent.push(did.text.clone());
                    }
                });
            });
        });
        for label in ["Plus", "Renommer"] {
            if label == "Renommer" {
                let dot = |s: &egui::Shape| matches!(s, egui::Shape::Circle(c) if c.fill == palette::TEAM_DESIGN);
                assert!(h.output().shapes.iter().any(|c| dot(&c.shape)), "its colour");
            }
            h.get_by_label(label).click();
            h.run_steps(24);
        }
        assert!(h.get_by_label("Nom").is_focused());
        h.key_press(Key::Enter);
        h.run_steps(24);
        assert!(h.state().1.sent.is_empty(), "nothing typed yet");
        h.get_by_label("Nom").focus();
        h.run_steps(4);
        h.get_by_label("Nom").type_text("Ete");
        h.run_steps(4);
        h.key_press(Key::ArrowLeft);
        h.run_steps(4);
        assert!(h.query_by_label("Retour : Renommer").is_some(), "in the text");
        h.key_press(Key::Enter);
        h.run_steps(24);
        assert_eq!(h.state().1.sent, ["Ete"]);
        assert!(h.query_by_label("Nom").is_none(), "closed");
    }

    /// The submenu shown can go away (the project was unshared elsewhere): the menu comes
    /// back rather than an empty panel.
    #[test]
    fn a_submenu_that_goes_away_leaves_the_menu() {
        let mut h = opened(Did::default());
        click(&mut h, "Visibilité : Privé");
        h.state_mut().1.no_sub = true;
        h.run();
        assert!(seen(&h, "Relire le code") && !seen(&h, "Partagé"));
    }

    /// A menu taller than the window stays inside it, and is as tall again after a short
    /// page; the keyboard brings its last row into view.
    #[test]
    fn a_long_menu_stays_in_the_window() {
        let mut h = opened(Did {
            pages: 20,
            ..Default::default()
        });
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
        let tall = panel(&h).rect;
        assert!(window.contains_rect(tall), "{tall:?}");
        assert!(tall.height() > 250.0, "{tall:?}");
        click(&mut h, "Visibilité : Privé");
        assert!(panel(&h).rect.height() < tall.height());
        press(&mut h, Key::ArrowLeft);
        assert_eq!(panel(&h).rect, tall);
        press(&mut h, Key::ArrowUp);
        press(&mut h, Key::ArrowUp);
        assert!(focused(&h, "Corbeille"));
        let last = h.get_by_label("Corbeille").rect();
        assert!(tall.contains_rect(last), "{last:?} {tall:?}");
    }
}
