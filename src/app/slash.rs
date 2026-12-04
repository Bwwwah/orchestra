//! The "/" menu, drawn after the reference picture: a floating window about 375 px wide with a
//! heading ("Blocs de base", or "Résultats filtrés" once you type), 32 px rows with a line icon,
//! the name and the Markdown shortcut on the right, the chosen row shaded, a scroll bar past
//! eight rows, and "Fermer le menu · esc" at the bottom.
//! Colours sampled on the reference (dark): window #252525, chosen row #313131, border #383836.

use super::icons::{self, Icon};
use super::*;

/// Block kinds in the order of the "Blocs de base" menu, with their icon and shortcut.
pub const ORDER: [(BlockKind, &str); 14] = [
    (BlockKind::Paragraph, ""),
    (BlockKind::Heading1, "#"),
    (BlockKind::Heading2, "##"),
    (BlockKind::Heading3, "###"),
    (BlockKind::Bullet, "-"),
    (BlockKind::Numbered, "1."),
    (BlockKind::Todo, "[]"),
    (BlockKind::Toggle, ">"),
    (BlockKind::PageLink, ""),
    (BlockKind::Callout, ""),
    (BlockKind::Quote, "\""),
    (BlockKind::Divider, "---"),
    (BlockKind::Code, "```"),
    (BlockKind::Table, ""),
];

pub fn kind_icon(k: BlockKind) -> Icon {
    match k {
        BlockKind::Paragraph => Icon::TextT,
        BlockKind::Heading1 => Icon::Heading(1),
        BlockKind::Heading2 => Icon::Heading(2),
        BlockKind::Heading3 => Icon::Heading(3),
        BlockKind::Todo => Icon::TodoList,
        BlockKind::Bullet => Icon::BulletList,
        BlockKind::Numbered => Icon::NumberList,
        BlockKind::Toggle => Icon::ToggleList,
        BlockKind::Quote => Icon::Quote,
        BlockKind::Callout => Icon::Callout,
        BlockKind::Code => Icon::Code,
        BlockKind::Table => Icon::Table,
        BlockKind::Database => Icon::Database,
        BlockKind::Divider => Icon::Divider,
        BlockKind::PageLink => Icon::Page,
        BlockKind::Live => Icon::Sparkle,
    }
}

/// One entry of the "/" menu: a kind of block, or an embedded database view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Block(BlockKind),
    /// An embedded database shown in this view (table, Kanban board, list).
    Database(DbView),
    /// Today's date written in the block ("Date ou rappel" / "@today" in Notion).
    Today,
    /// A live block of a project page (its steps, its versions…).
    Live(LiveKind),
}

impl Item {
    pub fn label(self) -> &'static str {
        match self {
            Item::Block(k) => k.label(),
            Item::Database(DbView::Table) => {
                crate::tr!("Base de données - Tableau", "Database - Table")
            }
            Item::Database(DbView::Board) => crate::tr!("Kanban", "Kanban"),
            Item::Database(DbView::List) => {
                crate::tr!("Base de données - Liste", "Database - List")
            }
            Item::Today => crate::tr!("Date du jour", "Today's date"),
            Item::Live(k) => k.label(),
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            Item::Block(k) => kind_icon(k),
            Item::Database(DbView::Table) => Icon::Database,
            Item::Database(DbView::Board) => Icon::Board,
            Item::Database(DbView::List) => Icon::BulletList,
            Item::Today => Icon::Calendar,
            Item::Live(_) => Icon::Sparkle,
        }
    }
    fn keywords(self) -> &'static [&'static str] {
        match self {
            Item::Block(k) => k.keywords(),
            Item::Database(DbView::Table) => {
                &["base", "database", "bdd", "table", "tableau", "grille"]
            }
            Item::Database(DbView::Board) => &[
                "kanban", "tableau", "board", "colonnes", "base", "database", "tâches", "taches",
            ],
            Item::Database(DbView::List) => &["base", "database", "liste", "list"],
            Item::Today => &[
                "date",
                "aujourd'hui",
                "aujourdhui",
                "today",
                "jour",
                "@today",
            ],
            Item::Live(k) => match k {
                LiveKind::Goal => &[
                    "vivant",
                    "live",
                    "objectif",
                    "but",
                    "goal",
                    "maestro",
                ],
                LiveKind::Summary => &["vivant", "live", "etat", "état", "lieux", "summary"],
                LiveKind::Steps => &["vivant", "live", "etapes", "étapes", "steps"],
                LiveKind::Activity => &[
                    "vivant",
                    "live",
                    "activite",
                    "activité",
                    "activity",
                    "sessions",
                    "questions",
                ],
                LiveKind::Versions => &["vivant", "live", "versions", "git", "commit", "branche"],
                LiveKind::Watch => &[
                    "vivant",
                    "live",
                    "cve",
                    "veille",
                    "watch",
                    "securite",
                    "sécurité",
                ],
                LiveKind::Review => &[
                    "vivant",
                    "live",
                    "regard",
                    "exterieur",
                    "extérieur",
                    "review",
                    "avis",
                ],
                LiveKind::Lessons => &["vivant", "live", "lecons", "leçons", "lessons"],
                LiveKind::Pages => &["vivant", "live", "pages", "sous-pages", "documents"],
                LiveKind::Members => &[
                    "vivant",
                    "live",
                    "membres",
                    "members",
                    "equipe",
                    "équipe",
                    "team",
                ],
            },
        }
    }
}

