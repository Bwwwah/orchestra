//! The block editor: draws the blocks of a page, one row each, and does what they ask.

use super::faces::{self, Faces};
use super::icons::Icon;
use super::parts::kit::menu::{self, Item, Menu};
use super::*;
use egui::text_edit::TextEditOutput;

/// What draws the content of a page's live blocks (a project page's cards): returns false
/// for a kind it doesn't draw.
pub(super) type LiveDraw<'a> = &'a mut dyn FnMut(&mut egui::Ui, LiveKind) -> bool;

/// Draw the blocks of a page. Returns a block to focus next frame and whether the asked focus was used.
/// `live` draws the live blocks' content; without it, they show their name only.
/// `live_menu`: the live blocks the "/" menu may add (a project page's, empty elsewhere).
/// `aside`: the live blocks drawn beside the text, in the page's side panel: left out here.
#[allow(clippy::too_many_arguments)]
pub(super) fn blocks_view(
    ui: &mut egui::Ui,
    page: &mut Page,
    titles: &HashMap<String, String>,
    trashed_pages: &HashSet<String>,
    focus: Option<&(String, Option<usize>)>,
    new_col: &mut (String, ColumnKind),
    actions: &mut Vec<Action>,
    live: Option<LiveDraw>,
    live_menu: &[LiveKind],
    aside: &[LiveKind],
) -> (Option<(String, Option<usize>)>, bool) {
    let dark = ui.visuals().dark_mode;
    let faces = Faces::of(ui.ctx());
    let own_styles = faces.apply(ui);
    let drag_key = egui::Id::unique(("block-drag", &page.id));
    let mut ed = Editor {
        page_id: page.id.clone(),
        count: page.blocks.len(),
        titles,
        focus,
        new_col,
        actions,
        live,
        live_menu: slash::live_offer(page, live_menu),
        live_drawn: vec![],
        dark,
        t: tone(dark),
        faces,
        pointer: ui.input(|i| i.pointer.hover_pos()),
        remote_carets: remote_carets(ui, &page.id),
        jump_to: caret_to_show(ui, &page.id),
        drag_key,
        dragging: ui.data(|d| d.get_temp::<String>(drag_key)),
        drag_stopped: false,
        new_focus: None,
        focus_used: false,
        remove: None,
        insert: None,
        select_all: false,
    };
    let mut rows: Vec<egui::Rect> = Vec::with_capacity(ed.count);
    let mut number = 0;
    ui.spacing_mut().item_spacing.y = 6.0;
    for i in 0..ed.count {
        let b = &page.blocks[i];
        number = if b.kind == BlockKind::Numbered {
            number + 1
        } else {
            0
        };
        if b.kind == BlockKind::PageLink && trashed_pages.contains(&b.extra) {
            continue;
        }
        if b.live().is_some_and(|k| aside.contains(&k)) {
            // `rows` goes by the blocks' places: an empty row, where the block would be.
            rows.push(egui::Rect::from_min_size(
                ui.cursor().min,
                egui::vec2(ui.available_width(), 0.0),
            ));
            continue;
        }
        let at = Place::of(&page.blocks, i, number);
        rows.push(ed.row(ui, &mut page.blocks[i], &at));
    }
    faces::restore(ui, own_styles);

    let delete = block_selection(
        ui,
        page,
        &rows,
        titles,
        ed.dragging.is_some(),
        ed.select_all,
    );
    if let Some((from, target)) = ed.drop_place(ui, page, &rows) {
        move_group(&mut page.blocks, from, target);
    } else {
        if let Some(r) = ed.remove
            && r < page.blocks.len()
        {
            page.blocks.remove(r);
        }
        if let Some((at, b)) = ed.insert {
            let at = at.min(page.blocks.len());
            page.blocks.insert(at, b);
        }
    }
    if let Some(ids) = delete {
        page.blocks.retain(|b| !ids.contains(&b.id));
    }
    if page.blocks.is_empty() && page.database.is_none() {
        page.blocks.push(Block::new(BlockKind::Paragraph, ""));
    }
    (ed.new_focus, ed.focus_used)
}

/// The page being drawn, and what its blocks ask for meanwhile (done once all are drawn).
struct Editor<'a, 'l> {
    page_id: String,
    /// How many blocks the page has.
    count: usize,
    titles: &'a HashMap<String, String>,
    /// The block to focus now, and where in its text.
    focus: Option<&'a (String, Option<usize>)>,
    new_col: &'a mut (String, ColumnKind),
    actions: &'a mut Vec<Action>,
    live: Option<LiveDraw<'l>>,
    /// The live blocks the "/" menu offers.
    live_menu: Vec<LiveKind>,
    /// Each kind of live block is drawn once per page: a second one would draw the same
    /// card twice (the same widgets, the same ids).
    live_drawn: Vec<LiveKind>,
    dark: bool,
    t: Tone,
    faces: Faces,
    pointer: Option<egui::Pos2>,
    /// A team space: where the others' carets are on this page (block, character, name).
    remote_carets: Vec<(String, usize, String)>,
    /// Whose caret to bring into view, after a click on their face.
    jump_to: Option<String>,
    drag_key: egui::Id,
    /// The block being moved by its handle.
    dragging: Option<String>,
    drag_stopped: bool,
    /// The block to focus next frame.
    new_focus: Option<(String, Option<usize>)>,
    focus_used: bool,
    remove: Option<usize>,
    insert: Option<(usize, Block)>,
    /// ⌘A in a block whose text was already all selected.
    select_all: bool,
}

