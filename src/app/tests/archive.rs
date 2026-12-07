use super::*;
use crate::app::toast::Level;
use crate::session::archive::Archive;
use crate::session::{ArchiveId, RemoveOutcome};

fn archive_id(n: u32, second: i64) -> ArchiveId {
    ArchiveId { key: issue_key(n), at: jiff::Timestamp::from_second(second).expect("time") }
}

fn archive(n: u32, second: i64) -> Archive {
    Archive {
        id: archive_id(n, second),
        branch: BranchName::parse(&format!("fix/{n}-x")).expect("branch"),
        harness: crate::config::Harness::Codex,
        mode: crate::domain::Mode::PlanFirst,
        model: None,
        unpushed: 2,
        uncommitted: 1,
    }
}

/// The Sessions tab with an exited #3 and two archives: #2 and an older #3.
fn with_archives() -> State {
    let (mut state, _) = app();
    state.sessions.insert(issue_key(3), session(3, SessionState::Exited));
    for a in [archive(2, 200), archive(3, 100)] {
        state.archives.insert(a.id, a);
    }
    press(&mut state, key('3'));
    state
}

fn restores(cmds: &[Cmd]) -> Vec<ArchiveId> {
    cmds.iter()
        .filter_map(|c| match c {
            Cmd::Job(Job::Write(WriteJob::Restore(id))) => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn archives_are_hidden_until_the_filter_asks_for_state_archived() {
    let mut state = with_archives();
    assert_eq!(visible_rows(&state), [RowKey::Session(issue_key(3))]);
    state.filter_mut().set("-state:exited");
    assert_eq!(visible_rows(&state), [], "only state:archived shows archives");
    state.filter_mut().set("state:archived");
    assert_eq!(
        visible_rows(&state),
        [RowKey::Archive(archive_id(2, 200)), RowKey::Archive(archive_id(3, 100))],
        "newest first"
    );
    assert!(visible_rows(&state).iter().all(|k| group_of(&state, *k) == Group::Session(SessionGroup::Archived)));
    state.filter_mut().set("state:archived retry");
    assert_eq!(visible_rows(&state), [RowKey::Archive(archive_id(3, 100))], "text matches the issue title");
}

#[test]
fn u_on_an_archive_row_restores_it() {
    let mut state = with_archives();
    state.filter_mut().set("state:archived");
    press(&mut state, key('j'));
    assert!(shows(&state, "u", "restore"));
    assert!(!shows(&state, "a", "resume"));
    assert_eq!(restores(&press(&mut state, key('u'))), [archive_id(3, 100)]);
    assert_eq!(toast(&state), "Restoring #3…");
}

#[test]
fn u_on_a_session_says_what_it_restores() {
    let mut state = with_archives();
    assert!(!shows(&state, "u", "restore"));
    assert!(press(&mut state, key('u')).is_empty());
    assert_eq!(toast(&state), "Only an archived session can be restored. Filter with state:archived to list them.");
}

#[test]
fn session_keys_on_an_archive_row_point_to_u() {
    for c in ['a', 'x', 'd', 'D', '!', 't', 'i'] {
        let mut state = with_archives();
        state.filter_mut().set("state:archived");
        let cmds = press(&mut state, key(c));
        assert!(restores(&cmds).is_empty() && !cmds.iter().any(|c| matches!(c, Cmd::Job(Job::Write(_)))), "{c}");
        assert_eq!(toast(&state), "#2 is archived. Press u to restore it.", "{c}");
    }
}

#[test]
fn a_restore_lists_the_session_selects_it_and_drops_the_archive() {
    let mut state = with_archives();
    state.sessions.clear();
    state.filter_mut().set("state:archived");
    let id = archive_id(2, 200);
    let cmds = press(&mut state, Msg::Restored { id, result: Ok(session(2, SessionState::Exited)) });
    assert_eq!(toast(&state), "Restored #2. Press a to resume it.");
    assert!(!state.archives.contains_key(&id));
    assert_eq!(selected_row(&state), Some(RowKey::Session(issue_key(2))));
    assert_eq!(state.filter(), "", "the filter that hid the session is cleared");
    assert!(matches!(cmds.as_slice(), [Cmd::Job(Job::Read(ReadJob::ObserveSessions))]));
}

#[test]
fn a_failed_restore_keeps_the_archive_and_says_why() {
    let mut state = with_archives();
    let id = archive_id(3, 100);
    let conflict = crate::session::error::RestoreConflict::SessionExists(issue_key(3));
    press(&mut state, Msg::Restored { id, result: Err(SessionError::Restore(conflict)) });
    assert_eq!(toast(&state), "Restoring #3 failed: #3 already has a session. Remove it first.");
    assert_eq!(state.toast.as_ref().map(Toast::level), Some(Level::Error));
    assert!(state.archives.contains_key(&id));
}

#[test]
fn an_archived_remove_says_how_to_restore() {
    let (mut state, _) = app();
    let result = Ok(RemoveOutcome::Archived(archive_id(3, 100)));
    press(&mut state, Msg::Removed { key: issue_key(3), result });
    assert_eq!(
        toast(&state),
        "Removed #3's worktree and branch, and archived its unsaved work. \
         Filter with state:archived and press u to restore it."
    );
}

#[test]
fn the_start_deletes_old_archives_and_a_failure_says_so() {
    let (_, cmds) = init(Instant::now(), Config::default(), Context::default());
    assert!(cmds.iter().any(|c| matches!(c, Cmd::Job(Job::Write(WriteJob::PruneArchives(14))))));

    let mut state = with_archives();
    press(&mut state, Msg::ArchivesPruned(Ok(vec![archive_id(3, 100)])));
    assert_eq!(state.archives.keys().copied().collect::<Vec<_>>(), [archive_id(2, 200)]);
    let err = SessionError::Git(crate::proc::fake::fail("git", 128, "fatal: bad ref"));
    press(&mut state, Msg::ArchivesPruned(Err(err)));
    assert_eq!(toast(&state), "Deleting old archives failed: git failed with code 128: fatal: bad ref.");
}

#[test]
fn an_observation_replaces_the_archives() {
    let mut state = with_archives();
    let fresh = archive(5, 300);
    let archives = [(fresh.id, fresh.clone())].into_iter().collect();
    let observation = Observation {
        sessions: state.sessions.clone(),
        transcripts: BTreeMap::new(),
        work: crate::session::Works::new(),
        archives,
    };
    press(&mut state, Msg::Observed { result: Ok(observation), at: Instant::now() });
    assert_eq!(state.archives.keys().copied().collect::<Vec<_>>(), [fresh.id]);
}
