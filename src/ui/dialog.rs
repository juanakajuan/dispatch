use super::markdown;
use super::palette;
use super::scrollbar::{beside, draw_scrollbar};
use super::text::{cells, fit_spans, one_line, span, spans_width, wrap};
use crate::app::keys::Key;
use crate::app::mouse::{HitMap, HitTarget};
use crate::app::scrollbar::ScrollView;
use crate::app::{self, State, dialog::DialogField};
use crate::domain::{Mode, ModelName};
use crate::session::Ask;
use crate::session::request::Launch;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph};

/// The exact commands the dialog will run, for the "Runs" preview.
pub(super) fn preview(state: &State, dialog: &app::dialog::StartDialog) -> Vec<String> {
    let branch = dialog.branch.lines().join("");
    let prompt = dialog.prompt.lines().join("\n");
    let launch = Launch::from_config(&state.config);
    let commands = state.context.start_preview.commands(
        dialog.key,
        branch.trim(),
        &dialog.from,
        &Ask { mode: dialog.mode, model: dialog.model.as_ref(), prompt: prompt.trim() },
        &launch,
    );
    commands
        .into_iter()
        .map(|argv| {
            let shown: Vec<String> = argv
                .into_iter()
                .map(|a| if a.contains([' ', '\n', '"']) { format!("{:?}", one_line(&a)) } else { a })
                .collect();
            shown.join(" ")
        })
        .collect()
}

/// The "Runs" label and each preview command, word-wrapped to `width` cells.
/// A wrapped row hangs under the start of its command.
pub(super) fn run_lines(state: &State, dialog: &app::dialog::StartDialog, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(span("  Runs", palette::DIM))];
    for command in preview(state, dialog) {
        for (i, row) in wrap(&command, width.saturating_sub(4).max(1)).into_iter().enumerate() {
            let indent = if i == 0 { "  $ " } else { "    " };
            lines.push(Line::from(span(format!("{indent}{row}"), palette::DIM)));
        }
    }
    lines
}

#[derive(Clone, Copy)]
pub(super) enum Focus {
    On,
    Off,
}

impl Focus {
    pub(super) fn of(dialog: &app::dialog::StartDialog, field: DialogField) -> Focus {
        if dialog.field == field { Focus::On } else { Focus::Off }
    }
}

pub(super) fn styled_input(source: &tui_textarea::TextArea<'static>, focus: Focus) -> tui_textarea::TextArea<'static> {
    let mut input = source.clone();
    input.set_style(palette::PLAIN);
    input.set_cursor_line_style(palette::PLAIN);
    input.set_cursor_style(match focus {
        Focus::On => palette::CURSOR,
        Focus::Off => palette::PLAIN,
    });
    input
}

pub(super) fn field_label(text: &str, focus: Focus) -> Line<'static> {
    match focus {
        Focus::On => Line::from(vec![span("› ", palette::ACCENT), span(text.to_string(), palette::ACTIVE)]),
        Focus::Off => Line::from(span(format!("  {text}"), palette::DIM)),
    }
}

/// " Start session for #2 <title> ", with the title as rendered Markdown, as
/// the row behind the dialog shows it. The prompt keeps the raw title.
fn dialog_title(d: &app::dialog::StartDialog) -> Line<'static> {
    let mut spans = vec![span(format!(" Start session for {} ", d.key), palette::HEADING)];
    spans.extend(fit_spans(markdown::title(&d.title, palette::HEADING), 50));
    spans.push(span(" ", palette::HEADING));
    Line::from(spans)
}

/// Rows of the start dialog that are not the prompt or the "Runs" preview.
pub(super) const DIALOG_FIXED_ROWS: u16 = 13;
/// Rows the dialog leaves clear at the bottom of the screen, so the footer
/// hints stay in view.
const FOOTER_ROWS: u16 = 2;
/// The prompt input keeps at least this many rows when the preview is tall.
pub(super) const PROMPT_MIN_ROWS: u16 = 3;

