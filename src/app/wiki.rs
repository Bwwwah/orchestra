//! The Wiki: every page but the projects themselves, with a tree on the left (a filter,
//! « Pages de l'espace », « Pages des projets », « README des dépôts », « Bases de données »,
//! the trash and its count, « Nouvelle page ») and the page in the middle, under a banner
//! that says where it comes from. The navigation column stays beside it, folded in a
//! narrow window (`nav_column::asks_to_fold`).

use super::icons::{self, Icon};
use super::page_menu::{self, PageAsk, PageFacts};
use super::style::{palette, typo};
use super::*;

/// The tree's width, beside the navigation column.
pub(super) const TREE_WIDTH: f32 = 240.0;
/// A row of the tree.
const ROW_H: f32 = 30.0;
/// How far a sub-page moves right.
const INDENT: f32 = 14.0;
const ROUND: f32 = 7.0;
const PAD: i8 = 12;

/// Whether `p` is a repository's README, mirrored under its project (docs.rs).
pub(super) fn is_readme(p: &Page) -> bool {
    p.source.as_ref().is_some_and(|s| {
        !s.is_dir
            && ["readme.md", "readme.markdown", "readme.mdx"]
                .contains(&s.rel.to_lowercase().as_str())
    })
}

/// Whether page `id` is a project's mirrored README: it is read-only,
/// it is changed in the repository.
pub(super) fn repo_readme(ws: &Workspace, id: &str) -> bool {
    ws.page(id).is_some_and(|p| {
        let parent = p.parent.as_deref().and_then(|q| ws.page(q));
        is_readme(p) && parent.is_some_and(|q| q.project.is_some())
    })
}

/// Whether page `id` is shown in the Wiki: any page but a project, which has its own screen.
pub(super) fn in_wiki(ws: &Workspace, id: &str) -> bool {
    ws.page(id).is_some_and(|p| p.project.is_none())
}

/// What the tree lists.
#[derive(Debug, Default, PartialEq)]
pub(super) struct WikiTree {
    /// The space's pages at the top, out of the projects, databases apart; « Rapports des
    /// IA » last.
    pub pages: Vec<String>,
    /// Each project that has pages, by name: its id and its top pages, those that follow a
    /// file of its folder last (its docs/ folder is one page, « Documentation », that folds).
    pub projects: Vec<(String, Vec<String>)>,
    /// Each repository's README: its page and the project's name, by name.
    pub readmes: Vec<(String, String)>,
    /// The databases out of the projects, wherever they are.
    pub databases: Vec<String>,
    /// How many things are in the trash, as its screen lists them (a page with its
    /// sub-pages once, rows and steps too).
    pub trashed: usize,
}

pub(super) fn wiki_tree(ws: &Workspace) -> WikiTree {
    let reports = ws.settings.orch.reports_page.as_str();
    let (mut pages, pinned): (Vec<String>, Vec<String>) = ws
        .children(None)
        .iter()
        .filter(|p| p.project.is_none() && p.database.is_none())
        .map(|p| p.id.clone())
        .partition(|id| reports.is_empty() || id != reports);
    pages.extend(pinned);
    let mut projects: Vec<&Page> = ws.projects();
    projects.sort_by_key(|p| p.display_title().to_lowercase());
    let projects = projects
        .into_iter()
        .filter_map(|pr| {
            let (mut own, files): (Vec<&Page>, Vec<&Page>) = ws
                .children(Some(&pr.id))
                .into_iter()
                // A project inside has its own group, a README its own section.
                .filter(|p| p.project.is_none())
                .filter(|p| !is_readme(p) || !ws.children(Some(&p.id)).is_empty())
                .partition(|p| p.source.is_none());
            own.extend(files);
            let ids: Vec<String> = own.iter().map(|p| p.id.clone()).collect();
            (!ids.is_empty()).then(|| (pr.id.clone(), ids))
        })
        .collect();
    let mut readmes: Vec<(String, String)> = ws
        .pages
        .iter()
        .filter(|p| !p.trashed && is_readme(p))
        .filter_map(|p| {
            let parent = ws.page(p.parent.as_deref()?)?;
            parent
                .project
                .is_some()
                .then(|| (p.id.clone(), parent.display_title()))
        })
        .collect();
    readmes.sort_by_key(|(_, name)| name.to_lowercase());
    let databases = ws
        .pages
        .iter()
        .filter(|p| !p.trashed && p.database.is_some() && ws.project_of(&p.id).is_none())
        .filter(|p| {
            p.parent
                .as_deref()
                .is_none_or(|q| ws.page(q).is_some_and(|q| !q.trashed))
        })
        .map(|p| p.id.clone())
        .collect();
    WikiTree {
        pages,
        projects,
        readmes,
        databases,
        trashed: ws.trash_entries().len(),
    }
}

