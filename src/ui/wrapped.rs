//! A text field that wraps long lines onto the next row instead of scrolling
//! to the side. `tui-textarea` still edits the text; this only draws it.
//! Wrapping is visual: the text keeps the user's own line breaks.

use super::palette;
use super::text::{cells, char_cells};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::ops::Range;

/// One row on screen: which logical line it shows, and which chars of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    pub line: usize,
    pub chars: Range<usize>,
}

/// Splits one line into rows of at most `width` cells, as char ranges that
/// cover every char in order. A row breaks after the last space that fits;
/// a word wider than a whole row is split by cell.
pub(super) fn soft_wrap(line: &str, width: usize) -> Vec<Range<usize>> {
    let chars: Vec<char> = line.chars().collect();
    let width = width.max(1);
    let mut rows = Vec::new();
    let mut start = 0;
    let mut used = 0;
    let mut after_space = None;
    let mut i = 0;
    while i < chars.len() {
        let w = char_cells(chars[i]);
        if used + w > width && i > start {
            let end = after_space.filter(|&b| b > start).unwrap_or(i);
            rows.push(start..end);
            start = end;
            used = chars[start..i].iter().map(|&c| char_cells(c)).sum();
            after_space = None;
            continue;
        }
        used += w;
        i += 1;
        if chars[i - 1] == ' ' {
            after_space = Some(i);
        }
    }
    rows.push(start..chars.len());
    rows
}

/// Every row of `lines` wrapped to `width`, and the row and cell column the
/// cursor `(line, char)` lands on. A cursor past a full row moves to the
/// start of a new row below it, so it never sits outside the field.
pub(super) fn layout(lines: &[String], cursor: (usize, usize), width: usize) -> (Vec<Row>, (usize, usize)) {
    let mut rows = Vec::new();
    let mut at = (0, 0);
    for (line, text) in lines.iter().enumerate() {
        let first = rows.len();
        rows.extend(soft_wrap(text, width).into_iter().map(|chars| Row { line, chars }));
        if line != cursor.0 {
            continue;
        }
        let (i, row) = rows[first..]
            .iter()
            .enumerate()
            .rev()
            .find(|(_, r)| r.chars.start <= cursor.1)
            .map_or((0, &rows[first]), |(i, r)| (i, r));
        let x = cells(&text.chars().skip(row.chars.start).take(cursor.1 - row.chars.start).collect::<String>());
        at = (first + i, x);
        if x >= width.max(1) {
            rows.insert(first + i + 1, Row { line, chars: cursor.1..cursor.1 });
            at = (first + i + 1, 0);
        }
    }
    (rows, at)
}

/// Draws the text of `input` wrapped to `area`, with the cursor shown and
/// kept in view: when the text is taller than the field, it scrolls down.
pub(super) fn draw_wrapped_input(frame: &mut Frame, area: Rect, input: &tui_textarea::TextArea<'static>) {
    let width = usize::from(area.width);
    let lines = input.lines();
    let (rows, (cy, cx)) = layout(lines, input.cursor(), width);
    let height = usize::from(area.height).max(1);
    let top = cy.saturating_sub(height - 1);
    let shown: Vec<Line> = rows
        .iter()
        .enumerate()
        .skip(top)
        .take(height)
        .map(|(y, row)| {
            let text: String = lines[row.line].chars().skip(row.chars.start).take(row.chars.len()).collect();
            if y != cy {
                return Line::from(Span::styled(text, palette::PLAIN));
            }
            let mut before = String::new();
            let mut rest = text.chars();
            while cells(&before) < cx {
                match rest.next() {
                    Some(c) => before.push(c),
                    None => break,
                }
            }
            let under = rest.next().map_or_else(|| " ".to_string(), String::from);
            Line::from(vec![
                Span::styled(before, palette::PLAIN),
                Span::styled(under, palette::CURSOR),
                Span::styled(rest.collect::<String>(), palette::PLAIN),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(shown).style(palette::PLAIN), area);
}
