//! A page's table: cells written in place, whose text wraps, between thin lines. The first row
//! is the header.
//!
//! Under the pointer show a strip at the right edge and one at the bottom, that add a column or
//! a row, and a handle on the row and the column pointed at, whose menu moves, inserts or
//! deletes them. A line between two columns is dragged to set a width, double-clicked to let it
//! go. Tab and Shift+Tab go from cell to cell, Enter to the one below; past the last cell, the
//! caret leaves the table. A table wider than the page scrolls sideways.

use super::super::table_look::{self as look, Grid};
use super::*;
use egui::{Rect, Sense, vec2};

/// The room of the strips that add a row or a column, their gap to the table included.
const STRIP: f32 = 18.0;
const STRIP_GAP: f32 = 4.0;
/// The widths a column can be dragged to.
const WIDTHS: std::ops::RangeInclusive<f32> = 48.0..=1200.0;
/// How far from a line between two columns it can be taken.
const GRIP: f32 = 4.0;

/// A cell: its row, then its column.
type Cell = (usize, usize);

/// What the strips and the menus ask of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Edit {
    /// An empty one, before the one now at this place.
    Insert(Axis, usize),
    /// From a place to another.
    Move(Axis, usize, usize),
    Remove(Axis, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Hash)]
enum Axis {
    Row,
    Column,
}

pub(super) fn cell_id(b: &Block, (row, column): Cell) -> egui::Id {
    edit_id(b).with(("cell", row, column))
}

/// Brings a cell into view, once the table is drawn.
pub(super) fn show(ctx: &egui::Context, b: &Block, cell: Cell) {
    ctx.data_mut(|d| d.insert_temp(edit_id(b).with("show-cell"), cell));
}

fn cells(b: &Block) -> impl Iterator<Item = Cell> + '_ {
    b.table.iter().enumerate().flat_map(|(r, row)| (0..row.len()).map(move |c| (r, c)))
}

/// Whether `id` is the text of a cell of this table.
pub(super) fn is_cell(b: &Block, id: egui::Id) -> bool {
    cells(b).any(|at| cell_id(b, at) == id)
}

/// Every row as long as the longest, two by two when there is nothing. Returns the columns.
fn square(b: &mut Block) -> usize {
    let columns = b.table.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        b.table = vec![vec![String::new(); 2]; 2];
        return 2;
    }
    for row in &mut b.table {
        row.resize(columns, String::new());
    }
    columns
}

/// Does what was asked, the widths of the columns with them. The last row and the last column
/// stay.
fn apply(b: &mut Block, edit: Edit) {
    let columns = square(b);
    let rows = b.table.len();
    let on_widths = matches!(
        edit,
        Edit::Insert(Axis::Column, _) | Edit::Move(Axis::Column, ..) | Edit::Remove(Axis::Column, _)
    );
    if on_widths {
        b.table_widths.resize(columns, 0.0);
    }
    match edit {
        Edit::Insert(Axis::Row, at) => b.table.insert(at.min(rows), vec![String::new(); columns]),
        Edit::Insert(Axis::Column, at) => {
            let at = at.min(columns);
            b.table.iter_mut().for_each(|row| row.insert(at, String::new()));
            b.table_widths.insert(at, 0.0);
        }
        Edit::Move(Axis::Row, from, to) if from < rows && to < rows => {
            let row = b.table.remove(from);
            b.table.insert(to, row);
        }
        Edit::Move(Axis::Column, from, to) if from < columns && to < columns => {
            for row in &mut b.table {
                let cell = row.remove(from);
                row.insert(to, cell);
            }
            let width = b.table_widths.remove(from);
            b.table_widths.insert(to, width);
        }
        Edit::Remove(Axis::Row, at) if rows > 1 && at < rows => {
            b.table.remove(at);
        }
        Edit::Remove(Axis::Column, at) if columns > 1 && at < columns => {
            b.table.iter_mut().for_each(|row| {
                row.remove(at);
            });
            b.table_widths.remove(at);
        }
        _ => {}
    }
    tidy_widths(b);
}

/// A table whose columns all share the room keeps no width.
fn tidy_widths(b: &mut Block) {
    if b.table_widths.iter().all(|w| *w <= 0.0) {
        b.table_widths.clear();
    }
}

