//! Session truth lives in git and the multiplexer, never in a dispatch file:
//!
//! - `git worktree list`: which worktrees exist, and their branch
//! - `git config branch.<b>.dispatch-issue`, `dispatch-harness`,
//!   `dispatch-mode`, and `dispatch-model`: which branches dispatch made, for
//!   which issue, which agent runs on them, whether it plans first, and on
//!   which model
//! - tmux window option `@dispatch-worktree` (and `@dispatch-waiting`): which
//!   window runs the agent in which worktree
//!
//! - `refs/dispatch/archive/<dir>/<seconds>`: sessions that `remove` took
//!   away with work that no remote had, until a restore or their age deletes
//!   them (see `archive`)
//!
//! `observe()` reads the first three and joins them on the worktree path. A
//! worktree at `.claude/worktrees/<issue>` stays that issue's session when it
//! has another branch checked out. Nothing is cached here; `Workspace` is
//! immutable and `Clone`, so each worker thread gets its own copy and no lock
//! exists anywhere.
//!
//! The git markers live in `.git/config`, so they survive a dispatch crash, a
//! tmux server restart, and a reboot. `git branch -D` deletes the `branch.<b>`
//! section, so a deleted branch leaves no stale marker.

pub mod archive;
mod diff;
pub mod error;
mod git;
mod hc;
mod herdr;
mod join;
mod markers;
mod mux;
mod ops;
mod plan;
pub mod request;
mod start_argv;
mod tmux;
mod work;
mod worktree;

pub use archive::{ArchiveId, Archives};
pub use diff::Diff;
pub use start_argv::{Ask, StartPreview};
pub use work::{Push, Work, Works, rebase_prompt};

use crate::config::{Harness, Multiplexer};
use crate::domain::{BranchName, CommitOid, Mode, ModelName, OriginRef, SessionKey, WorktreePath};
use error::{SessionError, SetupError, StartWarning};
use mux::{Backend, MuxEnv, Repo, detect_mux, each_backend};
use request::{Launch, StartRequest};
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::PathBuf;

/// One issue or PR being worked in one worktree. Derived, never stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub key: SessionKey,
    /// The branch marked for the session. PRs and `D` go by this branch.
    pub branch: BranchName,
    pub checkout: Checkout,
    pub worktree: WorktreePath,
    /// From `dispatch-harness`. Claude when the branch has none.
    pub harness: Harness,
    /// From `dispatch-mode`. A resume keeps it. Implement when the branch
    /// has none.
    pub mode: Mode,
    /// From `dispatch-model`. A resume keeps it. `None` runs the harness's
    /// default model.
    pub model: Option<ModelName>,
    pub state: SessionState,
}

impl Session {
    /// What the worktree has checked out, as the list shows it.
    pub fn checked_out(&self) -> &str {
        match &self.checkout {
            Checkout::SessionBranch => self.branch.as_str(),
            Checkout::Other(branch) => branch.as_str(),
            Checkout::Detached => "detached HEAD",
        }
    }
}

/// What the session's worktree has checked out. Someone can switch it by
/// hand; the session stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checkout {
    SessionBranch,
    Other(BranchName),
    Detached,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Running,
    /// Claude waits for the user.
    NeedsYou,
    /// Claude exited, or its window is gone. The worktree and branch stay.
    Exited,
}

impl SessionState {
    pub fn is_live(self) -> bool {
        matches!(self, SessionState::Running | SessionState::NeedsYou)
    }
}

/// At most one session per key, by construction of the map.
pub type Sessions = BTreeMap<SessionKey, Session>;

/// A converged start. `warnings` hold non-fatal problems, such as a failed
/// `git fetch` that fell back to the local base.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartOutcome {
    pub session: Session,
    pub warnings: Vec<StartWarning>,
}

/// What `Workspace::remove` did. A refusal is an answer, not an error: it
/// changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveOutcome {
    Removed,
    /// Removed, and its work that no remote had is in this archive.
    Archived(ArchiveId),
    Refused(RemoveRefusal),
}

