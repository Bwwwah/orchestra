//! What a table looks like, the one of a page (`blocks/table.rs`) as the one an AI wrote
//! (`rich.rs`): where its cells are, its thin lines and its header.

use super::Tone;
use eframe::egui;
use egui::{Rect, Vec2, vec2};

/// The room around the text of a cell.
pub(super) const PAD: Vec2 = vec2(12.0, 8.0);
/// The narrowest a column gets on its own: past that, the table scrolls sideways.
const NARROWEST: f32 = 110.0;
const ROUND: f32 = 4.0;

/// The width of each of the `count` columns of a table in `room`. Those the person set (more
/// than 0 in `set`) keep theirs, the others share what is left.
pub(super) fn columns(room: f32, set: &[f32], count: usize) -> Vec<f32> {
    let set_at = |c: usize| set.get(c).copied().filter(|w| w.is_finite() && *w > 0.0);
    let taken: f32 = (0..count).filter_map(set_at).sum();
    let free = (0..count).filter(|c| set_at(*c).is_none()).count();
    let share = ((room - taken) / free.max(1) as f32).floor().max(NARROWEST);
    let mut out: Vec<f32> = (0..count).map(|c| set_at(c).unwrap_or(share)).collect();
    // The pixels lost in rounding: the table goes to the edge exactly.
    if let Some(last) = (0..count).rev().find(|c| set_at(*c).is_none()) {
        out[last] += (room - taken - share * free as f32).max(0.0);
    }
    out
}

/// The same columns squeezed into `room`, for a table that can't be scrolled.
pub(super) fn squeezed(mut columns: Vec<f32>, room: f32) -> Vec<f32> {
    let total: f32 = columns.iter().sum();
    if total > room {
        columns.iter_mut().for_each(|w| *w *= room / total);
    }
    columns
}

/// Where the cells of a table are.
pub(super) struct Grid {
    /// The left edge of each column then the right one of the last, and the same downwards.
    xs: Vec<f32>,
    ys: Vec<f32>,
}

fn edges(from: f32, sizes: &[f32]) -> Vec<f32> {
    let mut at = from;
    let after = sizes.iter().map(|s| {
        at += s;
        at
    });
    std::iter::once(from).chain(after).collect()
}

impl Grid {
    pub(super) fn new(origin: egui::Pos2, widths: &[f32], heights: &[f32]) -> Grid {
        Grid { xs: edges(origin.x, widths), ys: edges(origin.y, heights) }
    }

    pub(super) fn size(widths: &[f32], heights: &[f32]) -> Vec2 {
        vec2(widths.iter().sum(), heights.iter().sum())
    }

    pub(super) fn cell(&self, row: usize, column: usize) -> Rect {
        Rect::from_x_y_ranges(
            self.xs[column]..=self.xs[column + 1],
            self.ys[row]..=self.ys[row + 1],
        )
    }

    /// Where the text of a cell goes.
    pub(super) fn text(&self, row: usize, column: usize) -> Rect {
        self.cell(row, column).shrink2(PAD)
    }

    pub(super) fn all(&self) -> Rect {
        Rect::from_x_y_ranges(
            self.xs[0]..=self.xs[self.xs.len() - 1],
            self.ys[0]..=self.ys[self.ys.len() - 1],
        )
    }

    /// The header's ground and the lines, under the text.
    pub(super) fn paint(&self, painter: &egui::Painter, t: &Tone) {
        let all = self.all();
        let line = egui::Stroke::new(1.0, t.border);
        let head = Rect::from_x_y_ranges(all.x_range(), self.ys[0]..=self.ys[1]);
        let round = ROUND as u8;
        let top = egui::CornerRadius { nw: round, ne: round, sw: 0, se: 0 };
        // Half of the usual fill: the lines, of nearly the same grey, still show on it.
        painter.rect_filled(head, top, t.fill.gamma_multiply(0.5));
        for y in &self.ys[1..self.ys.len() - 1] {
            painter.hline(all.x_range(), *y, line);
        }
        for x in &self.xs[1..self.xs.len() - 1] {
            painter.vline(*x, all.y_range(), line);
        }
        painter.rect_stroke(all, ROUND, line, egui::StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_the_room_the_person_left() {
        assert_eq!(columns(700.0, &[], 3), [233.0, 233.0, 234.0]);
        assert_eq!(columns(700.0, &[300.0], 3), [300.0, 200.0, 200.0]);
        // Every width set: the table is as wide as they say.
        assert_eq!(columns(700.0, &[200.0, 150.0], 2), [200.0, 150.0]);
        // Too many for the room: it goes past, and scrolls.
        assert_eq!(columns(300.0, &[], 5), [NARROWEST; 5]);
        // Anything unreadable is a column without a width.
        assert_eq!(columns(400.0, &[f32::NAN, -5.0, 0.0, 9.0], 2), [200.0, 200.0]);
    }

    #[test]
    fn a_table_that_cannot_scroll_fits() {
        assert_eq!(squeezed(vec![300.0, 100.0], 200.0), [150.0, 50.0]);
        assert_eq!(squeezed(vec![60.0, 100.0], 200.0), [60.0, 100.0]);
    }
}
