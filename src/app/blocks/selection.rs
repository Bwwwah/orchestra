//! A selection over several blocks, made with the mouse: from the exact letter pressed to the
//! one under the pointer. Each block is its own text field, which only selects its own text:
//! as soon as the pointer leaves it, the selection is ours; back in a single block, the text
//! field takes it again on release.
//!
//! It also starts beside the text (the margins, between two lines) and under the page. ⌘C
//! copies it as Markdown, ⌘X too and removes it, ⌫ removes it, Échap or a press elsewhere lets
//! go; ⌘A in a block whose text is all selected takes the whole page. The menu of a selected
//! block highlights or deletes all of it. In a locked page, it is only copied.

use super::*;
use crate::highlight::Passage;
use std::sync::Arc;

/// A place in the page: a block and a character of its text (0 in a block without text).
#[derive(Clone, Debug, PartialEq)]
struct Caret {
    block: String,
    at: usize,
}

/// The selection as kept from one frame to the next: where it started, where the pointer is.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    from: Caret,
    to: Caret,
}

/// What is selected, by the blocks' places: from character `start` of block `first` to
/// character `end` of block `last`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    first: usize,
    start: usize,
    last: usize,
    end: usize,
}

/// A block as drawn this frame. `shown`: a block left out keeps its place, without height.
pub(super) struct Row {
    pub rect: egui::Rect,
    pub shown: bool,
    /// Its text and where it is.
    pub text: Option<(egui::Pos2, Arc<egui::Galley>)>,
}

/// What the menu of a selected block says of the whole selection's colours.
#[derive(Clone, Copy)]
pub(super) struct Colours {
    /// The colour all its letters have.
    pub same: Option<HighlightColor>,
    /// Whether some have one.
    pub any: bool,
}

/// What is asked of the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Ask {
    Colour(Option<HighlightColor>),
    Remove,
}

fn len(b: &Block) -> usize {
    if has_text(b.kind) { b.text.chars().count() } else { 0 }
}

impl Span {
    /// The kept selection in the page as it is now: a block gone or a text made shorter
    /// meanwhile (an AI, another member) must not break it.
    fn of(kept: &Kept, blocks: &[Block]) -> Option<Span> {
        let place = |c: &Caret| {
            let i = blocks.iter().position(|b| b.id == c.block)?;
            Some((i, c.at.min(len(&blocks[i]))))
        };
        let (a, z) = (place(&kept.from)?, place(&kept.to)?);
        let ((first, start), (last, end)) = (a.min(z), a.max(z));
        (a != z).then_some(Span { first, start, last, end })
    }

    pub(super) fn contains(&self, i: usize) -> bool {
        (self.first..=self.last).contains(&i)
    }

    /// Whether the selection goes on in the blocks after block `i`.
    pub(super) fn goes_on(&self, i: usize) -> bool {
        (self.first..self.last).contains(&i)
    }

    /// The characters selected in block `i`, whose text has `len` of them.
    pub(super) fn chars(&self, i: usize, len: usize) -> Option<Range<usize>> {
        let start = if i == self.first { self.start } else { 0 };
        let end = if i == self.last { self.end } else { len };
        self.contains(i).then(|| start.min(len)..end.min(len))
    }

    /// Whether all of block `i` is selected.
    fn takes(&self, i: usize, b: &Block) -> bool {
        let len = len(b);
        self.chars(i, len) == Some(0..len)
    }

    /// The colours of what is selected.
    pub(super) fn colours(&self, blocks: &[Block]) -> Colours {
        let mut parts = (self.first..=self.last)
            .filter(|i| has_text(blocks[*i].kind))
            .filter_map(|i| Some((&blocks[i], self.chars(i, len(&blocks[i]))?)))
            .filter(|(_, r)| !r.is_empty());
        let any = parts.clone().any(|(b, r)| b.is_coloured(Some(&r)));
        let same = parts.next().and_then(|(b, r)| b.colour_of(Some(&r)));
        let same = same.filter(|c| parts.all(|(b, r)| b.colour_of(Some(&r)) == Some(*c)));
        Colours { same, any }
    }

    /// Colours what is selected, or takes its colours off.
    fn colour(&self, blocks: &mut [Block], color: Option<HighlightColor>) {
        for (i, b) in blocks.iter_mut().enumerate() {
            let chars = self.chars(i, len(b)).filter(|r| !r.is_empty());
            if let Some(r) = chars.filter(|_| has_text(b.kind)) {
                b.colour(Some(r), color);
            }
        }
    }

