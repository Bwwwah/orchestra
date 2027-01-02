//! The navigation column, beside the bar of spaces: the
//! space's name, whether it is private or shared and its members at the top, a search field
//! (⌘K), the screens with their counters, then the discussion, the settings and the person at
//! the bottom. With the bar it makes a 300 px wide left side.

use super::icons::{self, Icon};
use super::parts::kit;
use super::settings::SettingsTab;
use super::space_rail::RAIL_WIDTH;
use super::style::{palette, typo};
use super::*;
use crate::space;

/// The whole left side, bar of spaces included.
pub(super) const VOLET_WIDTH: f32 = 300.0;
/// The column alone.
pub(super) const NAV_WIDTH: f32 = VOLET_WIDTH - RAIL_WIDTH;
/// The whole left side with the column folded to its icons.
pub(super) const VOLET_FOLDED_WIDTH: f32 = 136.0;
/// The column folded to its icons.
pub(super) const NAV_FOLDED_WIDTH: f32 = VOLET_FOLDED_WIDTH - RAIL_WIDTH;

/// The narrowest window that keeps the column unfolded beside a page, a session or a debate:
/// under it, a side panel of 340 px would leave less than 360 px to what one reads.
const UNFOLDED_FROM: f32 = 1000.0;

/// The column's width, folded or not.
pub(super) fn nav_width(folded: bool) -> f32 {
    if folded { NAV_FOLDED_WIDTH } else { NAV_WIDTH }
}
/// A row: an entry, the search field.
pub(super) const ROW_H: f32 = 34.0;
/// A team's row, a little lower than a screen's.
const TEAM_ROW_H: f32 = 30.0;
/// Room on each side of the column.
const PAD: i8 = 12;
/// The same, folded: the rows are 44 px wide, in a 64 px column.
const PAD_FOLDED: i8 = 10;
/// The button that folds the column, in the corner of the space's name.
const FOLD_SIZE: f32 = 28.0;
const ROUND: f32 = 8.0;
/// The room kept between an entry's name and its counter.
const COUNT_GAP: f32 = 8.0;

/// A screen the column opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    /// « Demander à l'IA », in violet.
    Ask,
    Dashboard,
    Projects,
    Tasks,
    Sessions,
    Inbox,
    Debates,
    Wiki,
    Skills,
}

impl Entry {
    pub const ALL: [Entry; 9] = [
        Entry::Ask,
        Entry::Dashboard,
        Entry::Projects,
        Entry::Tasks,
        Entry::Sessions,
        Entry::Inbox,
        Entry::Debates,
        Entry::Wiki,
        Entry::Skills,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Entry::Ask => crate::tr!("Demander à l'IA", "Ask the AI"),
            Entry::Dashboard => crate::tr!("Tableau de bord", "Dashboard"),
            Entry::Projects => crate::tr!("Projets", "Projects"),
            Entry::Tasks => crate::tr!("Mes tâches", "My tasks"),
            Entry::Sessions => crate::tr!("Sessions IA", "AI sessions"),
            Entry::Inbox => crate::tr!("Boîte de réception", "Inbox"),
            Entry::Debates => crate::tr!("Débats", "Debates"),
            Entry::Wiki => crate::tr!("Wiki", "Wiki"),
            Entry::Skills => crate::tr!("Skills", "Skills"),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Entry::Ask => Icon::Chat,
            Entry::Dashboard => Icon::Home,
            Entry::Projects => Icon::Board,
            Entry::Tasks => Icon::TodoList,
            Entry::Sessions => Icon::Sparkle,
            Entry::Inbox => Icon::Download,
            Entry::Debates => Icon::Quote,
            Entry::Wiki => Icon::Page,
            Entry::Skills => Icon::Library,
        }
    }
}

/// A counter beside an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Count {
    #[default]
    None,
    /// A number in grey: how many there are.
    Plain(usize),
    /// A violet badge: messages not read.
    Badge(usize),
    /// A violet badge: what waits for something the person does.
    Todo(usize),
}

impl Count {
    /// A counter of `n`, nothing for 0.
    fn plain(n: usize) -> Count {
        if n > 0 { Count::Plain(n) } else { Count::None }
    }
    fn badge(n: usize) -> Count {
        if n > 0 { Count::Badge(n) } else { Count::None }
    }
    fn todo(n: usize) -> Count {
        if n > 0 { Count::Todo(n) } else { Count::None }
    }
}

/// An entry's state this frame.
#[derive(Clone, Debug, Default)]
pub(super) struct Row {
    pub count: Count,
    /// None: it can be clicked; else why it can't, on hover.
    pub off: Option<&'static str>,
}

/// A team of the space, under the screens.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NavTeam {
    /// What the dashboard is filtered on.
    pub id: String,
    pub name: String,
    pub color: Color32,
    /// Who works in it, humans and AIs, the first one first.
    pub who: Vec<String>,
    /// A click prepares it (`to_prepare`) instead of showing its dashboard.
    pub prepare: bool,
}

/// Whether the team `id` of `teams` is still to prepare: the Design team without an AI.
fn to_prepare(teams: &[crate::model::Team], id: &str) -> bool {
    id == crate::teams::DESIGN && teams.iter().any(|t| t.id == id && !t.any_ai())
}

impl NavTeam {
    /// A team of the space as the screens draw it (who works in it isn't said yet).
    pub(super) fn of(t: &crate::model::Team) -> NavTeam {
        NavTeam {
            id: t.id.clone(),
            name: t.name.clone(),
            color: crate::teams::rgb(&t.color)
                .map_or(palette::TEXT_FAINT, |[r, g, b]| Color32::from_rgb(r, g, b)),
            who: Vec::new(),
            prepare: false,
        }
    }
}

/// The space's teams until the space keeps its own: the four of every new space, nobody in
/// them yet.
pub(super) fn default_teams() -> Vec<NavTeam> {
    [
        (
            "design",
            crate::tr!("Design", "Design"),
            palette::TEAM_DESIGN,
        ),
        (
            "dev",
            crate::tr!("Développement", "Development"),
            palette::TEAM_DEV,
        ),
        ("tests", crate::tr!("Tests", "Tests"), palette::TEAM_TESTS),
        (
            "security",
            crate::tr!("Sécurité", "Security"),
            palette::TEAM_SECURITY,
        ),
    ]
    .into_iter()
    .map(|(id, name, color)| NavTeam {
        id: id.into(),
        name: name.into(),
        color,
        who: Vec::new(),
        prepare: false,
    })
    .collect()
}