/// The Wiki's pages whose title holds `filter` (any case), in the tree's order.
pub(super) fn filtered(ws: &Workspace, filter: &str) -> Vec<String> {
    let f = filter.trim().to_lowercase();
    ws.pages
        .iter()
        .filter(|p| !p.trashed && in_wiki(ws, &p.id))
        .filter(|p| p.display_title().to_lowercase().contains(&f))
        .map(|p| p.id.clone())
        .collect()
}

/// 2001-09-09 in ms: any real edit is later.
const SOME_DATE: u64 = 1_000_000_000_000;

/// Where page `id` comes from, for the banner over it.
pub(super) fn origin(ws: &Workspace, id: &str) -> String {
    let Some(p) = ws.page(id) else {
        return String::new();
    };
    if is_readme(p)
        && let Some(pr) = ws.project_of(id)
    {
        return crate::trf!(
            "README du dépôt de « {} »",
            "README of the « {} » repository",
            pr.display_title()
        );
    }
    let project = ws.project_of(id).map(|pr| pr.display_title());
    let mut out = match (&project, p.database.is_some()) {
        (Some(name), true) => crate::trf!(
            "Base de données du projet « {name} »",
            "Database of the project « {name} »"
        ),
        (Some(name), false) => {
            crate::trf!(
                "Page du projet « {name} »",
                "Page of the project « {name} »"
            )
        }
        (None, true) => {
            crate::tr!("Base de données de l'espace", "Database of the space").to_string()
        }
        (None, false) => crate::tr!("Page de l'espace", "Page of the space").to_string(),
    };
    let parent = p.parent.as_deref().and_then(|q| ws.page(q));
    if let Some(parent) = parent.filter(|q| q.project.is_none()) {
        out += &crate::trf!(" · dans « {} »", " · in « {} »", parent.display_title());
    }
    // The pages a new space starts with are dated 1 ms: no date rather than 50 years ago.
    if p.updated > SOME_DATE {
        out += &crate::trf!(
            " · modifiée {}",
            " · edited {}",
            super::chrome::relative_time(p.updated)
        );
    }
    out
}

/// What a click in the tree asks for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Pick {
    Open(String),
    Toggle(String),
    NewPage(Option<String>),
    NewDatabase(Option<String>),
    /// What the menu of a page asked for.
    Menu(String, PageAsk),
    ShowTrash,
}

/// What the tree needs to be drawn.
pub(super) struct TreeIn<'a> {
    pub ws: &'a Workspace,
    pub current: Option<&'a str>,
    pub expanded: &'a HashSet<String>,
}

/// A section's name, in small capitals.
fn section(ui: &mut egui::Ui, name: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(
            RichText::new(name.to_uppercase())
                .font(typo::semibold(11.0))
                .color(palette::TEXT_FAINT),
        );
    });
    ui.add_space(2.0);
}

/// A quiet line under a section with nothing in it.
fn empty_line(ui: &mut egui::Ui, says: &str) {
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(says)
                    .font(typo::text(typo::CAPTION))
                    .color(palette::TEXT_FAINT),
            )
            .wrap(),
        );
    });
}

/// What a row shows on its left: an emoji, or one of the app's icons.
enum Mark<'a> {
    Emoji(&'a str),
    Line(Icon),
}

/// One row: its mark, its name, a count on the right if any. `fold`: Some(open) when it has
/// sub-pages, with the arrow's own response.
struct RowOut {
    row: egui::Response,
    arrow: Option<egui::Response>,
}