/// Where a block is among those of its page.
struct Place {
    i: usize,
    /// Its number in a numbered list.
    number: usize,
    /// The deepest it can be nested: one level under the block above.
    indent_limit: u8,
    prev: Option<String>,
    next: Option<String>,
}

impl Place {
    fn of(blocks: &[Block], i: usize, number: usize) -> Place {
        let above = i.checked_sub(1).map(|k| &blocks[k]);
        Place {
            i,
            number,
            indent_limit: above.map_or(0, |b| b.indent.saturating_add(1).min(8)),
            prev: above.map(|b| b.id.clone()),
            next: blocks.get(i + 1).map(|b| b.id.clone()),
        }
    }
}

/// The "/" menu open on a block.
struct SlashMenu {
    /// The chosen entry.
    sel: usize,
    /// The arrows moved the choice: bring it into view.
    scroll: bool,
    /// The text it opens under.
    anchor: egui::Rect,
}

/// What the rest of a row needs to know of its content.
#[derive(Default)]
struct Drawn {
    /// Where a quote's bar goes.
    quote_x: Option<f32>,
    slash: Option<SlashMenu>,
}

/// A text block's line as the keys find it: before this frame's typing, and the caret after.
struct Typing {
    was_empty: bool,
    was_code: bool,
    changed: bool,
    cursor: Option<usize>,
}