/// « Claude », « Claude +1 »: the first one who works in the team, then how many more.
pub(super) fn who_line(who: &[String]) -> String {
    match who {
        [] => String::new(),
        [one] => one.clone(),
        [first, rest @ ..] => format!("{first} +{}", rest.len()),
    }
}

/// What the column shows.
#[derive(Clone, Debug, Default)]
pub(super) struct NavState {
    pub space: String,
    /// The space is a team server's, not this computer's alone.
    pub shared: bool,
    pub members: usize,
    /// The entry of the screen shown, if one is.
    pub current: Option<Entry>,
    /// In `Entry::ALL`'s order.
    pub rows: Vec<Row>,
    /// The unread messages of the team discussion, all channels together.
    pub discussion: usize,
    pub discussion_on: bool,
    pub settings_on: bool,
    pub me: String,
    /// The person's role in the space; empty in a space of this computer.
    pub role: String,
    /// Only the icons, a violet dot in place of the counters.
    pub folded: bool,
    /// Under the screens, unfolded only.
    pub teams: Vec<NavTeam>,
    /// The team the dashboard shown is filtered on.
    pub team_on: Option<String>,
}

/// What the person chose in the column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NavPick {
    Go(Entry),
    Search,
    Discussion,
    Settings,
    Profile,
    /// The button at the top: fold the column or unfold it.
    Fold,
    /// The dashboard filtered on this team, by its index in `NavState::teams`.
    Team(usize),
}

/// « Privé · 1 membre », « Partagé · 4 membres ».
pub(super) fn space_line(shared: bool, members: usize) -> String {
    let kind = if shared {
        crate::tr!("Partagé", "Shared")
    } else {
        crate::tr!("Privé", "Private")
    };
    let who = if members <= 1 {
        crate::tr!("1 membre", "1 member").to_string()
    } else {
        crate::trf!("{members} membres", "{members} members")
    };
    format!("{kind} · {who}")
}

/// What a row says to a screen reader and on hover: its name and its counter.
fn said(label: &str, count: Count) -> String {
    match count {
        Count::None => label.to_string(),
        Count::Plain(n) => format!("{label}, {n}"),
        Count::Todo(n) => crate::trf!("{label}, {n} à traiter", "{label}, {n} to deal with"),
        Count::Badge(1) => crate::trf!("{label}, 1 non lu", "{label}, 1 unread"),
        Count::Badge(n) => crate::trf!("{label}, {n} non lus", "{label}, {n} unread"),
    }
}

/// The violet badge, its right edge at `right`; its width.
fn paint_badge(p: &egui::Painter, right: egui::Pos2, n: usize) -> f32 {
    let g = p.layout_no_wrap(kit::badge_text(n), typo::semibold(11.0), Color32::WHITE);
    let h = kit::BADGE_H;
    let w = (g.size().x + 10.0).max(h);
    let rect = egui::Rect::from_min_size(right - egui::vec2(w, h / 2.0), egui::vec2(w, h));
    p.rect_filled(rect, h / 2.0, palette::ACCENT);
    p.galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
    w
}

/// One row of the column: its icon, its name, its counter on the right. `violet`: the row of
/// « Demander à l'IA », on a violet ground of its own.
#[allow(clippy::too_many_arguments)]
fn nav_row(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    count: Count,
    selected: bool,
    off: Option<&str>,
    folded: bool,
    violet: bool,
) -> egui::Response {
    let w = ui.available_width();
    let sense = if off.is_some() {
        egui::Sense::hover()
    } else {
        egui::Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), sense);
    let p = ui.painter().with_clip_rect(rect);
    let fill = match (selected, resp.hovered() && off.is_none()) {
        (true, _) if violet => Some(palette::ASK_ON),
        (true, _) => Some(palette::RAISED),
        (false, true) if violet => Some(palette::AI_ROW),
        (false, true) => Some(palette::CARD_HOVER),
        _ => violet.then_some(palette::AI_CARD),
    };
    if let Some(fill) = fill {
        p.rect_filled(rect, ROUND, fill);
    }
    let (ink, icon_ink) = if violet {
        (palette::ASK, palette::ASK)
    } else if off.is_some() {
        let dim = palette::TEXT_FAINT.gamma_multiply(0.6);
        (dim, dim)
    } else if selected {
        (palette::TEXT, palette::ACCENT_LIGHT)
    } else {
        (palette::TEXT_SECOND, palette::TEXT_SECOND)
    };
    let icon_x = if folded {
        rect.center().x
    } else {
        rect.left() + 20.0
    };
    icons::paint(
        &p,
        egui::Rect::from_center_size(egui::pos2(icon_x, rect.center().y), egui::Vec2::splat(18.0)),
        icon,
        icon_ink,
    );
    if folded {
        // What waits for the person is one violet dot on the icon's corner.
        if let Count::Badge(_) | Count::Todo(_) = count {
            let at = egui::pos2(icon_x + 9.0, rect.center().y - 8.0);
            p.circle_filled(at, 5.0, palette::SIDE);
            p.circle_filled(at, 3.5, palette::ACCENT);
        }
        let name = said(label, count);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, off.is_none(), selected, &name)
        });
        return match off {
            Some(why) => resp.on_hover_text(why),
            None => resp
                .on_hover_text(name)
                .on_hover_cursor(egui::CursorIcon::PointingHand),
        };
    }
    let right = rect.right_center() - egui::vec2(10.0, 0.0);
    let mut room = right.x;
    match count {
        Count::None => {}
        Count::Plain(n) => {
            let g = p.layout_no_wrap(n.to_string(), typo::text(12.0), palette::TEXT_FAINT);
            room -= g.size().x + COUNT_GAP;
            p.galley(
                right - egui::vec2(g.size().x, g.size().y / 2.0),
                g,
                palette::TEXT_FAINT,
            );
        }
        Count::Badge(n) | Count::Todo(n) => {
            room -= paint_badge(&p, right, n) + COUNT_GAP;
        }
    }
    let left = rect.left() + 40.0;
    // Too long for the room before the counter, the name ends with « … ».
    let mut job =
        egui::text::LayoutJob::simple_singleline(label.to_string(), typo::medium(14.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width((room - left).max(1.0));
    let g = p.layout_job(job);
    p.galley(egui::pos2(left, rect.center().y - g.size().y / 2.0), g, ink);
    let name = said(label, count);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, off.is_none(), selected, &name)
    });
    match off {
        Some(why) => resp.on_hover_text(why),
        None => resp.on_hover_cursor(egui::CursorIcon::PointingHand),
    }
}

