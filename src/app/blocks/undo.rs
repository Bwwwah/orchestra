//! ⌘Z, ⇧⌘Z and ⌘Y on a page (Ctrl elsewhere): one history for all of it (`crate::undo`), taken
//! before its text fields see the keys, which would each undo on their own. The caret goes back
//! to the change, and the page scrolls there.

use super::*;
use crate::undo::{Histories, Outcome, Place};
use egui::Modifiers;

/// The text field of a page's title.
pub(in crate::app) fn title_id(page: &str) -> egui::Id {
    egui::Id::unique(title_key(page))
}

/// The title, as the target of a focus (`NotesApp::focus`).
pub(in crate::app) fn title_key(page: &str) -> String {
    format!("title-{page}")
}

/// Whether `id` is one of the page's own text fields: its title, a block, a table's cell, what
/// a toggle list holds. Those of its databases undo on their own.
fn is_field(page: &Page, id: egui::Id) -> bool {
    id == title_id(&page.id)
        || page.blocks.iter().any(|b| {
            id == edit_id(b)
                || (b.kind == BlockKind::Toggle && id == inside_id(b))
                || (b.kind == BlockKind::Table && table::is_cell(b, id))
        })
}

/// Whether the keys pressed undo (true) or redo on `page`, if they do: they are then taken.
/// Written elsewhere (a comment, a search, a task), they are for that text.
pub(in crate::app) fn asked(ctx: &egui::Context, page: &Page) -> Option<bool> {
    let focused = ctx.memory(|m| m.focused());
    if focused.is_some_and(|id| !is_field(page, id)) {
        return None;
    }
    ctx.input_mut(|i| {
        // ⇧⌘Z first: consume_key(COMMAND, Z) takes it too.
        let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || i.consume_key(Modifiers::COMMAND, Key::Y);
        let undo = i.consume_key(Modifiers::COMMAND, Key::Z);
        (undo || redo).then_some(!redo)
    })
}

/// Undoes (`back`) or redoes the last gesture on `page`, and sends the caret there.
pub(in crate::app) fn go(
    ctx: &egui::Context,
    page: &mut Page,
    histories: &mut Histories,
    back: bool,
    focus: &mut Option<(String, Option<usize>)>,
) -> Outcome {
    let out = histories.go(page, back, Instant::now());
    if let Outcome::Done(place) = &out {
        show(ctx, page, place, focus);
    }
    out
}

fn show(
    ctx: &egui::Context,
    page: &mut Page,
    place: &Place,
    focus: &mut Option<(String, Option<usize>)>,
) {
    // The selection was of the page as it was.
    selection::forget(ctx, &page.id);
    let write = |id: egui::Id, at: usize| {
        set_cursor(ctx, id, at);
        ctx.memory_mut(|m| m.request_focus(id));
    };
    let scroll = |id: &String| ctx.data_mut(|d| d.insert_temp(show_key(), id.clone()));
    *focus = None;
    match place {
        Place::Title { at } => {
            set_cursor(ctx, title_id(&page.id), *at);
            *focus = Some((title_key(&page.id), None));
        }
        Place::Block { id, at } => {
            scroll(id);
            let kind = page.blocks.iter().find(|b| b.id == *id).map(|b| b.kind);
            if kind.is_some_and(|k| has_text(k) || k == BlockKind::Table) {
                *focus = Some((id.clone(), Some(*at)));
            } else if let Some(field) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(field));
            }
        }
        Place::Inside { id, at } => {
            scroll(id);
            if let Some(b) = page.blocks.iter_mut().find(|b| b.id == *id) {
                b.checked = true;
                write(inside_id(b), *at);
            }
        }
        Place::Cell { id, row, column, at } => {
            if let Some(b) = page.blocks.iter().find(|b| b.id == *id) {
                write(table::cell_id(b, (*row, *column)), *at);
                table::show(ctx, b, (*row, *column));
            }
        }
    }
    ctx.request_repaint();
}

/// The block to bring into view, once (`scroll_to_shown`).
fn show_key() -> egui::Id {
    egui::Id::unique("block-to-show")
}