impl Editor<'_, '_> {
    /// One block: its "+" and handle, its content, then what opens under it. Returns its rect.
    fn row(&mut self, ui: &mut egui::Ui, b: &mut Block, at: &Place) -> egui::Rect {
        let row_key = edit_id(b).with("row");
        let last_rect: Option<egui::Rect> = ui.data(|d| d.get_temp(row_key));
        let hovered = matches!((last_rect, self.pointer), (Some(r), Some(p)) if r.expand2(egui::vec2(0.0, 1.0)).contains(p));
        let is_dragged = self.dragging.as_deref() == Some(b.id.as_str());
        let above = space_above(b.kind, at.i);
        if above > 0.0 {
            ui.add_space(above);
        }
        let line = self.faces.line(b.kind);
        let middle_key = middle_key(&b.id);
        let middle: f32 = ui.data(|d| d.get_temp(middle_key)).unwrap_or(line / 2.0);
        ui.data_mut(|d| d.remove::<f32>(first_line_key()));
        let row = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.add_space(b.indent as f32 * 26.0);
            let shown = (hovered && self.dragging.is_none()) || is_dragged;
            let (plus, handle) = block_gutter(ui, shown, &self.t, line, middle);
            self.gutter_used(ui, b, at.i, &plus, &handle);
            self.content(ui, b, at, line)
        });
        let rect = row.response.rect;
        if let Some(x) = row.inner.quote_x {
            ui.painter().vline(
                x,
                rect.y_range().shrink(2.0),
                egui::Stroke::new(3.0, self.t.text),
            );
        }
        if is_dragged {
            // The block being moved is dimmed in place.
            ui.painter()
                .rect_filled(rect, 3.0, ui.visuals().panel_fill.gamma_multiply(0.6));
        }
        ui.data_mut(|d| {
            d.insert_temp(row_key, rect);
            let middle = match d.remove_temp::<f32>(first_line_key()) {
                Some(y) => y - rect.top(),
                None => line / 2.0,
            };
            d.insert_temp(middle_key, middle);
        });
        if b.kind == BlockKind::Toggle && b.checked {
            toggle_content(ui, &mut b.extra, self.faces, &self.t);
        }
        if let Some(menu) = &row.inner.slash {
            self.slash_popup(ui, b, at.i, menu);
        }
        rect
    }

    /// What a click on the "+" or the handle does, and the start and end of a move.
    fn gutter_used(
        &mut self,
        ui: &mut egui::Ui,
        b: &mut Block,
        i: usize,
        plus: &egui::Response,
        handle: &egui::Response,
    ) {
        if plus.clicked() {
            self.insert_below(i, Block::new(BlockKind::Paragraph, "/"), 1);
        }
        if handle.drag_started() {
            self.dragging = Some(b.id.clone());
            ui.data_mut(|d| d.insert_temp(self.drag_key, b.id.clone()));
        }
        if handle.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if handle.drag_stopped() {
            self.drag_stopped = true;
        }
        if chrome::new_ui(ui.ctx()) {
            menu::show(handle, |m| match block_rows(m, b) {
                Some(BlockAsk::Comment) => comments_ui::start(ui.ctx(), &self.page_id, &b.id),
                Some(BlockAsk::Duplicate) => {
                    let mut c = b.clone();
                    c.id = new_id();
                    self.insert = Some((i + 1, c));
                }
                Some(BlockAsk::Remove) => self.remove = Some(i),
                None => {}
            });
        } else {
            egui::Popup::menu(handle).show(|ui| self.handle_menu(ui, b, i));
        }
    }

    /// Adds a block under block `i`, the caret at `caret` in it.
    fn insert_below(&mut self, i: usize, b: Block, caret: usize) {
        self.new_focus = Some((b.id.clone(), Some(caret)));
        self.insert = Some((i + 1, b));
    }

    /// The menu of a block's handle, in the old interface.
    fn handle_menu(&mut self, ui: &mut egui::Ui, b: &mut Block, i: usize) {
        ui.set_min_width(200.0);
        // A live block's content is Orchestra's: it doesn't turn into a text line.
        if b.kind != BlockKind::Live {
            menu_title(ui, crate::tr!("Transformer en", "Turn into"), &self.t);
            for k in BlockKind::ALL {
                if k == BlockKind::PageLink {
                    continue;
                }
                if ui.selectable_label(b.kind == k, k.label()).clicked() {
                    b.kind = k;
                    ui.close();
                }
            }
            ui.separator();
        }
        if ui.button(crate::tr!("Commenter", "Comment")).clicked() {
            comments_ui::start(ui.ctx(), &self.page_id, &b.id);
            ui.close();
        }
        if !matches!(
            b.kind,
            BlockKind::Table
                | BlockKind::Database
                | BlockKind::Divider
                | BlockKind::PageLink
                | BlockKind::Live
        ) {
            ui.separator();
            highlight_menu(ui, b, &self.t);
        }
        // A live block shows Orchestra's content: a copy would show it twice.
        if b.kind != BlockKind::Live && ui.button(crate::tr!("Dupliquer", "Duplicate")).clicked() {
            let mut c = b.clone();
            c.id = new_id();
            self.insert = Some((i + 1, c));
            ui.close();
        }
        if ui.button(crate::tr!("Supprimer", "Delete")).clicked() {
            self.remove = Some(i);
            ui.close();
        }
    }

    /// What a block shows right of its handle. `line`: the height of a line of its text.
    fn content(&mut self, ui: &mut egui::Ui, b: &mut Block, at: &Place, line: f32) -> Drawn {
        let mut quote_x = None;
        match b.kind {
            BlockKind::Divider => {
                divider(ui, &self.t);
                return Drawn::default();
            }
            BlockKind::Table => {
                table(ui, b, self.faces, &self.t);
                return Drawn::default();
            }
            BlockKind::Database => {
                let db = b.database.get_or_insert_with(Database::new_default);
                database_view(
                    ui,
                    &self.page_id,
                    Some(&b.id),
                    db,
                    self.new_col,
                    false,
                    self.actions,
                );
                return Drawn::default();
            }
            BlockKind::PageLink => {
                self.page_link(ui, b);
                return Drawn::default();
            }
            BlockKind::Live => {
                self.live(ui, b);
                return Drawn::default();
            }
            BlockKind::Todo => todo_box(ui, &mut b.checked, &self.t),
            BlockKind::Bullet => {
                let r = marker(ui, 24.0, line);
                ui.painter().circle_filled(r.center(), 2.8, self.t.text);
            }
            BlockKind::Numbered => {
                let r = marker(ui, 24.0, line);
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{}.", at.number),
                    self.faces.block(b.kind),
                    self.t.text,
                );
            }
            BlockKind::Toggle => toggle_arrow(ui, &mut b.checked, line, &self.t),
            BlockKind::Quote => quote_x = Some(marker(ui, 14.0, line).left() + 1.5),
            _ => {}
        }
        let slash = self.text(ui, b, at, line);
        Drawn { quote_x, slash }
    }

    fn page_link(&mut self, ui: &mut egui::Ui, b: &Block) {
        let label = self
            .titles
            .get(&b.extra)
            .cloned()
            .unwrap_or_else(|| crate::tr!("📄 Page supprimée", "📄 Deleted page").into());
        let resp = ui
            .add(
                egui::Label::new(
                    RichText::new(label)
                        .font(self.faces.block(b.kind))
                        .underline()
                        .color(self.t.text),
                )
                .sense(egui::Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        note_first_line(ui, resp.rect.center().y);
        if resp.hovered() {
            ui.painter()
                .rect_filled(resp.rect.expand(2.0), 3.0, self.t.hover);
        }
        if resp.clicked() && !b.extra.is_empty() {
            self.actions.push(Action::Open(b.extra.clone()));
        }
    }

    fn live(&mut self, ui: &mut egui::Ui, b: &Block) {
        let note = match b.live() {
            Some(k) if self.live_drawn.contains(&k) => Some(crate::tr!(
                "Déjà affiché plus haut dans la page.",
                "Already shown higher up the page."
            )),
            Some(k) => {
                self.live_drawn.push(k);
                if self.live.as_mut().is_some_and(|draw| draw(ui, k)) {
                    return;
                }
                None
            }
            None => None,
        };
        live_block(ui, b, note, &self.t);
    }

    /// The text of a block and what is typed in it. Returns the "/" menu when it is open.
    fn text(
        &mut self,
        ui: &mut egui::Ui,
        b: &mut Block,
        at: &Place,
        line: f32,
    ) -> Option<SlashMenu> {
        let edit_id = edit_id(b);
        let (was_empty, was_code) = (b.text.is_empty(), b.kind == BlockKind::Code);
        let focused = ui.memory(|m| m.has_focus(edit_id));
        let mut slash = None;
        if focused {
            self.select_all |= select_all_again(ui, &b.text, edit_id);
            if !was_code {
                nest_with_tab(ui, b, at.indent_limit);
                slash = slash_keys(ui, &b.text, edit_id, &self.live_menu);
            }
        }
        let query_bg = ui.painter().add(egui::Shape::Noop);
        let out = text_field(ui, b, edit_id, focused, self.dark, self.faces, &self.t);
        note_first_line(ui, out.galley_pos.y + line / 2.0);
        if let Some(menu) = &mut slash {
            menu.anchor = egui::Rect::from_min_size(out.galley_pos, out.galley.size());
            let fill = if self.dark {
                Color32::from_rgb(32, 32, 32)
            } else {
                Color32::from_rgb(241, 241, 239)
            };
            let r = menu.anchor.expand2(egui::vec2(5.0, 2.0));
            ui.painter()
                .set(query_bg, egui::Shape::rect_filled(r, 6.0, fill));
        }
        self.carets(ui, &b.id, &out);
        let resp = &out.response.response;
        // Screen readers announce the block's type ("Titre 1", "Liste de tâches"...).
        let kind_label = b.kind.label();
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, kind_label)
        });
        if let Some((fid, at)) = self.focus
            && *fid == b.id
        {
            resp.request_focus();
            let pos = at.unwrap_or_else(|| b.text.chars().count());
            set_cursor(ui.ctx(), edit_id, pos);
            self.focus_used = true;
        }
        if resp.has_focus() {
            let typing = Typing {
                was_empty,
                was_code,
                changed: resp.changed(),
                cursor: out.cursor_range.map(|r| r.primary.index.0),
            };
            self.keys(ui, b, at, slash.as_ref(), &typing);
        }
        slash
    }

    /// A team space: tells the others where this person writes, and shows where they write.
    fn carets(&self, ui: &mut egui::Ui, block: &str, out: &TextEditOutput) {
        if out.response.response.has_focus()
            && let Some(r) = &out.cursor_range
        {
            // A plain number (egui's `CharIndex` wouldn't be found again under `usize`).
            let mine: (String, String, usize) =
                (self.page_id.clone(), block.to_string(), r.primary.index.0);
            ui.data_mut(|d| d.insert_temp(live_ui::my_caret_key(), mine));
        }
        // The others: a bar of their colour with a bubble of their initial.
        let theirs: Vec<(egui::Rect, &str)> = self
            .remote_carets
            .iter()
            .filter(|c| c.0 == block)
            .map(|(_, at, name)| {
                let r = out
                    .galley
                    .pos_from_cursor(egui::text::CCursor::new(*at))
                    .translate(out.galley_pos.to_vec2());
                (r, name.as_str())
            })
            .collect();
        if let Some((r, _)) = theirs.iter().find(|c| Some(c.1) == self.jump_to.as_deref()) {
            live_ui::scroll_to_caret(ui, *r);
        }
        live_ui::remote_carets(ui, &theirs, ui.visuals().panel_fill);
    }

    /// What the keys do beyond the text itself: Markdown shortcuts, the "/" menu's choice,
    /// a new line, an emptied line, going to the block above or below.
    fn keys(
        &mut self,
        ui: &egui::Ui,
        b: &mut Block,
        at: &Place,
        slash: Option<&SlashMenu>,
        typing: &Typing,
    ) {
        if b.kind == BlockKind::Paragraph
            && typing.changed
            && let Some((k, len)) = markdown_shortcut(&b.text)
        {
            b.kind = k;
            b.text = b.text[len..].to_string();
            if k == BlockKind::Divider {
                b.text.clear();
                self.insert_below(at.i, Block::new(BlockKind::Paragraph, ""), 0);
            }
        }
        let (enter, backspace, up, down) = ui.input(|inp| {
            (
                inp.key_pressed(Key::Enter) && !inp.modifiers.shift && !inp.modifiers.command,
                inp.key_pressed(Key::Backspace),
                inp.key_pressed(Key::ArrowUp),
                inp.key_pressed(Key::ArrowDown),
            )
        });
        let one_line = !b.text.contains('\n');
        let cursor = typing.cursor;
        let picked = slash.filter(|_| enter).and_then(|menu| {
            let picks = slash::matches_with(&b.text, &self.live_menu);
            let last = picks.len().checked_sub(1)?;
            Some(picks[menu.sel.min(last)].0)
        });
        if let Some(item) = picked {
            self.pick(b, item, at.i);
        } else if enter && !typing.was_code {
            self.new_line(b, at.i, cursor);
        } else if backspace && typing.was_empty {
            if b.kind != BlockKind::Paragraph {
                b.kind = BlockKind::Paragraph;
            } else if self.count > 1 {
                self.remove = Some(at.i);
                self.go_above(at);
            }
        } else if up && one_line && cursor.unwrap_or(0) == 0 {
            self.go_above(at);
        } else if down
            && one_line
            && cursor.is_none_or(|c| c >= b.text.chars().count())
            && let Some(next) = &at.next
        {
            self.new_focus = Some((next.clone(), Some(0)));
        }
    }

    /// The caret goes to the end of the block above, when there is one.
    fn go_above(&mut self, at: &Place) {
        if let Some(prev) = &at.prev {
            self.new_focus = Some((prev.clone(), None));
        }
    }

    /// Enter: the text after the caret goes to a new block (a list goes on); in a list, an
    /// empty line ends it instead.
    fn new_line(&mut self, b: &mut Block, i: usize, cursor: Option<usize>) {
        let list = matches!(
            b.kind,
            BlockKind::Todo | BlockKind::Bullet | BlockKind::Numbered
        );
        if list && b.text.is_empty() {
            b.kind = BlockKind::Paragraph;
            return;
        }
        let len = b.text.chars().count();
        let at = cursor.unwrap_or(len).min(len);
        let byte = b
            .text
            .char_indices()
            .nth(at)
            .map(|(x, _)| x)
            .unwrap_or(b.text.len());
        let tail = b.text[byte..].to_string();
        b.text.truncate(byte);
        let kind = if list { b.kind } else { BlockKind::Paragraph };
        self.insert_below(i, Block::new(kind, tail), 0);
    }

    /// An entry of the "/" menu is chosen.
    fn pick(&mut self, b: &mut Block, item: slash::Item, i: usize) {
        apply_item(
            b,
            item,
            i,
            &self.page_id,
            self.actions,
            &mut self.insert,
            &mut self.new_focus,
        );
    }

    /// The "/" menu, floating over the page.
    fn slash_popup(&mut self, ui: &mut egui::Ui, b: &mut Block, i: usize, menu: &SlashMenu) {
        let edit_id = edit_id(b);
        match slash::popup(
            ui.ctx(),
            edit_id.with("slash-popup"),
            menu.anchor,
            &b.text,
            &self.live_menu,
            menu.sel,
            menu.scroll,
        ) {
            Some(slash::SlashEvent::Pick(k)) => {
                self.pick(b, k, i);
                if self.new_focus.is_none() {
                    self.new_focus = Some((b.id.clone(), None));
                }
            }
            Some(slash::SlashEvent::Hover(j)) => {
                ui.data_mut(|d| d.insert_temp(edit_id.with("slash"), j));
            }
            Some(slash::SlashEvent::Close) => {
                ui.data_mut(|d| d.insert_temp(edit_id.with("slash").with("off"), b.text.clone()));
                self.new_focus = Some((b.id.clone(), None));
            }
            None => {}
        }
    }

    /// While a block is moved by its handle: a blue line where it would land and a faint copy
    /// under the pointer. On release, its place and the one it goes to (see `move_group`).
    fn drop_place(
        &self,
        ui: &mut egui::Ui,
        page: &Page,
        rows: &[egui::Rect],
    ) -> Option<(usize, usize)> {
        let drag_id = self.dragging.as_ref()?;
        let let_go = |ui: &egui::Ui| ui.data_mut(|d| d.remove::<String>(self.drag_key));
        let from = page.blocks.iter().position(|b| b.id == *drag_id);
        let cancel = ui.input(|i| i.key_pressed(Key::Escape));
        let (Some(from), Some(p), false, false) = (from, self.pointer, cancel, rows.is_empty())
        else {
            let_go(ui);
            return None;
        };
        let target = rows.iter().filter(|r| r.center().y < p.y).count();
        let useful = target < from || target > from + group_len(&page.blocks, from);
        if useful {
            drop_line(ui, rows, target);
        }
        self.ghost(ui, &page.blocks[from], p);
        scroll_near_edges(ui, p);
        ui.ctx().request_repaint();
        if !self.drag_stopped && !ui.input(|i| i.pointer.any_released()) {
            return None;
        }
        let_go(ui);
        useful.then_some((from, target))
    }

    /// A faint copy of the block being moved follows the pointer.
    fn ghost(&self, ui: &egui::Ui, b: &Block, p: egui::Pos2) {
        let first_line: String = b
            .text
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(60)
            .collect();
        let label = if first_line.trim().is_empty() {
            b.kind.label().to_string()
        } else {
            first_line
        };
        let layer = egui::LayerId::new(egui::Order::Tooltip, self.drag_key);
        let painter = ui.ctx().layer_painter(layer);
        let galley = painter.layout_no_wrap(
            label,
            self.faces.block(BlockKind::Paragraph),
            self.t.text.gamma_multiply(0.5),
        );
        let pos = p + egui::vec2(14.0, -10.0);
        painter.rect_filled(
            egui::Rect::from_min_size(
                pos - egui::vec2(6.0, 3.0),
                galley.size() + egui::vec2(12.0, 6.0),
            ),
            4.0,
            self.t.hover,
        );
        painter.galley(pos, galley, self.t.text);
    }
}

