//! Rendering. Reads `State`, writes nothing but the frame, and returns the
//! clickable regions it drew. Layout: the header (tab row, logo, repo name
//! with the age of the shown list, session counts), the grouped rows (one
//! line each), the message rows (only when there is a message, word-wrapped), the prompt
//! between two rules, and the footer keys. The dialog is a centered overlay.

mod batch;
mod dialog;
mod footer;
mod header;
mod markdown;
mod menus;
mod new_issue;
mod palette;
mod rows;
mod scrollbar;
pub(crate) mod text;
mod usage;
mod wrapped;

use crate::app::mouse::{HitMap, HitTarget};
use crate::app::{Focus, State};
use batch::draw_batch;
use dialog::draw_dialog;
use footer::{draw_footer, draw_prompt, message, message_rows};
use header::draw_header;
use menus::{draw_diff, draw_keybinds, draw_palette, draw_settings, draw_summary};
use new_issue::draw_new_issue;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Color;
use ratatui::text::{Line, Text};
use ratatui::widgets::Paragraph;
use rows::draw_rows;
use text::span;

pub fn draw(frame: &mut Frame, state: &State) -> HitMap {
    let now = jiff::Timestamp::now();
    let clock = std::time::Instant::now();
    let full = frame.area();
    let icons = state.config.icons.icons();
    frame.buffer_mut().set_style(full, palette::PLAIN);
    let screen = Rect {
        x: full.x + 2,
        y: full.y + 1,
        width: full.width.saturating_sub(4),
        height: full.height.saturating_sub(1),
    };
    let (rows, style) = message(state)
        .map_or((Vec::new(), palette::PLAIN), |(text, style)| (message_rows(&text, usize::from(screen.width)), style));
    let [header, _, body, msg, rule1, prompt, rule2, footer] = Layout::vertical([
        Constraint::Length(5),
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(u16::try_from(rows.len()).unwrap_or(u16::MAX)),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(screen);
    let mut hits = HitMap::default();
    draw_header(frame, header, state, icons, &mut hits);
    draw_rows(frame, body, state, now, clock, icons, &mut hits);
    let text = Text::from(rows.into_iter().map(Line::from).collect::<Vec<_>>()).style(style);
    frame.render_widget(Paragraph::new(text), msg);
    let rule = || Paragraph::new(span("─".repeat(usize::from(screen.width)), palette::DIM));
    frame.render_widget(rule(), rule1);
    frame.render_widget(rule(), rule2);
    draw_prompt(frame, prompt, state, &mut hits);
    let overlay_owns_mouse = !matches!(state.focus, Focus::List | Focus::Filter);
    if overlay_owns_mouse {
        hits.targets.clear();
    }
    draw_footer(frame, footer, state, &mut hits);
    draw_overlay(frame, state, &mut hits);
    draw_hover(frame, &hits, state.pointer);
    hits
}

/// Tint the target under the pointer, so the user sees what a click hits.
/// A text input shows its own cursor instead, and a tab badge keeps its color.
fn draw_hover(frame: &mut Frame, hits: &HitMap, pointer: Option<Position>) {
    let Some((rect, target)) = pointer.and_then(|p| hits.at(p.x, p.y)) else { return };
    if matches!(target, HitTarget::Text { .. }) {
        return;
    }
    let buf = frame.buffer_mut();
    for pos in rect.intersection(buf.area).positions() {
        let cell = &mut buf[pos];
        if cell.bg == Color::Reset {
            cell.set_style(palette::HOVER);
        }
    }
}

/// The dialog or a menu, over the screen of either view.
fn draw_overlay(frame: &mut Frame, state: &State, hits: &mut HitMap) {
    match &state.focus {
        Focus::Dialog(dialog) => draw_dialog(frame, frame.area(), state, dialog, hits),
        Focus::Batch(batch) => draw_batch(frame, frame.area(), state, batch, hits),
        Focus::NewIssue(dialog) => draw_new_issue(frame, frame.area(), dialog, hits),
        Focus::Settings(menu) => draw_settings(frame, frame.area(), state, menu, hits),
        Focus::Palette(p) => draw_palette(frame, frame.area(), state, p, hits),
        Focus::Keybinds { scroll } => hits.max_scroll = draw_keybinds(frame, frame.area(), *scroll, hits),
        Focus::Summary { key, scroll } => {
            hits.max_scroll = draw_summary(frame, frame.area(), state, *key, *scroll, hits);
        }
        Focus::Diff { key, scroll, body } => {
            hits.max_scroll = draw_diff(frame, frame.area(), *key, *scroll, body, hits);
        }
        Focus::List | Focus::Filter | Focus::Message { .. } => {}
    }
}

#[cfg(test)]
mod tests;