/// A team's row: its colour dot, its name, who works in it on the right.
fn team_row(ui: &mut egui::Ui, t: &NavTeam, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, TEAM_ROW_H), egui::Sense::click());
    let p = ui.painter().with_clip_rect(rect);
    if selected {
        p.rect_filled(rect, ROUND, palette::RAISED);
    } else if resp.hovered() {
        p.rect_filled(rect, ROUND, palette::CARD_HOVER);
    }
    p.circle_filled(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        4.0,
        t.color,
    );
    let who = who_line(&t.who);
    let right = rect.right() - 10.0;
    let mut room = right;
    if !who.is_empty() {
        let g = p.layout_no_wrap(who.clone(), typo::text(12.0), palette::TEXT_FAINT);
        room -= g.size().x + 8.0;
        p.galley(
            egui::pos2(right - g.size().x, rect.center().y - g.size().y / 2.0),
            g,
            palette::TEXT_FAINT,
        );
    }
    let left = rect.left() + 40.0;
    let ink = if selected {
        palette::TEXT
    } else {
        palette::TEXT_SECOND
    };
    let g = p.layout(t.name.clone(), typo::medium(13.0), ink, f32::INFINITY);
    p.with_clip_rect(egui::Rect::from_x_y_ranges(
        left..=room.max(left),
        rect.y_range(),
    ))
    .galley(egui::pos2(left, rect.center().y - g.size().y / 2.0), g, ink);
    let name = if who.is_empty() {
        t.name.clone()
    } else {
        format!("{}, {who}", t.name)
    };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name));
    let hover = if t.prepare {
        crate::trf!("Préparer l'équipe {}", "Prepare the {} team", t.name)
    } else {
        crate::trf!(
            "Tableau de bord de l'équipe {}",
            "The {} team's dashboard",
            t.name
        )
    };
    resp.on_hover_text(hover)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The search field: its icon, « Rechercher », the shortcut on the right.
fn search_field(ui: &mut egui::Ui, folded: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(
        rect,
        ROUND,
        if resp.hovered() {
            palette::CARD_HOVER
        } else {
            palette::CARD
        },
    );
    p.rect_stroke(
        rect,
        ROUND,
        egui::Stroke::new(1.0, palette::BORDER),
        egui::StrokeKind::Inside,
    );
    let key = if cfg!(target_os = "macos") {
        "⌘K"
    } else {
        "Ctrl+K"
    };
    let name = crate::trf!("Rechercher ({key})", "Search ({key})");
    if folded {
        icons::paint(
            p,
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(15.0)),
            Icon::Search,
            palette::TEXT_SECOND,
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        return resp
            .on_hover_text(name)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    icons::paint(
        p,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            egui::Vec2::splat(15.0),
        ),
        Icon::Search,
        palette::TEXT_FAINT,
    );
    p.text(
        rect.left_center() + egui::vec2(34.0, 0.0),
        egui::Align2::LEFT_CENTER,
        crate::tr!("Rechercher", "Search"),
        typo::text(13.0),
        palette::TEXT_FAINT,
    );
    let g = p.layout_no_wrap(key.into(), typo::semibold(11.0), palette::TEXT_SECOND);
    let badge = egui::Rect::from_center_size(
        rect.right_center() - egui::vec2(8.0 + g.size().x / 2.0 + 5.0, 0.0),
        g.size() + egui::vec2(10.0, 4.0),
    );
    p.rect_filled(badge, 4.0, palette::RAISED);
    p.galley(badge.center() - g.size() / 2.0, g, palette::TEXT_SECOND);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The button at the top of the column: it folds the column to its icons or unfolds it.
fn fold_button(ui: &mut egui::Ui, rect: egui::Rect, folded: bool) -> egui::Response {
    let resp = ui.interact(rect, ui.id().with("nav-fold"), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, ROUND, palette::CARD_HOVER);
    }
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.0)),
        Icon::Sidebar,
        if resp.hovered() {
            palette::TEXT
        } else {
            palette::TEXT_SECOND
        },
    );
    let name = if folded {
        crate::tr!("Déplier la colonne", "Unfold the column")
    } else {
        crate::tr!("Replier la colonne", "Fold the column")
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp.on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The person at the very bottom: their chip, their name, their role.
fn profile(ui: &mut egui::Ui, me: &str, role: &str, folded: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 44.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, ROUND, palette::CARD_HOVER);
    }
    let chip = egui::Rect::from_center_size(
        egui::pos2(
            if folded {
                rect.center().x
            } else {
                rect.left() + 20.0
            },
            rect.center().y,
        ),
        egui::Vec2::splat(28.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(chip), |ui| {
        kit::member_chip(ui, &kit::Member { name: me, ai: None }, 28.0)
    });
    if folded {
        let name = if role.is_empty() {
            crate::trf!("{me}, ton profil", "{me}, your profile")
        } else {
            crate::trf!("{me}, {role}, ton profil", "{me}, {role}, your profile")
        };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        return resp
            .on_hover_text(name)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let p = ui
        .painter()
        .with_clip_rect(rect.shrink2(egui::vec2(4.0, 0.0)));
    let x = rect.left() + 42.0;
    if role.is_empty() {
        p.text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            me,
            typo::medium(13.0),
            palette::TEXT,
        );
    } else {
        p.text(
            egui::pos2(x, rect.center().y - 1.0),
            egui::Align2::LEFT_BOTTOM,
            me,
            typo::medium(13.0),
            palette::TEXT,
        );
        p.text(
            egui::pos2(x, rect.center().y + 1.0),
            egui::Align2::LEFT_TOP,
            role,
            typo::text(11.5),
            palette::TEXT_FAINT,
        );
    }
    let name = if role.is_empty() {
        crate::trf!("{me}, ton profil", "{me}, your profile")
    } else {
        crate::trf!("{me}, {role}, ton profil", "{me}, {role}, your profile")
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The space's name at the top of the column, which opens its menu (`nav_space_menu`).
fn space_button_id() -> egui::Id {
    egui::Id::unique("nav-space")
}

/// The space's name and an arrow, then private or shared and its members, in `rect`.
fn space_name(ui: &mut egui::Ui, rect: egui::Rect, s: &NavState) {
    let resp = ui.interact(rect, space_button_id(), egui::Sense::click());
    let p = ui.painter();
    let around = rect.expand2(egui::vec2(6.0, 3.0));
    if resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp)) {
        p.rect_filled(around, ROUND, palette::CARD_HOVER);
    }
    if resp.has_focus() {
        let ring = egui::Stroke::new(1.5, palette::ACCENT);
        p.rect_stroke(around, ROUND, ring, egui::StrokeKind::Inside);
    }
    let arrow = 12.0;
    let font = typo::title(16.0);
    let mut job = egui::text::LayoutJob::simple_singleline(s.space.clone(), font, palette::TEXT);
    let room = rect.width() - arrow - 10.0;
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(1.0));
    let g = p.layout_job(job);
    let at = rect.left_top() + egui::vec2(2.0, 2.0);
    let middle = at + egui::vec2(g.size().x + 6.0 + arrow / 2.0, g.size().y / 2.0);
    p.galley(at, g, palette::TEXT);
    let arrow = egui::Rect::from_center_size(middle, egui::Vec2::splat(arrow));
    icons::paint(p, arrow, Icon::ChevronDown, palette::TEXT_SECOND);
    let under = space_line(s.shared, s.members);
    p.with_clip_rect(rect).text(
        rect.left_bottom() + egui::vec2(2.0, -2.0),
        egui::Align2::LEFT_BOTTOM,
        &under,
        typo::text(12.0),
        palette::TEXT_FAINT,
    );
    let line = format!("{}, {under}", s.space);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &line));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// The column's content, `top` points under its upper edge; `extra` draws above the