/// The text field of a block.
fn edit_id(b: &Block) -> egui::Id {
    egui::Id::unique(("block", &b.id))
}

/// A team space: where the others' carets are on this page (live_ui::live_tick).
fn remote_carets(ui: &egui::Ui, page_id: &str) -> Vec<(String, usize, String)> {
    ui.data(|d| d.get_temp::<(String, Vec<(String, usize, String)>)>(live_ui::remote_carets_key()))
        .filter(|(p, _)| p == page_id)
        .map(|(_, c)| c)
        .unwrap_or_default()
}

/// Whose caret to bring into view, after a click on their face. Asked once: a caret gone
/// meanwhile must not move the view later.
fn caret_to_show(ui: &egui::Ui, page_id: &str) -> Option<String> {
    ui.data_mut(|d| d.remove_temp::<(String, String)>(live_ui::jump_key()))
        .filter(|(p, _)| p == page_id)
        .map(|(_, name)| name)
}

/// Space above headings (Notion: about 2 em, 1.4 em and 1 em; estimated).
fn space_above(kind: BlockKind, i: usize) -> f32 {
    match kind {
        BlockKind::Heading1 if i > 0 => 22.0,
        BlockKind::Heading2 if i > 0 => 16.0,
        BlockKind::Heading3 if i > 0 => 10.0,
        _ => 0.0,
    }
}