/// Entries after the basic blocks ("Vues de base de données" and "En ligne" in Notion).
const VIEWS: [(Item, &str); 4] = [
    (Item::Database(DbView::Table), ""),
    (Item::Database(DbView::Board), ""),
    (Item::Database(DbView::List), ""),
    (Item::Today, "@"),
];

/// The live blocks among `kinds` the "/" menu of `page` offers: those not on it yet, as a
/// page draws each kind once.
pub fn live_offer(page: &Page, kinds: &[LiveKind]) -> Vec<LiveKind> {
    kinds
        .iter()
        .copied()
        .filter(|k| !page.has_live(*k))
        .collect()
}

/// Entries matching what was typed after "/", in menu order (no live block).
#[cfg(test)]
pub fn matches(text: &str) -> Vec<(Item, &'static str)> {
    matches_with(text, &[])
}

/// The same, with the live blocks `live` at the end (a project page's, those not already on
/// it), marked « vivant » on the right.
pub fn matches_with(text: &str, live: &[LiveKind]) -> Vec<(Item, &'static str)> {
    let q = text.trim_start_matches('/').trim().to_lowercase();
    let tag = crate::tr!("vivant", "live");
    ORDER
        .into_iter()
        .map(|(k, h)| (Item::Block(k), h))
        .chain(VIEWS)
        .chain(live.iter().map(|k| (Item::Live(*k), tag)))
        .filter(|(k, _)| {
            q.is_empty()
                || k.label().to_lowercase().contains(&q)
                || k.keywords().iter().any(|w| w.starts_with(&q))
        })
        .collect()
}

pub enum SlashEvent {
    Pick(Item),
    Hover(usize),
    Close,
}

const WIDTH: f32 = 375.0;
const ROW: f32 = 32.0;
const HEAD: f32 = 34.0;
const FOOT: f32 = 41.0;
const MAX_ROWS: f32 = 8.0;

