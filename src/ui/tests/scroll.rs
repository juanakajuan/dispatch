use super::*;

/// 30 plain issues with no sessions: one "Open" group, so the list has a
/// heading line and then one line per issue.
pub(super) fn long_list() -> State {
    let mut state = full_state();
    state.sessions = crate::session::Sessions::new();
    state.issues.items = (1..=30).rev().map(|n| issue(n, &format!("Issue {n}"), &[])).collect();
    state
}

/// The screen row of the `❯` marker on a list row.
pub(super) fn selector_row(screen: &str) -> usize {
    screen.lines().position(|l| l.contains('❯') && l.contains('#')).unwrap_or_else(|| panic!("no ❯ in\n{screen}"))
}

#[test]
fn the_selector_moves_to_the_center_then_the_list_scrolls_under_it_then_it_moves_to_the_end() {
    let mut state = long_list();
    let mut rows = Vec::new();
    for _ in 0..30 {
        let screen = draw_into(&mut state, 100, 17);
        rows.push(selector_row(&screen));
        send(&mut state, KeyCode::Char('j'));
    }
    let first = rows[0];
    let max = *rows.iter().max().expect("rows");
    let center = rows.iter().copied().filter(|&r| r == rows[15]).count();
    assert!(rows.windows(2).all(|w| w[0] <= w[1]), "the selector never moves up on j: {rows:?}");
    assert!(center > 10, "the selector stays on one center row for most of the list: {rows:?}");
    assert!(rows[15] > first && rows[15] < max, "the center is between the top and the last row: {rows:?}");
    assert_eq!(rows[29], max, "at the end the selector is on the last row: {rows:?}");
}

#[test]
fn the_center_has_the_same_number_of_list_lines_above_and_below() {
    let mut state = long_list();
    for _ in 0..15 {
        send(&mut state, KeyCode::Char('j'));
    }
    let _ = draw_into(&mut state, 100, 17);
    let ys: Vec<u16> =
        state.hits.targets.iter().filter_map(|(r, t)| matches!(t, HitTarget::Row(_)).then_some(r.y)).collect();
    let screen = draw_into(&mut state, 100, 17);
    let at = u16::try_from(selector_row(&screen)).expect("y");
    let (top, bottom) = (*ys.first().expect("rows"), *ys.last().expect("rows"));
    assert!((at - top).abs_diff(bottom - at) <= 1, "rows {top}..={bottom}, selector at {at}");
    assert!(screen.contains("#15 Issue 15"), "the selected issue is drawn\n{screen}");
}

#[test]
fn a_click_selects_the_row_drawn_under_it_after_a_scroll() {
    let mut state = long_list();
    for _ in 0..20 {
        send(&mut state, KeyCode::Char('j'));
    }
    let screen = draw_into(&mut state, 100, 17);
    assert_clickable(&state, &screen, "Issue 9", HitTarget::Row(RowKey::Issue(IssueNumber(9))));
    let (x, y) = find(&screen, "Issue 9");
    click_at(&mut state, x, y);
    let screen = draw_into(&mut state, 100, 17);
    let line = screen.lines().nth(selector_row(&screen)).expect("line");
    assert!(line.contains("#9 Issue 9"), "the clicked row is selected: {line:?}");
}

/// The scrollbar on the screen, top to bottom: a column of at least three
/// cells that holds only the track `│` and at least one thumb `█`.
pub(super) fn scrollbar(screen: &str) -> Option<String> {
    let grid: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
    let width = grid.iter().map(Vec::len).max().unwrap_or(0);
    let is_bar = |c: char| c == '│' || c == '█';
    (0..width).find_map(|x| {
        let column: Vec<char> = grid.iter().map(|row| row.get(x).copied().unwrap_or(' ')).collect();
        column
            .split(|c| !is_bar(*c))
            .map(|run| run.iter().collect::<String>())
            .find(|run| run.chars().count() >= 3 && run.contains('█'))
    })
}

pub(super) fn assert_thumb_at_top(screen: &str) {
    let bar = scrollbar(screen).unwrap_or_else(|| panic!("no scrollbar in\n{screen}"));
    assert!(bar.starts_with('█') && bar.ends_with('│'), "the thumb is at the top: {bar:?}\n{screen}");
}

pub(super) fn assert_thumb_at_end(screen: &str) {
    let bar = scrollbar(screen).unwrap_or_else(|| panic!("no scrollbar in\n{screen}"));
    assert!(bar.starts_with('│') && bar.ends_with('█'), "the thumb is at the end: {bar:?}\n{screen}");
}