/// A small grey title in the menu of a block's handle.
fn menu_title(ui: &mut egui::Ui, text: &str, t: &Tone) {
    ui.label(RichText::new(text).small().color(t.secondary));
}

/// What a row of a block's menu asks of the page; the others change the block itself.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BlockAsk {
    Comment,
    Duplicate,
    Remove,
}

/// Whether the text of a block of this kind can be highlighted.
fn has_text(kind: BlockKind) -> bool {
    !matches!(
        kind,
        BlockKind::Table
            | BlockKind::Database
            | BlockKind::Divider
            | BlockKind::PageLink
            | BlockKind::Live
    )
}

/// The rows of a block's menu in the new interface. A live block shows Orchestra's content: it
/// doesn't turn into a text line, and a copy would show it twice.
fn block_rows(m: &mut Menu, b: &mut Block) -> Option<BlockAsk> {
    let mut ask = None;
    let live = b.kind == BlockKind::Live;
    if !live {
        let row = Item::new(crate::tr!("Transformer en", "Turn into"));
        m.sub(row.icon(Icon::TextT).value(b.kind.label()), |m| {
            for k in BlockKind::ALL {
                if k != BlockKind::PageLink && m.choice(Item::new(k.label()), b.kind == k) {
                    b.kind = k;
                }
            }
        });
    }
    if m.item(Item::new(crate::tr!("Commenter", "Comment")).icon(Icon::Compose)) {
        ask = Some(BlockAsk::Comment);
    }
    if has_text(b.kind) {
        let none = crate::tr!("Aucune couleur", "No color");
        let row = Item::new(crate::tr!("Surligner", "Highlight")).icon(Icon::Callout);
        m.sub(row.value(b.highlight.map_or("", HighlightColor::label)), |m| {
            for color in HighlightColor::ALL {
                let row = Item::new(color.label()).dot(highlight_fill(color, true));
                if m.choice(row, b.highlight == Some(color)) {
                    b.highlight = Some(color);
                }
            }
            m.separator();
            if m.choice(Item::new(none), b.highlight.is_none()) {
                b.highlight = None;
            }
        });
    }
    if !live && m.item(Item::new(crate::tr!("Dupliquer", "Duplicate")).icon(Icon::Plus)) {
        ask = Some(BlockAsk::Duplicate);
    }
    m.separator();
    let remove = Item::new(crate::tr!("Supprimer", "Delete")).icon(Icon::Trash);
    if m.item(remove.danger()) {
        ask = Some(BlockAsk::Remove);
    }
    ask
}