    /// What is selected, as Markdown. `shown`: the blocks on screen, the only ones copied.
    fn markdown(
        &self,
        blocks: &[Block],
        shown: &dyn Fn(usize) -> bool,
        titles: &HashMap<String, String>,
    ) -> String {
        let mut taken: Vec<Block> = (self.first..=self.last)
            .filter(|i| shown(*i))
            // A line only touched by its end gives nothing.
            .filter(|i| {
                let b = &blocks[*i];
                self.takes(*i, b) || self.chars(*i, len(b)).is_some_and(|r| !r.is_empty())
            })
            .map(|i| {
                // Pasted as text: without the tags a page's export writes for its colours.
                let mut b = blocks[i].without_colour();
                let Some(r) = self.chars(i, len(&b)).filter(|_| !self.takes(i, &b)) else {
                    return b;
                };
                b.text = b.text.chars().skip(r.start).take(r.len()).collect();
                if i == self.last {
                    b.extra.clear();
                }
                // The end of a line is no longer a heading, nor an item of a list.
                if r.start > 0 && b.extra.is_empty() && b.kind != BlockKind::Code {
                    b.kind = BlockKind::Paragraph;
                    b.indent = 0;
                }
                b
            })
            .collect();
        if let [b] = taken.as_slice()
            && has_text(b.kind)
            && !self.takes(self.first, &blocks[self.first])
        {
            return b.text.clone();
        }
        // Copied from deep in a list, it starts at the margin all the same.
        let cut = |b: &&Block| self.start > 0 && b.id == blocks[self.first].id;
        let depth = taken.iter().find(|b| !cut(b)).map_or(0, |b| b.indent);
        for b in &mut taken {
            b.indent = b.indent.saturating_sub(depth);
        }
        let md = crate::store::blocks_to_markdown(&taken, &|id| titles.get(id).cloned());
        md.trim_end().to_string()
    }

    /// Removes what is selected: the blocks taken whole, and the selected letters of the first
    /// and the last one, whose remains are joined. Returns where the caret goes. `shown`: a
    /// block that isn't on screen stays.
    fn remove(
        &self,
        blocks: &mut Vec<Block>,
        shown: &dyn Fn(usize) -> bool,
    ) -> Option<(String, Option<usize>)> {
        let whole: HashSet<String> = (self.first..=self.last)
            .filter(|i| shown(*i) && self.takes(*i, &blocks[*i]))
            .map(|i| blocks[i].id.clone())
            .collect();
        let kept = |i: usize| has_text(blocks[i].kind) && !whole.contains(&blocks[i].id);
        let (head, tail) = (kept(self.first), kept(self.last));
        let mut caret = None;
        if self.first == self.last {
            if head {
                let b = &mut blocks[self.first];
                let mut rest = b.split_off(self.start, b.kind);
                b.append(rest.split_off(self.end - self.start, b.kind));
                caret = Some((b.id.clone(), Some(self.start)));
            }
        } else {
            if tail {
                let b = &mut blocks[self.last];
                let after = b.split_off(self.end, b.kind);
                (b.text, b.passages) = (after.text, after.passages);
                caret = Some((b.id.clone(), Some(0)));
            }
            if head {
                let b = &mut blocks[self.first];
                b.split_off(self.start, b.kind);
                caret = Some((b.id.clone(), Some(self.start)));
            }
            // What a toggle list holds would be lost with its line.
            if head && tail && blocks[self.last].extra.is_empty() {
                let last = blocks.remove(self.last);
                blocks[self.first].append(last);
            }
        }
        let caret = caret.or_else(|| {
            // The line that takes the place of those removed, else the one above.
            let free = |i: &usize| has_text(blocks[*i].kind) && shown(*i);
            let below = (self.last + 1..blocks.len()).next().filter(free);
            let above = (0..self.first).next_back().filter(free);
            below
                .map(|i| (blocks[i].id.clone(), Some(0)))
                .or(above.map(|i| (blocks[i].id.clone(), None)))
        });
        blocks.retain(|b| !whole.contains(&b.id));
        caret
    }
}

impl Block {
    /// Puts the text of `other` after its own, each letter keeping its colour.
    fn append(&mut self, other: Block) {
        let len = self.text.chars().count();
        let (mut passages, theirs) = if self.highlight == other.highlight {
            (std::mem::take(&mut self.passages), other.passages)
        } else {
            let both = (self.colours(), other.colours());
            // An empty line has no colour to keep: the text takes the other's.
            self.highlight = other.highlight.filter(|_| self.text.is_empty());
            both
        };
        passages.extend(theirs.into_iter().map(|p| Passage {
            start: p.start + len,
            end: p.end + len,
            ..p
        }));
        self.text.push_str(&other.text);
        self.passages = highlight::tidy(passages, self.text.chars().count());
    }
}

fn key(page: &str) -> egui::Id {
    egui::Id::unique(("block-sel", page))
}