/// discussion (the update cards). The screens scroll when the window is short.
pub(super) fn nav(
    ui: &mut egui::Ui,
    top: f32,
    s: &NavState,
    extra: impl FnOnce(&mut egui::Ui),
) -> Option<NavPick> {
    let mut pick = None;
    let folded = s.folded;
    let pad = if folded { PAD_FOLDED } else { PAD };
    let margin = egui::Margin::symmetric(pad, 0);
    // The bottom first, so the screens leave it its room.
    egui::Panel::bottom("nav-bottom")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().inner_margin(egui::Margin {
            left: pad,
            right: pad,
            top: 0,
            bottom: 10,
        }))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            // The update cards need the whole width: they wait for the column to unfold.
            if !folded {
                extra(ui);
            }
            ui.add_space(6.0);
            let r = ui.available_rect_before_wrap();
            ui.painter().hline(
                r.x_range(),
                r.top(),
                egui::Stroke::new(1.0, palette::BORDER),
            );
            ui.add_space(8.0);
            let talk = nav_row(
                ui,
                Icon::People,
                crate::tr!("Discussion", "Discussion"),
                Count::badge(s.discussion),
                s.discussion_on,
                None,
                folded,
                false,
            );
            super::tutorial::mark(ui, "nav:discussion", talk.rect);
            if talk.clicked() {
                pick = Some(NavPick::Discussion);
            }
            if nav_row(
                ui,
                Icon::Gear,
                crate::tr!("Réglages", "Settings"),
                Count::None,
                s.settings_on,
                None,
                folded,
                false,
            )
            .clicked()
            {
                pick = Some(NavPick::Settings);
            }
            ui.add_space(4.0);
            if profile(ui, &s.me, &s.role, folded).clicked() {
                pick = Some(NavPick::Profile);
            }
        });
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.add_space(top);
        // The space: its name, then private or shared and its members.
        // Folded, only the button that unfolds the column stays at the top.
        let w = ui.available_width();
        let (head, _) = ui.allocate_exact_size(egui::vec2(w, 42.0), egui::Sense::hover());
        let fold = if folded {
            egui::Rect::from_center_size(head.center(), egui::vec2(w, ROW_H))
        } else {
            egui::Rect::from_min_size(
                head.right_top() - egui::vec2(FOLD_SIZE, 0.0),
                egui::Vec2::splat(FOLD_SIZE),
            )
        };
        if !folded {
            // The name keeps clear of the button.
            let edge = egui::pos2(fold.left() - 4.0, head.max.y);
            space_name(ui, egui::Rect::from_min_max(head.min, edge), s);
        }
        if fold_button(ui, fold, folded).clicked() {
            pick = Some(NavPick::Fold);
        }
        ui.add_space(12.0);
        if search_field(ui, folded).clicked() {
            pick = Some(NavPick::Search);
        }
        ui.add_space(12.0);
        egui::ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, e) in Entry::ALL.into_iter().enumerate() {
                    let row = s.rows.get(i).cloned().unwrap_or_default();
                    if nav_row(
                        ui,
                        e.icon(),
                        e.label(),
                        row.count,
                        s.current == Some(e),
                        row.off,
                        folded,
                        e == Entry::Ask,
                    )
                    .clicked()
                    {
                        pick = Some(NavPick::Go(e));
                    }
                }
                // The teams need their names: they wait for the column to unfold.
                if !folded && !s.teams.is_empty() {
                    ui.add_space(16.0);
                    let (title, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 20.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().text(
                        title.left_center() + egui::vec2(10.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        crate::tr!("ÉQUIPES", "TEAMS"),
                        typo::semibold(11.0),
                        palette::TEXT_FAINT,
                    );
                    for (i, t) in s.teams.iter().enumerate() {
                        if team_row(ui, t, s.team_on.as_deref() == Some(t.id.as_str())).clicked() {
                            pick = Some(NavPick::Team(i));
                        }
                    }
                }
            });
    });
    pick
}

