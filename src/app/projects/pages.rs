//! The pages of a project (README, documentation…): the strip of a page that follows a file, and
//! the foldable tree of the pages.

use super::*;

/// The strip above a page that mirrors a project file (README, docs…).
pub(in crate::app) fn source_banner(
    ui: &mut egui::Ui,
    page_id: &str,
    src: &crate::docs::PageSource,
    edited: bool,
    actions: &mut Vec<Action>,
) {
    let t = tone(ui.visuals().dark_mode);
    if src.is_dir || src.rel.is_empty() {
        return;
    }
    egui::Frame::new().fill(t.fill).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(crate::tr!("Fichier", "File")).size(12.5).color(t.tertiary));
            ui.label(RichText::new(&src.rel).font(FontId::monospace(12.0)).color(t.secondary));
            let (msg, color) = if src.missing {
                (crate::tr!("· le fichier a été supprimé, cette page est gardée car modifiée ici", "· the file was deleted, this page is kept because it was edited here"), ORANGE)
            } else if src.conflict {
                (crate::tr!("· le fichier a changé, mais cette page a été modifiée ici : elle n'est plus mise à jour", "· the file changed, but this page was edited here: it's no longer updated"), ORANGE)
            } else if edited {
                (crate::tr!("· modifiée ici : elle ne suit plus le fichier", "· edited here: it no longer follows the file"), ORANGE)
            } else {
                (crate::tr!("· suit le fichier automatiquement", "· follows the file automatically"), t.tertiary)
            };
            ui.label(RichText::new(msg).size(12.5).color(color));
            if (edited || src.conflict) && !src.missing && link(ui, crate::tr!("Revenir au fichier", "Back to the file")) {
                actions.push(Action::RevertDoc(page_id.to_string()));
            }
            if !src.missing && link(ui, crate::tr!("Ouvrir le fichier", "Open the file")) {
                let _ = crate::opener::open_path(std::path::Path::new(&src.path));
            }
        });
    });
}

/// One row of the project's page tree.
#[derive(Clone)]
pub struct PageRow {
    pub id: String,
    pub depth: usize,
    pub icon: String,
    pub title: String,
    pub has_kids: bool,
    pub rel: String,
}

/// The project's sub-pages, depth first.
pub(in crate::app) fn page_tree(ws: &Workspace, root: &str) -> Vec<PageRow> {
    fn walk(ws: &Workspace, id: &str, depth: usize, out: &mut Vec<PageRow>) {
        for c in ws.children(Some(id)) {
            let kids = !ws.children(Some(&c.id)).is_empty();
            out.push(PageRow {
                id: c.id.clone(),
                depth,
                icon: page_icon(c).to_string(),
                title: c.display_title(),
                has_kids: kids,
                rel: c.source.as_ref().map(|s| s.rel.clone()).unwrap_or_default(),
            });
            if depth < 6 {
                walk(ws, &c.id, depth + 1, out);
            }
        }
    }
    let mut out = vec![];
    walk(ws, root, 0, &mut out);
    out
}

/// The project's pages (README, documentation…) as a tidy, foldable tree.
pub(super) fn pages_card(ui: &mut egui::Ui, cx: &mut Cx, extra: f32) -> f32 {
    let (page_id, t, ro) = (cx.page_id, cx.t, cx.pr.read_only);
    let pages = cx.pages;
    let actions = &mut *cx.actions;
    card(ui, t, extra, |ui| {
        card_title(
            ui,
            "Pages",
            &if pages.is_empty() {
                String::new()
            } else {
                pages.len().to_string()
            },
            t,
        );
        if pages.is_empty() {
            ui.label(
                RichText::new(crate::tr!(
                    "Le README et le dossier docs/ du projet apparaîtront ici en pages.",
                    "The project's README and docs/ folder will show up here as pages."
                ))
                .color(t.tertiary)
                .italics(),
            );
        }
        tree_list(ui, pages, 1, t, actions);
        if !ro {
            ui.add_space(4.0);
            if link(ui, crate::tr!("+ Nouvelle page", "+ New page")) {
                actions.push(Action::NewPage(Some(page_id.to_string())));
            }
        }
    })
}