/// What is selected in the page, as of the last frame.
pub(super) fn current(ui: &egui::Ui, page: &Page) -> Option<Span> {
    let kept: Kept = ui.data(|d| d.get_temp(key(&page.id)))?;
    Span::of(&kept, &page.blocks)
}

/// What is behind the blocks, from the first one down to the bottom of the view and on its
/// whole width: dragging it selects. Drawn before them, so what they hold comes first; on its
/// own, so a locked page still has it. On a touch screen, dragging scrolls instead.
pub(super) fn behind(ui: &egui::Ui, page: &Page) -> egui::Response {
    // A page that scrolls down is only clipped in height: its width is the scrolled view's, or
    // this would also cover what is beside, and take its clicks.
    let view = ui.stack().iter().find(|s| s.kind() == Some(egui::UiKind::ScrollArea));
    let width = view.map_or(ui.max_rect(), |v| v.max_rect).x_range();
    let mut area = ui.clip_rect().intersect(egui::Rect::everything_right_of(width.min));
    area.max.x = area.max.x.min(width.max).max(area.min.x);
    area.min.y = area.min.y.max(ui.cursor().top()).min(area.max.y);
    let id = key(&page.id).with("behind");
    let mut under = egui::Ui::new(
        ui.ctx().clone(),
        id,
        egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(area),
    );
    under.set_clip_rect(area);
    let touch = ui.input(|i| i.has_touch_screen());
    let sense = if touch { egui::Sense::hover() } else { egui::Sense::drag() };
    under.interact(area, id.with("drag"), sense)
}

/// The place in the page nearest to `p`.
fn caret_at(blocks: &[Block], rows: &[Row], p: egui::Pos2) -> Option<Caret> {
    let shown = || rows.iter().enumerate().filter(|(_, r)| r.shown);
    let (i, row) = shown()
        .take_while(|(_, r)| r.rect.top() <= p.y)
        .last()
        .or_else(|| shown().next())?;
    let at = row.text.as_ref().map_or(0, |(pos, galley)| galley.cursor_from_pos(p - *pos).index.0);
    Some(Caret { block: blocks.get(i)?.id.clone(), at })
}

/// What `follow` needs to know of this frame.
pub(super) struct Frame<'a> {
    /// The blocks as drawn, in the order of `page.blocks`.
    pub rows: &'a [Row],
    pub titles: &'a HashMap<String, String>,
    /// `behind`'s response.
    pub behind: &'a egui::Response,
    /// A block is being moved by its handle.
    pub moving: bool,
    /// The block whose handle is pressed: the menu of a selected block is about the selection.
    pub on_handle: Option<usize>,
    /// ⌘A in a block whose text was already all selected.
    pub select_all: bool,
    /// What the menu of a selected block asks.
    pub ask: Option<Ask>,
}

