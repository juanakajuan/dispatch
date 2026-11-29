//! The bar beside a view whose lines do not all fit: a dim track with a
//! thumb that shows how much of the view is shown, and where.

use super::palette;
use crate::app::mouse::{HitMap, HitTarget};
use crate::app::scrollbar::{Bar, ScrollView};
use ratatui::Frame;
use ratatui::layout::Rect;

/// Draws a bar in the one-cell-wide `column` for a view of `lines` lines that
/// shows `column.height` of them from line `top`, and makes the column a
/// target for the mouse. Draws nothing when every line fits.
pub(super) fn draw_scrollbar(
    frame: &mut Frame,
    column: Rect,
    view: ScrollView,
    (lines, top): (usize, usize),
    hits: &mut HitMap,
) {
    let column = column.intersection(frame.area());
    let Some(bar) = Bar::new(view, lines, usize::from(column.height), top) else { return };
    let thumb = bar.thumb();
    let buf = frame.buffer_mut();
    for (row, pos) in column.positions().enumerate() {
        let (symbol, style) = if thumb.contains(&row) { ("█", palette::PLAIN) } else { ("│", palette::DIM) };
        buf[pos].set_symbol(symbol).set_style(style);
    }
    hits.targets.push((column, HitTarget::Scrollbar(bar)));
}

/// The column just right of `area`.
pub(super) fn beside(area: Rect) -> Rect {
    Rect::new(area.right(), area.y, 1, area.height)
}
