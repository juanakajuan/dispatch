use super::*;
use crate::app::commands::entries;

fn open(state: &mut State, query: &str) {
    send(state, KeyCode::Char(':'));
    for c in query.chars() {
        send(state, KeyCode::Char(c));
    }
}

/// The foreground of the first cell of `needle` on the drawn screen.
fn fg_of(buf: &Buffer, needle: &str) -> Color {
    let (x, y) = find(&text(buf), needle);
    buf[(x, y)].fg
}

#[test]
fn the_palette_shows_the_query_and_each_action_with_its_keys() {
    let mut state = full_state();
    open(&mut state, "");
    let screen = draw_into(&mut state, 100, 50);
    for want in [
        " Actions ",
        "› type to find an action",
        ",         open the settings menu",
        "enter to run · down/up to move · esc to close",
    ] {
        assert!(screen.contains(want), "{want:?} in\n{screen}");
    }
    assert!(!screen.contains("find and run an action"), "the palette does not list itself\n{screen}");
}

#[test]
fn a_typed_query_narrows_the_drawn_list() {
    let mut state = full_state();
    open(&mut state, "diff");
    let screen = draw_into(&mut state, 100, 50);
    assert!(screen.contains("› diff"), "{screen}");
    assert!(
        screen.contains("› d         show the diff of the session's worktree"),
        "the best match is selected\n{screen}"
    );
    assert!(!screen.contains("open the settings menu"), "{screen}");
    let mut state = full_state();
    open(&mut state, "qqqq");
    let screen = draw_into(&mut state, 100, 50);
    assert!(screen.contains("No action matches."), "{screen}");
}

#[test]
fn an_action_that_does_not_apply_is_dim() {
    let mut state = full_state();
    open(&mut state, "");
    let buf = frame(&mut state, 100, 50);
    assert_eq!(fg_of(&buf, "restore an archived session"), palette::GRAY, "#3 is not archived");
    assert_eq!(fg_of(&buf, "open the settings menu"), palette::FG);
}

#[test]
fn a_click_on_a_drawn_entry_runs_it_and_esc_closes() {
    let mut state = full_state();
    open(&mut state, "");
    let screen = draw_into(&mut state, 100, 50);
    assert_clickable(&state, &screen, "esc ✕", HitTarget::Key(Key::Code(KeyCode::Esc)));
    let (x, y) = find(&screen, "esc ✕");
    click_at(&mut state, x + 1, y);
    assert!(matches!(state.focus, Focus::List), "esc ✕ closes the palette");
    open(&mut state, "");
    let screen = draw_into(&mut state, 100, 50);
    let (x, y) = find(&screen, "open the settings menu");
    click_at(&mut state, x, y);
    assert!(matches!(state.focus, app::Focus::Settings(_)), "the click ran the action");
}

#[test]
fn a_short_terminal_scrolls_the_list_to_the_selection() {
    let mut state = full_state();
    open(&mut state, "");
    let count = entries(&state, "").len();
    for _ in 0..count {
        send(&mut state, KeyCode::Down);
    }
    let screen = draw_into(&mut state, 100, 16);
    let last = entries(&state, "").last().expect("an entry").binding.desc;
    let line = screen.lines().find(|l| l.contains(last)).unwrap_or_else(|| panic!("{last:?} in\n{screen}"));
    assert!(line.contains('›'), "the selected last entry is marked\n{screen}");
    let targets = state.hits.targets.iter().filter(|(_, t)| matches!(t, HitTarget::Binding(_))).count();
    assert!(targets > 0 && targets < count, "only the drawn entries are targets");
}