/// Follows the pointer and the keys, once the blocks are drawn. Returns where the caret goes
/// when the selection was removed.
pub(super) fn follow(
    ui: &mut egui::Ui,
    page: &mut Page,
    f: Frame,
) -> Option<(String, Option<usize>)> {
    let (key, start_key) = (key(&page.id), key(&page.id).with("start"));
    let before: Option<Kept> = ui.data(|d| d.get_temp(key));
    let mut kept = before.clone();
    let (pressed, down, dragging, pos) = ui.input(|i| {
        let p = &i.pointer;
        (p.primary_pressed(), p.primary_down(), p.is_decidedly_dragging(), p.interact_pos())
    });
    // A press in what floats over the page (a menu, the AI's bubble) is not for the page.
    let ours = |p| ui.ctx().layer_id_at(p).is_none_or(|l| l == ui.layer_id());
    if pressed && let Some(p) = pos.filter(|p| ours(*p)) {
        let span = kept.as_ref().and_then(|k| Span::of(k, &page.blocks));
        if !f.on_handle.is_some_and(|i| span.is_some_and(|s| s.contains(i))) {
            kept = None;
        }
        // Between two lines, the press goes to the text field of the nearest one.
        let near = |r: &Row| r.rect.expand2(egui::vec2(0.0, 6.0)).contains(p);
        let on_row = ui.clip_rect().contains(p) && f.rows.iter().any(near);
        let start = caret_at(&page.blocks, f.rows, p)
            .filter(|_| f.on_handle.is_none() && (on_row || f.behind.is_pointer_button_down_on()));
        ui.data_mut(|d| match start {
            Some(c) => {
                d.insert_temp(start_key, c);
            }
            None => d.remove::<Caret>(start_key),
        });
    }
    if f.moving {
        kept = None;
    }
    let start: Option<Caret> = ui.data(|d| d.get_temp(start_key));
    if let Some(from) = start.filter(|_| !f.moving) {
        let block = page.blocks.iter().find(|b| b.id == from.block);
        // What was pressed on, when it is dragged too: the text field of the block, a table's
        // cell… Within the block, it selects its own text.
        let own = ui.ctx().dragged_id().filter(|d| {
            let other = |b: &Block| b.id != from.block && edit_id(b) == *d;
            *d != f.behind.id && !page.blocks.iter().any(other)
        });
        // A base moves its own cards and columns; a finger on the page scrolls it.
        let busy = own.is_some_and(|own| {
            block.is_none_or(|b| {
                let touch = !f.behind.sense.senses_drag();
                // Nor do the lines between a table's columns and its scroll bar select.
                let in_table = b.kind == BlockKind::Table && !table::is_cell(b, own);
                b.kind == BlockKind::Database || in_table || (touch && own != edit_id(b))
            })
        });
        if down
            && dragging
            && !busy
            && let Some(p) = pos
            && let Some(to) = caret_at(&page.blocks, f.rows, p)
            && (own.is_none() || to.block != from.block)
            && (kept.is_some() || to != from)
        {
            if own.is_some() || kept.is_none() {
                // The text field lets go of the pointer and of the keyboard.
                ui.ctx().set_dragged_id(f.behind.id);
                let_go_of_keyboard(ui);
            }
            kept = Some(Kept { from, to });
            scroll_near_edges(ui, p);
            ui.ctx().request_repaint();
        } else if !down {
            ui.data_mut(|d| d.remove::<Caret>(start_key));
            if let Some(k) = kept.take_if(|k| k.from.block == k.to.block && ui.is_enabled()) {
                give_back(ui, page, &k);
            }
        }
    }
    if f.select_all && let (Some(first), Some(last)) = (page.blocks.first(), page.blocks.last()) {
        kept = Some(Kept {
            from: Caret { block: first.id.clone(), at: 0 },
            to: Caret { block: last.id.clone(), at: usize::MAX },
        });
        let_go_of_keyboard(ui);
    }
    let mut caret = None;
    if let Some(span) = kept.as_ref().and_then(|k| Span::of(k, &page.blocks)) {
        let shown = |i: usize| f.rows.get(i).is_some_and(|r| r.shown);
        let typing = ui.memory(|m| m.focused().is_some());
        let (copy, cut, erase, esc) = ui.input(|i| {
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
                i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete),
                i.key_pressed(Key::Escape),
            )
        });
        if (copy || cut) && !typing {
            ui.ctx().copy_text(span.markdown(&page.blocks, &shown, f.titles));
        }
        if let Some(Ask::Colour(color)) = f.ask {
            span.colour(&mut page.blocks, color);
            for b in &page.blocks[span.first..=span.last] {
                // What ⌘Z knew of the colours is out of date.
                ui.data_mut(|d| d.remove::<Seen>(seen_key(edit_id(b))));
            }
        }
        if (f.ask == Some(Ask::Remove) || (cut || erase) && !typing) && ui.is_enabled() {
            caret = span.remove(&mut page.blocks, &shown);
            kept = None;
        } else if esc && !typing {
            kept = None;
            ui.data_mut(|d| d.remove::<Caret>(start_key));
        }
    } else if !down {
        kept = None;
    }
    if kept != before {
        // The blocks show it from the next frame.
        ui.ctx().request_repaint();
        ui.data_mut(|d| match kept {
            Some(k) => {
                d.insert_temp(key, k);
            }
            None => d.remove::<Kept>(key),
        });
    }
    caret
}

fn let_go_of_keyboard(ui: &egui::Ui) {
    ui.memory_mut(|m| {
        if let Some(f) = m.focused() {
            m.surrender_focus(f)
        }
    });
}

/// A selection that ends in the block it started in becomes the text field's own: typing
/// replaces it, the arrows leave it.
fn give_back(ui: &egui::Ui, page: &Page, k: &Kept) {
    let Some(b) = page.blocks.iter().find(|b| b.id == k.from.block && has_text(b.kind)) else {
        return;
    };
    if k.from == k.to {
        return;
    }
    let id = edit_id(b);
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let place = |c: &Caret| egui::text::CCursor::new(c.at);
    let range = egui::text::CCursorRange::two(place(&k.from), place(&k.to));
    state.cursor.set_char_range(Some(range));
    state.store(ui.ctx(), id);
    ui.memory_mut(|m| m.request_focus(id));
}

/// Shows the selected characters of a text, behind its letters.
pub(super) fn paint(ui: &egui::Ui, galley: &mut Arc<egui::Galley>, chars: &Range<usize>) {
    let place = |at| egui::text::CCursor::new(at);
    let range = egui::text::CCursorRange::two(place(chars.start), place(chars.end));
    egui::text_selection::visuals::paint_text_selection(galley, ui.visuals(), &range, None);
}

