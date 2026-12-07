use super::*;
use crate::app::commands::{CommandPalette, entries, fuzzy_score};

fn palette(state: &State) -> &CommandPalette {
    match &state.focus {
        Focus::Palette(p) => p,
        _ => panic!("the command palette is not open"),
    }
}

fn type_text(state: &mut State, text: &str) {
    for c in text.chars() {
        press(state, key(c));
    }
}

/// The descriptions the palette lists for `query`, in order.
fn listed(state: &State, query: &str) -> Vec<&'static str> {
    entries(state, query).iter().map(|e| e.binding.desc).collect()
}

fn applies(state: &State, desc: &str) -> bool {
    entries(state, "").iter().find(|e| e.binding.desc == desc).expect("listed").applies
}

#[test]
fn colon_and_ctrl_p_open_the_palette_and_esc_closes_it() {
    let (mut state, _) = app();
    assert!(press(&mut state, key(':')).is_empty());
    assert_eq!(palette(&state).query.text(), "");
    press(&mut state, code(KeyCode::Esc));
    assert!(matches!(state.focus, Focus::List));
    press(&mut state, ctrl('p'));
    assert!(matches!(state.focus, Focus::Palette(_)), "ctrl+p opens it too");
    assert!(press(&mut state, key('q')).is_empty(), "q types into the query and does not quit");
    assert_eq!(palette(&state).query.text(), "q");
}

#[test]
fn the_key_bar_still_shows_keys_and_quit() {
    let (state, _) = app();
    assert!(shows(&state, "?", "show keys"));
    assert!(shows(&state, "q", "quit"));
}

#[test]
fn the_fuzzy_match_wants_every_query_char_in_order() {
    assert!(fuzzy_score("start a session", "srt").is_some());
    assert!(fuzzy_score("start a session", "STaS").is_some(), "case is ignored");
    assert!(fuzzy_score("start a session", "tss").is_some());
    assert!(fuzzy_score("start a session", "zz").is_none());
    assert!(fuzzy_score("start a session", "ts s").is_some(), "spaces in the query are skipped");
    let start = fuzzy_score("start a session", "ses").expect("match");
    let inside = fuzzy_score("processes", "ses").expect("match");
    assert!(start > inside, "a match at a word start scores more");
}

#[test]
fn a_typed_query_narrows_the_list_and_puts_the_best_match_first() {
    let (mut state, _) = app();
    let all = listed(&state, "");
    assert!(all.len() > 10, "the empty query lists every action");
    assert!(!all.contains(&"find and run an action"), "the palette does not list itself");
    assert!(!all.contains(&"move down"), "keys that only move are not listed");
    press(&mut state, key(':'));
    type_text(&mut state, "settings");
    let shown = listed(&state, palette(&state).query.text());
    assert_eq!(shown.first(), Some(&"open the settings menu"));
    assert!(shown.len() < all.len());
    assert!(listed(&state, "qqqq").is_empty());
}

#[test]
fn an_action_that_does_not_apply_to_the_row_is_listed_dim_and_last() {
    let (mut state, _) = app();
    assert!(!applies(&state, "stop the session"), "issue #3 has no session");
    assert!(applies(&state, "start a session, or go to the row's session"));
    assert!(applies(&state, "change the sort order"), "an action with no key bar entry always applies");
    let order: Vec<bool> = entries(&state, "").iter().map(|e| e.applies).collect();
    assert!(order.windows(2).all(|w| w[0] >= w[1]), "the ones that apply come first: {order:?}");
    state.sessions.insert(issue_key(3), session(3, SessionState::Running));
    assert!(applies(&state, "stop the session"), "the same When rule as the key bar");
}

#[test]
fn enter_runs_the_selected_action_as_its_key_would() {
    let (mut by_key, _) = app();
    press(&mut by_key, key('s'));
    let (mut state, _) = app();
    press(&mut state, key(':'));
    type_text(&mut state, "start a session");
    press(&mut state, code(KeyCode::Enter));
    assert!(matches!(state.focus, Focus::Dialog(_)), "s on an issue opens the start dialog");
    assert_eq!(dialog(&state).key, dialog(&by_key).key);
    assert_eq!(dialog(&state).key, issue_key(3));
}

#[test]
fn enter_with_no_match_does_nothing() {
    let (mut state, _) = app();
    press(&mut state, key(':'));
    type_text(&mut state, "qqqq");
    assert!(press(&mut state, code(KeyCode::Enter)).is_empty());
    assert!(matches!(state.focus, Focus::Palette(_)));
}

#[test]
fn down_and_up_move_the_selection_within_the_list() {
    let (mut state, _) = app();
    press(&mut state, key(':'));
    press(&mut state, code(KeyCode::Up));
    assert_eq!(palette(&state).at, 0, "up stops at the top");
    press(&mut state, code(KeyCode::Down));
    press(&mut state, ctrl('n'));
    assert_eq!(palette(&state).at, 2);
    press(&mut state, ctrl('p'));
    assert_eq!(palette(&state).at, 1, "ctrl+p moves up in the open palette");
    let second = entries(&state, "")[1].binding.action;
    let third = entries(&state, "")[2].binding.action;
    assert_ne!(second, third);
    press(&mut state, key('x'));
    assert_eq!(palette(&state).at, 0, "a typed char selects the best match again");
    let count = entries(&state, "").len();
    press(&mut state, code(KeyCode::Backspace));
    for _ in 0..count + 3 {
        press(&mut state, code(KeyCode::Down));
    }
    assert_eq!(palette(&state).at, count - 1, "down stops at the bottom");
}

#[test]
fn the_last_action_run_from_the_palette_lists_first() {
    let (mut state, _) = app();
    let first = listed(&state, "")[0];
    press(&mut state, key(':'));
    type_text(&mut state, "sort order");
    press(&mut state, code(KeyCode::Enter));
    assert!(matches!(state.focus, Focus::List));
    assert_ne!(first, "change the sort order");
    assert_eq!(listed(&state, "")[0], "change the sort order");
    press(&mut state, key(':'));
    type_text(&mut state, "settings menu");
    press(&mut state, code(KeyCode::Enter));
    press(&mut state, code(KeyCode::Esc));
    assert_eq!(listed(&state, "")[..2], ["open the settings menu", "change the sort order"]);
}

#[test]
fn a_click_on_a_palette_entry_runs_its_action() {
    let (mut state, now) = with_target(HitTarget::Binding(Action::Settings));
    press(&mut state, key(':'));
    press(&mut state, click(0, 0, now));
    assert!(matches!(state.focus, Focus::Settings(_)));
    assert_eq!(state.recent, vec![Action::Settings]);
}
