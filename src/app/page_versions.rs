//! The versions kept for a page on this computer (history.rs), newest first. The new
//! interface lists them in the « Historique » tab of the page's right panel
//! (`comments_ui::panel`) and shows the chosen one in place of the page. The old interface,
//! and a window too narrow for the panel, list them in a window.

use super::comments_ui::panel::{self, Ask};
use super::parts::kit;
use super::style::palette;
use super::*;
use crate::history::{By, Content, Snapshot};
use std::path::Path;
use std::time::SystemTime;

/// The history open on a page.
pub(super) struct Open {
    pub page: String,
    title: String,
    list: Vec<Snapshot>,
    /// For each version of `list`: its content's key and what it changed.
    notes: Vec<(String, String)>,
    stamp: Option<SystemTime>,
    /// The version shown in place of the page, by its time.
    shown: Option<u64>,
    /// The page's panel has it: no window.
    in_panel: bool,
}

impl Open {
    pub(super) fn of(ws: &Workspace, id: &str) -> Open {
        let mut open = Open {
            page: id.to_string(),
            title: ws.page(id).map(|p| p.display_title()).unwrap_or_default(),
            list: vec![],
            notes: vec![],
            stamp: None,
            shown: None,
            in_panel: ws.settings.new_ui,
        };
        open.read(&crate::history::dir());
        open
    }

    fn read(&mut self, root: &Path) {
        self.stamp = crate::history::stamp(root, &self.page);
        self.list = crate::history::list(root, &self.page);
        self.notes = self
            .list
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let older = self.list.get(i + 1).map(|s| &s.content);
                (v.content.key(), changes(older, &v.content))
            })
            .collect();
    }

    /// Reads the versions again when one was added since.
    fn refresh(&mut self, root: &Path) {
        if crate::history::stamp(root, &self.page) != self.stamp {
            self.read(root);
        }
    }
}