fn assert_no_scrollbar(screen: &str) {
    assert_eq!(scrollbar(screen), None, "everything fits, so no scrollbar in\n{screen}");
}

#[test]
fn a_list_taller_than_the_screen_shows_a_scrollbar_right_of_the_ages() {
    let mut state = long_list();
    let screen = draw_into(&mut state, 100, 17);
    assert_thumb_at_top(&screen);
    for line in screen.lines().filter(|l| l.contains('#')) {
        assert!(line.trim_end().ends_with('│') || line.trim_end().ends_with('█'), "the bar ends the row: {line:?}");
        let age = line.trim_end().chars().rev().nth(2).expect("age");
        assert_ne!(age, '│', "the bar keeps a gap from the age: {line:?}");
    }
    for _ in 0..30 {
        send(&mut state, KeyCode::Char('j'));
    }
    assert_thumb_at_end(&draw_into(&mut state, 100, 17));
}

#[test]
fn a_list_that_fits_shows_no_scrollbar() {
    let mut state = full_state();
    assert_no_scrollbar(&draw_into(&mut state, 100, 30));
}

#[test]
fn the_keys_overlay_shows_a_scrollbar_only_when_its_keys_do_not_fit() {
    let mut state = full_state();
    send(&mut state, KeyCode::Char('?'));
    assert_no_scrollbar(&draw_into(&mut state, 100, 60));
    assert_thumb_at_top(&draw_into(&mut state, 100, 16));
    for _ in 0..u32::from(state.hits.max_scroll) {
        send(&mut state, KeyCode::Char('j'));
    }
    assert_thumb_at_end(&draw_into(&mut state, 100, 16));
}

#[test]
fn the_summary_overlay_shows_a_scrollbar_only_when_its_text_does_not_fit() {
    use crate::transcript::{Summary, SummaryKind, Transcript};
    let mut state = full_state();
    let text = (1..=30).map(|n| format!("Line {n}.\n")).collect::<Vec<_>>().join("\n");
    let said = Summary { kind: SummaryKind::Message, text };
    state.transcripts.insert(issue_key(3), Transcript { said: Some(said), active_at: jiff::Timestamp::UNIX_EPOCH });
    send(&mut state, KeyCode::Char('3'));
    send(&mut state, KeyCode::Char('i'));
    assert_no_scrollbar(&draw_into(&mut state, 80, 70));
    assert_thumb_at_top(&draw_into(&mut state, 80, 16));
    for _ in 0..u32::from(state.hits.max_scroll) {
        send(&mut state, KeyCode::Char('j'));
    }
    assert_thumb_at_end(&draw_into(&mut state, 80, 16));
}

#[test]
fn the_diff_overlay_shows_a_scrollbar_only_when_its_lines_do_not_fit() {
    use crate::app::DiffBody;
    use crate::session::Diff;
    let mut state = full_state();
    send(&mut state, KeyCode::Char('3'));
    send(&mut state, KeyCode::Char('d'));
    let patch = (1..=30).map(|n| format!("+line {n}")).collect::<Vec<_>>().join("\n");
    let diff = Diff { untracked: Vec::new(), patch };
    state.focus = Focus::Diff { key: issue_key(3), scroll: 0, body: DiffBody::Read(diff) };
    assert_no_scrollbar(&draw_into(&mut state, 80, 40));
    assert_thumb_at_top(&draw_into(&mut state, 80, 16));
    for _ in 0..u32::from(state.hits.max_scroll) {
        send(&mut state, KeyCode::Char('j'));
    }
    assert_thumb_at_end(&draw_into(&mut state, 80, 16));
}

#[test]
fn the_dialog_prompt_shows_a_scrollbar_only_when_its_lines_do_not_fit() {
    let mut state = full_state();
    send(&mut state, KeyCode::Char('j'));
    send(&mut state, KeyCode::Char('s'));
    assert_no_scrollbar(&draw_into(&mut state, 120, 40));
    let Focus::Dialog(d) = &mut state.focus else { panic!("dialog open") };
    d.prompt = tui_textarea::TextArea::new((0..40).map(|i| format!("{i:02} line")).collect());
    assert_thumb_at_top(&draw_into(&mut state, 120, 40));
    let Focus::Dialog(d) = &mut state.focus else { panic!("dialog open") };
    d.prompt.move_cursor(tui_textarea::CursorMove::Bottom);
    assert_thumb_at_end(&draw_into(&mut state, 120, 40));
}
