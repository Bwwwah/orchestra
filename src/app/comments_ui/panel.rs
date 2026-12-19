//! The new interface's panel of a page (`Settings::new_ui`), 340 px on the right, with two
//! tabs: « Historique » (the page's versions, `page_versions`) and « Commentaires »:
//! one card per commented passage, with the number it has in the text, its quote and its
//! threads. The resolved threads stay, dimmed. A window too narrow for the panel keeps the
//! numbers in the text, which open the threads over the page.

use super::super::page_versions;
use super::super::parts::kit;
use super::super::style::palette;
use super::*;

/// The panel's width.
const WIDTH: f32 = 340.0;
/// The least it leaves to the page: room for a text column at its narrowest (`MIN_TEXT`).
const MIN_PAGE: f32 = 480.0;

/// Whether `avail` points have room for the panel beside the page.
pub(in crate::app) fn fits(avail: f32) -> bool {
    avail - WIDTH >= MIN_PAGE
}

/// Whether the person wants the panel on this page; unset until it has been shown or closed.
fn wanted_key(page: &str) -> egui::Id {
    egui::Id::unique(("comment-panel", page))
}

/// The block whose passage the panel is to scroll to.
fn reveal_key(page: &str) -> egui::Id {
    egui::Id::unique(("comment-panel-reveal", page))
}

/// The comments tab was chosen: shown even with nothing in it.
fn chosen_key(page: &str) -> egui::Id {
    egui::Id::unique(("comment-panel-chosen", page))
}

/// Whether a passage is waiting to be shown: the panel goes back to the comments.
pub(in crate::app) fn revealing(ctx: &egui::Context, page: &str) -> bool {
    ctx.data(|d| d.get_temp::<String>(reveal_key(page)))
        .is_some()
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Comments,
    History,
}

/// What the person asked of the panel's history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum Ask {
    /// Open the « Historique » tab.
    History,
    /// Leave it: the « Commentaires » tab, or the panel closed.
    Leave,
    /// Show this version in place of the page, or the page as it is.
    Version(Option<u64>),
}

/// Open the panel at a block's passage (a click on its number, a new comment).
pub(super) fn reveal(ctx: &egui::Context, page: &str, block: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(wanted_key(page), true);
        d.insert_temp(reveal_key(page), block.to_string());
    });
    ctx.request_repaint();
}

/// Every passage, resolved ones too, in the page's order; the threads of blocks gone last.
fn passages(page: &Page, composing: Option<&str>) -> Vec<Spot> {
    let rows: Vec<(String, egui::Rect)> = page
        .blocks
        .iter()
        .map(|b| (b.id.clone(), egui::Rect::NOTHING))
        .collect();
    spots(page, &rows, composing, true)
}

/// The commented blocks in the page's order: passage n is the n-th, from 1.
pub(super) fn numbers(page: &Page, composing: Option<&str>) -> Vec<String> {
    passages(page, composing)
        .into_iter()
        .map(|s| s.block)
        .filter(|b| !b.is_empty())
        .collect()
}

/// A block's text as quoted: without its Markdown markers; its kind when it has no text.
fn quote(b: &Block) -> String {
    let text = b.text.as_str();
    let mut out = String::new();
    let mut pos = 0;
    if b.kind != BlockKind::Code {
        for (start, end, m, _) in super::super::inline_spans(text) {
            out.push_str(&text[pos..start]);
            out.push_str(&text[start + m..end - m]);
            pos = end;
        }
    }
    out.push_str(&text[pos..]);
    if out.trim().is_empty() {
        b.kind.label().to_string()
    } else {
        out.trim().to_string()
    }
}

/// The passage's quote beside its number, two lines at most.
fn quoted(ui: &mut egui::Ui, text: &str) {
    let width = ui.available_width();
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: FontId::proportional(13.0),
            color: palette::TEXT_SECOND,
            italics: true,
            ..Default::default()
        },
    );
    job.wrap.max_width = width;
    job.wrap.max_rows = 2;
    let g = ui.painter().layout_job(job);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, g.size().y), egui::Sense::hover());
    ui.painter().galley(rect.min, g, palette::TEXT_SECOND);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

