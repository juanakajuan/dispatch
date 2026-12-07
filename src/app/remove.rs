use super::State;
use super::feed::observe_now;
use super::list::{RowKey, current_session, jump_to, pr_for_session, selected_row};
use super::merge::Armed;
use super::msg::{Cmd, Job, WriteJob};
use super::sessions::no_session;
use super::toast;
use crate::domain::{CommitOid, PrState, SessionKey};
use crate::session::error::SessionError;
use crate::session::{ArchiveId, CleanReport, RemoveOutcome, RemoveRefusal, RemoveTarget, Session, SessionState};

/// Safe to remove: Claude is not working in it, or its PR is merged, so the
/// work is done and the job closes the window.
fn is_removable(state: &State, session: &Session) -> bool {
    session.state == SessionState::Exited || merged_pr(state, session).is_some()
}

/// The selected session can be removed. Drives the key bar entry.
pub(super) fn removable(state: &State) -> bool {
    current_session(state).is_some_and(|s| is_removable(state, s))
}

fn merged_pr<'a>(state: &'a State, session: &Session) -> Option<&'a crate::domain::PullRequest> {
    pr_for_session(state, session).filter(|pr| pr.state == PrState::Merged)
}

fn merged_head(state: &State, session: &Session) -> Option<CommitOid> {
    merged_pr(state, session).map(|pr| pr.head_oid.clone())
}

fn remove_target(state: &State, session: &Session) -> RemoveTarget {
    RemoveTarget { key: session.key, merged_head: merged_head(state, session) }
}

fn merged_targets(state: &State) -> Vec<RemoveTarget> {
    state
        .sessions
        .values()
        .filter_map(|s| merged_head(state, s).map(|head| RemoveTarget { key: s.key, merged_head: Some(head) }))
        .collect()
}

pub(super) fn has_merged_sessions(state: &State) -> bool {
    state.sessions.values().any(|s| merged_pr(state, s).is_some())
}

fn merged_sessions_count(n: usize) -> String {
    if n == 1 { "1 merged session".to_string() } else { format!("{n} merged sessions") }
}

/// `D`: the first press arms, the next press on the same session removes. The
/// job checks the worktree again before it removes anything.
pub(super) fn remove_key(state: &mut State, armed: Option<&Armed>) -> Vec<Cmd> {
    let Some(session) = current_session(state) else {
        no_session(state);
        return Vec::new();
    };
    let key = session.key;
    if !is_removable(state, session) {
        toast::info(state, format!("{key} is still running. Press x to stop it first."));
        return Vec::new();
    }
    if armed != Some(&Armed::Remove(key)) {
        state.armed = Some(Armed::Remove(key));
        toast::info(state, format!("Press D again to remove {key}'s worktree and branch."));
        return Vec::new();
    }
    let target = remove_target(state, session);
    toast::info(state, format!("Removing {key}…"));
    vec![Cmd::Job(Job::Write(WriteJob::Remove(target)))]
}

pub(super) fn clean_key(state: &mut State, armed: Option<&Armed>) -> Vec<Cmd> {
    let targets = merged_targets(state);
    if targets.is_empty() {
        toast::info(state, "No merged sessions to clean.".to_string());
        return Vec::new();
    }
    let issues: Vec<SessionKey> = targets.iter().map(|t| t.key).collect();
    let label = merged_sessions_count(issues.len());
    if !matches!(armed, Some(Armed::Clean(a)) if *a == issues) {
        state.armed = Some(Armed::Clean(issues));
        toast::info(state, format!("Press c again to remove {label}."));
        return Vec::new();
    }
    toast::info(state, format!("Removing {label}…"));
    vec![Cmd::Job(Job::Write(WriteJob::Clean(targets)))]
}

fn refusal_sentence(key: SessionKey, why: RemoveRefusal) -> String {
    match why {
        RemoveRefusal::Uncommitted => {
            format!("{key} has changes that are not committed. Commit or drop them, then press D again.")
        }
        RemoveRefusal::Unpushed(n) if n.get() == 1 => {
            format!("{key} has 1 commit that is not pushed. Push it, then press D again.")
        }
        RemoveRefusal::Unpushed(n) => {
            format!("{key} has {n} commits that are not pushed. Push them, then press D again.")
        }
    }
}

