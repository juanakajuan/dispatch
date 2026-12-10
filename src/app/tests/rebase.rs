use super::*;
use crate::config::Harness;
use crate::session::Push;
use crate::session::Work;
use crate::transcript::Transcript;

fn work(behind: u32) -> Work {
    Work { commits: 1, behind, uncommitted: 0, push: Push::NotPushed }
}

fn behind(state: &mut State, n: u32, session_state: SessionState, behind_by: u32) {
    state.sessions.insert(issue_key(n), session(n, session_state));
    state.work.insert(issue_key(n), work(behind_by));
}

#[test]
fn r_asks_a_live_behind_session_once_to_rebase_and_the_toasts_say_so() {
    let (mut state, _) = app();
    behind(&mut state, 3, SessionState::Running, 2);
    let cmds = press(&mut state, key('R'));
    let [Cmd::Job(Job::Write(WriteJob::Send { key: k, kind: SendKind::Rebase, text }))] = cmds.as_slice() else {
        panic!("one send")
    };
    assert_eq!(*k, issue_key(3));
    assert!(text.starts_with("This branch is 2 commits behind origin/main. Run git fetch origin, then rebase"));
    assert!(text.ends_with("push it again with git push --force-with-lease."));
    assert_eq!(toast(&state), "Asking #3's agent to rebase onto origin/main…");

    press(&mut state, Msg::Sent { key: issue_key(3), kind: SendKind::Rebase, result: Ok(()) });
    assert_eq!(toast(&state), "Asked #3's agent to rebase onto origin/main.");
    press(&mut state, Msg::Sent { key: issue_key(3), kind: SendKind::Rebase, result: Err(git_error("boom")) });
    assert!(toast(&state).starts_with("Sending the rebase request to #3 failed"), "{}", toast(&state));
}

#[test]
fn the_prompt_says_one_commit_for_one() {
    let (mut state, _) = app();
    behind(&mut state, 3, SessionState::Running, 1);
    let cmds = press(&mut state, key('R'));
    let [Cmd::Job(Job::Write(WriteJob::Send { text, .. }))] = cmds.as_slice() else { panic!("one send") };
    assert!(text.starts_with("This branch is 1 commit behind origin/main."), "{text}");
}

#[test]
fn r_resumes_an_exited_behind_session_with_the_prompt() {
    let (mut state, _) = app();
    behind(&mut state, 3, SessionState::Exited, 4);
    state.transcripts.insert(issue_key(3), Transcript { said: None, active_at: jiff::Timestamp::UNIX_EPOCH });
    let cmds = press(&mut state, key('R'));
    let [Cmd::Job(Job::Write(WriteJob::Resume(k, _, Some(text))))] = cmds.as_slice() else {
        panic!("one resume with a prompt")
    };
    assert_eq!(*k, issue_key(3));
    assert!(text.contains("4 commits behind origin/main"));

    press(&mut state, Msg::Resumed { key: issue_key(3), kind: ResumeKind::Rebase, result: Ok(()) });
    assert_eq!(toast(&state), "Resumed #3 and asked its agent to rebase onto origin/main.");
    press(&mut state, Msg::Resumed { key: issue_key(3), kind: ResumeKind::Plain, result: Ok(()) });
    assert_eq!(toast(&state), "Resumed #3. Press a to attach.");
}

#[test]
fn r_on_a_claude_session_with_no_conversation_offers_to_start_it_again() {
    let (mut state, _) = app();
    behind(&mut state, 3, SessionState::Exited, 4);
    let cmds = press(&mut state, key('R'));
    assert!(cmds.is_empty());
    assert_eq!(toast(&state), "#3 has no conversation to continue. Start it again.");
    assert!(matches!(state.focus, Focus::Dialog(_)));
}

#[test]
fn r_resumes_a_codex_session_with_no_transcript() {
    let (mut state, _) = app();
    behind(&mut state, 3, SessionState::Exited, 4);
    state.sessions.get_mut(&issue_key(3)).expect("session").harness = Harness::Codex;
    let cmds = press(&mut state, key('R'));
    assert!(matches!(cmds.as_slice(), [Cmd::Job(Job::Write(WriteJob::Resume(_, _, Some(_))))]));
}

#[test]
fn r_on_a_session_that_is_not_behind_does_nothing_but_say_so() {
    let (mut state, _) = app();
    state.sessions.insert(issue_key(3), session(3, SessionState::Running));
    assert!(press(&mut state, key('R')).is_empty(), "no work read yet");
    assert_eq!(toast(&state), "#3 is not behind origin/main.");
    state.work.insert(issue_key(3), work(0));
    assert!(press(&mut state, key('R')).is_empty());
    assert_eq!(toast(&state), "#3 is not behind origin/main.");
}

#[test]
fn r_on_a_row_with_no_session_says_so() {
    let (mut state, _) = app();
    assert!(press(&mut state, key('R')).is_empty());
    assert_eq!(toast(&state), "No session for this issue. Press s to start one.");
}

#[test]
fn the_key_bar_offers_r_only_when_the_session_is_behind() {
    let (mut state, _) = app();
    assert!(!shows(&state, "R", "rebase"));
    state.sessions.insert(issue_key(3), session(3, SessionState::Running));
    state.work.insert(issue_key(3), work(0));
    assert!(!shows(&state, "R", "rebase"));
    state.work.insert(issue_key(3), work(1));
    assert!(shows(&state, "R", "rebase"));
}
