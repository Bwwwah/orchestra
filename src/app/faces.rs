//! The typefaces and sizes of a page and of a base: those of `style::typo` in the new
//! interface, the system's font in the old one.

use super::*;
use std::collections::BTreeMap;
use style::typo;

#[derive(Clone, Copy)]
pub(super) struct Faces {
    new_ui: bool,
}

impl Faces {
    /// The faces of the interface drawn this frame.
    pub(super) fn of(ctx: &egui::Context) -> Faces {
        Faces {
            new_ui: chrome::new_ui(ctx),
        }
    }

    /// The faces of `ui` itself: the new interface's where `style::skin` was put on.
    pub(super) fn in_ui(ui: &egui::Ui) -> Faces {
        Faces {
            new_ui: style::skinned(ui),
        }
    }

    /// A page's title. The new interface's is a screen's title, smaller when `old` is (a
    /// project in a narrow window).
    pub(super) fn title(self, old: f32) -> FontId {
        if !self.new_ui {
            bold(old)
        } else if old < PROJECT_TITLE {
            typo::title(old)
        } else {
            typo::title(typo::SCREEN_TITLE)
        }
    }

    pub(super) fn text(self, size: f32) -> FontId {
        if self.new_ui {
            typo::text(size)
        } else {
            FontId::proportional(size)
        }
    }

    pub(super) fn strong(self, size: f32) -> FontId {
        if self.new_ui {
            typo::semibold(size)
        } else {
            semibold(size)
        }
    }

    pub(super) fn code(self, size: f32) -> FontId {
        if self.new_ui {
            typo::code(size)
        } else {
            FontId::monospace(size)
        }
    }

    /// The text of a block.
    pub(super) fn block(self, kind: BlockKind) -> FontId {
        if !self.new_ui {
            return block_font(kind);
        }
        match kind {
            BlockKind::Heading1 => typo::title(24.0),
            BlockKind::Heading2 => typo::title(20.0),
            BlockKind::Heading3 => typo::title(typo::CARD_TITLE),
            BlockKind::Code => typo::code(13.0),
            _ => typo::text(typo::TEXT),
        }
    }

    /// Bold words in the text of a block: a heading of the new interface is already so.
    pub(super) fn bold_in(self, kind: BlockKind) -> FontId {
        let font = self.block(kind);
        let heading = matches!(
            kind,
            BlockKind::Heading1 | BlockKind::Heading2 | BlockKind::Heading3
        );
        if self.new_ui && heading {
            font
        } else {
            self.strong(font.size)
        }
    }

    /// The height of a line of a block. Text keeps 24 px in both: the to-do boxes and the
    /// handles beside it are that tall.
    pub(super) fn line(self, kind: BlockKind) -> f32 {
        match kind {
            BlockKind::Heading1 if self.new_ui => 32.0,
            BlockKind::Heading2 if self.new_ui => 27.0,
            BlockKind::Heading3 if self.new_ui => 24.0,
            _ => block_line_height(kind),
        }
    }

    /// Gives `ui` these faces for the text that names no font (labels, buttons, fields),
    /// sizes unchanged. Returns what to give back to `restore` once it is drawn.
    pub(super) fn apply(self, ui: &mut egui::Ui) -> Option<BTreeMap<egui::TextStyle, FontId>> {
        if !self.new_ui {
            return None;
        }
        let before = ui.style().text_styles.clone();
        for font in ui.style_mut().text_styles.values_mut() {
            *font = if font.family == egui::FontFamily::Monospace {
                typo::code(font.size)
            } else {
                typo::text(font.size)
            };
        }
        Some(before)
    }
}

/// The font of a text field that asks for no size: the body's in `ui`, in the face of the
/// interface shown.
pub(super) fn field(ui: &egui::Ui) -> FontId {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    Faces::of(ui.ctx()).text(size)
}

/// The hint of a text field: egui draws it in the body's font, whatever the field's own.
pub(super) fn hint(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).font(field(ui))
}