/// What `new` changed from `old`, in a few words.
fn changes(old: Option<&Content>, new: &Content) -> String {
    let Some(old) = old else {
        return crate::tr!("Première version gardée", "First version kept").into();
    };
    let json = |b: &Block| serde_json::to_string(b).unwrap_or_default();
    let before: HashMap<&str, &Block> = old.blocks.iter().map(|b| (b.id.as_str(), b)).collect();
    let after: HashSet<&str> = new.blocks.iter().map(|b| b.id.as_str()).collect();
    let added = new
        .blocks
        .iter()
        .filter(|b| !before.contains_key(b.id.as_str()))
        .count();
    let edited = new
        .blocks
        .iter()
        .filter(|b| before.get(b.id.as_str()).is_some_and(|o| json(o) != json(b)))
        .count();
    let removed = old
        .blocks
        .iter()
        .filter(|b| !after.contains(b.id.as_str()))
        .count();
    let mut said: Vec<String> = vec![];
    if old.title != new.title {
        said.push(crate::tr!("titre changé", "title changed").into());
    }
    if old.icon != new.icon {
        said.push(crate::tr!("icône changée", "icon changed").into());
    }
    for (n, fr, en) in [
        (added, "ajouté", "added"),
        (edited, "modifié", "edited"),
        (removed, "retiré", "removed"),
    ] {
        if n > 0 {
            let s = crate::i18n::plural(n);
            said.push(crate::trf!("{n} bloc{s} {fr}{s}", "{n} block{s} {en}"));
        }
    }
    let order = |c: &Content| c.blocks.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    if added == 0 && removed == 0 && order(old) != order(new) {
        said.push(crate::tr!("blocs déplacés", "blocks moved").into());
    }
    if serde_json::to_string(&old.database).ok() != serde_json::to_string(&new.database).ok() {
        said.push(crate::tr!("base modifiée", "database changed").into());
    }
    let said = said.join(" · ");
    let mut chars = said.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// « 18 décembre 2026 à 14:32 ».
fn when(at: u64) -> String {
    let day = (at as i64 + crate::dates::local_offset_ms()).div_euclid(86_400_000);
    let (date, time) = (super::ai_ui::date_label(day), crate::dates::hm(at));
    crate::trf!("{date} à {time}", "{date} at {time}")
}

/// One version in the panel. True when clicked.
fn row(ui: &mut egui::Ui, title: &str, by: &str, ai: bool, summary: &str, on: bool) -> bool {
    let name = format!("{title} · {by} · {summary}");
    let r = kit::card_button(ui, &name, |ui| {
        // Selectable text would take the card's click.
        ui.style_mut().interaction.selectable_labels = false;
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(title).font(semibold(13.0)).color(palette::TEXT));
        let ink = if ai {
            palette::ACCENT_LIGHT
        } else {
            palette::TEXT_FAINT
        };
        ui.label(RichText::new(by).size(12.0).color(ink));
        if !summary.is_empty() {
            ui.label(
                RichText::new(summary)
                    .size(12.5)
                    .color(palette::TEXT_SECOND),
            );
        }
    });
    if on {
        ui.painter().rect_stroke(
            r.response.rect,
            kit::CARD_ROUND,
            egui::Stroke::new(1.5, palette::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    r.response.clicked()
}

/// What the panel's « Historique » tab lists.
pub(super) struct List<'a> {
    open: &'a Open,
    /// The page as it is.
    current: Content,
    /// Who made an edit by hand: « Toi », or « Une personne » on a shared page.
    person: &'a str,
}

impl List<'_> {
    /// Draws the versions. The one clicked: None inside for the page as it is.
    pub(super) fn list(&self, ui: &mut egui::Ui) -> Option<Option<u64>> {
        let open = self.open;
        let mut picked = None;
        let key = self.current.key();
        let now = crate::tr!("Version actuelle", "Current version");
        // Edited since the latest version: the page as it is comes first, on its own.
        if open.notes.first().is_some_and(|(k, _)| *k != key) {
            let summary = changes(open.list.first().map(|v| &v.content), &self.current);
            let on = open.shown.is_none();
            if ui
                .push_id("now", |ui| row(ui, now, self.person, false, &summary, on))
                .inner
            {
                picked = Some(None);
            }
        }
        for (i, (v, (k, summary))) in open.list.iter().zip(&open.notes).enumerate() {
            let is_now = i == 0 && *k == key;
            let ai = v.by == By::Ai;
            let by = match v.by {
                By::Ai if v.author.is_empty() => crate::tr!("IA", "AI").to_string(),
                By::Ai => crate::trf!("IA · {}", "AI · {}", v.author),
                By::Edit => self.person.to_string(),
            };
            let date = when(v.at);
            let (title, by) = if is_now {
                (now, format!("{by} · {date}"))
            } else {
                (date.as_str(), by)
            };
            let on = if is_now {
                open.shown.is_none()
            } else {
                open.shown == Some(v.at)
            };
            if ui
                .push_id(v.at, |ui| row(ui, title, &by, ai, summary, on))
                .inner
            {
                picked = Some((!is_now).then_some(v.at));
            }
        }
        if open.list.is_empty() {
            ui.label(RichText::new(none_yet()).color(palette::TEXT_FAINT));
        }
        picked
    }
}

fn none_yet() -> &'static str {
    crate::tr!(
        "Aucune version gardée pour l'instant. Une version est gardée à chaque écriture d'une IA et toutes les 10 minutes d'édition.",
        "No version kept yet. A version is kept at each write by an AI and every 10 minutes of editing."
    )
}

/// What the banner over an old version asks for.
#[derive(Clone, Copy, PartialEq)]
enum Banner {
    Restore,
    Back,
}

fn banner(ui: &mut egui::Ui, at: u64, can_restore: bool) -> Option<Banner> {
    let mut asked = None;
    let a = palette::ACCENT;
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 30))
        .stroke(egui::Stroke::new(1.0, a))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let date = when(at);
                ui.label(
                    RichText::new(crate::trf!(
                        "Tu regardes la version du {date}",
                        "You are viewing the version of {date}"
                    ))
                    .font(semibold(13.5))
                    .color(palette::TEXT),
                );
                ui.add_space(8.0);
                let restore = crate::tr!("Restaurer cette version", "Restore this version");
                if can_restore && kit::button(ui, restore, true).clicked() {
                    asked = Some(Banner::Restore);
                }
                let back = crate::tr!("Revenir à la version actuelle", "Back to the current one");
                if kit::button(ui, back, false).clicked() {
                    asked = Some(Banner::Back);
                }
            });
        });
    asked
}

