use super::dialog::{Focus, draw_buttons, field_label};
use super::palette;
use super::text::span;
use super::wrapped::draw_wrapped_input;
use crate::app::mouse::HitMap;
use crate::app::new_issue::NewIssueDialog;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph};

/// Rows of the dialog that are not the text field: label, blank, error, buttons.
const FIXED_ROWS: u16 = 4;
const BORDER_AND_PADDING_ROWS: u16 = 3;
/// Rows the dialog leaves clear at the bottom of the screen, so the footer
/// hints stay in view.
const FOOTER_ROWS: u16 = 2;
const TEXT_ROWS: u16 = 12;

pub(super) fn draw_new_issue(frame: &mut Frame, screen: Rect, d: &NewIssueDialog, hits: &mut HitMap) {
    let width = screen.width.min(96);
    let height = (TEXT_ROWS + FIXED_ROWS + BORDER_AND_PADDING_ROWS).min(screen.height.saturating_sub(FOOTER_ROWS));
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + screen.height.saturating_sub(height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    frame.buffer_mut().set_style(area, palette::PLAIN);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(palette::DIM)
        .title(span(" Describe the issue ", palette::HEADING))
        .padding(Padding::new(2, 2, 1, 0));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [label, text, _, error, buttons] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(field_label("What should the issue say?", Focus::On)), label);
    let indented = Rect { x: text.x.saturating_add(2), width: text.width.saturating_sub(2), ..text };
    draw_wrapped_input(frame, indented, &d.text);
    if let Some(e) = &d.error {
        frame.render_widget(Paragraph::new(span(format!("  {e}"), palette::ERROR)), error);
    }
    draw_buttons(frame, buttons, hits);
}