/// A row's name on one line, ending in « … » when it is wider than `room`.
fn name_galley(
    p: &egui::Painter,
    name: &str,
    color: Color32,
    room: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::simple_singleline(name.to_string(), typo::text(13.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(1.0));
    p.layout_job(job)
}

fn row(
    ui: &mut egui::Ui,
    mark: Mark,
    name: &str,
    selected: bool,
    depth: usize,
    fold: Option<bool>,
    count: Option<usize>,
) -> RowOut {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), egui::Sense::click());
    let indent = depth as f32 * INDENT;
    let arrow_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 12.0 + indent, rect.center().y),
        egui::Vec2::splat(18.0),
    );
    let arrow = fold.map(|_| ui.interact(arrow_rect, resp.id.with("arrow"), egui::Sense::click()));
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, ROUND, palette::RAISED);
    } else if resp.hovered() || arrow.as_ref().is_some_and(|a| a.hovered()) {
        p.rect_filled(rect, ROUND, palette::CARD_HOVER);
    }
    if let Some(open) = fold {
        icons::paint(
            p,
            arrow_rect.shrink(4.0),
            if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            palette::TEXT_FAINT,
        );
    }
    let mark_c = egui::pos2(rect.left() + 32.0 + indent, rect.center().y);
    match mark {
        Mark::Emoji(e) => {
            p.text(
                mark_c,
                egui::Align2::CENTER_CENTER,
                e,
                FontId::proportional(14.0),
                palette::TEXT,
            );
        }
        Mark::Line(i) => icons::paint(
            p,
            egui::Rect::from_center_size(mark_c, egui::Vec2::splat(15.0)),
            i,
            palette::TEXT_SECOND,
        ),
    }
    let mut right = rect.right() - 10.0;
    if let Some(n) = count {
        let g = p.layout_no_wrap(
            n.to_string(),
            typo::medium(typo::CAPTION),
            palette::TEXT_FAINT,
        );
        right -= g.size().x;
        p.galley(
            egui::pos2(right, rect.center().y - g.size().y / 2.0),
            g,
            palette::TEXT_FAINT,
        );
        right -= 8.0;
    }
    let left = mark_c.x + 14.0;
    let color = if selected {
        palette::TEXT
    } else {
        palette::TEXT_SECOND
    };
    let g = name_galley(p, name, color, right - left);
    p.galley(
        egui::pos2(left, rect.center().y - g.size().y / 2.0),
        g,
        palette::TEXT,
    );
    let said = match count {
        Some(n) => format!("{name} {n}"),
        None => name.to_string(),
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    RowOut {
        row: resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        arrow,
    }
}

/// The menu of page `id`, with a right click on its `row`.
fn page_menu(row: &egui::Response, t: &TreeIn, id: &str, pick: &mut Option<Pick>) {
    let asked = parts::kit::menu::show_in(egui::Popup::context_menu(row), |m| {
        let page = t.ws.page(id)?;
        let f = PageFacts {
            page,
            locked: t.ws.is_locked(id),
            readme: repo_readme(t.ws, id),
            move_to: &page_menu::move_choices(t.ws, id),
        };
        page_menu::rows(m, &f)
    });
    if let Some(ask) = asked.and_then(|r| r.inner) {
        *pick = Some(Pick::Menu(id.to_string(), ask));
    }
}

/// A page of the space and, when open, its sub-pages.
fn page_rows(ui: &mut egui::Ui, t: &TreeIn, id: &str, depth: usize, pick: &mut Option<Pick>) {
    let Some(p) = t.ws.page(id) else {
        return;
    };
    let kids: Vec<String> =
        t.ws.children(Some(id))
            .iter()
            .map(|c| c.id.clone())
            .collect();
    let open = !kids.is_empty() && t.expanded.contains(id);
    let out = row(
        ui,
        Mark::Emoji(page_icon(p)),
        &p.display_title(),
        t.current == Some(id),
        depth,
        (!kids.is_empty()).then_some(open),
        None,
    );
    if out.arrow.is_some_and(|a| a.clicked()) {
        *pick = Some(Pick::Toggle(id.to_string()));
    } else if out.row.clicked() {
        *pick = Some(Pick::Open(id.to_string()));
    }
    page_menu(&out.row, t, id, pick);
    if open {
        for k in &kids {
            page_rows(ui, t, k, depth + 1, pick);
        }
    }
}

