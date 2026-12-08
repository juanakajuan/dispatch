use super::*;
use crate::domain::DraftNumber;
use crate::session::ArchiveId;

fn draft(n: u32) -> SessionKey {
    SessionKey::NewIssue(DraftNumber(n))
}

fn type_text(state: &mut State, text: &str) {
    for c in text.chars() {
        press(state, key(c));
    }
}

fn open_with(text: &str) -> State {
    let (mut state, _) = app();
    press(&mut state, key('n'));
    type_text(&mut state, text);
    state
}

fn error_of(state: &State) -> Option<&str> {
    match &state.focus {
        Focus::NewIssue(d) => d.error.as_deref(),
        _ => panic!("no new-issue dialog is open"),
    }
}

#[test]
fn n_on_the_issues_tab_opens_the_dialog_and_on_another_tab_says_where_it_works() {
    let (mut state, _) = app();
    assert!(press(&mut state, key('n')).is_empty());
    assert!(matches!(state.focus, Focus::NewIssue(_)));

    let (mut state, _) = app();
    press(&mut state, key('2'));
    assert!(press(&mut state, key('n')).is_empty());
    assert!(matches!(state.focus, Focus::List));
    assert_eq!(toast(&state), "Press n on the Issues tab to describe a new issue.");
}

#[test]
fn ctrl_s_starts_a_session_whose_prompt_carries_the_description() {
    let mut state = open_with("dark mode");
    press(&mut state, code(KeyCode::Enter));
    type_text(&mut state, "for the board");
    let cmds = press(&mut state, ctrl('s'));
    let reqs = starts(&cmds);
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].key, draft(1));
    assert_eq!(reqs[0].branch.as_str(), "dispatch/new-issue-1");
    assert_eq!((reqs[0].mode, reqs[0].model.clone(), reqs[0].from.clone()), (Mode::Implement, None, StartFrom::Base));
    assert!(reqs[0].prompt.contains("dark mode\nfor the board"), "{}", reqs[0].prompt);
    assert!(reqs[0].prompt.contains("gh issue create"), "{}", reqs[0].prompt);
    assert!(state.starting.contains(&draft(1)));
    assert!(matches!(state.focus, Focus::List));
    assert_eq!((state.tab, selected_row(&state)), (Tab::Sessions, Some(RowKey::Session(draft(1)))));
    assert_eq!(toast(&state), "Starting Draft 1…");
}

#[test]
fn ctrl_enter_confirms_too() {
    let mut state = open_with("a thing");
    let cmds = press(&mut state, Msg::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL)));
    assert_eq!(starts(&cmds).len(), 1);
}

#[test]
fn an_empty_description_keeps_the_dialog_open_with_an_error_and_starts_nothing() {
    let mut state = open_with("  ");
    press(&mut state, code(KeyCode::Enter));
    let cmds = press(&mut state, ctrl('s'));
    assert!(cmds.is_empty());
    assert_eq!(error_of(&state), Some("The description is empty."));
    assert!(state.starting.is_empty());

    press(&mut state, key('x'));
    assert_eq!(error_of(&state), None, "typing clears the error");
}

#[test]
fn numbering_skips_every_number_a_session_a_start_or_an_archive_uses() {
    let (mut state, _) = app();
    let mut running = session(1, SessionState::Running);
    running.key = draft(1);
    state.sessions.insert(draft(1), running);
    state.starting.insert(draft(2));
    let id = ArchiveId { key: draft(3), at: jiff::Timestamp::from_second(5).expect("time") };
    state.archives.insert(
        id,
        crate::session::archive::Archive {
            id,
            branch: BranchName::parse("dispatch/new-issue-3").expect("branch"),
            harness: crate::config::Harness::Claude,
            mode: Mode::Implement,
            model: None,
            unpushed: 0,
            uncommitted: 0,
        },
    );
    press(&mut state, key('n'));
    type_text(&mut state, "x");
    let cmds = press(&mut state, ctrl('s'));
    assert_eq!(starts(&cmds)[0].key, draft(4));
}

#[test]
fn esc_closes_the_dialog_with_no_command() {
    let mut state = open_with("half a thought");
    assert!(press(&mut state, code(KeyCode::Esc)).is_empty());
    assert!(matches!(state.focus, Focus::List));
    assert!(state.starting.is_empty());
}

#[test]
fn keys_that_are_bound_elsewhere_type_into_the_dialog() {
    let state = open_with("qsn");
    let Focus::NewIssue(d) = &state.focus else { panic!("dialog") };
    assert_eq!(d.text.lines(), ["qsn"]);
}

#[test]
fn o_m_and_a_on_a_new_issue_session_refuse_without_a_command() {
    let (mut state, _) = app();
    let mut s = session(1, SessionState::Exited);
    s.key = draft(1);
    state.sessions.insert(draft(1), s);
    press(&mut state, key('3'));
    assert_eq!(selected_row(&state), Some(RowKey::Session(draft(1))));
    assert!(
        !crate::app::keys::key_bar(&state).iter().any(|h| h.desc == "open on GitHub"),
        "the key bar offers no page to open"
    );

    assert!(press(&mut state, key('o')).is_empty());
    assert_eq!(toast(&state), "A new-issue session has no GitHub page yet.");
    assert!(press(&mut state, key('m')).is_empty());
    assert_eq!(toast(&state), "A new-issue session has no PR.");
}

#[test]
fn a_new_issue_session_with_no_conversation_says_so_instead_of_opening_a_dialog() {
    let (mut state, _) = app();
    let mut s = session(1, SessionState::Exited);
    s.key = draft(1);
    state.sessions.insert(draft(1), s);
    press(&mut state, key('3'));
    press(&mut state, key('a'));
    assert!(matches!(state.focus, Focus::List));
    assert_eq!(toast(&state), "Draft 1 has no conversation to continue. Describe the issue again with n.");
}