/// Whether a screen asks for the column folded: never by default; on the second level, when
/// « Repli automatique » is on (`setting`) or the window is too narrow for both.
fn asks_to_fold(second_level: bool, setting: bool, window: f32) -> bool {
    second_level && (setting || window < UNFOLDED_FROM)
}

/// Folded or not: what the screen asks for (`auto`), unless the person's button chose
/// otherwise while the screen asked for the same thing.
fn folded_by(auto: bool, by_hand: Option<(bool, bool)>) -> bool {
    match by_hand {
        Some((asked, chosen)) if asked == auto => chosen,
        _ => auto,
    }
}

/// « administrateur » → « Administrateur ».
pub(super) fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

impl NotesApp {
    /// The entry of the screen shown: Projets on a project's page, Wiki on another page.
    /// None on the settings, which have their own button.
    fn nav_current(&self) -> Option<Entry> {
        if self.settings_shown() {
            return None;
        }
        match self.view {
            View::Home => Some(Entry::Dashboard),
            View::Projects => Some(Entry::Projects),
            View::Tasks => Some(Entry::Tasks),
            View::Orchestra => Some(Entry::Sessions),
            View::Inbox => Some(Entry::Inbox),
            View::Ask => Some(Entry::Ask),
            View::Debates => Some(Entry::Debates),
            View::Skills => Some(Entry::Skills),
            View::Browser if self.browser_from_session() => Some(Entry::Sessions),
            View::Browser | View::Mockups => Some(Entry::Projects),
            View::Trash | View::DesignTeam => None,
            View::Page => self.current.as_deref().map(|id| {
                if super::wiki::in_wiki(&self.ws, id) {
                    Entry::Wiki
                } else {
                    Entry::Projects
                }
            }),
        }
    }

    /// The page « Wiki » opens: the last page shown if it is one of the Wiki's, else the first
    /// one at the top, else the first one of a project.
    fn wiki_page(&self) -> Option<String> {
        let listed = |p: &&crate::model::Page| !p.trashed && super::wiki::in_wiki(&self.ws, &p.id);
        let shown = self.current.as_deref().and_then(|id| self.ws.page(id));
        shown
            .filter(listed)
            .or_else(|| self.ws.children(None).into_iter().find(listed))
            .or_else(|| self.ws.pages.iter().find(listed))
            .map(|p| p.id.clone())
    }

    /// Whether the screen shown is on the second level of navigation: a page (a project's, a
    /// wiki page, a database), its « Aperçu », the trash, the settings, a session followed, a debate. The first
    /// level is the column's own entries (questions, dashboard, projects, tasks, sessions, inbox, debates);
    /// a screen of the second level is where one works: the column leaves it room when asked
    /// to (« Repli automatique ») or when the window is narrow.
    fn nav_second_level(&self) -> bool {
        self.settings_tab.is_some()
            || matches!(
                self.view,
                View::Page | View::Trash | View::Browser | View::DesignTeam | View::Mockups
            )
            || self.follows_session()
            || self.debate_shown().is_some()
    }

    /// What the screen shown asks for, in the window as wide as it is: `asks_to_fold`.
    fn nav_auto(&self, ctx: &egui::Context) -> bool {
        asks_to_fold(
            self.nav_second_level(),
            self.ws.settings.nav_auto_fold,
            ctx.content_rect().width(),
        )
    }

    /// Whether the column is folded to its icons: what the screen asks for, unless the
    /// person's button said otherwise while it asked for the same thing.
    fn nav_folded(&self, ctx: &egui::Context) -> bool {
        folded_by(self.nav_auto(ctx), self.nav_fold_by_hand)
    }

    fn nav_state(&self, ctx: &egui::Context) -> NavState {
        let space = space::current();
        let shared = !matches!(space.kind, space::SpaceKind::Local);
        let mut people: std::collections::BTreeSet<&str> = Default::default();
        for p in self.ws.pages.iter().filter(|p| !p.trashed) {
            if let Some(pr) = &p.project {
                people.extend(
                    pr.members
                        .iter()
                        .filter(|m| m.ai.is_empty())
                        .map(|m| m.id.as_str()),
                );
            }
        }
        let me = super::members_ui::my_id(ctx);
        let tasks = super::my_tasks::sidebar_count(&self.ws, &me, &self.my_tasks_now());
        let waiting = self.inbox_waiting().len();
        let rows = Entry::ALL
            .into_iter()
            .map(|e| match e {
                Entry::Tasks => Row {
                    count: Count::plain(tasks),
                    off: None,
                },
                Entry::Sessions => Row {
                    count: Count::plain(self.orch.runs.len()),
                    off: None,
                },
                Entry::Inbox => Row {
                    count: Count::todo(waiting),
                    off: None,
                },
                Entry::Debates => Row {
                    count: Count::plain(super::debate_ui::open_count(&self.ws)),
                    off: None,
                },
                Entry::Ask
                | Entry::Dashboard
                | Entry::Projects
                | Entry::Wiki
                | Entry::Skills => Row::default(),
            })
            .collect();
        // The dashboard filtered on a team lights the team's row, not « Tableau de bord ».
        let current = self.nav_current();
        let team_on = self
            .dashboard_team
            .clone()
            .filter(|_| current == Some(Entry::Dashboard));
        let team_on = if self.view == View::DesignTeam && !self.settings_shown() {
            Some(crate::teams::DESIGN.to_string())
        } else {
            team_on
        };
        let mut teams = default_teams();
        for t in &mut teams {
            t.prepare = to_prepare(&self.ws.teams, &t.id);
        }
        NavState {
            space: self.listed_name(&space),
            shared,
            members: people.len().max(1),
            current: if team_on.is_some() { None } else { current },
            teams,
            team_on,
            folded: self.nav_folded(ctx),
            rows,
            discussion: self.team_talk_unread(ctx),
            discussion_on: self.team_talk.open,
            settings_on: self.settings_tab.is_some(),
            me: self.my_name(),
            role: if shared {
                crate::team::Role::from_key(&space.role)
                    .map(|r| capitalized(r.label()))
                    .unwrap_or_default()
            } else {
                String::new()
            },
        }
    }