/// A project's name and, when open, its `pages`. A click folds it: its own screen is in
/// « Projets ».
fn project_rows(
    ui: &mut egui::Ui,
    t: &TreeIn,
    id: &str,
    pages: &[String],
    pick: &mut Option<Pick>,
) {
    let Some(p) = t.ws.page(id) else {
        return;
    };
    let open = t.expanded.contains(id);
    let mark = Mark::Emoji(page_icon(p));
    let out = row(ui, mark, &p.display_title(), false, 0, Some(open), None);
    if out.row.clicked() || out.arrow.is_some_and(|a| a.clicked()) {
        *pick = Some(Pick::Toggle(id.to_string()));
    }
    if open {
        for page in pages {
            page_rows(ui, t, page, 1, pick);
        }
    }
}

/// The tree, its filter in `filter`. Returns what was clicked.
pub(super) fn tree(ui: &mut egui::Ui, t: &TreeIn, filter: &mut String) -> Option<Pick> {
    let mut pick = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.add_space(14.0);
    ui.add(
        egui::TextEdit::singleline(filter)
            .hint_text(faces::hint(
                ui,
                crate::tr!("Chercher une page", "Find a page"),
            ))
            .font(typo::text(13.0))
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(10, 7)),
    );
    let w = wiki_tree(t.ws);
    let bottom = 2.0 * (ROW_H + 2.0) + 12.0;
    let room = (ui.available_height() - bottom).max(ROW_H);
    egui::ScrollArea::vertical()
        .id_salt("wiki-tree")
        .auto_shrink([false, false])
        .max_height(room)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if !filter.trim().is_empty() {
                section(ui, crate::tr!("Résultats", "Results"));
                let found = filtered(t.ws, filter);
                if found.is_empty() {
                    empty_line(
                        ui,
                        crate::tr!("Aucune page ne correspond.", "No page matches."),
                    );
                }
                for id in found {
                    let Some(p) = t.ws.page(&id) else { continue };
                    // Several projects can have a page of the same name.
                    let name = match t.ws.project_of(&id) {
                        Some(pr) => format!("{} · {}", p.display_title(), pr.display_title()),
                        None => p.display_title(),
                    };
                    let r = row(
                        ui,
                        Mark::Emoji(page_icon(p)),
                        &name,
                        t.current == Some(id.as_str()),
                        0,
                        None,
                        None,
                    );
                    page_menu(&r.row, t, &id, &mut pick);
                    if r.row.clicked() {
                        pick = Some(Pick::Open(id));
                    }
                }
                return;
            }
            section(ui, crate::tr!("Pages de l'espace", "Pages of the space"));
            if w.pages.is_empty() {
                empty_line(
                    ui,
                    crate::tr!("Aucune page pour l'instant.", "No page yet."),
                );
            }
            for id in &w.pages {
                page_rows(ui, t, id, 0, &mut pick);
            }
            if !w.projects.is_empty() {
                section(ui, crate::tr!("Pages des projets", "Pages of the projects"));
            }
            for (id, pages) in &w.projects {
                project_rows(ui, t, id, pages, &mut pick);
            }
            section(ui, crate::tr!("README des dépôts", "Repository READMEs"));
            if w.readmes.is_empty() {
                empty_line(
                    ui,
                    crate::tr!(
                        "Aucun dépôt suivi n'a de README.",
                        "No followed repository has a README."
                    ),
                );
            }
            for (id, name) in &w.readmes {
                let r = row(
                    ui,
                    Mark::Emoji("📘"),
                    name,
                    t.current == Some(id.as_str()),
                    0,
                    None,
                    None,
                );
                page_menu(&r.row, t, id, &mut pick);
                if r.row.clicked() {
                    pick = Some(Pick::Open(id.clone()));
                }
            }
            section(ui, crate::tr!("Bases de données", "Databases"));
            for id in &w.databases {
                let Some(p) = t.ws.page(id) else { continue };
                let r = row(
                    ui,
                    Mark::Emoji(page_icon(p)),
                    &p.display_title(),
                    t.current == Some(id.as_str()),
                    0,
                    None,
                    None,
                );
                page_menu(&r.row, t, id, &mut pick);
                if r.row.clicked() {
                    pick = Some(Pick::Open(id.clone()));
                }
            }
            let r = row(
                ui,
                Mark::Line(Icon::Plus),
                crate::tr!("Nouvelle base", "New database"),
                false,
                0,
                None,
                None,
            );
            if r.row.clicked() {
                pick = Some(Pick::NewDatabase(None));
            }
        });
    // At the bottom: the trash and its count, then a new page.
    ui.add_space(4.0);
    ui.painter().hline(
        ui.max_rect().x_range(),
        ui.cursor().top(),
        egui::Stroke::new(1.0, palette::BORDER),
    );
    ui.add_space(6.0);
    let r = row(
        ui,
        Mark::Line(Icon::Trash),
        crate::tr!("Corbeille", "Trash"),
        false,
        0,
        None,
        Some(w.trashed),
    );
    if r.row.clicked() {
        pick = Some(Pick::ShowTrash);
    }
    let r = row(
        ui,
        Mark::Line(Icon::Plus),
        crate::tr!("Nouvelle page", "New page"),
        false,
        0,
        None,
        None,
    );
    if r.row.clicked() {
        pick = Some(Pick::NewPage(None));
    }
    pick
}