/// Rows of a page tree: fold arrows, icon, title, the file path on hover; a click opens.
/// Branches at `fold_from` levels and deeper start folded.
fn tree_list(
    ui: &mut egui::Ui,
    pages: &[PageRow],
    fold_from: usize,
    t: &Tone,
    actions: &mut Vec<Action>,
) {
    // Folded branches: everything below a folded row is skipped.
    let mut hide_below: Option<usize> = None;
    for p in pages {
        if let Some(d) = hide_below {
            if p.depth > d {
                continue;
            }
            hide_below = None;
        }
        let fold_key = ("page-folded", p.id.as_str());
        let folded = p.has_kids && (flag(ui, fold_key) != (p.depth >= fold_from));
        let row_h = 28.0;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
        let a = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
        if a > 0.0 {
            ui.painter()
                .rect_filled(rect, 6.0, t.hover.gamma_multiply(a));
        }
        let x0 = rect.left() + 4.0 + p.depth as f32 * 18.0 + 3.0 * a;
        // Fold arrow.
        let arrow =
            egui::Rect::from_min_size(egui::pos2(x0, rect.top() + 6.0), egui::vec2(16.0, 16.0));
        let mut arrow_clicked = false;
        if p.has_kids {
            let ar = ui.interact(arrow, resp.id.with("fold"), egui::Sense::click());
            icons::paint(
                ui.painter(),
                arrow.shrink(2.0),
                if folded {
                    icons::Icon::ChevronRight
                } else {
                    icons::Icon::ChevronDown
                },
                t.tertiary,
            );
            arrow_clicked = ar.clicked();
            if arrow_clicked {
                toggle_flag(ui, fold_key);
            }
        }
        let x = x0 + 20.0;
        ui.painter().text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            &p.icon,
            FontId::proportional(14.0),
            t.text,
        );
        let path_w = if p.rel.is_empty() {
            0.0
        } else {
            ui.painter()
                .layout_no_wrap(p.rel.clone(), FontId::monospace(11.0), t.tertiary)
                .size()
                .x
                .min(w * 0.4)
        };
        let mut job = egui::text::LayoutJob::single_section(
            p.title.clone(),
            egui::TextFormat::simple(FontId::proportional(14.0), t.text),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (rect.right() - x - 26.0 - path_w - 16.0).max(40.0),
        );
        let g = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(
            egui::pos2(x + 24.0, rect.center().y - g.size().y / 2.0),
            g,
            t.text,
        );
        if !p.rel.is_empty() && resp.hovered() {
            let mut job = egui::text::LayoutJob::single_section(
                p.rel.clone(),
                egui::TextFormat::simple(FontId::monospace(11.0), t.tertiary),
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(path_w);
            let g = ui.fonts_mut(|f| f.layout_job(job));
            ui.painter().galley(
                egui::pos2(
                    rect.right() - 8.0 - g.size().x,
                    rect.center().y - g.size().y / 2.0,
                ),
                g,
                t.tertiary,
            );
        }
        if resp.clicked() && !arrow_clicked {
            actions.push(Action::Open(p.id.clone()));
        }
        if folded {
            hide_below = Some(p.depth);
        }
    }
}

/// A documentation folder: everything inside it, as a tree.
pub(in crate::app) fn folder_view(
    ui: &mut egui::Ui,
    rel: &str,
    pages: &[PageRow],
    t: &Tone,
    actions: &mut Vec<Action>,
) {
    let files = pages.iter().filter(|p| !p.has_kids).count();
    card(ui, t, 0.0, |ui| {
        let what = if rel.is_empty() {
            crate::tr!("Dossier", "Folder").to_string()
        } else {
            crate::trf!("Dossier {rel}", "Folder {rel}")
        };
        card_title(
            ui,
            crate::tr!("Contenu", "Contents"),
            &crate::trf!(
                "{files} fichier{s}",
                "{files} file{s}",
                s = crate::i18n::plural(files)
            ),
            t,
        );
        ui.label(
            RichText::new(what)
                .font(FontId::monospace(12.0))
                .color(t.tertiary),
        );
        ui.add_space(6.0);
        if pages.is_empty() {
            ui.label(
                RichText::new(crate::tr!("Ce dossier est vide.", "This folder is empty."))
                    .color(t.tertiary)
                    .italics(),
            );
        }
        tree_list(ui, pages, usize::MAX, t, actions);
    });
}