/// After the last letter of a selected line, a little more shows that the selection goes on
/// below, and that an empty line is selected. `line`: the height of a line, that an empty text
/// doesn't have.
pub(super) fn paint_line_end(ui: &egui::Ui, out: &TextEditOutput, line: f32) {
    let end = out.galley.pos_from_cursor(out.galley.end()).translate(out.galley_pos.to_vec2());
    let size = egui::vec2(6.0, end.height().max(line));
    let end = egui::Rect::from_min_size(end.left_top(), size);
    ui.painter().rect_filled(end, 0.0, ui.visuals().selection.bg_fill);
}

/// A selected block without text: a divider, a table…
pub(super) fn paint_block(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().rect_filled(rect, 4.0, ui.visuals().selection.bg_fill);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn page(lines: &[(BlockKind, u8, &str)]) -> Page {
        let mut p = Page::new("Test", None);
        p.blocks = lines
            .iter()
            .map(|(kind, indent, text)| {
                let mut b = Block::new(*kind, *text);
                b.indent = *indent;
                b
            })
            .collect();
        p
    }

    fn list() -> Page {
        use BlockKind::{Bullet, Paragraph};
        page(&[
            (Paragraph, 0, "Alpha un"),
            (Bullet, 0, "Beta deux"),
            (Bullet, 1, "Gamma trois"),
            (Bullet, 2, "Delta quatre"),
            (Paragraph, 0, "Epsilon cinq"),
        ])
    }

    /// Left of the blocks in the page drawn below, as in a wide window.
    const MARGIN: f32 = 120.0;
    const LIST: f32 = 140.0;

    /// The page as in the window: a list on its left, margins on both sides, a blank under it,
    /// a view that scrolls. A click in the list adds an « icon » to the page.
    fn shown(page: Page, locked: bool) -> Harness<'static, Page> {
        let mut new_col = (String::new(), ColumnKind::Text);
        let mut focus = None;
        let mut h = Harness::builder().with_size([1040.0, 400.0]).build_ui_state(
            move |ui, page: &mut Page| {
                if !fonts_ready(ui) {
                    return;
                }
                egui::Panel::left("list").exact_size(LIST).show(ui, |ui| {
                    if ui.button("Une autre page").clicked() {
                        page.icon.push('x');
                    }
                });
                let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
                scroll.show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add_space(MARGIN);
                        ui.vertical(|ui| {
                            ui.set_width(600.0);
                            ui.scope(|ui| {
                                if locked {
                                    ui.disable();
                                }
                                let (asked, used) = blocks_view(
                                    ui,
                                    page,
                                    &HashMap::new(),
                                    &HashSet::from(["trashed".to_string()]),
                                    focus.as_ref(),
                                    &mut new_col,
                                    &mut vec![],
                                    &[],
                                    BLOCK_GUTTER,
                                );
                                if used {
                                    focus = None;
                                }
                                if asked.is_some() {
                                    focus = asked;
                                }
                            });
                            ui.allocate_response(egui::vec2(600.0, 160.0), egui::Sense::click());
                        });
                    });
                });
            },
            page,
        );
        h.ctx
            .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        h.run_steps(3);
        h
    }

    fn row(h: &Harness<Page>, i: usize) -> egui::Rect {
        let id = edit_id(&h.state().blocks[i]).with("row");
        h.ctx.data(|d| d.get_temp(id)).expect("row drawn")
    }

    /// Just before character `at` of block `i`, as drawn while it isn't being written.
    fn letter(h: &Harness<Page>, i: usize, at: usize) -> egui::Pos2 {
        let b = &h.state().blocks[i];
        let faces = Faces::OURS;
        let job = block_job(&b.text, b.kind, false, false, faces, &tone(true));
        let galley = h.ctx.fonts_mut(|f| f.layout_job(job));
        let x = galley.pos_from_cursor(egui::text::CCursor::new(at)).left();
        let marker = if b.kind == BlockKind::Bullet { 26.0 } else { 0.0 };
        let r = row(h, i);
        let left = r.left() + BLOCK_GUTTER + b.indent as f32 * 26.0 + marker;
        egui::pos2(left + x + 0.5, r.top() + 12.0)
    }

    fn press(h: &mut Harness<Page>, from: egui::Pos2) {
        h.hover_at(from);
        h.run_steps(2);
        h.drag_at(from);
        h.run_steps(1);
    }

    fn go(h: &mut Harness<Page>, from: egui::Pos2, to: egui::Pos2) {
        for k in 1..=10 {
            h.hover_at(from + (to - from) * (k as f32 / 10.0));
            h.run_steps(1);
        }
    }

    fn drag(h: &mut Harness<Page>, from: egui::Pos2, to: egui::Pos2) {
        press(h, from);
        go(h, from, to);
        h.drop_at(to);
        h.run_steps(24);
    }

    fn copied(h: &mut Harness<Page>, event: egui::Event) -> String {
        h.event(event);
        h.step();
        let commands = &h.output().platform_output.commands;
        let text = commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(s) => Some(s.clone()),
            _ => None,
        });
        h.run_steps(3);
        text.unwrap_or_default()
    }

    fn copy(h: &mut Harness<Page>) -> String {
        copied(h, egui::Event::Copy)
    }

    fn texts(h: &Harness<Page>) -> Vec<String> {
        h.state().blocks.iter().map(|b| b.text.clone()).collect()
    }

    fn key(h: &mut Harness<Page>, key: Key) {
        h.key_press(key);
        h.run_steps(4);
    }

    fn write(h: &mut Harness<Page>, text: &str) {
        h.event(egui::Event::Text(text.into()));
        h.run_steps(3);
    }

    #[test]
    fn from_the_text_to_the_exact_letter_down_and_up() {
        let mut h = shown(list(), false);
        let (a, z) = (letter(&h, 0, 6), letter(&h, 2, 5));
        drag(&mut h, a, z);
        assert_eq!(copy(&mut h), "un\n\n- Beta deux\n\n  - Gamma");
        drag(&mut h, z, a);
        assert_eq!(copy(&mut h), "un\n\n- Beta deux\n\n  - Gamma");
        // Between two nested items.
        let (a, z) = (letter(&h, 2, 6), letter(&h, 3, 5));
        drag(&mut h, a, z);
        assert_eq!(copy(&mut h), "trois\n\n- Delta");
    }

    #[test]
    fn from_the_margins_and_between_two_lines() {
        let mut h = shown(list(), false);
        let first = row(&h, 0);
        let end = letter(&h, 2, 5);
        // The left margin: from the start of the line.
        let left = egui::pos2(LIST + MARGIN - 60.0, first.center().y);
        drag(&mut h, left, end);
        assert_eq!(copy(&mut h), "Alpha un\n\n- Beta deux\n\n  - Gamma");
        // The right one: from its end.
        let right = egui::pos2(first.right() + 60.0, first.center().y);
        drag(&mut h, right, end);
        assert_eq!(copy(&mut h), "- Beta deux\n\n  - Gamma");
        // Between two lines, up to the margin of another.
        let between = egui::pos2(end.x + 200.0, first.bottom() + 3.0);
        assert!(!row(&h, 1).contains(between));
        let far = egui::pos2(LIST + MARGIN - 60.0, row(&h, 3).center().y);
        drag(&mut h, between, far);
        assert_eq!(copy(&mut h), "- Beta deux\n\n  - Gamma trois");
        // A click there selects nothing.
        drag(&mut h, left, left);
        assert_eq!(copy(&mut h), "");
    }

    #[test]
    fn from_the_blank_under_the_page() {
        let mut h = shown(list(), false);
        let blank = egui::pos2(letter(&h, 0, 0).x + 200.0, row(&h, 4).bottom() + 70.0);
        let to = letter(&h, 3, 6);
        drag(&mut h, blank, to);
        assert_eq!(copy(&mut h), "quatre\n\nEpsilon cinq");
        key(&mut h, Key::Delete);
        assert_eq!(texts(&h), ["Alpha un", "Beta deux", "Gamma trois", "Delta "]);
    }

    #[test]
    fn removing_joins_what_is_left_and_the_caret_stays_there() {
        let mut h = shown(list(), false);
        let (a, z) = (letter(&h, 0, 6), letter(&h, 2, 6));
        drag(&mut h, a, z);
        key(&mut h, Key::Backspace);
        assert_eq!(texts(&h), ["Alpha trois", "Delta quatre", "Epsilon cinq"]);
        write(&mut h, "X");
        assert_eq!(texts(&h)[0], "Alpha Xtrois");
        // Cut: copied, then removed.
        let (a, z) = (letter(&h, 1, 0), letter(&h, 2, 7));
        drag(&mut h, a, z);
        assert_eq!(copied(&mut h, egui::Event::Cut), "- Delta quatre\n\nEpsilon");
        assert_eq!(texts(&h), ["Alpha Xtrois", " cinq"]);
    }

    /// Back in the block it started in, the selection is the text field's: typing replaces it.
    #[test]
    fn coming_back_to_the_first_block_leaves_its_text_selected() {
        let mut h = shown(list(), false);
        let (a, far, z) = (letter(&h, 0, 0), letter(&h, 2, 3), letter(&h, 0, 5));
        press(&mut h, a);
        go(&mut h, a, far);
        go(&mut h, far, z);
        h.drop_at(z);
        h.run_steps(24);
        write(&mut h, "Omega");
        assert_eq!(texts(&h)[..2], ["Omega un", "Beta deux"]);
    }

    #[test]
    fn the_menu_of_a_selected_block_colours_then_removes_the_selection() {
        let mut h = shown(list(), false);
        let (a, z) = (letter(&h, 0, 6), letter(&h, 2, 5));
        drag(&mut h, a, z);
        let menu = |h: &mut Harness<Page>, path: &[&str]| {
            let r = row(h, 1);
            let handle = egui::pos2(r.left() + 33.0, r.center().y);
            press(h, handle);
            h.drop_at(handle);
            h.run_steps(24);
            for label in path {
                h.get_by_label(label).click();
                h.run_steps(24);
            }
        };
        let green = HighlightColor::Green;
        menu(&mut h, &["Surligner la sélection", green.label()]);
        let ranges = |h: &Harness<Page>| -> Vec<Vec<(usize, usize)>> {
            let of = |b: &Block| b.colours().iter().map(|p| (p.start, p.end)).collect();
            h.state().blocks.iter().map(of).collect()
        };
        let want = [vec![(6, 8)], vec![(0, 9)], vec![(0, 5)], vec![], vec![]];
        assert_eq!(ranges(&h), want);
        // Still selected: its colour is taken off, then it is removed.
        let row = format!("Surligner la sélection : {}", green.label());
        menu(&mut h, &[&row, "Aucune couleur"]);
        assert!(ranges(&h).iter().all(Vec::is_empty));
        menu(&mut h, &["Supprimer la sélection"]);
        assert_eq!(texts(&h), ["Alpha  trois", "Delta quatre", "Epsilon cinq"]);
    }

    /// The handle still moves its block, selected or not.
    #[test]
    fn the_handle_moves_its_block_and_lets_the_selection_go() {
        let mut h = shown(list(), false);
        let (a, z) = (letter(&h, 0, 6), letter(&h, 2, 5));
        drag(&mut h, a, z);
        let r = row(&h, 0);
        let handle = egui::pos2(r.left() + 33.0, r.center().y);
        let below = egui::pos2(handle.x + 40.0, row(&h, 4).bottom() + 4.0);
        drag(&mut h, handle, below);
        assert_eq!(texts(&h)[3..], ["Epsilon cinq", "Alpha un"]);
        assert_eq!(copy(&mut h), "");
    }

    #[test]
    fn the_page_scrolls_when_the_pointer_nears_its_edge() {
        let lines: Vec<String> = (0..40).map(|i| format!("Ligne {i}")).collect();
        let lines: Vec<_> =
            lines.iter().map(|l| (BlockKind::Paragraph, 0, l.as_str())).collect();
        let mut h = shown(page(&lines), false);
        let from = letter(&h, 1, 0);
        let edge = egui::pos2(from.x, 390.0);
        press(&mut h, from);
        go(&mut h, from, edge);
        // The pointer stays where it is: the page goes on under it.
        h.run_steps(200);
        h.drop_at(edge);
        h.run_steps(24);
        assert!(row(&h, 1).bottom() < 0.0, "scrolled");
        let md = copy(&mut h);
        assert!(md.starts_with("Ligne 1\n") && md.contains("Ligne 38"), "{md}");
        // And back up.
        let from = letter(&h, 39, 5);
        press(&mut h, from);
        let edge = egui::pos2(from.x, 10.0);
        go(&mut h, from, edge);
        h.run_steps(200);
        h.drop_at(edge);
        h.run_steps(24);
        let md = copy(&mut h);
        assert!(md.contains("Ligne 1\n") && md.ends_with("Ligne"), "{md}");
    }

    /// A locked page is copied, even within one line, and never changed.
    #[test]
    fn a_locked_page_is_only_copied() {
        let mut h = shown(list(), true);
        let (a, z) = (letter(&h, 0, 6), letter(&h, 1, 4));
        drag(&mut h, a, z);
        assert_eq!(copied(&mut h, egui::Event::Cut), "un\n\n- Beta");
        key(&mut h, Key::Backspace);
        assert_eq!(h.state().blocks.len(), 5);
        let (a, z) = (letter(&h, 1, 5), letter(&h, 1, 9));
        drag(&mut h, a, z);
        assert_eq!(copy(&mut h), "deux");
    }

    /// Blocks without text are taken whole; one that isn't on screen is neither copied nor
    /// removed, and doesn't shift the others.
    #[test]
    fn blocks_without_text_are_taken_and_hidden_ones_left() {
        use BlockKind::{Divider, PageLink, Paragraph};
        let mut p = page(&[
            (PageLink, 0, ""),
            (Paragraph, 0, "Alpha"),
            (Divider, 0, ""),
            (PageLink, 0, ""),
            (Paragraph, 0, "Beta"),
        ]);
        p.blocks[0].extra = "trashed".into();
        p.blocks[3].extra = "trashed".into();
        let mut h = shown(p, false);
        let (a, z) = (letter(&h, 1, 2), letter(&h, 4, 2));
        drag(&mut h, a, z);
        assert_eq!(copy(&mut h), "pha\n\n---\n\nBe");
        key(&mut h, Key::Backspace);
        assert_eq!(texts(&h), ["", "Alta", ""]);
        assert_eq!(h.state().blocks[2].extra, "trashed");
    }

    /// Accents and emojis count as what they are, and each letter keeps its colour.
    #[test]
    fn colours_stay_on_their_letters_when_lines_are_joined() {
        let mut p = page(&[
            (BlockKind::Paragraph, 0, "été 🎉 fin"),
            (BlockKind::Paragraph, 0, "début là"),
        ]);
        p.blocks[0].colour(Some(0..3), Some(HighlightColor::Pink));
        p.blocks[1].colour(None, Some(HighlightColor::Blue));
        let span = Span { first: 0, start: 5, last: 1, end: 6 };
        let caret = span.remove(&mut p.blocks, &|_| true);
        assert_eq!(p.blocks.len(), 1);
        assert_eq!(p.blocks[0].text, "été 🎉là");
        let colours: Vec<_> =
            p.blocks[0].colours().iter().map(|c| (c.start, c.end, c.color)).collect();
        assert_eq!(colours, [(0, 3, HighlightColor::Pink), (5, 7, HighlightColor::Blue)]);
        assert_eq!(caret, Some((p.blocks[0].id.clone(), Some(5))));
    }

    /// A click in the page, wherever it is, takes nothing from the next one beside it.
    #[test]
    fn a_click_in_the_page_leaves_the_next_one_to_what_is_beside() {
        let mut h = shown(list(), false);
        let first = row(&h, 0);
        let places = [
            letter(&h, 1, 3),
            egui::pos2(LIST + MARGIN - 60.0, first.center().y),
            egui::pos2(first.right() + 60.0, first.center().y),
            egui::pos2(first.center().x, first.bottom() + 3.0),
            egui::pos2(first.center().x, row(&h, 4).bottom() + 70.0),
        ];
        let click = |h: &mut Harness<Page>, pos: egui::Pos2| {
            h.event(egui::Event::PointerMoved(pos));
            h.run_steps(1);
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
                h.run_steps(1);
            }
            h.run_steps(24);
        };
        let button = h.get_by_label("Une autre page").rect().center();
        for (i, place) in places.into_iter().enumerate() {
            click(&mut h, place);
            click(&mut h, button);
            assert_eq!(h.state().icon.len(), i + 1, "after a click at {place:?}");
        }
        // Nor does a selection.
        let (a, z) = (letter(&h, 0, 6), letter(&h, 2, 5));
        drag(&mut h, a, z);
        click(&mut h, button);
        assert_eq!(h.state().icon.len(), 6);
        assert_eq!(copy(&mut h), "");
    }

    /// What a toggle list holds is never lost with a part of its line.
    #[test]
    fn a_toggle_list_partly_selected_keeps_its_content() {
        let mut p = page(&[
            (BlockKind::Paragraph, 0, "Alpha"),
            (BlockKind::Toggle, 0, "Plus de détails"),
        ]);
        p.blocks[1].extra = "caché".into();
        let span = Span { first: 0, start: 2, last: 1, end: 5 };
        span.remove(&mut p.blocks, &|_| true);
        let left: Vec<_> =
            p.blocks.iter().map(|b| (b.text.as_str(), b.extra.as_str())).collect();
        assert_eq!(left, [("Al", ""), ("de détails", "caché")]);
    }

    /// A text shortened by someone else meanwhile, or a block gone.
    #[test]
    fn a_selection_follows_a_page_that_changes() {
        let mut p = list();
        let caret = |i: usize, at| Caret { block: p.blocks[i].id.clone(), at };
        let kept = Kept { from: caret(3, 12), to: caret(0, 6) };
        p.blocks[3].text = "De".into();
        p.blocks.remove(1);
        let want = Span { first: 0, start: 6, last: 2, end: 2 };
        assert_eq!(Span::of(&kept, &p.blocks), Some(want));
        p.blocks.remove(2);
        assert_eq!(Span::of(&kept, &p.blocks), None);
    }
}