/// The banner over a Wiki page: where it comes from, and what the AIs do with it.
pub(super) fn banner(ui: &mut egui::Ui, origin: &str) {
    egui::Frame::new()
        .fill(palette::CARD)
        .stroke(egui::Stroke::new(1.0, palette::BORDER))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(origin)
                        .font(typo::text(typo::CAPTION))
                        .color(palette::TEXT_SECOND),
                );
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(palette::AI_CARD)
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(crate::tr!("Lisible par les IA", "Readable by the AIs"))
                                .font(typo::medium(11.5))
                                .color(palette::ACCENT_LIGHT),
                        )
                    })
                    .response
                    .on_hover_text(crate::tr!(
                        "Les IA la lisent quand elles en ont besoin, par les outils d'Orchestra \
                         (read_page, search_pages). Elle ne leur est pas donnée d'office avant \
                         une session.",
                        "The AIs read it when they need to, through Orchestra's tools \
                         (read_page, search_pages). It isn't handed to them before a session."
                    ));
            });
        });
}

/// What the README's strip asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ReadmeAct {
    OpenRepo,
    Revert,
}

/// The strip over a repository's README: green while the page follows its file, orange once
/// it was changed in Orchestra (by an AI, or in an earlier version).
pub(super) fn readme_banner(
    ui: &mut egui::Ui,
    src: &crate::docs::PageSource,
    edited: bool,
) -> Option<ReadmeAct> {
    let stale = edited || src.conflict || src.missing;
    let color = if stale {
        palette::BLOCKED
    } else {
        palette::DONE
    };
    let says = if src.missing {
        crate::tr!(
            "Le README a été supprimé du dépôt : cette page, modifiée dans Orchestra, est gardée.",
            "The README was deleted from the repository: this page, edited in Orchestra, is kept."
        )
    } else if stale {
        crate::tr!(
            "Modifiée dans Orchestra : cette page ne suit plus le fichier du dépôt.",
            "Edited in Orchestra: this page no longer follows the repository's file."
        )
    } else {
        crate::tr!(
            "Synchronisé depuis le dépôt local, modifiable seulement dans le dépôt.",
            "Synced from the local repository, editable only in the repository."
        )
    };
    let mut act = None;
    egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(says).font(typo::text(13.0)).color(color));
                ui.add_space(6.0);
                if stale
                    && !src.missing
                    && super::style::secondary(
                        ui,
                        crate::tr!("Revenir au fichier", "Back to the file"),
                    )
                    .clicked()
                {
                    act = Some(ReadmeAct::Revert);
                }
                if super::style::secondary(ui, crate::tr!("Ouvrir le dépôt", "Open the repository"))
                    .clicked()
                {
                    act = Some(ReadmeAct::OpenRepo);
                }
            });
        });
    act
}

impl NotesApp {
    /// Whether page `id` can't be changed here: a project in « lecture seule », or a
    /// repository's README.
    pub(super) fn page_locked(&self, id: &str) -> bool {
        self.ws.is_locked(id) || repo_readme(&self.ws, id)
    }

    /// Does what the README's strip over page `id` asked for.
    pub(super) fn readme_asked(&mut self, id: &str, act: ReadmeAct, actions: &mut Vec<Action>) {
        match act {
            ReadmeAct::Revert => actions.push(Action::RevertDoc(id.to_string())),
            ReadmeAct::OpenRepo => {
                let folder = self
                    .ws
                    .project_of(id)
                    .and_then(|p| p.project.as_ref())
                    .map(|pr| crate::project::normalize_folder(pr.folder.trim()));
                if let Some(folder) = folder
                    && let Err(e) = crate::opener::open_in_editor(&folder)
                {
                    self.fail(e);
                }
            }
        }
    }

