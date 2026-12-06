//! `D` on a session with work that no remote has, then a restore, against a
//! real git repository. Only tmux is faked, and it has no windows.

use super::workspace;
use crate::config::Harness;
use crate::domain::{Mode, SessionKey};
use crate::proc::{self, fake};
use crate::session::error::{RestoreConflict, SessionError};
use crate::session::{ArchiveId, Checkout, RemoveOutcome, RemoveTarget, SessionState, Workspace};
use crate::testutil::{issue_key, temp_dir};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    let setup = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    proc::run("git", setup.iter().chain(args), dir).unwrap_or_else(|e| panic!("git {args:?} in {}: {e}", dir.display()))
}

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).expect("write");
}

/// Every file of the worktree but `.git`, with its text.
fn files(dir: &Path) -> BTreeMap<String, String> {
    std::fs::read_dir(dir)
        .expect("read dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name != ".git")
        .map(|name| {
            let text = std::fs::read_to_string(dir.join(&name)).expect("read");
            (name, text)
        })
        .collect()
}

/// `orbit` with `main` pushed to a bare origin, and a session for #142 on
/// `fix/142-x`: two commits that are on no remote, a changed file, a
/// deleted file, and an untracked file. It runs Codex and planned first.
fn session_with_unsaved_work(name: &str) -> (Workspace, PathBuf) {
    let base = temp_dir(name);
    let ws = workspace(&base);
    fake::install(|_| Ok(String::new()));
    fake::run_for_real(&["git"]);
    let root = base.join("orbit");
    git(&base, &["init", "--quiet", "--bare", "origin.git"]);
    git(&root, &["init", "--quiet", "--initial-branch=main"]);
    write(&root, "kept.txt", "kept\n");
    write(&root, "gone.txt", "gone\n");
    git(&root, &["add", "--all"]);
    git(&root, &["commit", "--quiet", "--message=base"]);
    git(&root, &["remote", "add", "origin", &base.join("origin.git").to_string_lossy()]);
    git(&root, &["push", "--quiet", "origin", "main"]);
    let dir = root.join(".claude/worktrees/142");
    git(&root, &["worktree", "add", "--quiet", "-b", "fix/142-x", &dir.to_string_lossy()]);
    for (key, value) in [("issue", "142"), ("harness", "codex"), ("mode", "plan")] {
        git(&root, &["config", &format!("branch.fix/142-x.dispatch-{key}"), value]);
    }
    for n in 1..=2 {
        write(&dir, &format!("commit{n}.txt"), "committed\n");
        git(&dir, &["add", "--all"]);
        git(&dir, &["commit", "--quiet", &format!("--message=work {n}")]);
    }
    write(&dir, "kept.txt", "changed\n");
    std::fs::remove_file(dir.join("gone.txt")).expect("rm");
    write(&dir, "new.txt", "untracked\n");
    (ws, base)
}

fn status(dir: &Path) -> String {
    git(dir, &["status", "--porcelain"])
}

#[test]
fn a_restore_brings_back_the_commits_the_uncommitted_files_and_the_markers() {
    let (ws, base) = session_with_unsaved_work("archive-roundtrip");
    let dir = base.join("orbit/.claude/worktrees/142");
    let tip = git(&dir, &["rev-parse", "HEAD"]);
    let (before, porcelain) = (files(&dir), status(&dir));

    let got = ws.remove(&RemoveTarget { key: issue_key(142), merged_head: None }).expect("removed");
    let RemoveOutcome::Archived(id) = got else { panic!("archived, got {got:?}") };
    assert!(!dir.exists());
    assert_eq!(git(&base.join("orbit"), &["branch", "--list", "fix/142-x"]), "");
    let archives = ws.archives().expect("listed");
    let archive = &archives[&id];
    assert_eq!(archive.branch.as_str(), "fix/142-x");
    assert_eq!((archive.harness, archive.mode), (Harness::Codex, Mode::PlanFirst));
    assert_eq!((archive.unpushed, archive.uncommitted), (2, 3));
    assert!(ws.observe().expect("observed").is_empty());

    let session = ws.restore(id).expect("restored");
    assert_eq!(session.key, issue_key(142));
    assert_eq!((session.harness, session.mode), (Harness::Codex, Mode::PlanFirst));
    assert_eq!((session.state, session.checkout), (SessionState::Exited, Checkout::SessionBranch));
    assert_eq!(session.worktree.as_path(), dir);
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), tip);
    assert_eq!(files(&dir), before);
    assert_eq!(status(&dir), porcelain);
    assert!(ws.archives().expect("listed").is_empty(), "a restore deletes its archive");
}

#[test]
fn a_restore_refuses_a_branch_that_exists_and_keeps_the_archive() {
    let (ws, base) = session_with_unsaved_work("archive-branch-exists");
    let root = base.join("orbit");
    let RemoveOutcome::Archived(id) =
        ws.remove(&RemoveTarget { key: issue_key(142), merged_head: None }).expect("removed")
    else {
        panic!("archived");
    };
    git(&root, &["branch", "fix/142-x", "main"]);
    let err = ws.restore(id).expect_err("the branch is in the way");
    let branch = crate::domain::BranchName::parse("fix/142-x").expect("branch");
    assert_eq!(err, SessionError::Restore(RestoreConflict::BranchExists(branch)));
    assert!(!root.join(".claude/worktrees/142").exists());
    assert!(ws.archives().expect("listed").contains_key(&id));

    git(&root, &["branch", "--delete", "fix/142-x"]);
    ws.restore(id).expect("restored once the branch is gone");
    let err = ws.restore(id).expect_err("restored already");
    assert_eq!(err, SessionError::NoArchive(id));
}

#[test]
fn a_clean_pushed_session_leaves_no_archive() {
    let (ws, base) = session_with_unsaved_work("archive-nothing-to-keep");
    let dir = base.join("orbit/.claude/worktrees/142");
    git(&dir, &["add", "--all"]);
    git(&dir, &["commit", "--quiet", "--message=all"]);
    git(&dir, &["push", "--quiet", "origin", "fix/142-x"]);
    let got = ws.remove(&RemoveTarget { key: issue_key(142), merged_head: None }).expect("removed");
    assert_eq!(got, RemoveOutcome::Removed);
    assert!(ws.archives().expect("listed").is_empty());
}

#[test]
fn archives_older_than_archive_days_are_deleted() {
    let (ws, base) = session_with_unsaved_work("archive-prune");
    let root = base.join("orbit");
    let RemoveOutcome::Archived(fresh) =
        ws.remove(&RemoveTarget { key: issue_key(142), merged_head: None }).expect("removed")
    else {
        panic!("archived");
    };
    let fresh_ref = format!("refs/dispatch/archive/142/{}", fresh.at.as_second());
    let old = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * 15);
    let old_ref = format!("refs/dispatch/archive/7/{}", old.as_second());
    git(&root, &["update-ref", &old_ref, &fresh_ref]);
    assert_eq!(ws.archives().expect("listed").len(), 2);

    let gone = ws.prune_archives(14).expect("pruned");
    let old_id = ArchiveId { key: SessionKey::Issue(crate::domain::IssueNumber(7)), at: gone[0].at };
    assert_eq!(gone, [old_id]);
    assert_eq!(old_id.at.as_second(), old.as_second());
    assert_eq!(ws.archives().expect("listed").into_keys().collect::<Vec<_>>(), [fresh]);
    assert!(ws.prune_archives(14).expect("pruned").is_empty());
}
