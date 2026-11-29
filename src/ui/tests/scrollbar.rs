use super::scroll::{assert_thumb_at_end, assert_thumb_at_top, long_list, scrollbar, selector_row};
use super::*;
use crate::app::dialog::DialogField;
use std::ops::Range;

/// Where the scrollbar is drawn: its column, its track rows, and its thumb rows.
struct Drawn {
    x: u16,
    track: Range<u16>,
    thumb: Range<u16>,
}

fn drawn(screen: &str) -> Drawn {
    let bar = scrollbar(screen).unwrap_or_else(|| panic!("no scrollbar in\n{screen}"));
    let grid: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
    let rows = |x: usize| grid.iter().map(move |row| row.get(x).copied().unwrap_or(' '));
    let x = (0..grid.iter().map(Vec::len).max().unwrap_or(0))
        .find(|x| rows(*x).collect::<String>().contains(&bar))
        .expect("bar column");
    let column: String = rows(x).collect();
    let char_at = |byte: usize| u16::try_from(column[..byte].chars().count()).expect("y");
    let top = char_at(column.find(&bar).expect("bar"));
    let thumb_from = bar.chars().position(|c| c == '█').expect("thumb");
    let thumb_len = bar.chars().filter(|c| *c == '█').count();
    let y = |n: usize| top + u16::try_from(n).expect("y");
    Drawn {
        x: u16::try_from(x).expect("x"),
        track: top..y(bar.chars().count()),
        thumb: y(thumb_from)..y(thumb_from + thumb_len),
    }
}

fn mouse(state: &mut State, kind: MouseEventKind, x: u16, y: u16) {
    let ev = MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE };
    let _ = app::update(state, Msg::Mouse(ev, Instant::now()));
}

/// Presses the thumb on its first row, drags it to row `to`, and lets it go.
fn drag_thumb(state: &mut State, bar: &Drawn, to: u16) {
    mouse(state, MouseEventKind::Down(MouseButton::Left), bar.x, bar.thumb.start);
    mouse(state, MouseEventKind::Drag(MouseButton::Left), bar.x, to);
    mouse(state, MouseEventKind::Up(MouseButton::Left), bar.x, to);
}

fn overlay_scroll(state: &State) -> u16 {
    match state.focus {
        Focus::Keybinds { scroll } | Focus::Summary { scroll, .. } | Focus::Diff { scroll, .. } => scroll,
        _ => panic!("no overlay open"),
    }
}

fn selected_issue(screen: &str) -> String {
    let line = screen.lines().nth(selector_row(screen)).expect("line");
    let at = line.find('#').expect("#");
    line[at..].split_whitespace().next().expect("number").to_string()
}

#[test]
fn dragging_the_list_thumb_scrolls_the_list_and_the_selection_follows() {
    let mut state = long_list();
    let screen = draw_into(&mut state, 100, 17);
    let first = selected_issue(&screen);
    let bar = drawn(&screen);
    drag_thumb(&mut state, &bar, bar.track.end - 1);
    let screen = draw_into(&mut state, 100, 17);
    assert_thumb_at_end(&screen);
    assert_ne!(selected_issue(&screen), first, "the selection moved down with the list\n{screen}");

    drag_thumb(&mut state, &drawn(&screen), bar.track.start);
    assert_thumb_at_top(&draw_into(&mut state, 100, 17));
}

#[test]
fn the_list_thumb_stays_under_the_pointer_while_it_is_dragged() {
    let mut state = long_list();
    let bar = drawn(&draw_into(&mut state, 100, 30));
    mouse(&mut state, MouseEventKind::Down(MouseButton::Left), bar.x, bar.thumb.start);
    for to in bar.track.clone().skip(1).take(bar.track.len() - bar.thumb.len()) {
        mouse(&mut state, MouseEventKind::Drag(MouseButton::Left), bar.x, to);
        let thumb = drawn(&draw_into(&mut state, 100, 30)).thumb;
        assert!(thumb.start.abs_diff(to) <= 1, "dragged to row {to}, the thumb is at {thumb:?}");
    }
}

#[test]
fn a_click_on_the_list_track_moves_the_list_one_page() {
    let mut state = long_list();
    let rows = |state: &State| -> Vec<RowKey> {
        state.hits.targets.iter().filter_map(|(_, t)| if let HitTarget::Row(k) = t { Some(*k) } else { None }).collect()
    };
    let screen = draw_into(&mut state, 100, 17);
    let before = rows(&state);
    let bar = drawn(&screen);
    click_at(&mut state, bar.x, bar.track.end - 1);
    let screen = draw_into(&mut state, 100, 17);
    let order = app::list::visible_rows(&state);
    let at = |key: &RowKey| order.iter().position(|k| k == key).expect("listed");
    let (last, first) = (before.last().expect("rows"), rows(&state)[0]);
    assert_eq!(at(&first), at(last) + 1, "the next page starts below the last row shown\n{screen}");

    let bar = drawn(&screen);
    click_at(&mut state, bar.x, bar.track.start);
    let _ = draw_into(&mut state, 100, 17);
    assert_eq!(rows(&state), before, "a click above the thumb goes back a page");
}

