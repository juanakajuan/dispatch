use super::*;
use crate::domain::{DraftNumber, SessionKey};

fn open_new_issue(state: &mut State) {
    send(state, KeyCode::Char('n'));
}

#[test]
fn the_dialog_shows_its_title_the_typed_text_the_buttons_and_the_hints() {
    let mut state = full_state();
    open_new_issue(&mut state);
    for c in "dark mode".chars() {
        send(&mut state, KeyCode::Char(c));
    }
    send(&mut state, KeyCode::Enter);
    for c in "for the board".chars() {
        send(&mut state, KeyCode::Char(c));
    }
    let screen = text(&render(&state, 120, 30));
    for want in [
        "Describe the issue",
        "dark mode",
        "for the board",
        "[ Start ]  [ Cancel ]",
        "ctrl+s to create · esc to cancel",
    ] {
        assert!(screen.contains(want), "missing {want:?} in\n{screen}");
    }
}

#[test]
fn an_empty_description_shows_its_error_in_the_dialog() {
    let mut state = full_state();
    open_new_issue(&mut state);
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).expect("terminal");
    let mut hits = HitMap::default();
    terminal.draw(|f| hits = draw(f, &state)).expect("draw");
    assert!(hits.targets.iter().any(|(_, t)| *t == HitTarget::Key(Key::Ctrl('s'))), "the Start button is clickable");
    let _ = app::update(&mut state, Msg::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)));
    let screen = text(&render(&state, 120, 30));
    assert!(screen.contains("The description is empty."), "{screen}");
}

#[test]
fn a_new_issue_session_row_shows_its_draft_and_a_fixed_title() {
    let mut state = full_state();
    let key = SessionKey::NewIssue(DraftNumber(1));
    state.sessions.insert(
        key,
        Session {
            key,
            branch: BranchName::parse("dispatch/new-issue-1").expect("branch"),
            checkout: crate::session::Checkout::SessionBranch,
            worktree: WorktreePath::planned(PathBuf::from("/w/orbit-new-1")),
            harness: crate::config::Harness::Claude,
            mode: crate::domain::Mode::Implement,
            model: None,
            state: SessionState::Running,
        },
    );
    send(&mut state, KeyCode::Char('3'));
    let screen = text(&render(&state, 120, 30));
    assert!(screen.contains("Draft 1 New issue"), "{screen}");
}

fn type_text(state: &mut State, s: &str) {
    for c in s.chars() {
        send(state, KeyCode::Char(c));
    }
}

#[test]
fn a_long_line_wraps_inside_the_field_and_its_start_stays_in_view() {
    let mut state = full_state();
    open_new_issue(&mut state);
    let words: Vec<String> = (1..=30).map(|n| format!("word{n:02}")).collect();
    type_text(&mut state, &words.join(" "));
    let screen = text(&render(&state, 120, 30));
    for want in &words {
        assert!(screen.contains(want.as_str()), "every word stays in view, missing {want:?} in\n{screen}");
    }
    let rows_with_words = screen.lines().filter(|l| l.contains("word")).count();
    assert!(rows_with_words >= 3, "the line wraps onto more rows:\n{screen}");
    let Focus::NewIssue(d) = &state.focus else { panic!("dialog open") };
    assert_eq!(d.text.lines(), [words.join(" ")], "wrapping adds no newlines to the text");
}

#[test]
fn text_taller_than_the_field_scrolls_down_to_keep_the_cursor_in_view() {
    let mut state = full_state();
    open_new_issue(&mut state);
    for n in 1..=20 {
        type_text(&mut state, &format!("line{n:02}"));
        send(&mut state, KeyCode::Enter);
    }
    type_text(&mut state, "last words");
    let screen = text(&render(&state, 120, 30));
    assert!(screen.contains("last words"), "{screen}");
    assert!(!screen.contains("line01"), "the first lines scroll out of view:\n{screen}");
}