/// Brings the block `id`, drawn in `rect`, into view when its change was just undone.
pub(super) fn scroll_to_shown(ui: &egui::Ui, id: &str, rect: egui::Rect) {
    let wanted = ui.data(|d| d.get_temp::<String>(show_key()));
    if wanted.is_some_and(|w| w == id) {
        ui.data_mut(|d| d.remove::<String>(show_key()));
        ui.scroll_to_rect(rect, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    /// A page as the window shows it: its title, its blocks, in a view that scrolls.
    struct Desk {
        page: Page,
        histories: Histories,
        focus: Option<(String, Option<usize>)>,
        /// A field that isn't the page's.
        elsewhere: String,
        last: Option<Outcome>,
    }

    fn elsewhere_id() -> egui::Id {
        egui::Id::unique("elsewhere")
    }

    fn desk(blocks: Vec<Block>) -> Harness<'static, Desk> {
        let mut page = Page::new("Titre", None);
        page.blocks = blocks;
        let focus = Some((page.blocks[0].id.clone(), None));
        let desk = Desk {
            page,
            histories: Histories::default(),
            focus,
            elsewhere: String::new(),
            last: None,
        };
        let mut new_col = (String::new(), ColumnKind::Text);
        let mut h = Harness::builder().with_size([900.0, 400.0]).build_ui_state(
            move |ui, d: &mut Desk| {
                let tofu = egui::epaint::text::MissingGlyphPolicy::Tofu;
                ui.ctx().set_missing_glyph_policy(tofu);
                if !fonts_ready(ui) {
                    return;
                }
                if d.histories.shown().is_some()
                    && let Some(back) = asked(ui.ctx(), &d.page)
                {
                    let out = go(ui.ctx(), &mut d.page, &mut d.histories, back, &mut d.focus);
                    d.last = Some(out);
                }
                d.histories.begin(&d.page);
                ui.add(egui::TextEdit::singleline(&mut d.elsewhere).id(elsewhere_id()).hint_text("Ailleurs"));
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let focus = d.focus.take();
                    let id = title_id(&d.page.id);
                    let title = ui.add(egui::TextEdit::singleline(&mut d.page.title).id(id).hint_text("Sans titre"));
                    let mut used = focus.as_ref().is_some_and(|f| f.0 == title_key(&d.page.id));
                    if used {
                        title.request_focus();
                    }
                    let (asked, drawn) = blocks_view(
                        ui,
                        &mut d.page,
                        &HashMap::new(),
                        &HashSet::new(),
                        focus.as_ref(),
                        &mut new_col,
                        &mut vec![],
                        &[],
                        BLOCK_GUTTER,
                    );
                    used |= drawn;
                    d.focus = asked.or(focus.filter(|_| !used));
                });
                d.histories.end(Some(&d.page), Instant::now());
            },
            desk,
        );
        h.run_steps(4);
        h
    }

    fn lines(lines: &[&str]) -> Vec<Block> {
        lines.iter().map(|l| Block::new(BlockKind::Paragraph, *l)).collect()
    }

    fn texts(h: &Harness<Desk>) -> Vec<String> {
        h.state().page.blocks.iter().map(|b| b.text.clone()).collect()
    }

    fn write(h: &mut Harness<Desk>, text: &str) {
        h.event(egui::Event::Text(text.into()));
        h.run_steps(3);
    }

    fn press(h: &mut Harness<Desk>, modifiers: Modifiers, key: Key) {
        h.key_press_modifiers(modifiers, key);
        h.run_steps(4);
    }

    fn undo(h: &mut Harness<Desk>) {
        press(h, Modifiers::COMMAND, Key::Z);
    }

    fn redo(h: &mut Harness<Desk>) {
        press(h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    }

    /// Typed, cut in two, changed of type, removed: one history, whatever the block, and the
    /// caret where it can go on writing.
    #[test]
    fn one_history_for_all_the_blocks() {
        let mut h = desk(lines(&["Été", "Beta"]));
        write(&mut h, " 🎉");
        press(&mut h, Modifiers::NONE, Key::Enter);
        write(&mut h, "- ");
        write(&mut h, "suite");
        assert_eq!(texts(&h), ["Été 🎉", "suite", "Beta"]);
        undo(&mut h);
        assert_eq!(texts(&h), ["Été 🎉", "", "Beta"]);
        assert_eq!(h.state().page.blocks[1].kind, BlockKind::Bullet);
        while h.state().page.blocks.len() > 2 {
            undo(&mut h);
        }
        assert_eq!(texts(&h), ["Été 🎉", "Beta"]);
        undo(&mut h);
        assert_eq!(texts(&h), ["Été", "Beta"]);
        undo(&mut h);
        assert_eq!(h.state().last, Some(Outcome::Nothing));
        // The field, that knows the letters too, doesn't undo on its own.
        assert_eq!(texts(&h), ["Été", "Beta"]);
        redo(&mut h);
        assert_eq!(texts(&h), ["Été 🎉", "Beta"]);
        press(&mut h, Modifiers::COMMAND, Key::Y);
        assert_eq!(texts(&h), ["Été 🎉", "", "Beta"]);
        undo(&mut h);
        write(&mut h, "!");
        assert_eq!(texts(&h), ["Été 🎉!", "Beta"]);
    }

    #[test]
    fn the_title_and_the_blocks_are_in_one_history() {
        let mut h = desk(lines(&["Alpha"]));
        write(&mut h, "!");
        let id = title_id(&h.state().page.id);
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.run_steps(2);
        press(&mut h, Modifiers::NONE, Key::End);
        write(&mut h, "s");
        assert_eq!(h.state().page.title, "Titres");
        undo(&mut h);
        assert_eq!(h.state().page.title, "Titre");
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(id));
        undo(&mut h);
        assert_eq!(texts(&h), ["Alpha"]);
        write(&mut h, "?");
        assert_eq!(texts(&h), ["Alpha?"]);
    }

    /// A table's cell and what a toggle list holds: the caret goes back in them.
    #[test]
    fn the_caret_goes_back_in_a_cell_and_in_a_toggle_list() {
        let mut toggle = Block::new(BlockKind::Toggle, "Plus");
        toggle.checked = true;
        let mut h = desk(vec![Block::new_table(), toggle]);
        write(&mut h, "un");
        press(&mut h, Modifiers::NONE, Key::Tab);
        write(&mut h, "deux");
        let inside = inside_id(&h.state().page.blocks[1]);
        h.ctx.memory_mut(|m| m.request_focus(inside));
        h.run_steps(2);
        write(&mut h, "dedans");
        assert_eq!(h.state().page.blocks[1].extra, "dedans");
        h.state_mut().page.blocks[1].checked = false;
        h.run_steps(2);
        undo(&mut h);
        assert_eq!(h.state().page.blocks[1].extra, "");
        assert!(h.state().page.blocks[1].checked, "opened, to show it");
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(inside));
        undo(&mut h);
        assert_eq!(h.state().page.blocks[0].table[0], ["un", ""]);
        write(&mut h, "2");
        assert_eq!(h.state().page.blocks[0].table[0], ["un", "2"]);
    }

    /// Written in another field, the keys are for it.
    #[test]
    fn a_field_out_of_the_page_keeps_its_own_undo() {
        let mut h = desk(lines(&["Alpha"]));
        write(&mut h, "!");
        h.ctx.memory_mut(|m| m.request_focus(elsewhere_id()));
        h.run_steps(2);
        write(&mut h, "ici");
        assert_eq!(h.state().elsewhere, "ici");
        undo(&mut h);
        assert_eq!(texts(&h), ["Alpha!"]);
        assert_eq!(h.state().last, None);
    }

    /// Far down a long page, the change undone at its top is brought into view.
    #[test]
    fn the_page_scrolls_to_what_was_undone() {
        let many: Vec<String> = (0..60).map(|i| format!("Ligne {i}")).collect();
        let mut h = desk(lines(&many.iter().map(String::as_str).collect::<Vec<_>>()));
        write(&mut h, "!");
        let last = h.state().page.blocks[59].id.clone();
        h.state_mut().focus = Some((last.clone(), Some(0)));
        h.ctx.data_mut(|d| d.insert_temp(show_key(), last));
        h.run_steps(60);
        let top = |h: &Harness<Desk>| {
            let id = edit_id(&h.state().page.blocks[0]).with("row");
            h.ctx.data(|d| d.get_temp::<egui::Rect>(id)).unwrap().top()
        };
        assert!(top(&h) < 0.0, "scrolled down: {}", top(&h));
        undo(&mut h);
        h.run_steps(60);
        assert_eq!(texts(&h)[0], "Ligne 0");
        assert!((0.0..400.0).contains(&top(&h)), "{}", top(&h));
    }

    /// Blocks removed with the mouse's selection come back, nothing being written any more.
    #[test]
    fn a_selection_removed_comes_back() {
        let mut h = desk(lines(&["Alpha", "Beta", "Gamma"]));
        for _ in 0..2 {
            press(&mut h, Modifiers::COMMAND, Key::A);
        }
        press(&mut h, Modifiers::NONE, Key::Delete);
        assert_eq!(texts(&h), [""]);
        undo(&mut h);
        assert_eq!(texts(&h), ["Alpha", "Beta", "Gamma"]);
    }
}