#[test]
fn the_keys_overlay_scrolls_by_its_thumb_and_its_track() {
    let mut state = full_state();
    send(&mut state, KeyCode::Char('?'));
    let bar = drawn(&draw_into(&mut state, 100, 16));
    let page = u16::try_from(bar.track.len()).expect("page");
    click_at(&mut state, bar.x, bar.track.end - 1);
    assert_eq!(overlay_scroll(&state), page.min(state.hits.max_scroll), "a click below the thumb goes down a page");
    let bar = drawn(&draw_into(&mut state, 100, 16));
    drag_thumb(&mut state, &bar, bar.track.end - 1);
    assert_thumb_at_end(&draw_into(&mut state, 100, 16));
    assert_eq!(overlay_scroll(&state), state.hits.max_scroll);
    let bar = drawn(&draw_into(&mut state, 100, 16));
    drag_thumb(&mut state, &bar, 0);
    assert_thumb_at_top(&draw_into(&mut state, 100, 16));
    assert!(matches!(state.focus, Focus::Keybinds { scroll: 0 }), "the keys stay open");
}

#[test]
fn the_summary_and_diff_overlays_scroll_to_the_end_by_their_thumbs() {
    use crate::app::DiffBody;
    use crate::session::Diff;
    use crate::transcript::{Summary, SummaryKind, Transcript};
    let mut summary = full_state();
    let text = (1..=30).map(|n| format!("Line {n}.\n")).collect::<Vec<_>>().join("\n");
    let said = Summary { kind: SummaryKind::Message, text };
    summary.transcripts.insert(issue_key(3), Transcript { said: Some(said), active_at: jiff::Timestamp::UNIX_EPOCH });
    send(&mut summary, KeyCode::Char('3'));
    send(&mut summary, KeyCode::Char('i'));
    let mut diff = full_state();
    let patch = (1..=30).map(|n| format!("+line {n}")).collect::<Vec<_>>().join("\n");
    let body = DiffBody::Read(Diff { untracked: Vec::new(), patch });
    diff.focus = Focus::Diff { key: issue_key(3), scroll: 0, body };
    for mut state in [summary, diff] {
        let bar = drawn(&draw_into(&mut state, 80, 16));
        drag_thumb(&mut state, &bar, bar.track.end - 1);
        assert_thumb_at_end(&draw_into(&mut state, 80, 16));
        assert_eq!(overlay_scroll(&state), state.hits.max_scroll);
    }
}

#[test]
fn dragging_the_prompt_thumb_scrolls_the_prompt_and_focuses_it() {
    let mut state = full_state();
    send(&mut state, KeyCode::Char('j'));
    send(&mut state, KeyCode::Char('s'));
    let Focus::Dialog(d) = &mut state.focus else { panic!("dialog open") };
    d.prompt = tui_textarea::TextArea::new((0..40).map(|i| format!("{i:02} line")).collect());
    d.field = DialogField::Branch;
    let bar = drawn(&draw_into(&mut state, 120, 40));
    drag_thumb(&mut state, &bar, bar.track.end - 1);
    let screen = draw_into(&mut state, 120, 40);
    assert_thumb_at_end(&screen);
    assert!(screen.contains("│    39 line"), "the last line shows\n{screen}");
    assert!(matches!(&state.focus, Focus::Dialog(d) if d.field == DialogField::Prompt), "the prompt has focus");

    let bar = drawn(&screen);
    click_at(&mut state, bar.x, bar.track.start);
    let screen = draw_into(&mut state, 120, 40);
    let first = screen.lines().find(|l| l.contains("│    3") || l.contains("│    2")).expect("prompt");
    assert!(first.contains("│    24 line"), "a click above the thumb goes up a page\n{screen}");
}

#[test]
fn a_drag_after_the_button_is_let_go_scrolls_nothing() {
    let mut state = long_list();
    let bar = drawn(&draw_into(&mut state, 100, 17));
    drag_thumb(&mut state, &bar, bar.thumb.start);
    mouse(&mut state, MouseEventKind::Drag(MouseButton::Left), bar.x, bar.track.end - 1);
    assert_thumb_at_top(&draw_into(&mut state, 100, 17));
    let row = state.hits.targets.iter().find(|(_, t)| matches!(t, HitTarget::Row(_))).map(|(r, _)| *r).expect("row");
    mouse(&mut state, MouseEventKind::Down(MouseButton::Left), row.x, row.y);
    mouse(&mut state, MouseEventKind::Drag(MouseButton::Left), bar.x, bar.track.end - 1);
    assert_thumb_at_top(&draw_into(&mut state, 100, 17));
}