    /// Whether the page shown is one of the Wiki's.
    pub(super) fn wiki_shown(&self) -> bool {
        self.view == View::Page
            && self
                .current
                .as_deref()
                .is_some_and(|id| in_wiki(&self.ws, id))
    }

    /// The Wiki: its tree on the left, the page beside it.
    pub(super) fn wiki_screen(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let key = egui::Id::unique("wiki-filter");
        let mut filter = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
        let resp = egui::Panel::left("wiki-tree")
            .exact_size(TREE_WIDTH)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(palette::BG)
                    .inner_margin(egui::Margin::symmetric(PAD, 0)),
            )
            .show(ui, |ui| {
                let t = TreeIn {
                    ws: &self.ws,
                    current: self.current.as_deref(),
                    expanded: &self.expanded,
                };
                tree(ui, &t, &mut filter)
            });
        ui.data_mut(|d| d.insert_temp(key, filter));
        let r = resp.response.rect;
        ui.painter().vline(
            r.right() - 0.5,
            r.y_range(),
            egui::Stroke::new(1.0, palette::BORDER),
        );
        match resp.inner {
            Some(Pick::Open(id)) => actions.push(Action::Open(id)),
            Some(Pick::Toggle(id)) => actions.push(Action::ToggleExpand(id)),
            Some(Pick::NewPage(at)) => actions.push(Action::NewPage(at)),
            Some(Pick::NewDatabase(at)) => actions.push(Action::NewDatabase(at)),
            Some(Pick::Menu(id, ask)) => self.page_asked(&id, ask, actions),
            Some(Pick::ShowTrash) => self.view = View::Trash,
            None => {}
        }
        self.page_view(ui, actions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// A space with a page and its sub-page, a database inside the page, a project with its
    /// README and another sub-page, the reports' page and a page in the trash.
    fn space() -> (Workspace, [String; 7]) {
        let mut ws = Workspace::default();
        let mut add = |title: &str, parent: Option<&String>| {
            let p = Page::new(title, parent.cloned());
            let id = p.id.clone();
            ws.pages.push(p);
            id
        };
        let reports = add("Rapports des IA", None);
        let notes = add("Notes", None);
        let sub = add("Idées", Some(&notes));
        let base = add("Lectures", Some(&notes));
        let proj = add("Orchestra", None);
        let readme = add("README", Some(&proj));
        let plan = add("Plan", Some(&proj));
        let gone = add("Vieille page", None);
        ws.page_mut(&base).unwrap().database = Some(Database::new_default());
        ws.page_mut(&proj).unwrap().project = Some(crate::project::Project::default());
        ws.page_mut(&readme).unwrap().source = Some(crate::docs::PageSource {
            rel: "README.md".into(),
            ..Default::default()
        });
        ws.page_mut(&gone).unwrap().trashed = true;
        ws.settings.orch.reports_page = reports.clone();
        (ws, [reports, notes, sub, base, proj, readme, plan])
    }

    #[test]
    fn the_wiki_holds_every_page_but_the_projects_themselves() {
        let (ws, [reports, notes, sub, base, proj, readme, plan]) = space();
        for id in [&reports, &notes, &sub, &base, &readme, &plan] {
            assert!(in_wiki(&ws, id), "{id}");
        }
        assert!(!in_wiki(&ws, &proj));
    }

    #[test]
    fn the_tree_has_its_sections_and_counts_the_trash() {
        let (ws, [reports, notes, _sub, base, proj, readme, plan]) = space();
        assert_eq!(
            wiki_tree(&ws),
            WikiTree {
                pages: vec![notes, reports],
                projects: vec![(proj, vec![plan])],
                readmes: vec![(readme, "Orchestra".into())],
                databases: vec![base],
                trashed: 1,
            }
        );
    }

    #[test]
    fn the_filter_finds_the_wiki_pages_by_their_title() {
        let (ws, [_reports, _notes, sub, _base, _proj, _readme, plan]) = space();
        assert_eq!(filtered(&ws, " idÉES "), vec![sub]);
        assert_eq!(filtered(&ws, "Plan"), vec![plan], "a project's page");
        assert!(filtered(&ws, "Vieille").is_empty(), "in the trash");
    }

    #[test]
    fn a_project_lists_its_own_pages_before_those_of_its_folder() {
        let (mut ws, [_reports, _notes, _sub, _base, proj, _readme, plan]) = space();
        let mut add = |title: &str, parent: &str, rel: Option<(&str, bool)>| {
            let mut p = Page::new(title, Some(parent.to_string()));
            p.source = rel.map(|(rel, is_dir)| crate::docs::PageSource {
                rel: rel.into(),
                is_dir,
                ..Default::default()
            });
            let id = p.id.clone();
            ws.pages.push(p);
            id
        };
        let docs = add("Documentation", &proj, Some(("docs", true)));
        add("Installer", &docs, Some(("docs/installer.md", false)));
        let base = add("Clients", &proj, None);
        let gone = add("Brouillon", &proj, None);
        ws.page_mut(&base).unwrap().database = Some(Database::new_default());
        ws.set_trashed(&gone, true);
        // A project without pages has no group.
        let mut empty = Page::new("Vide", None);
        empty.project = Some(crate::project::Project::default());
        ws.pages.push(empty);
        let w = wiki_tree(&ws);
        assert_eq!(w.projects, vec![(proj, vec![plan, base.clone(), docs])]);
        assert!(!w.databases.contains(&base), "with its project");
    }

    #[test]
    fn a_project_page_is_in_the_tree_and_the_filter_finds_it() {
        let (ws, [_reports, _notes, _sub, _base, proj, _readme, plan]) = space();
        let mut h = harness(ws.clone(), HashSet::new());
        h.get_by_label("PAGES DES PROJETS");
        assert!(h.query_by_label("Plan").is_none(), "folded");
        // The project's group, then its README's row.
        h.get_all_by_label("Orchestra").next().unwrap().click();
        h.run();
        assert_eq!(h.state().1, Some(Pick::Toggle(proj.clone())));
        let mut h = harness(ws.clone(), HashSet::from([proj]));
        h.get_by_label("Plan").click();
        h.run();
        assert_eq!(h.state().1, Some(Pick::Open(plan.clone())));
        let mut h = searching(ws, HashSet::new(), "plan");
        h.get_by_label("Plan · Orchestra").click();
        h.run();
        assert_eq!(h.state().1, Some(Pick::Open(plan)));
    }

    #[test]
    fn the_banner_says_where_the_page_comes_from() {
        let (mut ws, [_reports, notes, sub, base, _proj, readme, plan]) = space();
        for id in [&notes, &sub, &base, &plan] {
            ws.page_mut(id).unwrap().updated = 1;
        }
        assert_eq!(origin(&ws, &notes), "Page de l'espace");
        assert_eq!(origin(&ws, &sub), "Page de l'espace · dans « Notes »");
        assert_eq!(
            origin(&ws, &base),
            "Base de données de l'espace · dans « Notes »"
        );
        assert_eq!(origin(&ws, &readme), "README du dépôt de « Orchestra »");
        assert_eq!(origin(&ws, &plan), "Page du projet « Orchestra »");
        ws.page_mut(&base).unwrap().parent = Some(plan.clone());
        assert_eq!(
            origin(&ws, &base),
            "Base de données du projet « Orchestra » · dans « Plan »"
        );
        ws.page_mut(&notes).unwrap().updated = crate::model::now_ms();
        assert_eq!(
            origin(&ws, &notes),
            "Page de l'espace · modifiée à l'instant"
        );
    }

    #[test]
    fn a_repository_readme_is_the_one_read_only_page() {
        let (ws, [reports, notes, _sub, _base, proj, readme, plan]) = space();
        assert!(repo_readme(&ws, &readme));
        for id in [&reports, &notes, &proj, &plan] {
            assert!(!repo_readme(&ws, id), "{id}");
        }
    }

    /// The README's strip, the page edited here or not.
    fn strip(edited: bool) -> Harness<'static, Option<ReadmeAct>> {
        let mut ready = false;
        let mut h = Harness::builder().with_size([700.0, 120.0]).build_ui_state(
            move |ui, out: &mut Option<ReadmeAct>| {
                // The fonts set on the first frame are there from the next one.
                if !std::mem::replace(&mut ready, true) {
                    crate::app::setup_fonts(ui.ctx());
                } else if let Some(a) = readme_banner(ui, &Default::default(), edited) {
                    *out = Some(a);
                }
            },
            None,
        );
        h.run_steps(2);
        h
    }