/// Ends `Faces::apply`: what comes after in `ui` is in its own faces again.
pub(super) fn restore(ui: &mut egui::Ui, before: Option<BTreeMap<egui::TextStyle, FontId>>) {
    if let Some(styles) = before {
        ui.style_mut().text_styles = styles;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    /// The font families of all the text drawn for a page with every kind of text and a base,
    /// in one interface or the other.
    fn families(new_ui: bool, view: DbView) -> Vec<(String, FontId)> {
        let mut page = Page::new("Essai", None);
        page.blocks = [
            (BlockKind::Heading1, "Un titre"),
            (BlockKind::Heading2, "Un **sous**-titre"),
            (BlockKind::Paragraph, "Du texte, du **gras** et du `code`"),
            (BlockKind::Numbered, "Un point"),
            (BlockKind::Code, "let x = 1;"),
        ]
        .into_iter()
        .map(|(k, text)| Block::new(k, text))
        .collect();
        page.blocks.push(Block::new_table());
        let mut db = Database::new_default();
        db.view = view;
        db.add_row("Une ligne");
        let mut new_col = (String::new(), ColumnKind::Text);
        let mut h = Harness::builder()
            .with_size([1000.0, 1200.0])
            // Empty cells have no name to tell: not what is looked at here.
            .with_accessibility_check(false)
            .build_ui_state(
                move |ui, (ready, page): &mut (bool, Page)| {
                    ui.ctx()
                        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
                    if !*ready {
                        setup_fonts(ui.ctx());
                        *ready = true;
                        return;
                    }
                    chrome::set_rail_shown(ui.ctx(), new_ui);
                    let mut actions = vec![];
                    database_view(ui, "p", None, &mut db, &mut new_col, false, &mut actions);
                    let (no_titles, no_trash) = (HashMap::new(), HashSet::new());
                    blocks_view(
                        ui,
                        page,
                        &no_titles,
                        &no_trash,
                        None,
                        &mut new_col,
                        &mut actions,
                        None,
                        &[],
                        &[],
                    );
                    ui.label("Après");
                },
                (false, page),
            );
        h.run_steps(3);
        let mut out = vec![];
        for s in &h.output().shapes {
            read(&s.shape, &mut out);
        }
        out
    }

    fn read(shape: &egui::Shape, out: &mut Vec<(String, FontId)>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| read(s, out)),
            egui::Shape::Text(t) => {
                let job = &t.galley.job;
                for s in &job.sections {
                    let text = &job.text[s.byte_range.start.0..s.byte_range.end.0];
                    out.push((text.to_string(), s.format.font_id.clone()));
                }
            }
            _ => {}
        }
    }

    fn is_system(f: &FontId) -> bool {
        [
            FontId::proportional(1.0).family,
            FontId::monospace(1.0).family,
            semibold(1.0).family,
            bold(1.0).family,
        ]
        .contains(&f.family)
    }

    #[test]
    fn the_new_interface_draws_pages_and_bases_in_its_own_faces() {
        for view in [DbView::Table, DbView::Board, DbView::List] {
            let drawn = families(true, view);
            let font = |text: &str| {
                let found = drawn.iter().find(|(t, _)| t == text);
                found
                    .unwrap_or_else(|| panic!("{text} in {drawn:?}"))
                    .1
                    .clone()
            };
            for (text, f) in &drawn {
                assert!(text == "Après" || !is_system(f), "« {text} » is in {f:?}");
            }
            assert_eq!(font("Un titre"), typo::title(24.0));
            assert_eq!(font("sous"), typo::title(20.0));
            assert_eq!(font("Du texte, du "), typo::text(typo::TEXT));
            assert_eq!(font("gras"), typo::semibold(typo::TEXT));
            assert_eq!(font("let x = 1;"), typo::code(13.0));
            // What follows the page keeps its own font.
            assert!(is_system(&font("Après")));
        }
    }

    #[test]
    fn the_old_interface_keeps_the_system_font_and_its_sizes() {
        for view in [DbView::Table, DbView::Board, DbView::List] {
            let drawn = families(false, view);
            for (text, f) in &drawn {
                assert!(is_system(f), "« {text} » is in {f:?}");
            }
            let has = |text: &str, font: FontId| drawn.contains(&(text.to_string(), font));
            assert!(has("Un titre", semibold(30.0)));
            assert!(has("Du texte, du ", FontId::proportional(16.0)));
            assert!(has("let x = 1;", FontId::monospace(14.0)));
        }
    }

    #[test]
    fn a_title_is_a_screens_title_but_in_a_narrow_window() {
        let new = Faces { new_ui: true };
        assert_eq!(new.title(40.0), typo::title(32.0));
        assert_eq!(new.title(PROJECT_TITLE), typo::title(32.0));
        assert_eq!(new.title(22.0), typo::title(22.0));
        assert_eq!(Faces { new_ui: false }.title(40.0), bold(40.0));
    }
}