/// The highlight colours in the menu of a block's handle.
fn highlight_menu(ui: &mut egui::Ui, b: &mut Block, t: &Tone) {
    menu_title(ui, crate::tr!("Surlignage", "Highlight"), t);
    for color in HighlightColor::ALL {
        if ui
            .selectable_label(b.highlight == Some(color), color.label())
            .clicked()
        {
            b.highlight = Some(color);
            ui.close();
        }
    }
    if b.highlight.is_some()
        && ui
            .button(crate::tr!("Aucune couleur", "No color"))
            .clicked()
    {
        b.highlight = None;
        ui.close();
    }
}

fn divider(ui: &mut egui::Ui, t: &Tone) {
    let width = ui.available_width();
    let r = marker(ui, width, 24.0);
    ui.painter()
        .hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, t.border));
}

/// The room a block's bullet, number or line takes.
fn marker(ui: &mut egui::Ui, width: f32, height: f32) -> egui::Rect {
    ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover())
        .0
}

fn table(ui: &mut egui::Ui, b: &mut Block, faces: Faces, t: &Tone) {
    if b.table.is_empty() {
        b.table = vec![vec![String::new(); 2]; 2];
    }
    let columns = b.table.iter().map(Vec::len).max().unwrap_or(1).max(1);
    for row in &mut b.table {
        row.resize(columns, String::new());
    }
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(6.0)
        .inner_margin(6)
        .show(ui, |ui| {
            let cell_width = ((ui.available_width() - 12.0) / columns as f32).max(72.0);
            egui::Grid::new(("page-table", &b.id))
                .spacing([4.0, 4.0])
                .show(ui, |ui| {
                    for (row_index, row) in b.table.iter_mut().enumerate() {
                        let font = if row_index == 0 {
                            faces.strong(14.0)
                        } else {
                            faces.text(14.0)
                        };
                        for cell in row {
                            let r = ui.add(
                                egui::TextEdit::singleline(cell)
                                    .font(font.clone())
                                    .desired_width(cell_width),
                            );
                            note_first_line(ui, r.rect.center().y);
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                if ui.small_button(crate::tr!("+ Ligne", "+ Row")).clicked() {
                    b.table.push(vec![String::new(); columns]);
                }
                if ui
                    .small_button(crate::tr!("+ Colonne", "+ Column"))
                    .clicked()
                {
                    for row in &mut b.table {
                        row.push(String::new());
                    }
                }
            });
        });
}

/// The triangle that opens a toggle list.
fn toggle_arrow(ui: &mut egui::Ui, open: &mut bool, line: f32, t: &Tone) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, line), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r.shrink(2.0), 4.0, t.hover);
    }
    let corners = if *open {
        [(-5.0, -3.0), (5.0, -3.0), (0.0, 4.0)]
    } else {
        [(-3.0, -5.0), (4.0, 0.0), (-3.0, 5.0)]
    };
    let pts = corners
        .iter()
        .map(|&(x, y)| r.center() + egui::vec2(x, y))
        .collect();
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, t.text, egui::Stroke::NONE));
    if resp.clicked() {
        *open = !*open;
    }
}

