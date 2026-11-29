//! The bar beside a view whose lines do not all fit: a dim track with a
//! thumb that shows how much of the view is shown, and where.

use super::palette;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState};

/// Draws a bar in the one-cell-wide `column` for a view of `lines` lines that
/// shows `column.height` of them from line `top`. Draws nothing when every
/// line fits.
pub(super) fn draw_scrollbar(frame: &mut Frame, column: Rect, lines: usize, top: usize) {
    let column = column.intersection(frame.area());
    let shown = usize::from(column.height);
    if lines <= shown || column.is_empty() {
        return;
    }
    let mut state = ScrollbarState::new(lines - shown + 1).position(top).viewport_content_length(shown);
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(Some("│"))
        .track_style(palette::DIM)
        .thumb_symbol("█")
        .thumb_style(palette::PLAIN);
    frame.render_stateful_widget(bar, column, &mut state);
}

/// The column just right of `area`.
pub(super) fn beside(area: Rect) -> Rect {
    Rect::new(area.right(), area.y, 1, area.height)
}