pub(super) fn removed(state: &mut State, key: SessionKey, result: Result<RemoveOutcome, SessionError>) -> Vec<Cmd> {
    match result {
        Ok(RemoveOutcome::Removed) => toast::info(state, format!("Removed {key}'s worktree and branch.")),
        Ok(RemoveOutcome::Archived(_)) => toast::info(
            state,
            format!(
                "Removed {key}'s worktree and branch, and archived its unsaved work. \
                 Filter with state:archived and press u to restore it."
            ),
        ),
        Ok(RemoveOutcome::Refused(why)) => toast::info(state, refusal_sentence(key, why)),
        Err(e) => toast::error(state, toast::failed(format!("Removing {key}"), e)),
    }
    observe_now(state)
}

pub(super) fn short_refusal(why: RemoveRefusal) -> String {
    match why {
        RemoveRefusal::Uncommitted => "uncommitted changes".to_string(),
        RemoveRefusal::Unpushed(n) if n.get() == 1 => "1 unpushed commit".to_string(),
        RemoveRefusal::Unpushed(n) => format!("{n} unpushed commits"),
    }
}

fn format_clean_report(report: &CleanReport) -> String {
    let skipped_details =
        report.skipped.iter().map(|(i, why)| format!("{i} ({})", short_refusal(*why))).collect::<Vec<_>>().join(", ");
    let failed_details = report.failed.iter().map(|(i, e)| format!("{i} ({e})")).collect::<Vec<_>>().join(", ");
    match (report.removed.len(), report.skipped.len(), report.failed.len()) {
        (0, 0, 0) => "No merged sessions to clean.".to_string(),
        (r, 0, 0) => format!("Removed {}.", merged_sessions_count(r)),
        (0, s, 0) => format!("Skipped {}: {skipped_details}.", merged_sessions_count(s)),
        (0, 0, f) => toast::failed(format!("Removing {}", merged_sessions_count(f)), failed_details),
        (r, s, f) => {
            let mut parts = Vec::new();
            if r > 0 {
                parts.push(format!("Removed {}", merged_sessions_count(r)));
            }
            if s > 0 {
                parts.push(format!("Skipped {s}: {skipped_details}"));
            }
            if f > 0 {
                parts.push(format!("Removing {f} failed: {failed_details}"));
            }
            format!("{}.", parts.join(". "))
        }
    }
}

pub(super) fn cleaned(state: &mut State, report: &CleanReport) -> Vec<Cmd> {
    let msg = format_clean_report(report);
    if report.failed.is_empty() {
        toast::info(state, msg);
    } else {
        toast::error(state, msg);
    }
    observe_now(state)
}

/// The selected archive row, which `u` restores.
fn selected_archive(state: &State) -> Option<ArchiveId> {
    match selected_row(state)? {
        RowKey::Archive(id) => Some(id),
        RowKey::Issue(_) | RowKey::Pr(_) | RowKey::Session(_) => None,
    }
}

pub(super) fn restorable(state: &State) -> bool {
    selected_archive(state).is_some()
}

/// `u` on an archive row. The job checks again that nothing is in the way.
pub(super) fn restore_key(state: &mut State) -> Vec<Cmd> {
    let Some(id) = selected_archive(state) else {
        toast::info(
            state,
            "Only an archived session can be restored. Filter with state:archived to list them.".to_string(),
        );
        return Vec::new();
    };
    toast::info(state, format!("Restoring {}…", id.key));
    vec![Cmd::Job(Job::Write(WriteJob::Restore(id)))]
}

pub(super) fn restored(state: &mut State, id: ArchiveId, result: Result<Session, SessionError>) -> Vec<Cmd> {
    let key = id.key;
    match result {
        Ok(session) => {
            state.archives.remove(&id);
            state.sessions.insert(key, session);
            jump_to(state, RowKey::Session(key));
            toast::info(state, format!("Restored {key}. Press a to resume it."));
        }
        Err(e) => toast::error(state, toast::failed(format!("Restoring {key}"), e)),
    }
    observe_now(state)
}

pub(super) fn archives_pruned(state: &mut State, result: Result<Vec<ArchiveId>, SessionError>) -> Vec<Cmd> {
    match result {
        Ok(gone) => {
            for id in gone {
                state.archives.remove(&id);
            }
        }
        Err(e) => toast::error(state, toast::failed("Deleting old archives", e)),
    }
    Vec::new()
}