impl NotesApp {
    /// The new interface's right panel of page `id`: its comments or its history. `room`:
    /// whether the window is wide enough for it.
    pub(super) fn page_panel(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        who: &comments_ui::Who,
        room: bool,
    ) {
        let ctx = ui.ctx().clone();
        // Another page's history is left behind, and a passage asked for brings the
        // comments back.
        if self
            .page_versions
            .as_ref()
            .is_some_and(|o| o.page != id || (room && panel::revealing(&ctx, id)))
        {
            self.page_versions = None;
        }
        if let Some(open) = &mut self.page_versions {
            open.in_panel = room;
            if room {
                open.refresh(&crate::history::dir());
            }
        }
        if !room {
            return;
        }
        let shared = self.ws.whole_shared
            || self
                .ws
                .project_of(id)
                .and_then(|p| p.project.as_ref())
                .is_some_and(|p| p.shared);
        let Some(page) = self.ws.page_mut(id) else {
            return;
        };
        let list = self.page_versions.as_ref().map(|open| List {
            open,
            current: Content::of(page),
            person: if shared {
                crate::tr!("Une personne", "A person")
            } else {
                crate::tr!("Toi", "You")
            },
        });
        match panel::show(ui, page, who, list.as_ref()) {
            Some(Ask::History) => self.page_versions = Some(Open::of(&self.ws, id)),
            Some(Ask::Leave) => self.page_versions = None,
            Some(Ask::Version(at)) => {
                if let Some(open) = &mut self.page_versions {
                    open.shown = at;
                }
                ctx.request_repaint();
            }
            None => {}
        }
    }