/// The card of one passage.
fn passage(
    ui: &mut egui::Ui,
    page: &Page,
    spot: &Spot,
    n: usize,
    who: &Who,
    t: &Tone,
    ops: &mut Vec<Op>,
) {
    kit::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        match page.blocks.iter().find(|b| b.id == spot.block) {
            Some(b) => {
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(
                        egui::Vec2::splat(NUMBER),
                        egui::Sense::hover(),
                    );
                    paint_number(ui.painter(), r, n, spot.is_open());
                    quoted(ui, &quote(b));
                });
            }
            None => {
                ui.label(
                    RichText::new(crate::tr!("Bloc supprimé", "Deleted block"))
                        .size(12.0)
                        .italics()
                        .color(t.tertiary),
                );
            }
        }
        for (first, replies) in &spot.threads {
            ui.separator();
            ui.push_id(&first.id, |ui| {
                if first.resolved {
                    ui.multiply_opacity(0.55);
                }
                thread_body(ui, first, replies, who, t, ops);
            });
        }
        if spot.composing {
            ui.separator();
            new_field(ui, &spot.block, t, ops);
        }
    });
}

/// Draw the panel right of `ui`: the history when `history` is open, else the comments,
/// when the page has some and the panel wasn't closed.
pub(in crate::app) fn show(
    ui: &mut egui::Ui,
    page: &mut Page,
    who: &Who,
    history: Option<&page_versions::List>,
) -> Option<Ask> {
    let ctx = ui.ctx().clone();
    let composing = composing(&ctx, page, who);
    let spots = passages(page, composing.as_deref());
    let open = page.threads().iter().filter(|th| !th.first.resolved).count();
    if history.is_none() {
        let chosen = ctx.data(|d| d.get_temp::<bool>(chosen_key(&page.id)));
        if spots.is_empty() && chosen != Some(true) {
            return None;
        }
        let wanted = ctx.data(|d| d.get_temp::<bool>(wanted_key(&page.id)));
        if !wanted.unwrap_or(open > 0 || composing.is_some()) {
            return None;
        }
        // Once shown, it stays: resolving the last thread doesn't take it away.
        ctx.data_mut(|d| d.insert_temp(wanted_key(&page.id), true));
    }
    let reveal: Option<String> = match history {
        Some(_) => None,
        None => ctx.data_mut(|d| d.remove_temp(reveal_key(&page.id))),
    };
    let t = tone(true);
    let mut ops = vec![];
    let mut close = false;
    let mut ask = None;
    let resp = egui::Panel::right("commentaires")
        .exact_size(WIDTH)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(palette::BG)
                .inner_margin(egui::Margin::symmetric(14, 0)),
        )
        .show(ui, |ui| {
            let count = (open > 0).then(|| open.to_string());
            let mut tab = if history.is_some() {
                Tab::History
            } else {
                Tab::Comments
            };
            let tabs = kit::tabs(
                ui,
                &mut tab,
                &[
                    kit::Tab {
                        value: Tab::Comments,
                        label: crate::tr!("Commentaires", "Comments"),
                        count: count.as_deref(),
                    },
                    kit::Tab {
                        value: Tab::History,
                        label: crate::tr!("Historique", "History"),
                        count: None,
                    },
                ],
            );
            if tabs.changed() {
                let comments = tab == Tab::Comments;
                ctx.data_mut(|d| {
                    d.insert_temp(chosen_key(&page.id), comments);
                    d.insert_temp(wanted_key(&page.id), true);
                });
                ask = Some(if comments { Ask::Leave } else { Ask::History });
                ctx.request_repaint();
            }
            let at = egui::pos2(ui.max_rect().right() - 24.0, tabs.rect.center().y - 12.0);
            let rect = egui::Rect::from_min_size(at, egui::Vec2::splat(24.0));
            let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            let close_name = match history {
                Some(_) => crate::tr!("Fermer l'historique", "Close the history"),
                None => crate::tr!("Fermer les commentaires", "Close the comments"),
            };
            close = icons::button(
                &mut corner,
                icons::Icon::Close,
                24.0,
                palette::TEXT_SECOND,
                t.hover,
                close_name,
            )
            .clicked();
            egui::ScrollArea::vertical()
                .id_salt(("comments", &page.id, history.is_some()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(12.0);
                    ui.spacing_mut().item_spacing.y = 10.0;
                    if let Some(history) = history {
                        if let Some(at) = history.list(ui) {
                            ask = Some(Ask::Version(at));
                        }
                    } else if spots.is_empty() {
                        ui.label(
                            RichText::new(crate::tr!(
                                "Aucun commentaire sur cette page.",
                                "No comment on this page."
                            ))
                            .color(t.tertiary),
                        );
                    } else {
                        for (i, spot) in spots.iter().enumerate() {
                            let r = ui.push_id(("passage", &spot.block), |ui| {
                                passage(ui, page, spot, i + 1, who, &t, &mut ops)
                            });
                            if reveal.as_deref() == Some(spot.block.as_str()) {
                                r.response.scroll_to_me(Some(egui::Align::Center));
                            }
                        }
                    }
                    // The AI bubble floats over the bottom corner.
                    ui.add_space(80.0);
                });
        });
    let r = resp.response.rect;
    ui.painter().vline(
        r.left() + 0.5,
        r.y_range(),
        egui::Stroke::new(1.0, palette::BORDER),
    );
    if close {
        ctx.data_mut(|d| {
            d.insert_temp(wanted_key(&page.id), false);
            d.remove::<bool>(chosen_key(&page.id));
        });
        ask = Some(Ask::Leave);
        ctx.request_repaint();
    }
    if !ops.is_empty() {
        apply(&ctx, page, who, ops);
        ctx.request_repaint();
    }
    ask
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct S {
        page: Page,
        /// False until the app's fonts are installed.
        draw: bool,
    }

    fn harness(page: Page) -> Harness<'static, S> {
        let who = Who {
            name: "Moi".into(),
            id: String::new(),
            members: vec![],
            can_write: true,
        };
        let mut h = Harness::builder().with_size([900.0, 600.0]).build_ui_state(
            move |ui, s: &mut S| {
                if s.draw {
                    show(ui, &mut s.page, &who, None);
                }
            },
            S { page, draw: false },
        );
        super::super::super::setup_fonts(&h.ctx);
        h.run_steps(1);
        h.state_mut().draw = true;
        h.run_steps(3);
        h
    }

    fn page() -> Page {
        let mut p = Page::new("P", None);
        p.blocks = vec![
            Block::new(BlockKind::Paragraph, "Alpha **gras**"),
            Block::new(BlockKind::Paragraph, "Beta"),
            Block::new(BlockKind::Divider, ""),
        ];
        p
    }

    /// Passages are numbered down the page, quoted without their markers, and a resolved
    /// thread stays in the panel, which resolving the last one doesn't close.
    #[test]
    fn the_panel_lists_the_passages_and_keeps_the_resolved_ones() {
        let mut p = page();
        let (a, b) = (p.blocks[0].id.clone(), p.blocks[1].id.clone());
        p.add_comment(&b, "sur beta", "Ana", "").unwrap();
        p.add_comment(&a, "sur alpha", "Ana", "").unwrap();
        assert_eq!(numbers(&p, None), [a, b]);
        let mut h = harness(p);
        h.get_by_label("Alpha gras");
        h.get_by_label("Beta");
        h.get_all_by_label("✓ Résoudre").next().unwrap().click();
        h.run_steps(3);
        h.get_by_label("✓ Résoudre").click();
        h.run_steps(3);
        assert!(h.state().page.threads().iter().all(|t| t.first.resolved));
        assert_eq!(h.get_all_by_label("Rouvrir").count(), 2);
        h.get_all_by_label("Rouvrir").next().unwrap().click();
        h.run_steps(3);
        let open = h.state().page.threads().iter().filter(|t| !t.first.resolved).count();
        assert_eq!(open, 1);
    }

    /// Closed, it stays closed until a number or a new comment reveals it. A page whose
    /// threads are all resolved doesn't open it by itself.
    #[test]
    fn the_panel_closes_and_reopens() {
        let mut p = page();
        let a = p.blocks[0].id.clone();
        let page_id = p.id.clone();
        p.add_comment(&a, "ici", "Ana", "").unwrap();
        let thread = p.threads()[0].first.id.clone();
        let mut h = harness(p.clone());
        h.get_by_label("Fermer les commentaires").click();
        h.run_steps(3);
        assert!(h.query_by_label("✓ Résoudre").is_none());
        reveal(&h.ctx, &page_id, &a);
        h.run_steps(3);
        h.get_by_label("✓ Résoudre");

        p.set_thread_resolved(&thread, true);
        let h = harness(p);
        assert!(h.query_by_label("Rouvrir").is_none());
    }

    #[test]
    fn a_block_without_text_is_quoted_by_its_kind() {
        let p = page();
        assert_eq!(quote(&p.blocks[2]), BlockKind::Divider.label());
        assert_eq!(quote(&p.blocks[0]), "Alpha gras");
    }
}