    #[test]
    fn the_readme_strip_opens_the_repository_and_offers_the_file_once_edited() {
        let mut h = strip(false);
        h.get_by_label("Synchronisé depuis le dépôt local, modifiable seulement dans le dépôt.");
        assert!(h.query_by_label("Revenir au fichier").is_none());
        h.get_by_label("Ouvrir le dépôt").click();
        h.run();
        assert_eq!(*h.state(), Some(ReadmeAct::OpenRepo));

        let mut h = strip(true);
        h.get_by_label("Modifiée dans Orchestra : cette page ne suit plus le fichier du dépôt.");
        h.get_by_label("Revenir au fichier").click();
        h.run();
        assert_eq!(*h.state(), Some(ReadmeAct::Revert));
    }

    fn harness(ws: Workspace, expanded: HashSet<String>) -> Harness<'static, (bool, Option<Pick>)> {
        searching(ws, expanded, "")
    }

    /// The tree with `filter` typed over it.
    fn searching(
        ws: Workspace,
        expanded: HashSet<String>,
        filter: &'static str,
    ) -> Harness<'static, (bool, Option<Pick>)> {
        let mut h = Harness::builder()
            .with_size([TREE_WIDTH, 700.0])
            .build_ui_state(
                move |ui, (ready, out): &mut (bool, Option<Pick>)| {
                    if !*ready {
                        crate::app::setup_fonts(ui.ctx());
                        // The pages' emojis come from the system's fonts, which tests don't load.
                        ui.ctx()
                            .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                        *ready = true;
                        return;
                    }
                    let t = TreeIn {
                        ws: &ws,
                        current: None,
                        expanded: &expanded,
                    };
                    let mut filter = filter.to_string();
                    if let Some(p) = tree(ui, &t, &mut filter) {
                        *out = Some(p);
                    }
                },
                (false, None),
            );
        h.run_steps(2);
        h
    }

    #[test]
    fn a_long_title_ends_with_dots_within_the_tree() {
        assert_eq!(TREE_WIDTH, 240.0);
        let (mut ws, [_reports, notes, ..]) = space();
        ws.page_mut(&notes).unwrap().title =
            "Compte rendu de la réunion de lancement du printemps".into();
        let h = harness(ws, HashSet::new());
        let names: Vec<(String, bool, f32)> = h
            .output()
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    let shown = t.galley.rows.iter().map(|r| r.text()).collect();
                    Some((shown, t.galley.elided, t.pos.x + t.galley.size().x))
                }
                _ => None,
            })
            .collect();
        let long = names.iter().find(|n| n.0.starts_with("Compte")).unwrap();
        assert!(long.1 && long.0.ends_with('…'), "{long:?}");
        assert!(long.2 <= TREE_WIDTH - 10.0, "{long:?}");
        let short = names.iter().find(|n| n.0.starts_with("Rapports")).unwrap();
        assert!(!short.1 && short.0 == "Rapports des IA", "{short:?}");
    }

    #[test]
    fn a_click_in_the_tree_says_what_to_do() {
        let (ws, [_reports, notes, ..]) = space();
        let mut h = harness(ws.clone(), HashSet::new());
        h.get_by_label("PAGES DE L'ESPACE");
        h.get_by_label("README DES DÉPÔTS");
        assert_eq!(h.get_all_by_label("Orchestra").count(), 2, "pages, README");
        assert!(h.query_by_label("Idées").is_none(), "folded");
        h.get_by_label("Corbeille 1").click();
        h.run();
        assert_eq!(h.state().1, Some(Pick::ShowTrash));
        h.get_by_label("Notes").click();
        h.run();
        assert_eq!(h.state().1, Some(Pick::Open(notes.clone())));
        h.get_by_label("Nouvelle page").click();
        h.run();
        assert_eq!(h.state().1, Some(Pick::NewPage(None)));
        let h = harness(ws, HashSet::from([notes]));
        h.get_by_label("Idées");
    }
}