/// Show the menu next to `anchor` (the block's text). Below it when there is room, above otherwise.
pub fn popup(
    ctx: &egui::Context,
    id: egui::Id,
    anchor: egui::Rect,
    text: &str,
    live: &[LiveKind],
    selected: usize,
    scroll_to_selected: bool,
) -> Option<SlashEvent> {
    let dark = ctx.global_style().visuals.dark_mode;
    let t = tone(dark);
    let (bg, sel_bg) = if dark {
        (Color32::from_rgb(37, 37, 37), Color32::from_rgb(49, 49, 49))
    } else {
        (Color32::WHITE, Color32::from_rgb(239, 238, 236))
    };
    let list = matches_with(text, live);
    let rows_h = if list.is_empty() {
        ROW
    } else {
        (list.len() as f32).min(MAX_ROWS + 0.5) * ROW
    };
    let height = HEAD + rows_h + 8.0 + FOOT;
    let screen = ctx.content_rect();
    let below = anchor.bottom() + 6.0 + height <= screen.bottom() - 8.0;
    let y = if below {
        anchor.bottom() + 6.0
    } else {
        (anchor.top() - 6.0 - height).max(screen.top() + 8.0)
    };
    let x = (anchor.left() - 4.0).min(screen.right() - WIDTH - 8.0);
    let mut event = None;
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(x, y))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(bg)
                .stroke(egui::Stroke::new(1.0, t.border))
                .corner_radius(12.0)
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let q = text.trim_start_matches('/').trim();
                    let head = if q.is_empty() {
                        crate::tr!("Blocs de base", "Basic blocks")
                    } else {
                        crate::tr!("Résultats filtrés", "Filtered results")
                    };
                    let (hr, _) =
                        ui.allocate_exact_size(egui::vec2(WIDTH, HEAD), egui::Sense::hover());
                    ui.painter().text(
                        egui::pos2(hr.left() + 12.0, hr.center().y + 2.0),
                        egui::Align2::LEFT_CENTER,
                        head,
                        semibold(14.0),
                        t.secondary,
                    );
                    egui::ScrollArea::vertical()
                        .id_salt(id.with("scroll"))
                        .max_height(MAX_ROWS * ROW + ROW / 2.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                            if list.is_empty() {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(WIDTH, ROW),
                                    egui::Sense::hover(),
                                );
                                ui.painter().text(
                                    egui::pos2(r.left() + 12.0, r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    crate::tr!("Aucun résultat", "No results"),
                                    FontId::proportional(16.0),
                                    t.tertiary,
                                );
                            }
                            for (i, (kind, hint)) in list.iter().enumerate() {
                                let (r, resp) = ui.allocate_exact_size(
                                    egui::vec2(WIDTH, ROW),
                                    egui::Sense::click(),
                                );
                                let inner = r.shrink2(egui::vec2(4.0, 0.0));
                                if i == selected {
                                    ui.painter().rect_filled(inner, 8.0, sel_bg);
                                    if scroll_to_selected {
                                        resp.scroll_to_me(None);
                                    }
                                }
                                icons::paint(
                                    ui.painter(),
                                    egui::Rect::from_center_size(
                                        egui::pos2(r.left() + 21.0, r.center().y),
                                        egui::vec2(18.0, 18.0),
                                    ),
                                    kind.icon(),
                                    t.text,
                                );
                                ui.painter().text(
                                    egui::pos2(r.left() + 40.0, r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    kind.label(),
                                    FontId::proportional(16.0),
                                    t.text,
                                );
                                if !hint.is_empty() {
                                    ui.painter().text(
                                        egui::pos2(r.right() - 30.0, r.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        *hint,
                                        FontId::proportional(14.0),
                                        t.tertiary,
                                    );
                                }
                                if resp.hovered()
                                    && i != selected
                                    && ui.input(|inp| inp.pointer.delta() != egui::Vec2::ZERO)
                                {
                                    event = Some(SlashEvent::Hover(i));
                                }
                                if resp.clicked() {
                                    event = Some(SlashEvent::Pick(*kind));
                                }
                            }
                        });
                    ui.add_space(8.0);
                    let (fr, fresp) =
                        ui.allocate_exact_size(egui::vec2(WIDTH, FOOT), egui::Sense::click());
                    ui.painter()
                        .hline(fr.x_range(), fr.top(), egui::Stroke::new(1.0, t.border));
                    if fresp.hovered() {
                        ui.painter().rect_filled(fr.shrink(4.0), 8.0, t.hover);
                    }
                    ui.painter().text(
                        egui::pos2(fr.left() + 12.0, fr.center().y),
                        egui::Align2::LEFT_CENTER,
                        crate::tr!("Fermer le menu", "Close the menu"),
                        FontId::proportional(16.0),
                        t.text,
                    );
                    ui.painter().text(
                        egui::pos2(fr.right() - 12.0, fr.center().y),
                        egui::Align2::RIGHT_CENTER,
                        "esc",
                        FontId::proportional(14.0),
                        t.tertiary,
                    );
                    if fresp.clicked() {
                        event = Some(SlashEvent::Close);
                    }
                });
        });
    event
}