    /// Shows the screen of entry `e` (the column's rows, the ⌘K palette's actions).
    pub(super) fn go_to_entry(&mut self, e: Entry, actions: &mut Vec<Action>) {
        self.leave_settings();
        match e {
            Entry::Ask => self.view = View::Ask,
            Entry::Dashboard => {
                self.view = View::Home;
                self.dashboard_team = None;
            }
            Entry::Projects => self.view = View::Projects,
            Entry::Tasks => self.view = View::Tasks,
            Entry::Sessions => self.view = View::Orchestra,
            Entry::Inbox => self.view = View::Inbox,
            Entry::Debates => self.show_debates(),
            Entry::Wiki => actions.push(match self.wiki_page() {
                Some(id) => Action::Open(id),
                None => Action::NewPage(None),
            }),
            Entry::Skills => self.view = View::Skills,
        }
    }

    /// The dashboard filtered on the team `id`.
    pub(super) fn show_team_dashboard(&mut self, id: String) {
        self.leave_settings();
        self.view = View::Home;
        self.dashboard_team = Some(id);
    }

    /// The navigation column, beside the bar of spaces.
    pub(super) fn nav_column(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let state = self.nav_state(ui.ctx());
        let dark = ui.visuals().dark_mode;
        let resp = egui::Panel::left("nav-column")
            .exact_size(nav_width(state.folded))
            .resizable(false)
            .frame(egui::Frame::new().fill(palette::SIDE))
            .show(ui, |ui| {
                // Its top moves the window, like the strip beside it.
                let top = ui.max_rect().min;
                let drag = egui::Rect::from_min_size(
                    top,
                    egui::vec2(nav_width(state.folded), 14.0 + 42.0),
                );
                chrome::window_drag_area(ui, drag, ui.scope_id().with("nav-drag"));
                nav(ui, 14.0, &state, |ui| {
                    let t = chrome::side_tone(dark);
                    self.newer_data_card(ui, &t);
                    self.update_card(ui, &t);
                })
            });
        let r = resp.response.rect;
        ui.painter().vline(
            r.right() - 0.5,
            r.y_range(),
            egui::Stroke::new(1.0, palette::BORDER),
        );
        // Inside the window's edges, so the tour's outline around it stays on screen.
        super::tutorial::mark(ui, "nav:column", r.shrink(8.0));
        if let Some(name) = ui.ctx().read_response(space_button_id()).filter(|_| !state.folded) {
            self.nav_space_menu(&name, actions);
        }
        match resp.inner {
            Some(NavPick::Go(e)) => self.go_to_entry(e, actions),
            Some(NavPick::Search) => {
                self.search_open = true;
                self.search_focus = true;
            }
            Some(NavPick::Discussion) => {
                self.toggle_team_talk();
            }
            Some(NavPick::Settings) => self.open_settings(SettingsTab::General),
            Some(NavPick::Profile) => self.open_settings(SettingsTab::Collab),
            Some(NavPick::Fold) => {
                self.nav_fold_by_hand = Some((self.nav_auto(ui.ctx()), !state.folded));
            }
            Some(NavPick::Team(i)) => {
                if let Some(t) = state.teams.get(i) {
                    if t.prepare {
                        self.show_design_team();
                    } else {
                        self.show_team_dashboard(t.id.clone());
                    }
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// The search field's name, with the shortcut as this computer writes it.
    const SEARCH: &str = if cfg!(target_os = "macos") {
        "Rechercher (⌘K)"
    } else {
        "Rechercher (Ctrl+K)"
    };

    fn state() -> NavState {
        let mut rows = vec![Row::default(); Entry::ALL.len()];
        rows[Entry::Tasks as usize].count = Count::Plain(3);
        rows[Entry::Inbox as usize].count = Count::Todo(2);
        rows[Entry::Debates as usize].off = Some("Les débats arrivent bientôt.");
        NavState {
            space: "Atelier".into(),
            shared: false,
            members: 1,
            current: Some(Entry::Projects),
            rows,
            discussion: 0,
            me: "Camille Martin".into(),
            ..Default::default()
        }
    }

    /// The column alone, `NAV_WIDTH` wide in a window `h` high, its pick kept in the state.
    fn harness(s: NavState, h: f32) -> Harness<'static, (bool, NavState, Option<NavPick>)> {
        let mut harness = Harness::builder().with_size([500.0, h]).build_ui_state(
            |ui, (ready, s, pick): &mut (bool, NavState, Option<NavPick>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                egui::Panel::left("nav")
                    .exact_size(NAV_WIDTH)
                    .resizable(false)
                    // As the app draws it: no margin of its own, so the rows have their real width.
                    .frame(egui::Frame::new().fill(palette::SIDE))
                    .show(ui, |ui| {
                        if let Some(p) = nav(ui, 14.0, s, |_| {}) {
                            *pick = Some(p);
                        }
                    });
            },
            (false, s, None),
        );
        harness.run();
        harness
    }

    #[test]
    fn only_a_design_team_without_an_ai_is_to_prepare() {
        let mut teams = crate::teams::defaults();
        assert!(to_prepare(&teams, "design"));
        assert!(!to_prepare(&teams, "dev") && !to_prepare(&[], "design"));
        // A person alone doesn't draw by themselves in a session.
        teams[0].add_person("cle-a");
        assert!(to_prepare(&teams, "design"));
        teams[0].add_ai("claude-code");
        assert!(!to_prepare(&teams, "design"));
    }

    #[test]
    fn the_left_side_is_300_px_wide() {
        assert_eq!(RAIL_WIDTH + NAV_WIDTH, 300.0);
    }

    #[test]
    fn the_space_says_private_or_shared_and_its_members() {
        assert_eq!(space_line(false, 1), "Privé · 1 membre");
        assert_eq!(space_line(false, 0), "Privé · 1 membre");
        assert_eq!(space_line(true, 4), "Partagé · 4 membres");
        let h = harness(state(), 700.0);
        h.get_by_label("Atelier, Privé · 1 membre");
        h.get_by_label(SEARCH);
    }

    #[test]
    fn each_screen_has_its_row_and_counter() {
        let mut h = harness(state(), 700.0);
        let mut last = 0.0;
        for (e, said) in [
            (Entry::Ask, "Demander à l'IA"),
            (Entry::Dashboard, "Tableau de bord"),
            (Entry::Projects, "Projets"),
            (Entry::Tasks, "Mes tâches, 3"),
            (Entry::Sessions, "Sessions IA"),
            (Entry::Inbox, "Boîte de réception, 2 à traiter"),
            (Entry::Debates, "Débats"),
            (Entry::Wiki, "Wiki"),
            (Entry::Skills, "Skills"),
        ] {
            let r = h.get_by_label(said).rect();
            assert_eq!(r.height(), ROW_H, "{e:?}");
            assert!(r.top() > last, "{e:?} comes after the one before");
            assert!(r.width() <= NAV_WIDTH - 2.0 * PAD as f32 + 0.5);
            last = r.top();
        }
        // The violet badge of the inbox.
        let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == palette::ACCENT))
        );
        h.get_by_label("Sessions IA").click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Go(Entry::Sessions)));
    }

    #[test]
    fn asking_the_ai_comes_first_in_violet_folded_or_not() {
        for (folded, open) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut s = state();
            s.folded = folded;
            if open {
                s.current = Some(Entry::Ask);
            }
            let mut h = if folded {
                folded_harness(s, 700.0)
            } else {
                harness(s, 700.0)
            };
            let ask = h.get_by_label("Demander à l'IA").rect();
            assert!(ask.bottom() <= h.get_by_label("Tableau de bord").rect().top());
            let ground = if open {
                palette::ASK_ON
            } else {
                palette::AI_CARD
            };
            let shapes = &h.output().shapes;
            assert!(
                shapes.iter().any(|c| matches!(&c.shape,
                    egui::Shape::Rect(r) if r.fill == ground && r.rect == ask)),
                "folded: {folded}, open: {open}"
            );
            h.get_by_label("Demander à l'IA").click();
            h.run();
            assert_eq!(h.state().2, Some(NavPick::Go(Entry::Ask)));
        }
    }

    #[test]
    fn a_name_shows_whole_beside_its_counter_or_ends_with_dots() {
        // The text drawn on the inbox's row, whether it was cut, and the room left before
        // the badge.
        let drawn = |count: Count| {
            let mut s = state();
            s.rows[Entry::Inbox as usize].count = count;
            let h = harness(s, 700.0);
            let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
            let badge = shapes
                .iter()
                .find_map(|s| match s {
                    egui::Shape::Rect(r) if r.fill == palette::ACCENT => Some(r.rect.left()),
                    _ => None,
                })
                .expect("the badge is drawn");
            shapes
                .iter()
                .find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.text().starts_with("Boîte") => {
                        let shown: String = t.galley.rows.iter().map(|r| r.text()).collect();
                        let end = t.pos.x + t.galley.size().x;
                        Some((shown, t.galley.elided, badge - end))
                    }
                    _ => None,
                })
                .expect("the name is drawn")
        };
        for n in [1, 8, 10, 88, 99] {
            let (shown, cut, gap) = drawn(Count::Badge(n));
            assert_eq!(shown, "Boîte de réception", "{n}");
            assert!(!cut, "{n}");
            assert!(gap >= COUNT_GAP - 0.5, "{n}: {gap}");
        }
        // « 99+ » is wider: whole or with dots, the name never runs under it.
        let (shown, cut, gap) = drawn(Count::Badge(250));
        assert_eq!(cut, shown.ends_with('…'), "{shown}");
        assert!(gap >= COUNT_GAP - 0.5, "{gap}");
    }

    #[test]
    fn a_screen_not_there_yet_cant_be_clicked() {
        let mut h = harness(state(), 700.0);
        h.get_by_label("Débats").click();
        h.run();
        assert_eq!(h.state().2, None);
        h.get_by_label("Discussion").click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Discussion), "from any screen");
    }

    #[test]
    fn the_bottom_holds_discussion_settings_and_the_person() {
        let mut s = state();
        s.discussion = 4;
        s.role = "Administrateur".into();
        let mut h = harness(s, 700.0);
        let talk = h.get_by_label("Discussion, 4 non lus").rect();
        let gear = h.get_by_label("Réglages").rect();
        let me = h
            .get_by_label("Camille Martin, Administrateur, ton profil")
            .rect();
        let skills = h.get_by_label("Skills").rect();
        assert!(talk.top() > skills.bottom() && gear.top() > talk.bottom());
        assert!(me.top() > gear.bottom() && me.bottom() <= 700.0);
        h.get_by_label("Discussion, 4 non lus").click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Discussion));
        h.get_by_label(SEARCH).click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Search));
    }

    /// The column folded, in a 64 px wide panel like the real one.
    fn folded_harness(s: NavState, h: f32) -> Harness<'static, (bool, NavState, Option<NavPick>)> {
        let mut harness = Harness::builder().with_size([500.0, h]).build_ui_state(
            |ui, (ready, s, pick): &mut (bool, NavState, Option<NavPick>)| {
                if !*ready {
                    crate::app::setup_fonts(ui.ctx());
                    *ready = true;
                    return;
                }
                egui::Panel::left("nav")
                    .exact_size(nav_width(s.folded))
                    .resizable(false)
                    .show(ui, |ui| {
                        if let Some(p) = nav(ui, 14.0, s, |_| {}) {
                            *pick = Some(p);
                        }
                    });
            },
            (false, s, None),
        );
        harness.run();
        harness
    }

    #[test]
    fn folded_the_left_side_is_136_px_wide() {
        assert_eq!(RAIL_WIDTH + NAV_FOLDED_WIDTH, 136.0);
        assert_eq!(nav_width(true), NAV_FOLDED_WIDTH);
        assert_eq!(nav_width(false), NAV_WIDTH);
    }

    #[test]
    fn folded_only_the_icons_are_left_with_a_dot_for_what_waits() {
        let mut s = state();
        s.folded = true;
        s.discussion = 4;
        let mut h = folded_harness(s, 700.0);
        // Every entry is still there, by name, on one icon each.
        for said in [
            "Demander à l'IA",
            "Tableau de bord",
            "Projets",
            "Mes tâches, 3",
            "Sessions IA",
            "Boîte de réception, 2 à traiter",
            "Débats",
            "Wiki",
            "Skills",
            "Discussion, 4 non lus",
            "Réglages",
            "Camille Martin, ton profil",
        ] {
            let r = h.get_by_label(said).rect();
            assert!(r.width() <= NAV_FOLDED_WIDTH, "{said}: {}", r.width());
        }
        // No number is drawn, no name: only the violet dots of what waits (the inbox, the discussion).
        let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
        let dots = shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Circle(c) if c.fill == palette::ACCENT))
            .count();
        assert_eq!(dots, 2);
        assert!(
            !shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == palette::ACCENT)),
            "no badge with a number"
        );
        h.get_by_label("Sessions IA").click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Go(Entry::Sessions)));
        h.get_by_label(SEARCH).click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Search));
    }

    #[test]
    fn the_column_stays_unfolded_unless_asked_or_short_of_room() {
        // By default, on every screen: a wiki page, a session, the settings…
        assert!(!asks_to_fold(true, false, 1440.0));
        assert!(!asks_to_fold(true, false, UNFOLDED_FROM));
        assert!(!asks_to_fold(false, false, 1440.0));
        // « Repli automatique » on: only on the second level.
        assert!(asks_to_fold(true, true, 1440.0));
        assert!(!asks_to_fold(false, true, 1440.0));
        // A narrow window: the page keeps its room.
        assert!(asks_to_fold(true, false, UNFOLDED_FROM - 1.0));
        assert!(!asks_to_fold(false, false, 640.0));
    }

    #[test]
    fn the_screen_folds_the_column_and_the_hand_wins_on_its_level_only() {
        assert!(!folded_by(false, None));
        assert!(folded_by(true, None));
        // Unfolded by hand on a second level screen: it stays so on the next one…
        assert!(!folded_by(true, Some((true, false))));
        // …and a first level screen starts from its own level again.
        assert!(!folded_by(false, Some((true, false))));
        // Folded by hand on a first level screen.
        assert!(folded_by(false, Some((false, true))));
        assert!(
            folded_by(true, Some((false, true))),
            "the second level folds anyway"
        );
    }

    #[test]
    fn the_button_at_the_top_folds_and_unfolds() {
        let mut h = folded_harness(
            NavState {
                folded: true,
                ..state()
            },
            700.0,
        );
        h.get_by_label("Déplier la colonne").click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Fold));
        let mut h = harness(state(), 700.0);
        h.get_by_label("Replier la colonne").click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Fold));
        // Unfolded, the button leaves the name its room.
        let btn = h.get_by_label("Replier la colonne").rect();
        // Counted from the column's own edge: the harness leaves a margin around it.
        let edge = h.get_by_label(SEARCH).rect().left() - PAD as f32;
        assert!(btn.right() - edge <= NAV_WIDTH - PAD as f32 + 0.5);
    }

    #[test]
    fn who_works_in_a_team_is_the_first_one_then_how_many_more() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(who_line(&[]), "");
        assert_eq!(who_line(&names(&["Claude"])), "Claude");
        assert_eq!(who_line(&names(&["Claude", "Camille"])), "Claude +1");
        assert_eq!(
            who_line(&names(&["Claude", "Codex", "Camille"])),
            "Claude +2"
        );
        let teams = default_teams();
        let ids: Vec<_> = teams.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["design", "dev", "tests", "security"]);
    }

    fn with_teams() -> NavState {
        let mut teams = default_teams();
        teams[0].who = vec!["Claude".into()];
        teams[1].who = vec!["Claude".into(), "Camille Martin".into()];
        NavState { teams, ..state() }
    }

    #[test]
    fn the_teams_come_under_the_screens_and_open_the_dashboard() {
        let mut h = harness(with_teams(), 900.0);
        let skills = h.get_by_label("Skills").rect();
        let design = h.get_by_label("Design, Claude").rect();
        let dev = h.get_by_label("Développement, Claude +1").rect();
        let tests = h.get_by_label("Tests").rect();
        let security = h.get_by_label("Sécurité").rect();
        assert!(design.top() > skills.bottom() + 16.0, "a title in between");
        assert!(dev.top() > design.top() && tests.top() > dev.top());
        assert!(security.top() > tests.top());
        assert_eq!(dev.height(), TEAM_ROW_H);
        // Each one in its colour.
        let shapes: Vec<_> = h.output().shapes.iter().map(|c| c.shape.clone()).collect();
        for t in default_teams() {
            assert!(
                shapes
                    .iter()
                    .any(|s| matches!(s, egui::Shape::Circle(c) if c.fill == t.color)),
                "{}",
                t.name
            );
        }
        h.get_by_label("Développement, Claude +1").click();
        h.run();
        assert_eq!(h.state().2, Some(NavPick::Team(1)));
    }

    #[test]
    fn the_team_shown_is_lit_and_folded_the_teams_go() {
        let mut s = with_teams();
        s.current = None;
        s.team_on = Some("tests".into());
        let h = harness(s, 900.0);
        // egui says « selected » to a screen reader as « toggled ».
        let lit = |label: &str| {
            h.get_by_label(label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
        };
        assert!(lit("Tests"));
        assert!(!lit("Design, Claude"));
        assert!(!lit("Tableau de bord"));
        let mut s = with_teams();
        s.folded = true;
        let h = folded_harness(s, 900.0);
        assert!(h.query_by_label("Design, Claude").is_none());
        assert!(h.query_by_label("Tests").is_none());
    }

    #[test]
    fn a_short_window_keeps_the_bottom_in_view() {
        let h = harness(state(), 380.0);
        let gear = h.get_by_label("Réglages").rect();
        let me = h.get_by_label("Camille Martin, ton profil").rect();
        assert!(me.bottom() <= 380.0, "the person stays on screen");
        // The screens scroll under the search field rather than run into the bottom.
        let search = h.get_by_label(SEARCH).rect();
        assert!(gear.top() > search.bottom());
    }
}