/// Why the worktree stays. Removing it would lose work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveRefusal {
    Uncommitted,
    /// This many commits of the branch are on no remote.
    Unpushed(NonZeroU32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoveTarget {
    pub key: SessionKey,
    pub merged_head: Option<CommitOid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanReport {
    pub removed: Vec<SessionKey>,
    pub skipped: Vec<(SessionKey, RemoveRefusal)>,
    pub failed: Vec<(SessionKey, SessionError)>,
}

/// What an attach shows: the session's Claude window, or a plain shell in
/// its worktree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachTo {
    Claude,
    Shell,
}

/// How the shell attaches. Pure data, so the choice is unit tested.
#[derive(Debug, PartialEq, Eq)]
pub enum AttachPlan {
    Switch(Vec<String>),
    Suspend(Vec<String>),
}

/// Startup facts, resolved once. Immutable after `discover`.
#[derive(Clone, Debug)]
pub struct Workspace {
    repo_root: PathBuf,
    /// The git dir that all worktrees share, for `info/exclude`.
    git_common_dir: PathBuf,
    /// From `git symbolic-ref --short refs/remotes/origin/HEAD`.
    base: OriginRef,
    mux: Backend,
}

impl Workspace {
    /// Fails before the TUI starts, so the user sees a plain error line.
    pub fn discover(cwd: &std::path::Path, multiplexer: Multiplexer) -> Result<Workspace, SetupError> {
        let git::RepoDirs { root: repo_root, common: git_common_dir } =
            git::repo_dirs(cwd).map_err(SetupError::NotARepo)?;
        let head = git::origin_head(&repo_root).map_err(SetupError::NoOriginHead)?;
        let base = OriginRef::parse(&head).ok_or(SetupError::BadOriginHead(head))?;
        let mux = detect_mux(multiplexer, &MuxEnv::from_process(), &repo_root)?;
        Ok(Workspace { repo_root, git_common_dir, base, mux })
    }

    pub fn repo_root(&self) -> &std::path::Path {
        &self.repo_root
    }

    /// The default branch on `origin`, which sessions are behind.
    pub fn base(&self) -> &OriginRef {
        &self.base
    }

    pub fn start_preview(&self) -> StartPreview {
        StartPreview { mux: self.mux.clone(), base: self.base.clone() }
    }

    fn repo(&self) -> Repo<'_> {
        Repo { root: &self.repo_root, git_common_dir: &self.git_common_dir }
    }

    /// A missing multiplexer server is an empty window list.
    pub fn observe(&self) -> Result<Sessions, SessionError> {
        each_backend!(&self.mux, mux => ops::observe(self, mux))
    }

    /// Commits, uncommitted files, and push state of each session. Read
    /// with git only; see `work`.
    pub fn work(&self, sessions: &Sessions) -> Works {
        work::read(self, sessions)
    }

    /// Converges to "a live window runs Claude in this issue's worktree".
    /// Safe to call twice, and safe to call again after a crash at any step:
    /// it re-observes, plans only the missing steps, and runs them.
    pub fn start(&self, req: &StartRequest, launch: &Launch) -> Result<StartOutcome, SessionError> {
        each_backend!(&self.mux, mux => ops::start(self, mux, req, launch))
    }

    /// Runs `claude --continue`, in the session's mode, for an exited session: in the dead window
    /// when it is still there, else in a new window as in `start`. No-op if
    /// the window is alive. A `prompt` is the first message of the continued
    /// conversation.
    pub fn resume(&self, key: SessionKey, launch: &Launch, prompt: Option<&str>) -> Result<(), SessionError> {
        each_backend!(&self.mux, mux => ops::resume(self, mux, key, launch, prompt))
    }

    /// Kills the window. The worktree and branch stay. A window that is
    /// already gone counts as success. Under hc this ends every terminal in
    /// the worktree's space, as herdr closes its whole workspace.
    pub fn stop(&self, key: SessionKey) -> Result<(), SessionError> {
        each_backend!(&self.mux, mux => ops::stop(self, mux, key))
    }

    /// `D`. Work that no remote has goes to an archive first, when the
    /// worktree is on the session branch. Elsewhere it refuses.
    pub fn remove(&self, target: &RemoveTarget) -> Result<RemoveOutcome, SessionError> {
        each_backend!(&self.mux, mux => ops::remove(self, mux, target))
    }

    /// Refuses work that no remote has, as `clean` does.
    pub fn stop_and_remove(&self, target: &RemoveTarget) -> Result<RemoveOutcome, SessionError> {
        each_backend!(&self.mux, mux => ops::stop_and_remove(self, mux, target))
    }

    pub fn clean(&self, targets: &[RemoveTarget]) -> CleanReport {
        each_backend!(&self.mux, mux => ops::clean(self, mux, targets))
    }

    /// The sessions that `remove` archived. Read with git only.
    pub fn archives(&self) -> Result<Archives, SessionError> {
        archive::list(&self.repo_root).map_err(SessionError::Git)
    }

    /// Brings an archived session back as an exited session. Refuses when
    /// its key has a session, or its branch or worktree dir exists.
    pub fn restore(&self, id: ArchiveId) -> Result<Session, SessionError> {
        each_backend!(&self.mux, mux => ops::restore(self, mux, id))
    }

    /// Deletes the archives older than `days`, and returns them.
    pub fn prune_archives(&self, days: u32) -> Result<Vec<ArchiveId>, SessionError> {
        let cutoff = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * i64::from(days));
        archive::prune(&self.repo_root, cutoff).map_err(SessionError::Git)
    }

    /// Types `text` into the session's Claude prompt and submits it. Refuses
    /// a dead window, where the keys would go nowhere.
    pub fn send(&self, key: SessionKey, text: &str) -> Result<(), SessionError> {
        each_backend!(&self.mux, mux => ops::send(self, mux, key, text))
    }

    /// How to show the session's live Claude window, or, for `AttachTo::Shell`,
    /// a new plain shell in its worktree (also for an exited session). Claude
    /// fails when the window died since the last poll; the next poll shows
    /// the session as exited.
    pub fn attach_plan(&self, key: SessionKey, to: AttachTo) -> Result<AttachPlan, SessionError> {
        each_backend!(&self.mux, mux => ops::attach_plan(self, mux, key, to))
    }

    /// The worktree's changes against the base: commits ahead, uncommitted
    /// tracked changes, and untracked files. Read with git only.
    pub fn diff(&self, key: SessionKey) -> Result<Diff, SessionError> {
        let dir = worktree::worktree_dir_for(&self.repo_root, key);
        if !dir.exists() {
            return Err(SessionError::NoSession(key));
        }
        diff::read(&dir, &self.base)
    }
}

#[cfg(test)]
mod tests;