/// What an open toggle list holds.
fn toggle_content(ui: &mut egui::Ui, text: &mut String, faces: Faces, t: &Tone) {
    ui.horizontal(|ui| {
        ui.add_space(70.0);
        ui.add(
            egui::TextEdit::multiline(text)
                .hint_text(
                    RichText::new(crate::tr!(
                        "Liste dépliante vide. Cliquez pour écrire.",
                        "Empty toggle list. Click to write."
                    ))
                    .color(t.tertiary),
                )
                .frame(egui::Frame::NONE)
                .font(faces.block(BlockKind::Paragraph))
                .desired_rows(1)
                .desired_width(f32::INFINITY),
        );
    });
}

/// What an empty block being written shows.
fn hint(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Paragraph => crate::tr!(
            "Écrivez, ou tapez « / » pour les commandes…",
            "Write, or type « / » for commands…"
        ),
        BlockKind::Heading1 => crate::tr!("Titre 1", "Heading 1"),
        BlockKind::Heading2 => crate::tr!("Titre 2", "Heading 2"),
        BlockKind::Heading3 => crate::tr!("Titre 3", "Heading 3"),
        BlockKind::Todo => crate::tr!("À faire", "To-do"),
        BlockKind::Toggle => crate::tr!("Liste dépliante", "Toggle list"),
        BlockKind::Quote => crate::tr!("Citation", "Quote"),
        BlockKind::Code => "Code",
        BlockKind::Callout => crate::tr!("Encadré", "Callout"),
        _ => crate::tr!("Liste", "List"),
    }
}

/// ⌘A in a block whose text is already all selected (or empty): the whole page.
fn select_all_again(ui: &egui::Ui, text: &str, edit_id: egui::Id) -> bool {
    if !ui.input(|i| i.modifiers.command && i.key_pressed(Key::A)) {
        return false;
    }
    let len = text.chars().count();
    let all = egui::TextEdit::load_state(ui.ctx(), edit_id)
        .and_then(|s| s.cursor.char_range())
        .is_some_and(|r| {
            let (a, z) = (r.primary.index.0, r.secondary.index.0);
            a.min(z) == 0 && a.max(z) >= len
        });
    all || len == 0
}

/// Tab nests the block under the one above (at most one level deeper), Shift+Tab un-nests.
fn nest_with_tab(ui: &egui::Ui, b: &mut Block, limit: u8) {
    // Shift+Tab first: consume_key(NONE, Tab) takes it too.
    let (untab, tab) = ui.input_mut(|inp| {
        (
            inp.consume_key(egui::Modifiers::SHIFT, Key::Tab),
            inp.consume_key(egui::Modifiers::NONE, Key::Tab),
        )
    });
    if tab && b.indent < limit {
        b.indent += 1;
    }
    if untab && b.indent > 0 {
        b.indent -= 1;
    }
}

/// "/" menu: open while the block starts with "/" (and Escape wasn't pressed on this text).
/// Takes the arrows and Escape; its `anchor` is known once the text is drawn.
fn slash_keys(
    ui: &egui::Ui,
    text: &str,
    edit_id: egui::Id,
    live_menu: &[LiveKind],
) -> Option<SlashMenu> {
    let key = edit_id.with("slash");
    let dismissed: Option<String> = ui.data(|d| d.get_temp(key.with("off")));
    if !text.starts_with('/') || text.contains('\n') || dismissed.as_deref() == Some(text) {
        return None;
    }
    let n = slash::matches_with(text, live_menu).len().max(1);
    let last_q: Option<String> = ui.data(|d| d.get_temp(key.with("q")));
    let mut sel: usize = if last_q.as_deref() == Some(text) {
        ui.data(|d| d.get_temp(key).unwrap_or(0))
    } else {
        0
    };
    let (down, up, esc) = ui.input_mut(|inp| {
        (
            inp.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
            inp.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            inp.consume_key(egui::Modifiers::NONE, Key::Escape),
        )
    });
    if down {
        sel = (sel + 1) % n;
    }
    if up {
        sel = (sel + n - 1) % n;
    }
    let sel = sel.min(n - 1);
    ui.data_mut(|d| {
        if esc {
            d.insert_temp(key.with("off"), text.to_string());
        }
        d.insert_temp(key, sel);
        d.insert_temp(key.with("q"), text.to_string());
    });
    (!esc).then_some(SlashMenu {
        sel,
        scroll: down || up,
        anchor: egui::Rect::NOTHING,
    })
}