/// The text of a cell as it is laid out: that of a paragraph, in bold for the header.
fn cell_job(text: &str, header: bool, editing: bool, faces: Faces, t: &Tone) -> egui::text::LayoutJob {
    let kind = BlockKind::Paragraph;
    let mut job = block_job(text, kind, false, editing, faces, t);
    if header {
        let plain = faces.block(kind);
        for s in job.sections.iter_mut().filter(|s| s.format.font_id == plain) {
            s.format.font_id = faces.bold_in(kind);
        }
    }
    job
}

/// The rows of the menu of a row or a column, the one at `at` of `count`.
fn axis_rows(m: &mut Menu, axis: Axis, at: usize, count: usize) -> Option<Edit> {
    let row = axis == Axis::Row;
    let (before, after, back, on, remove) = if row {
        (
            crate::tr!("Insérer une ligne au-dessus", "Insert a row above"),
            crate::tr!("Insérer une ligne en dessous", "Insert a row below"),
            crate::tr!("Monter la ligne", "Move the row up"),
            crate::tr!("Descendre la ligne", "Move the row down"),
            crate::tr!("Supprimer la ligne", "Delete the row"),
        )
    } else {
        (
            crate::tr!("Insérer une colonne à gauche", "Insert a column on the left"),
            crate::tr!("Insérer une colonne à droite", "Insert a column on the right"),
            crate::tr!("Déplacer à gauche", "Move left"),
            crate::tr!("Déplacer à droite", "Move right"),
            crate::tr!("Supprimer la colonne", "Delete the column"),
        )
    };
    let mut asked = None;
    if m.item(Item::new(before).icon(Icon::Plus)) {
        asked = Some(Edit::Insert(axis, at));
    }
    if m.item(Item::new(after).icon(Icon::Plus)) {
        asked = Some(Edit::Insert(axis, at + 1));
    }
    m.separator();
    if m.item(Item::new(back).enabled(at > 0)) {
        asked = Some(Edit::Move(axis, at, at.saturating_sub(1)));
    }
    if m.item(Item::new(on).enabled(at + 1 < count)) {
        asked = Some(Edit::Move(axis, at, at + 1));
    }
    m.separator();
    if m.item(Item::new(remove).icon(Icon::Trash).danger().enabled(count > 1)) {
        asked = Some(Edit::Remove(axis, at));
    }
    asked
}

