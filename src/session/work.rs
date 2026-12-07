//! What each session has done that a row can show without an attach: commits
//! on its branch, files not committed in its worktree, how far the base has
//! moved on without it, and how its branch stands against its remote copy,
//! on `origin` or in its fork. The poll reads it every 2 s, so it costs one
//! `for-each-ref` for all sessions, one `status` per worktree, and one
//! `rev-list` only for a branch whose `origin` copy is at another commit.

use super::{Sessions, Workspace, git};
use crate::domain::{BranchName, OriginRef, SessionKey};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work {
    /// Commits on the session branch that the base does not have.
    pub commits: u32,
    /// Commits on the base that the session branch does not have, as of the
    /// last fetch. The poll does not fetch.
    pub behind: u32,
    /// Paths that `git status` lists in the worktree, untracked ones included.
    pub uncommitted: u32,
    pub push: Push,
}

impl Work {
    pub fn has_changes(self) -> bool {
        self.commits > 0 || self.uncommitted > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    /// `origin` has no branch of this name.
    NotPushed,
    /// `origin/<branch>` is at the branch's commit.
    Pushed,
    /// Commits only on the local branch, and commits only on
    /// `origin/<branch>`. At least one is not zero.
    Differs { to_push: u32, to_pull: u32 },
}

/// Only sessions whose git reads all worked. A worktree removed during the
/// poll has no entry, and the next poll reads it again.
pub type Works = BTreeMap<SessionKey, Work>;

pub(super) fn read(ws: &Workspace, sessions: &Sessions) -> Works {
    let branches: Vec<&BranchName> = sessions.values().map(|s| &s.branch).collect();
    let Ok(tips) = git::tips(&ws.repo_root, &ws.base, &branches) else {
        return Works::new();
    };
    sessions.values().filter_map(|s| Some((s.key, one(ws, &tips, &s.branch, s.worktree.as_path())?))).collect()
}

fn one(ws: &Workspace, tips: &git::Tips, branch: &BranchName, worktree: &std::path::Path) -> Option<Work> {
    let local = git::local_ref(branch);
    let tip = tips.get(&local)?;
    let push = match git::remote_copy(tips, branch) {
        None => Push::NotPushed,
        Some((_, remote)) if remote.commit == tip.commit => Push::Pushed,
        Some((remote, _)) => {
            let (to_push, to_pull) = git::left_right(&ws.repo_root, &local, remote).ok()?;
            Push::Differs { to_push, to_pull }
        }
    };
    let uncommitted = git::uncommitted_count(worktree).ok()?;
    Some(Work { commits: tip.ahead_of_base, behind: tip.behind_base, uncommitted, push })
}

/// What `R` asks the agent: bring the branch up to date with the base.
pub fn rebase_prompt(base: &OriginRef, behind: u32) -> String {
    let commits = if behind == 1 { "commit" } else { "commits" };
    format!(
        "This branch is {behind} {commits} behind {base}. Run git fetch origin, then rebase this branch onto {base}. \
         Fix any conflicts, then run the project's checks. If the branch was pushed before, push it again with \
         git push --force-with-lease."
    )
}
