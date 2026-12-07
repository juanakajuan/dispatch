use super::*;

#[test]
fn a_needs_you_row_shows_how_long_it_has_waited_and_a_running_row_does_not() {
    let mut state = full_state();
    state.issues.items[0].title = "Retry queue".to_string();
    let waited_since = Instant::now().checked_sub(Duration::from_mins(14)).expect("an instant 14 minutes back");
    state.waiting_since.insert(issue_key(3), waited_since);
    send(&mut state, KeyCode::Char('3'));
    let screen = text(&render(&state, 100, 30));
    assert!(screen.contains("needs you 14m"), "{screen}");

    state.sessions.get_mut(&issue_key(3)).expect("session").state = SessionState::Running;
    state.waiting_since.clear();
    let screen = text(&render(&state, 100, 30));
    let row = screen.lines().find(|l| l.contains("#3")).expect("the row");
    assert!(!row.contains("needs you"), "{screen}");
}