    /// The version chosen in the history, read-only, in place of page `id`. False when none
    /// is.
    pub(super) fn version_view(&mut self, ui: &mut egui::Ui, id: &str) -> bool {
        let Some(open) = self.page_versions.as_ref().filter(|o| o.page == id) else {
            return false;
        };
        let Some(i) = open
            .shown
            .and_then(|at| open.list.iter().position(|v| v.at == at))
        else {
            return false;
        };
        let Some(page) = self.ws.page(id) else {
            return false;
        };
        let at = open.list[i].at;
        let same = Content::of(page).key() == open.notes[i].0;
        let (full, project) = (page.full_width, page.project.is_some());
        let mut old = Page::new("", None);
        open.list[i].content.apply_to(&mut old, 0);
        old.id = format!("{id}-version");
        // A closed toggle couldn't be opened here.
        for b in &mut old.blocks {
            if b.kind == BlockKind::Toggle {
                b.checked = true;
            }
        }
        let locked = self.page_locked(id);
        let titles: HashMap<String, String> = self
            .ws
            .pages
            .iter()
            .map(|p| (p.id.clone(), title_with_icon(p)))
            .collect();
        let trashed: HashSet<String> = self
            .ws
            .pages
            .iter()
            .filter(|p| p.trashed)
            .map(|p| p.id.clone())
            .collect();
        let t = tone(ui.visuals().dark_mode);
        let mut asked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("version", id, at))
            .show(ui, |ui| {
                let avail = ui.available_width();
                let width = page_column_width(avail, full, BLOCK_GUTTER);
                let margin = ((avail - width - BLOCK_GUTTER) / 2.0).max(10.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let indented = egui::Frame::new().inner_margin(egui::Margin {
                            left: BLOCK_GUTTER as i8,
                            right: 0,
                            top: 0,
                            bottom: 0,
                        });
                        ui.add_space(12.0);
                        indented.show(ui, |ui| {
                            asked = banner(ui, at, !locked && !same);
                            ui.add_space(18.0);
                            let head = header_sizes(project);
                            if !old.icon.is_empty() {
                                ui.label(RichText::new(&old.icon).size(head.icon));
                            }
                            let title = old.display_title();
                            let font = faces::Faces::of(ui.ctx()).title(head.title);
                            ui.label(RichText::new(title).font(font).color(t.text));
                        });
                        ui.add_space(10.0);
                        // Shown as usual, but nothing can be changed nor clicked.
                        ui.visuals_mut().disabled_alpha = 1.0;
                        ui.disable();
                        let mut new_col = (String::new(), ColumnKind::Text);
                        if let Some(db) = old.database.as_mut() {
                            indented.show(ui, |ui| {
                                database_view(ui, &old.id, None, db, &mut new_col, false, &mut vec![])
                            });
                            ui.add_space(16.0);
                        }
                        blocks_view(
                            ui,
                            &mut old,
                            &titles,
                            &trashed,
                            None,
                            &mut new_col,
                            &mut vec![],
                            None,
                            &[],
                            // Live blocks show today's project: not part of a version.
                            &LiveKind::ALL,
                        );
                        ui.add_space(80.0);
                    });
                });
            });
        match asked {
            Some(Banner::Restore) => {
                self.restore_page_version(id, i);
                if let Some(open) = &mut self.page_versions {
                    open.shown = None;
                }
                ui.ctx().request_repaint();
            }
            Some(Banner::Back) => {
                if let Some(open) = &mut self.page_versions {
                    open.shown = None;
                }
                ui.ctx().request_repaint();
            }
            None => {}
        }
        true
    }

    pub(super) fn page_versions_window(&mut self, ctx: &egui::Context) {
        let Some(open) = self.page_versions.as_ref().filter(|o| !o.in_panel) else {
            return;
        };
        let id = open.page.clone();
        // Gone meanwhile (deleted, or moved to the trash): nothing to show.
        let Some(page) = self.ws.page(&id) else {
            self.page_versions = None;
            return;
        };
        let current = Content::of(page);
        let locked = self.page_locked(&id);
        let dark = ctx.global_style().visuals.dark_mode;
        let t = tone(dark);
        let lk = super::settings::look(dark);
        let open = self.page_versions.as_ref().unwrap();
        let mut close = false;
        let mut restore: Option<usize> = None;
        let resp = super::style::modal("page-versions", &lk)
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                super::style::modal_title(ui, crate::tr!("Versions de la page", "Page versions"), &t);
                ui.label(RichText::new(&open.title).color(t.tertiary));
                if open.list.is_empty() {
                    ui.label(RichText::new(none_yet()).color(t.tertiary));
                }
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (i, v) in open.list.iter().enumerate() {
                            let same = v.content.same(&current);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    let name = if v.content.title.trim().is_empty() {
                                        crate::tr!("Sans titre", "Untitled").to_string()
                                    } else {
                                        v.content.title.clone()
                                    };
                                    ui.label(RichText::new(name).color(t.text));
                                    let by = match v.by {
                                        By::Ai => crate::tr!("après une écriture d'une IA", "after an AI's write"),
                                        By::Edit => crate::tr!("pendant la modification", "while editing"),
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {by}",
                                            super::chrome::relative_time(v.at)
                                        ))
                                        .small()
                                        .color(t.tertiary),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if same {
                                        ui.label(
                                            RichText::new(crate::tr!("Version actuelle", "Current version"))
                                                .small()
                                                .color(t.tertiary),
                                        );
                                    } else if !locked
                                        && projects::action_link(ui, crate::tr!("Restaurer", "Restore")).clicked()
                                    {
                                        restore = Some(i);
                                    }
                                });
                            });
                            ui.separator();
                        }
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if projects::quiet_link(ui, crate::tr!("Fermer", "Close"), &t).clicked() {
                        close = true;
                    }
                });
            });
        if let Some(i) = restore {
            self.restore_page_version(&id, i);
        }
        if close || resp.should_close() || restore.is_some() {
            self.page_versions = None;
        }
    }

    /// Puts version `i` of the open list back on the page, as a new version: the others stay,
    /// and what the page was just before is one of them, so that this can be undone.
    fn restore_page_version(&mut self, id: &str, i: usize) {
        let Some(content) = self
            .page_versions
            .as_ref()
            .and_then(|o| o.list.get(i))
            .map(|s| s.content.clone())
        else {
            return;
        };
        let dir = crate::history::dir();
        // What was typed until now is noted first.
        self.detect_changes();
        let Some(before) = self.ws.page(id) else {
            return;
        };
        crate::history::record(&dir, before, By::Edit);
        let now = crate::model::now_ms();
        let Some(p) = self.ws.page_mut(id) else {
            return;
        };
        content.apply_to(p, now);
        p.updated = now;
        let title = p.display_title();
        // Noted now, so the next look at the edits doesn't keep the old page after this one.
        self.detect_changes();
        if let Some(p) = self.ws.page(id) {
            crate::history::record(&dir, p, By::Edit);
        }
        self.dirty_since.get_or_insert_with(Instant::now);
        self.ack(crate::trf!(
            "« {title} » remise dans cette version.",
            "« {title} » put back to this version."
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn content(title: &str, blocks: &[(&str, &str)]) -> Content {
        let mut p = Page::new(title, None);
        p.blocks = blocks
            .iter()
            .map(|(id, text)| {
                let mut b = Block::new(BlockKind::Paragraph, *text);
                b.id = id.to_string();
                b
            })
            .collect();
        Content::of(&p)
    }

    #[test]
    fn a_version_says_what_it_changed() {
        let a = content("P", &[("1", "un"), ("2", "deux")]);
        assert_eq!(changes(None, &a), "Première version gardée");
        let b = content("Q", &[("1", "UN"), ("3", "trois"), ("4", "quatre")]);
        assert_eq!(
            changes(Some(&a), &b),
            "Titre changé · 2 blocs ajoutés · 1 bloc modifié · 1 bloc retiré"
        );
        let moved = content("P", &[("2", "deux"), ("1", "un")]);
        assert_eq!(changes(Some(&a), &moved), "Blocs déplacés");
    }

    struct S {
        open: Open,
        current: Content,
        picked: Option<Option<u64>>,
        /// False until the app's fonts are installed.
        draw: bool,
    }

    fn kept(at: u64, by: By, author: &str, content: Content) -> Snapshot {
        Snapshot {
            at,
            by,
            author: author.into(),
            content,
        }
    }

    fn harness(current: Content) -> Harness<'static, S> {
        let list = vec![
            kept(2000, By::Ai, "claude-code", content("P", &[("1", "après")])),
            kept(1000, By::Edit, "", content("P", &[("1", "avant")])),
        ];
        let notes = list
            .iter()
            .map(|v| (v.content.key(), String::new()))
            .collect();
        let open = Open {
            page: "p".into(),
            title: "P".into(),
            list,
            notes,
            stamp: None,
            shown: None,
            in_panel: true,
        };
        let mut h = Harness::builder().with_size([340.0, 600.0]).build_ui_state(
            |ui, s: &mut S| {
                if !s.draw {
                    return;
                }
                let list = List {
                    open: &s.open,
                    current: s.current.clone(),
                    person: "Toi",
                };
                if let Some(picked) = list.list(ui) {
                    s.picked = Some(picked);
                }
            },
            S {
                open,
                current,
                picked: None,
                draw: false,
            },
        );
        setup_fonts(&h.ctx);
        h.run_steps(1);
        h.state_mut().draw = true;
        h.run_steps(3);
        h
    }

    /// Versions are listed with their author; choosing an old one asks to show it, the
    /// latest one, the same as the page, asks for the page itself.
    #[test]
    fn the_history_lists_the_versions_and_picks_one() {
        let mut h = harness(content("P", &[("1", "après")]));
        h.get_by_label_contains("IA · claude-code");
        h.get_by_label_contains("Toi").click();
        h.run_steps(3);
        assert_eq!(h.state().picked, Some(Some(1000)));
        h.get_by_label_contains("Version actuelle").click();
        h.run_steps(3);
        assert_eq!(h.state().picked, Some(None));
    }

    /// A page edited since the latest version comes first on its own.
    #[test]
    fn a_page_edited_since_stands_above_the_versions() {
        let h = harness(content("P", &[("1", "encore")]));
        h.get_by_label("Version actuelle · Toi · 1 bloc modifié");
        h.get_by_label_contains("IA · claude-code");
    }
}