/// The text of a block, in its frame for a callout or code.
fn text_field(
    ui: &mut egui::Ui,
    b: &mut Block,
    edit_id: egui::Id,
    focused: bool,
    dark: bool,
    faces: Faces,
    t: &Tone,
) -> TextEditOutput {
    let kind = b.kind;
    let done = kind == BlockKind::Todo && b.checked;
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = block_job(buf.as_str(), kind, done, focused, faces, t);
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let highlight = b.highlight.map(|color| highlight_fill(color, dark));
    let mut te = egui::TextEdit::multiline(&mut b.text)
        .id(edit_id)
        .font(faces.block(kind))
        .text_color(if done { t.tertiary } else { t.text })
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .lock_focus(true)
        .layouter(&mut layouter)
        .frame(egui::Frame::NONE);
    if let Some(fill) = highlight {
        te = te.frame(egui::Frame::NONE.fill(fill));
    }
    if kind != BlockKind::Code {
        te = te.return_key(egui::KeyboardShortcut::new(
            egui::Modifiers::SHIFT,
            Key::Enter,
        ));
    }
    if focused {
        te = te.hint_text(RichText::new(hint(kind)).color(t.tertiary));
    }
    // Callout and code: Notion's soft grey (dark #252525, light #F1F1EF; estimated).
    let soft = highlight.unwrap_or(if dark {
        Color32::from_rgb(37, 37, 37)
    } else {
        Color32::from_rgb(241, 241, 239)
    });
    let frame = |left, right, y| {
        egui::Frame::new()
            .fill(soft)
            .corner_radius(4.0)
            .inner_margin(egui::Margin {
                left,
                right,
                top: y,
                bottom: y,
            })
    };
    match kind {
        BlockKind::Callout => {
            let row = |ui: &mut egui::Ui| {
                ui.label(RichText::new("💡").size(18.0));
                te.show(ui)
            };
            frame(12, 16, 14)
                .show(ui, |ui| ui.horizontal_top(row).inner)
                .inner
        }
        BlockKind::Code => frame(20, 16, 20).show(ui, |ui| te.show(ui)).inner,
        _ => te.show(ui),
    }
}

/// How many blocks move with block `from`: itself and those nested under it.
fn group_len(blocks: &[Block], from: usize) -> usize {
    let base = blocks[from].indent;
    1 + blocks[from + 1..]
        .iter()
        .take_while(|b| b.indent > base)
        .count()
}

/// Moves block `from` and those nested under it before the one now at `target`.
fn move_group(blocks: &mut Vec<Block>, from: usize, target: usize) {
    let base = blocks[from].indent;
    let group = group_len(blocks, from);
    let moved: Vec<Block> = blocks.drain(from..from + group).collect();
    let to = if target > from {
        target - group
    } else {
        target
    };
    let to = to.min(blocks.len());
    // Keep the nesting valid where it lands: at most one level under the block above.
    let limit = if to == 0 {
        0
    } else {
        blocks[to - 1].indent + 1
    };
    let shift = base.saturating_sub(limit);
    for (k, mut b) in moved.into_iter().enumerate() {
        b.indent = b.indent.saturating_sub(shift);
        blocks.insert(to + k, b);
    }
}

/// The blue line where the block being moved would land.
fn drop_line(ui: &egui::Ui, rows: &[egui::Rect], target: usize) {
    let y = if target == 0 {
        rows[0].top() - 1.0
    } else if target >= rows.len() {
        rows[rows.len() - 1].bottom() + 1.0
    } else {
        (rows[target - 1].bottom() + rows[target].top()) / 2.0
    };
    let left = rows[0].left() + 40.0;
    let right = rows.iter().map(|r| r.right()).fold(left, f32::max);
    // Palette blue 500: rgba(35, 131, 226, 0.57).
    let blue = Color32::from_rgba_unmultiplied(ACCENT[0], ACCENT[1], ACCENT[2], 145);
    ui.painter().line_segment(
        [egui::pos2(left, y), egui::pos2(right, y)],
        egui::Stroke::new(4.0, blue),
    );
}

/// Scrolls the page when the pointer nears its top or bottom edge.
fn scroll_near_edges(ui: &egui::Ui, p: egui::Pos2) {
    let clip = ui.clip_rect();
    if p.y < clip.top() + 40.0 {
        ui.scroll_with_delta(egui::vec2(0.0, 10.0));
    } else if p.y > clip.bottom() - 40.0 {
        ui.scroll_with_delta(egui::vec2(0.0, -10.0));
    }
}

#[cfg(test)]
mod tests {
    use super::menu::testing::{click, opened};
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn rows(m: &mut Menu, (b, asked): &mut (Block, Option<BlockAsk>)) {
        if let Some(ask) = block_rows(m, b) {
            *asked = Some(ask);
        }
    }

    #[test]
    fn a_block_changes_from_its_menu() {
        let b = Block::new(BlockKind::Paragraph, "Bonjour");
        let mut h = opened((b, None), rows);
        click(&mut h, &format!("Transformer en : {}", BlockKind::Paragraph.label()));
        click(&mut h, BlockKind::Quote.label());
        assert_eq!(h.state().1.0.kind, BlockKind::Quote);
        for (row, ask) in [
            ("Commenter", BlockAsk::Comment),
            ("Dupliquer", BlockAsk::Duplicate),
            ("Supprimer", BlockAsk::Remove),
        ] {
            click(&mut h, "Plus");
            click(&mut h, row);
            assert_eq!(h.state().1.1, Some(ask));
        }
        click(&mut h, "Plus");
        click(&mut h, "Surligner");
        let color = HighlightColor::ALL[0];
        click(&mut h, color.label());
        assert_eq!(h.state().1.0.highlight, Some(color));
    }

    /// Its content is Orchestra's: it is only commented or taken off the page.
    #[test]
    fn a_live_block_is_not_turned_into_text_nor_copied() {
        let h = opened((Block::new(BlockKind::Live, ""), None), rows);
        assert!(h.query_by_label("Dupliquer").is_none());
        assert!(h.query_by_label("Surligner").is_none());
        h.get_by_label("Commenter");
        h.get_by_label("Supprimer");
    }
}