pub(super) fn draw_dialog(
    frame: &mut Frame,
    screen: Rect,
    state: &State,
    d: &app::dialog::StartDialog,
    hits: &mut HitMap,
) {
    let width = screen.width.min(96);
    let height = screen.height.saturating_sub(FOOTER_ROWS).min(31);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height.saturating_sub(height)) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    frame.buffer_mut().set_style(area, palette::PLAIN);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(palette::DIM)
        .title(dialog_title(d))
        .padding(Padding::new(2, 2, 1, 0));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let run_lines = run_lines(state, d, usize::from(inner.width));
    let room = inner.height.saturating_sub(DIALOG_FIXED_ROWS + PROMPT_MIN_ROWS);
    let runs_h = u16::try_from(run_lines.len()).unwrap_or(u16::MAX).min(room);
    let [branch_l, branch, _, mode, _, pick_model, _, prompt_l, prompt, _, runs, error, buttons] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(PROMPT_MIN_ROWS),
        Constraint::Length(1),
        Constraint::Length(runs_h),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let indent = |r: Rect| Rect { x: r.x.saturating_add(2), width: r.width.saturating_sub(2), ..r };
    let focus = |f: DialogField| Focus::of(d, f);
    frame.render_widget(Paragraph::new(field_label("Branch", focus(DialogField::Branch))), branch_l);
    if d.branch_editable() {
        frame.render_widget(&styled_input(&d.branch, focus(DialogField::Branch)), indent(branch));
    } else {
        let name = d.branch.lines().join("");
        frame.render_widget(Paragraph::new(span(format!("{name} (PR branch)"), palette::DIM)), indent(branch));
    }
    hits.targets.push((branch_l, HitTarget::Field(DialogField::Branch)));
    hits.targets.push(text_target(&d.branch, DialogField::Branch, indent(branch)));

    let [mode_l, mode_options] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(mode);
    frame.render_widget(Paragraph::new(field_label("Mode", focus(DialogField::Mode))), mode_l);
    hits.targets.push((mode, HitTarget::Field(DialogField::Mode)));
    draw_mode_options(frame, state, d.mode, mode_options, hits);
    let [model_label, model_radios] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(pick_model);
    frame.render_widget(Paragraph::new(field_label("Model", focus(DialogField::Model))), model_label);
    hits.targets.push((pick_model, HitTarget::Field(DialogField::Model)));
    draw_model_options(frame, state, d, model_radios, hits);
    frame.render_widget(Paragraph::new(field_label("Prompt", focus(DialogField::Prompt))), prompt_l);
    frame.render_widget(&styled_input(&d.prompt, focus(DialogField::Prompt)), indent(prompt));
    hits.targets.push((prompt_l, HitTarget::Field(DialogField::Prompt)));
    hits.targets.push(text_target(&d.prompt, DialogField::Prompt, indent(prompt)));
    let lines_from = (d.prompt.lines().len(), usize::from(scroll_of(&d.prompt, indent(prompt)).0));
    draw_scrollbar(frame, beside(indent(prompt)), ScrollView::Prompt, lines_from, hits);

    frame.render_widget(Paragraph::new(run_lines), runs);
    if let Some(e) = &d.error {
        frame.render_widget(Paragraph::new(span(format!("  {e}"), palette::ERROR)), error);
    }
    draw_buttons(frame, buttons, hits);
}

/// One radio option for `value`: the on glyph when it is `current`, then `text`.
fn radio<T: PartialEq>(state: &State, value: &T, current: &T, text: &str) -> Vec<Span<'static>> {
    let icons = state.config.icons.icons();
    if value == current {
        vec![span(format!("{} ", icons.radio_on), palette::ACCENT), Span::raw(text.to_string())]
    } else {
        vec![span(format!("{} {text}", icons.radio_off), palette::DIM)]
    }
}