impl Editor<'_> {
    /// The table of a block, right of its handle.
    pub(super) fn table(&mut self, ui: &mut egui::Ui, b: &mut Block, at: &Place) {
        let columns = square(b);
        let rows = b.table.len();
        if let Some(cell) = self.asked_cell(b).or_else(|| self.table_keys(ui, b, at)) {
            let end = b.table[cell.0][cell.1].chars().count();
            set_cursor(ui.ctx(), cell_id(b, cell), end);
            ui.memory_mut(|m| m.request_focus(cell_id(b, cell)));
            show(ui.ctx(), b, cell);
        }
        let room = (ui.available_width() - STRIP).max(1.0);
        let mut widths = look::columns(room, &b.table_widths, columns);
        if !ui.is_enabled() {
            // Read only: egui scrolls nothing there, so all of it must show.
            widths = look::squeezed(widths, room);
        }
        let heights: Vec<f32> = (0..rows).map(|r| self.row_height(ui, b, r, &widths)).collect();
        let edit = ui
            .vertical(|ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let area = egui::ScrollArea::horizontal()
                    .id_salt(("page-table", &b.id))
                    .max_width(room)
                    .show(ui, |ui| {
                        let size = Grid::size(&widths, &heights);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        let grid = Grid::new(rect.min, &widths, &heights);
                        grid.paint(ui.painter(), &self.t);
                        self.cells(ui, b, &grid, &heights);
                        self.column_edges(ui, b, &grid, &widths);
                        (self.axis_handles(ui, b, &grid), rect)
                    });
                let (asked, table) = area.inner;
                // What shows of it: egui gives the view the whole height of the page.
                let shown = table.intersect(Rect::everything_right_of(area.inner_rect.left()));
                let shown = shown.intersect(Rect::everything_left_of(area.inner_rect.right()));
                ui.allocate_space(vec2(shown.width() + STRIP, STRIP));
                asked.or_else(|| self.strips(ui, b, shown))
            })
            .inner;
        if let Some(edit) = edit {
            // What each field knew (its caret, its own undo) is another cell's now.
            for cell in cells(b) {
                let id = cell_id(b, cell);
                ui.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(id));
            }
            apply(b, edit);
            ui.ctx().request_repaint();
        }
    }

    /// The caret was sent to this block: in its first cell, or its last when it comes from below.
    fn asked_cell(&mut self, b: &Block) -> Option<Cell> {
        let (_, at) = self.focus.filter(|f| f.0 == b.id)?;
        self.focus_used = true;
        let blank = b.table.iter().flatten().all(String::is_empty);
        if at.is_some() || blank { Some((0, 0)) } else { cells(b).last() }
    }

    /// Tab, Shift+Tab and Enter in a cell: the cell to go to.
    fn table_keys(&mut self, ui: &egui::Ui, b: &Block, at: &Place) -> Option<Cell> {
        let all: Vec<Cell> = cells(b).collect();
        let here = ui.memory(|m| m.focused())?;
        let i = all.iter().position(|c| cell_id(b, *c) == here)?;
        // Shift+Tab first: consume_key(NONE, Tab) takes it too.
        let (back, on, enter) = ui.input_mut(|inp| {
            (
                inp.consume_key(egui::Modifiers::SHIFT, Key::Tab),
                inp.consume_key(egui::Modifiers::NONE, Key::Tab),
                inp.consume_key(egui::Modifiers::NONE, Key::Enter),
            )
        });
        let (row, column) = all[i];
        if back {
            if i == 0 {
                self.go_above(at);
            }
            return i.checked_sub(1).map(|i| all[i]);
        }
        let to = match (on, enter) {
            (true, _) => all.get(i + 1).copied(),
            (_, true) => Some((row + 1, column)).filter(|c| c.0 < b.table.len()),
            _ => return None,
        };
        if to.is_none() {
            match &at.next {
                Some(next) => self.new_focus = Some((next.clone(), Some(0))),
                // Nothing under the table: Enter makes a line to go on writing.
                None if enter => self.insert_below(at.i, Block::new(BlockKind::Paragraph, ""), 0),
                None => {}
            }
        }
        to
    }

    /// The height of a row: that of its longest cell.
    fn row_height(&self, ui: &egui::Ui, b: &Block, row: usize, widths: &[f32]) -> f32 {
        let tallest = b.table[row].iter().zip(widths).enumerate().map(|(column, (text, width))| {
            let editing = ui.memory(|m| m.has_focus(cell_id(b, (row, column))));
            let mut job = cell_job(text, row == 0, editing, self.faces, &self.t);
            job.wrap.max_width = width - 2.0 * look::PAD.x;
            ui.fonts_mut(|f| f.layout_job(job)).size().y
        });
        let line = self.faces.line(BlockKind::Paragraph);
        tallest.fold(line, f32::max).ceil() + 2.0 * look::PAD.y
    }

    fn cells(&self, ui: &mut egui::Ui, b: &mut Block, grid: &Grid, heights: &[f32]) {
        let show = edit_id(b).with("show-cell");
        let to_show = ui.data_mut(|d| d.remove_temp::<Cell>(show));
        let line = self.faces.line(BlockKind::Paragraph);
        let (faces, t) = (self.faces, &self.t);
        for (row, column) in cells(b).collect::<Vec<_>>() {
            let id = cell_id(b, (row, column));
            let (rect, inside) = (grid.cell(row, column), grid.text(row, column));
            // A click beside the text is for it too.
            let around = ui.interact(rect, id.with("around"), Sense::click());
            let editing = ui.memory(|m| m.has_focus(id));
            let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                let mut job = cell_job(text.as_str(), row == 0, editing, faces, t);
                job.wrap.max_width = wrap;
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let text = &mut b.table[row][column];
            let mut place = ui.new_child(egui::UiBuilder::new().max_rect(inside));
            let out = egui::TextEdit::multiline(text)
                .id(id)
                .font(faces.block(BlockKind::Paragraph))
                .text_color(t.text)
                .desired_rows(1)
                .desired_width(inside.width())
                .lock_focus(true)
                // Enter goes to the cell below (`table_keys`).
                .return_key(None)
                .layouter(&mut layouter)
                .frame(egui::Frame::NONE)
                .show(&mut place);
            note_first_line(ui, out.galley_pos.y + line / 2.0);
            let field = &out.response.response;
            let name =
                crate::trf!("Ligne {}, colonne {}", "Row {}, column {}", row + 1, column + 1);
            field.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, &name)
            });
            if field.changed() {
                if text.contains(['\n', '\r']) {
                    // Pasted: a cell is one line of Markdown. As many letters, for the caret.
                    *text = text.replace(['\n', '\r'], " ");
                }
                let tall = out.galley.size().y.max(line).ceil() + 2.0 * look::PAD.y;
                if tall != heights[row] {
                    ui.ctx().request_discard("a table's cell changed height");
                }
            }
            if around.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            }
            if around.clicked() {
                set_cursor(ui.ctx(), id, text.chars().count());
                field.request_focus();
            }
            if to_show == Some((row, column)) {
                ui.scroll_to_rect(rect, None);
            }
        }
    }

    /// The lines between the columns: dragged, they set the width of the column on their left.
    fn column_edges(&self, ui: &mut egui::Ui, b: &mut Block, grid: &Grid, widths: &[f32]) {
        for column in 0..widths.len() {
            let cell = grid.cell(0, column);
            let edge = Rect::from_x_y_ranges(cell.right()..=cell.right(), grid.all().y_range());
            let id = edit_id(b).with(("edge", column));
            let grip = ui.interact(edge.expand2(vec2(GRIP, 0.0)), id, Sense::click_and_drag());
            if !(grip.hovered() || grip.dragged()) {
                continue;
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            let x = edge.left().min(grid.all().right() - 1.0);
            let line = egui::Stroke::new(2.0, rgb(ACCENT));
            ui.painter().vline(x, edge.y_range(), line);
            if grip.double_clicked() {
                b.table_widths.resize(widths.len(), 0.0);
                b.table_widths[column] = 0.0;
                tidy_widths(b);
            } else if let Some(p) = grip.interact_pointer_pos().filter(|_| grip.dragged()) {
                b.table_widths.resize(widths.len(), 0.0);
                // Those before it keep their place, for the line to follow the pointer; those
                // after it that have no width of their own share what is left.
                b.table_widths[..column].copy_from_slice(&widths[..column]);
                let (min, max) = (*WIDTHS.start(), *WIDTHS.end());
                b.table_widths[column] = (p.x - cell.left()).round().clamp(min, max);
            }
        }
    }

    /// The handles of the row and the column under the pointer, and their menus.
    fn axis_handles(&self, ui: &mut egui::Ui, b: &Block, grid: &Grid) -> Option<Edit> {
        let (rows, columns) = (b.table.len(), b.table[0].len());
        let over = self.pointer.filter(|_| self.dragging.is_none());
        let over = over.filter(|_| ui.rect_contains_pointer(grid.all()));
        let mut asked = None;
        let each = (0..rows).map(|i| (Axis::Row, i));
        for (axis, i) in each.chain((0..columns).map(|i| (Axis::Column, i))) {
            let (cell, label, count) = match axis {
                Axis::Row => (grid.cell(i, 0), crate::trf!("Ligne {}", "Row {}", i + 1), rows),
                Axis::Column => {
                    (grid.cell(0, i), crate::trf!("Colonne {}", "Column {}", i + 1), columns)
                }
            };
            // In the room around the text: nothing written is hidden.
            let rect = match axis {
                Axis::Row => {
                    let left = cell.left().max(ui.clip_rect().left());
                    let middle = egui::pos2(left + look::PAD.x / 2.0, cell.center().y);
                    Rect::from_center_size(middle, vec2(look::PAD.x, 26.0))
                }
                Axis::Column => {
                    let middle = egui::pos2(cell.center().x, cell.top() + look::PAD.y / 2.0);
                    Rect::from_center_size(middle, vec2(30.0, look::PAD.y))
                }
            };
            let handle = ui.interact(rect, edit_id(b).with((axis, i)), Sense::click());
            handle.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label)
            });
            let menu = menu::show(&handle, |m| axis_rows(m, axis, i, count));
            let open = menu.is_some();
            asked = asked.or(menu.and_then(|m| m.inner));
            let pointed = over.is_some_and(|p| match axis {
                Axis::Row => cell.y_range().contains(p.y),
                Axis::Column => cell.x_range().contains(p.x),
            });
            if !ui.is_enabled() || !(pointed || open || handle.has_focus()) {
                continue;
            }
            let strong = open || handle.hovered() || handle.has_focus();
            let ink = if strong { self.t.text } else { self.t.tertiary };
            let along = if axis == Axis::Row { vec2(0.0, 5.0) } else { vec2(5.0, 0.0) };
            for step in [-1.0, 0.0, 1.0] {
                ui.painter().circle_filled(rect.center() + along * step, 1.25, ink);
            }
        }
        asked
    }

    /// The strips that add a column, right of the table, and a row, under it. They show under
    /// the pointer, or with the keyboard on them.
    fn strips(&self, ui: &mut egui::Ui, b: &Block, table: Rect) -> Option<Edit> {
        let reach = Rect::from_min_max(table.min, table.max + egui::Vec2::splat(STRIP));
        let over = self.dragging.is_none() && ui.rect_contains_pointer(reach);
        let thick = STRIP - STRIP_GAP;
        let right = Rect::from_min_size(
            table.right_top() + vec2(STRIP_GAP, 0.0),
            vec2(thick, table.height()),
        );
        let under = Rect::from_min_size(
            table.left_bottom() + vec2(0.0, STRIP_GAP),
            vec2(table.width(), thick),
        );
        let mut asked = None;
        for (axis, rect, count, label, help) in [
            (
                Axis::Column,
                right,
                b.table[0].len(),
                crate::tr!("+ Colonne", "+ Column"),
                crate::tr!("Ajouter une colonne", "Add a column"),
            ),
            (
                Axis::Row,
                under,
                b.table.len(),
                crate::tr!("+ Ligne", "+ Row"),
                crate::tr!("Ajouter une ligne", "Add a row"),
            ),
        ] {
            let strip = ui.interact(rect, edit_id(b).with(("add", axis)), Sense::click());
            strip.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
            });
            if ui.is_enabled() && (over || strip.has_focus()) {
                let strong = strip.hovered() || strip.has_focus();
                let (ground, ink) = if strong {
                    (self.t.selected, self.t.text)
                } else {
                    (self.t.hover, self.t.tertiary)
                };
                let p = ui.painter();
                p.rect_filled(rect, 4.0, ground);
                let (c, pen) = (rect.center(), egui::Stroke::new(1.4, ink));
                p.line_segment([c - vec2(4.0, 0.0), c + vec2(4.0, 0.0)], pen);
                p.line_segment([c - vec2(0.0, 4.0), c + vec2(0.0, 4.0)], pen);
            }
            if strip.on_hover_text(help).clicked() {
                asked = Some(Edit::Insert(axis, count));
            }
        }
        asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn table_of(rows: &[&[&str]]) -> Block {
        let mut b = Block::new_table();
        b.table = rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect();
        b
    }

    fn abc() -> Block {
        table_of(&[&["A", "B", "C"], &["1", "2", "3"], &["4", "5", "6"]])
    }

    #[test]
    fn rows_and_columns_move_with_their_cells_and_widths() {
        let mut b = abc();
        b.table_widths = vec![100.0, 0.0, 300.0];
        apply(&mut b, Edit::Move(Axis::Column, 2, 0));
        assert_eq!(b.table, [["C", "A", "B"], ["3", "1", "2"], ["6", "4", "5"]]);
        assert_eq!(b.table_widths, [300.0, 100.0, 0.0]);
        apply(&mut b, Edit::Move(Axis::Row, 1, 2));
        assert_eq!(b.table, [["C", "A", "B"], ["6", "4", "5"], ["3", "1", "2"]]);
        apply(&mut b, Edit::Insert(Axis::Column, 1));
        assert_eq!(b.table[0], ["C", "", "A", "B"]);
        assert_eq!(b.table_widths, [300.0, 0.0, 100.0, 0.0]);
        apply(&mut b, Edit::Remove(Axis::Column, 0));
        assert_eq!(b.table[1], ["", "4", "5"]);
        assert_eq!(b.table_widths, [0.0, 100.0, 0.0]);
        apply(&mut b, Edit::Remove(Axis::Column, 1));
        assert!(b.table_widths.is_empty(), "no width left: none kept");
        apply(&mut b, Edit::Insert(Axis::Row, 1));
        apply(&mut b, Edit::Remove(Axis::Row, 0));
        assert_eq!(b.table, [["", ""], ["", "5"], ["", "2"]]);
    }

    #[test]
    fn the_last_row_and_the_last_column_stay() {
        let mut b = table_of(&[&["seul"]]);
        apply(&mut b, Edit::Remove(Axis::Row, 0));
        apply(&mut b, Edit::Remove(Axis::Column, 0));
        assert_eq!(b.table, [["seul"]]);
        // Out of the table (an AI made it smaller meanwhile): nothing happens.
        apply(&mut b, Edit::Move(Axis::Row, 5, 0));
        apply(&mut b, Edit::Move(Axis::Column, 0, 5));
        assert_eq!(b.table, [["seul"]]);
    }

    /// A table saved before the widths reads as it was, and is written back the same.
    #[test]
    fn a_table_without_widths_is_kept_as_it_was() {
        let b = abc();
        let json = serde_json::to_string(&b).unwrap();
        assert!(!json.contains("table_widths"));
        let back: Block = serde_json::from_str(&json).unwrap();
        assert_eq!((back.table, back.table_widths), (b.table, vec![]));
    }

    /// The table between two lines of text, `width` wide.
    fn shown(table: Block, width: f32, locked: bool) -> Harness<'static, Page> {
        let mut page = Page::new("Essai", None);
        let line = |text| Block::new(BlockKind::Paragraph, text);
        page.blocks = vec![line("Haut"), table, line("Bas")];
        let mut focus: Option<(String, Option<usize>)> = None;
        let mut new_col = (String::new(), ColumnKind::Text);
        let mut h = Harness::builder().with_size([width, 600.0]).build_ui_state(
            move |ui, page: &mut Page| {
                if !fonts_ready(ui) {
                    return;
                }
                if locked {
                    ui.disable();
                }
                let (titles, trashed) = (HashMap::new(), HashSet::new());
                let (asked, actions) = (focus.as_ref(), &mut vec![]);
                let (next, used) = blocks_view(
                    ui, page, &titles, &trashed, asked, &mut new_col, actions, &[], BLOCK_GUTTER,
                );
                if used {
                    focus = None;
                }
                if next.is_some() {
                    focus = next;
                }
            },
            page,
        );
        // The emojis come from the system's fonts, which the tests don't load.
        let tofu = egui::epaint::text::MissingGlyphPolicy::Tofu;
        h.ctx.set_missing_glyph_policy(tofu);
        h.run_steps(4);
        h
    }

    fn cell(h: &Harness<Page>, row: usize, column: usize) -> Rect {
        let name = crate::trf!("Ligne {}, colonne {}", "Row {}, column {}", row, column);
        h.get_by_label(&name).rect()
    }

    fn click_at(h: &mut Harness<Page>, at: egui::Pos2) {
        h.hover_at(at);
        h.run_steps(1);
        for pressed in [true, false] {
            let button = egui::PointerButton::Primary;
            h.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() });
            h.run_steps(1);
        }
        h.run_steps(24);
    }

    fn write(h: &mut Harness<Page>, text: &str) {
        h.event(egui::Event::Text(text.into()));
        h.run_steps(3);
    }

    fn press(h: &mut Harness<Page>, shift: bool, key: Key) {
        let modifiers = egui::Modifiers { shift, ..Default::default() };
        h.key_press_modifiers(modifiers, key);
        h.run_steps(3);
    }

    fn row_rect(h: &Harness<Page>) -> Rect {
        let id = edit_id(&h.state().blocks[1]).with("row");
        h.ctx.data(|d| d.get_temp(id)).expect("row drawn")
    }

    #[test]
    fn tab_goes_from_cell_to_cell_and_out() {
        let mut h = shown(abc(), 900.0, false);
        let at = cell(&h, 1, 2).center();
        click_at(&mut h, at);
        press(&mut h, false, Key::Tab);
        write(&mut h, "x");
        press(&mut h, false, Key::Tab);
        write(&mut h, "y");
        press(&mut h, true, Key::Tab);
        press(&mut h, true, Key::Tab);
        write(&mut h, "z");
        press(&mut h, false, Key::Enter);
        write(&mut h, "w");
        assert_eq!(
            h.state().blocks[1].table,
            [["A", "Bz", "Cx"], ["1y", "2w", "3"], ["4", "5", "6"]]
        );
        // Out by both ends, to the lines around.
        for _ in 0..5 {
            press(&mut h, false, Key::Tab);
        }
        write(&mut h, "!");
        assert_eq!(h.state().blocks[2].text, "!Bas");
        let at = cell(&h, 1, 1).center();
        click_at(&mut h, at);
        press(&mut h, true, Key::Tab);
        write(&mut h, "!");
        assert_eq!(h.state().blocks[0].text, "Haut!");
        assert_eq!(h.state().blocks.len(), 3);
    }

    /// Enter under the last row of a table that ends the page: a line to go on writing.
    #[test]
    fn enter_past_the_last_row_goes_on_under_the_table() {
        let mut h = shown(abc(), 900.0, false);
        h.state_mut().blocks.truncate(2);
        h.run_steps(2);
        let at = cell(&h, 3, 1).center();
        click_at(&mut h, at);
        press(&mut h, false, Key::Enter);
        write(&mut h, "suite");
        assert_eq!(h.state().blocks[2].text, "suite");
        assert_eq!(h.state().blocks[1].table.len(), 3);
    }

    #[test]
    fn a_long_text_wraps_in_its_cell() {
        let long = "Un texte bien trop long pour tenir sur une seule ligne de sa cellule, \
                    qui continue donc dessous sans rien couper ni pousser les autres colonnes.";
        let mut h = shown(abc(), 700.0, false);
        let before = (row_rect(&h), cell(&h, 1, 2));
        h.state_mut().blocks[1].table[1][0] = long.into();
        h.run_steps(3);
        let field = cell(&h, 2, 1);
        assert!(field.height() > 3.0 * 24.0, "{field}");
        assert_eq!(cell(&h, 1, 2), before.1, "the columns stay where they were");
        let grown = row_rect(&h).height() - before.0.height();
        assert_eq!(grown, field.height() - 24.0);
        assert!(cell(&h, 3, 1).top() > field.bottom());
    }

    /// Several lines pasted in a cell stay one line: a table in Markdown has no other.
    #[test]
    fn lines_pasted_in_a_cell_become_one() {
        let mut h = shown(abc(), 900.0, false);
        let at = cell(&h, 2, 2).center();
        click_at(&mut h, at);
        h.event(egui::Event::Paste(" été\n🎉 fin".into()));
        h.run_steps(3);
        assert_eq!(h.state().blocks[1].table[1][1], "2 été 🎉 fin");
    }

    #[test]
    fn a_wide_table_scrolls_without_widening_the_page() {
        let wide: Vec<String> = (0..14).map(|i| format!("c{i}")).collect();
        let mut table = Block::new_table();
        table.table = vec![wide.clone(), wide];
        let mut h = shown(table, 600.0, false);
        assert!(row_rect(&h).right() <= 600.0, "{}", row_rect(&h));
        assert!(cell(&h, 1, 14).left() > 600.0);
        // Tab brings into view the cell it goes to.
        let at = cell(&h, 1, 1).center();
        click_at(&mut h, at);
        for _ in 0..13 {
            press(&mut h, false, Key::Tab);
        }
        h.run_steps(60);
        assert!(cell(&h, 1, 14).right() < 600.0, "{}", cell(&h, 1, 14));
        // Read only, nothing scrolls: all of it shows.
        let table = h.state().blocks[1].clone();
        let h = shown(table, 600.0, true);
        assert!(cell(&h, 1, 14).right() < 600.0);
    }

    fn drag(h: &mut Harness<Page>, from: egui::Pos2, to: egui::Pos2) {
        h.drag_at(from);
        h.run_steps(2);
        for k in 1..=4 {
            h.hover_at(from + (to - from) * (k as f32 / 4.0));
            h.run_steps(1);
        }
        h.drop_at(to);
        h.run_steps(3);
    }

    #[test]
    fn a_line_between_two_columns_sets_a_width() {
        let mut h = shown(abc(), 900.0, false);
        let second = cell(&h, 1, 2).left() - look::PAD.x;
        let from = egui::pos2(second, cell(&h, 2, 1).center().y);
        // The pointer ends on the line above: the drag stays the column's.
        drag(&mut h, from, egui::pos2(second - 80.0, 4.0));
        let moved = cell(&h, 1, 2).left() - look::PAD.x;
        assert!((moved - (second - 80.0)).abs() <= 1.0, "{moved} for {}", second - 80.0);
        assert_eq!(h.state().blocks[1].table_widths[1..], [0.0, 0.0]);
        assert_eq!(h.state().blocks[1].table, abc().table);
        // A double click lets it go (the tests' frames are too far apart for a real one).
        h.ctx.options_mut(|o| o.input_options.max_double_click_delay = 2.0);
        let at = egui::pos2(moved, from.y);
        h.hover_at(at);
        h.run_steps(24);
        for pressed in [true, false, true, false] {
            let button = egui::PointerButton::Primary;
            h.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() });
            h.run_steps(1);
        }
        h.run_steps(3);
        assert!(h.state().blocks[1].table_widths.is_empty());
        assert_eq!(cell(&h, 1, 2).left() - look::PAD.x, second);
    }

    /// The strips run along the table, no further, even when it is scrolled.
    #[test]
    fn the_strips_are_at_the_edges_of_the_table() {
        let wide: Vec<String> = (0..14).map(|i| format!("c{i}")).collect();
        let mut scrolled = Block::new_table();
        scrolled.table = vec![wide.clone(), wide];
        for (table, width) in [(abc(), 900.0), (scrolled, 600.0)] {
            let rows = table.table.len();
            let h = shown(table, width, false);
            let first = cell(&h, 1, 1).expand2(look::PAD);
            let last = cell(&h, rows, 1).expand2(look::PAD);
            let right = h.get_by_label(crate::tr!("+ Colonne", "+ Column")).rect();
            let under = h.get_by_label(crate::tr!("+ Ligne", "+ Row")).rect();
            assert!((right.top() - first.top()).abs() < 1.0, "{right} {first}");
            assert!((right.bottom() - last.bottom()).abs() < 1.0, "{right} {last}");
            assert!((under.top() - last.bottom() - STRIP_GAP).abs() < 1.0, "{under} {last}");
            assert!((under.left() - first.left()).abs() < 1.0, "{under} {first}");
            assert!((right.left() - under.right() - STRIP_GAP).abs() < 1.0, "{right} {under}");
            assert!(right.right() <= width);
        }
    }

    #[test]
    fn the_menus_move_and_delete() {
        let mut h = shown(abc(), 900.0, false);
        for (handle, row) in [
            (crate::tr!("Ligne 3", "Row 3"), crate::tr!("Monter la ligne", "Move the row up")),
            (crate::tr!("Colonne 1", "Column 1"), crate::tr!("Supprimer la colonne", "Delete the column")),
        ] {
            let at = h.get_by_label(handle).rect().center();
            click_at(&mut h, at);
            h.get_by_label(row).click();
            h.run_steps(24);
        }
        assert_eq!(h.state().blocks[1].table, [["B", "C"], ["5", "6"], ["2", "3"]]);
    }

    /// ⌘Z in a cell never brings back the text of the row that was there before.
    #[test]
    fn undo_does_not_cross_a_move() {
        let mut h = shown(abc(), 900.0, false);
        let at = cell(&h, 2, 1).center();
        click_at(&mut h, at);
        write(&mut h, "x");
        let at = h.get_by_label(crate::tr!("Ligne 2", "Row 2")).rect().center();
        click_at(&mut h, at);
        h.get_by_label(crate::tr!("Descendre la ligne", "Move the row down")).click();
        h.run_steps(24);
        let moved = [["A", "B", "C"], ["4", "5", "6"], ["1x", "2", "3"]];
        assert_eq!(h.state().blocks[1].table, moved);
        let at = cell(&h, 2, 1).center();
        click_at(&mut h, at);
        h.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        assert_eq!(h.state().blocks[1].table, moved);
    }
}
