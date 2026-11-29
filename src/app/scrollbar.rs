//! The mouse on a scrollbar. A press on the thumb grabs it, and a drag moves
//! the view with it. A press on the track above or below the thumb moves the
//! view one page that way.

use super::dialog::DialogField;
use super::list::{RowKey, select};
use super::msg::Cmd;
use super::{Focus, State};
use ratatui::layout::Rect;
use std::ops::Range;

/// What a scrollbar scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollView {
    /// The issue, PR, or session list. It scrolls by moving the selection.
    List,
    /// The open keys, summary, or diff overlay.
    Overlay,
    /// The prompt of the start dialog. It scrolls by moving the cursor.
    Prompt,
}

/// A scrollbar as drawn: a view of `shown` rows from line `top` of `lines`
/// lines. A view whose lines all fit has no bar, so `lines > shown > 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub view: ScrollView,
    pub lines: usize,
    pub shown: usize,
    pub top: usize,
}

impl Bar {
    /// The bar for a view, or `None` when every line fits.
    pub fn new(view: ScrollView, lines: usize, shown: usize, top: usize) -> Option<Bar> {
        (shown > 0 && lines > shown).then(|| Bar { view, lines, shown, top: top.min(lines - shown) })
    }

    /// The track rows that the thumb covers. Its length is to the track what
    /// `shown` is to `lines`, and its start is to the track what `top` is to `lines`.
    pub fn thumb(self) -> Range<usize> {
        let start = self.row_of(self.top).min(self.shown - 1);
        let end = self.row_of(self.top + self.shown).min(self.shown).max(start + 1);
        start..end
    }

    /// The first `top` that draws the thumb from track row `start`.
    pub fn top_for(self, start: usize) -> usize {
        let top = (2 * start).saturating_sub(1) * self.lines;
        top.div_ceil(2 * self.shown).min(self.lines - self.shown)
    }

    /// The track row of `line`, rounded to the nearest row.
    fn row_of(self, line: usize) -> usize {
        (2 * line * self.shown + self.lines) / (2 * self.lines)
    }
}

/// A grabbed thumb: what it scrolls, and how far below the thumb's first row
/// the pointer took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grab {
    view: ScrollView,
    offset: usize,
}

/// A left press on the bar drawn in `rect`, at screen row `row`.
pub(super) fn press(state: &mut State, rect: Rect, bar: Bar, row: u16) -> Vec<Cmd> {
    let at = usize::from(row.saturating_sub(rect.y));
    let thumb = bar.thumb();
    if thumb.contains(&at) {
        state.grab = Some(Grab { view: bar.view, offset: at - thumb.start });
        return Vec::new();
    }
    let top = if at < thumb.start { bar.top.saturating_sub(bar.shown) } else { bar.top + bar.shown };
    scroll_to(state, bar, top);
    Vec::new()
}

/// A drag with the left button to screen row `row`. It moves a grabbed thumb.
pub(super) fn drag(state: &mut State, row: u16) -> Vec<Cmd> {
    let Some(grab) = state.grab else { return Vec::new() };
    let Some((rect, bar)) = state.hits.scrollbar(grab.view) else {
        state.grab = None;
        return Vec::new();
    };
    let start = usize::from(row.saturating_sub(rect.y)).saturating_sub(grab.offset);
    scroll_to(state, bar, bar.top_for(start));
    Vec::new()
}

fn scroll_to(state: &mut State, bar: Bar, top: usize) {
    let top = top.min(bar.lines - bar.shown);
    if top == bar.top {
        return;
    }
    match (&mut state.focus, bar.view) {
        (Focus::List | Focus::Filter, ScrollView::List) => {
            if let Some(key) = row_for_top(state, bar, top) {
                select(state, key);
            }
        }
        (
            Focus::Keybinds { scroll } | Focus::Summary { scroll, .. } | Focus::Diff { scroll, .. },
            ScrollView::Overlay,
        ) => *scroll = u16::try_from(top).unwrap_or(u16::MAX),
        (Focus::Dialog(dialog), ScrollView::Prompt) => {
            let (row, col) = dialog.prompt.cursor();
            let row = if top == 0 { row.min(bar.shown - 1) } else { top + bar.shown - 1 };
            let jump = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
            dialog.prompt.move_cursor(tui_textarea::CursorMove::Jump(jump(row), jump(col)));
            dialog.field = DialogField::Prompt;
        }
        _ => {}
    }
}

/// The list keeps its selected row on the center line, so the row nearest
/// the center line of the view from `top` scrolls the list there.
fn row_for_top(state: &State, bar: Bar, top: usize) -> Option<RowKey> {
    let center = top + bar.shown / 2;
    let rows = state.hits.list_lines.iter().enumerate().filter_map(|(i, row)| row.map(|key| (i, key)));
    rows.min_by_key(|(i, _)| i.abs_diff(center)).map(|(_, key)| key)
}