/// The two mode radios on one row, each a click target for its mode.
pub(super) fn draw_mode_options(frame: &mut Frame, state: &State, current: Mode, row: Rect, hits: &mut HitMap) {
    let options = [(Mode::PlanFirst, PLAN_FIRST), (Mode::Implement, IMPLEMENT)]
        .map(|(mode, text)| (radio(state, &mode, &current, text), HitTarget::Mode(mode)));
    draw_radios(frame, row, hits, options.into());
}

/// One radio per model on one row, `default` first, each a click target
/// for its index in `model_choices`.
fn draw_model_options(frame: &mut Frame, state: &State, d: &app::dialog::StartDialog, row: Rect, hits: &mut HitMap) {
    let options = d.model_choices().enumerate().map(|(index, choice)| {
        let text = choice.map_or(DEFAULT_MODEL, ModelName::as_str);
        (radio(state, &choice, &d.model.as_ref(), text), HitTarget::Model(index))
    });
    draw_radios(frame, row, hits, options.collect());
}

/// Radio options on one row, 4 cells apart, each a click target.
fn draw_radios(frame: &mut Frame, row: Rect, hits: &mut HitMap, options: Vec<(Vec<Span<'static>>, HitTarget)>) {
    let mut spans = vec![Span::raw("  ")];
    let mut option_x: u16 = 2;
    for (option, target) in options {
        let w = u16::try_from(spans_width(&option)).unwrap_or(u16::MAX);
        let rect = Rect::new(row.x.saturating_add(option_x), row.y, w, 1);
        hits.targets.push((rect.intersection(row), target));
        option_x = option_x.saturating_add(w).saturating_add(4);
        spans.extend(option);
        spans.push(Span::raw("    "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), row);
}

/// The Model row's first choice: the harness's own model, with no flag.
const DEFAULT_MODEL: &str = "default";
const PLAN_FIRST: &str = "Plan first, then wait for approval";
const IMPLEMENT: &str = "Implement directly";

/// `[ Start ]` presses ctrl+s and `[ Cancel ]` presses esc.
pub(super) fn draw_buttons(frame: &mut Frame, row: Rect, hits: &mut HitMap) {
    let (start, cancel) = ("[ Start ]", "[ Cancel ]");
    let start_w = u16::try_from(cells(start)).unwrap_or(0);
    let cancel_w = u16::try_from(cells(cancel)).unwrap_or(0);
    let at = Rect { x: row.x.saturating_add(2), width: row.width.saturating_sub(2), ..row };
    let start_rect = Rect::new(at.x, row.y, start_w, 1).intersection(at);
    let cancel_rect = Rect::new(at.x + start_w + 2, row.y, cancel_w, 1).intersection(at);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw("  "),
            span(start, palette::ACTIVE),
            Span::raw("  "),
            span(cancel, palette::DIM),
        ])),
        row,
    );
    hits.targets.push((start_rect, HitTarget::Key(Key::Ctrl('s'))));
    hits.targets.push((cancel_rect, HitTarget::Key(Key::Code(KeyCode::Esc))));
}

/// A click target for a text input drawn in `rect`.
fn text_target(input: &tui_textarea::TextArea<'static>, field: DialogField, rect: Rect) -> (Rect, HitTarget) {
    let (top, left) = scroll_of(input, rect);
    (rect, HitTarget::Text { field, top, left })
}

/// The first line and column of `input` drawn in `rect`.
fn scroll_of(input: &tui_textarea::TextArea<'static>, rect: Rect) -> (u16, u16) {
    // tui-textarea does not show its scroll, so this copies its rule: https://github.com/rhysd/tui-textarea/issues/82
    let (row, col) = input.cursor();
    let scroll_from_zero = |cursor: usize, len: u16| {
        let cursor = u16::try_from(cursor).unwrap_or(u16::MAX);
        cursor.saturating_sub(len.saturating_sub(1))
    };
    (scroll_from_zero(row, rect.height), scroll_from_zero(col, rect.width))
}
