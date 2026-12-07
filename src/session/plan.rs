use super::error::StartConflict;
use super::markers;
use super::request::{StartFrom, StartRequest};
use super::start_argv::agent_argv;
use super::worktree::worktree_dir_for;
use super::{Session, Sessions, git};
use crate::config::{AgentCommand, Harness};
use crate::domain::{BranchName, Mode, ModelName, OriginRef, RepoSlug, SessionKey, WorktreePath};
use std::path::PathBuf;

/// Everything `plan_start` needs. Gathered by `observe_for_start`.
pub(super) struct StartObservation {
    pub(super) sessions: Sessions,
    pub(super) worktrees: Vec<git::Worktree>,
    pub(super) markers: markers::Markers,
    pub(super) target_dir: TargetDir,
    pub(super) branch: LocalBranch,
}

/// Whether the deterministic dir (`worktree_dir_for`) exists on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TargetDir {
    Free,
    Taken,
}

/// Whether `req.branch` exists as a local branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalBranch {
    Missing,
    Exists,
}

pub(super) struct Layout {
    pub(super) repo_root: PathBuf,
    pub(super) base: OriginRef,
    pub(super) hooks: Option<&'static str>,
    pub(super) harness: Harness,
    pub(super) command: AgentCommand,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum StartPlan {
    AlreadyRunning(Session),
    Steps(Vec<Step>),
}

/// One subprocess-level action. Each is idempotent on its own or guarded by
/// the plan, so a crash between any two steps leaves a state that the next
/// `plan_start` recognizes and finishes.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// `git fetch origin <branch>`, so the new branch starts from fresh commits.
    Fetch(OriginRef),
    /// Adds the fork as the remote `fork/<owner>/<name>`, has `branch` track
    /// `head` on it, and fetches `head` into `branch`, which is new.
    FetchFork { repo: RepoSlug, head: BranchName, branch: BranchName },
    /// `git worktree add <dir> -b <branch> <from>` when the branch is new,
    /// `git worktree add <dir> <branch>` when it exists (`from` is `None`).
    AddWorktree { dir: PathBuf, branch: BranchName, from: Option<OriginRef> },
    /// `git config branch.<b>.dispatch-issue N` (or `dispatch-pr N`) and
    /// `git config branch.<b>.dispatch-harness <harness>`, and
    /// `git config branch.<b>.dispatch-mode <mode>`, and
    /// `git config branch.<b>.dispatch-model <model>` (unset for `None`).
    /// Overwrites, so running it twice is harmless.
    Mark { branch: BranchName, key: SessionKey, harness: Harness, mode: Mode, model: Option<ModelName> },
    /// `Mux::open` with the harness's argv.
    OpenWindow { dir: WorktreePath, argv: Vec<String> },
}

/// Pure. Decision table, tested row by row:
///
/// | observed                                              | plan                              |
/// |-------------------------------------------------------|-----------------------------------|
/// | session for key, window alive                       | `AlreadyRunning`                    |
/// | session for key, no window or dead window           | [`OpenWindow`]                      |
/// | a branch marked for key, no worktree (crash)        | [`AddWorktree` create=false, Mark, `OpenWindow`] using that branch |
/// | worktree at target dir, branch unmarked (crash)       | [Mark, `OpenWindow`]                |
/// | target dir exists, not a worktree                     | Conflict `PathTaken`                |
/// | req.branch marked for another key                   | Conflict `BranchBelongsTo`          |
/// | req.branch checked out elsewhere                      | Conflict `BranchCheckedOut`         |
/// | req.branch exists, unmarked, free                     | [`AddWorktree` create=false, Mark, `OpenWindow`] |
/// | nothing exists                                        | [Fetch, `AddWorktree` create=true, Mark, `OpenWindow`] |
/// | nothing exists, `req.from` is `StartFrom::Fork`         | [`FetchFork`, `AddWorktree` create=false, Mark, `OpenWindow`] |
///
/// A created branch starts from the default branch, or from `origin/<branch>`
/// when `req.from` is `StartFrom::Origin`.
///
/// A marked branch for this key wins over `req.branch`, so a retry with an
/// edited branch name can not make a second branch for one key.
pub(super) fn plan_start(
    obs: &StartObservation,
    req: &StartRequest,
    layout: &Layout,
) -> Result<StartPlan, StartConflict> {
    let target = worktree_dir_for(&layout.repo_root, req.key);
    let open = |dir: WorktreePath| Step::OpenWindow {
        dir,
        argv: agent_argv(&layout.command, layout.harness, layout.hooks, req.mode, req.model.as_ref(), &req.prompt),
    };
    let mark = |branch: BranchName| Step::Mark {
        branch,
        key: req.key,
        harness: layout.harness,
        mode: req.mode,
        model: req.model.clone(),
    };
    let add = |branch: BranchName, from: Option<OriginRef>| Step::AddWorktree { dir: target.clone(), branch, from };
    let planned = WorktreePath::planned(target.clone());

    if let Some(s) = obs.sessions.get(&req.key) {
        return Ok(if s.state.is_live() {
            StartPlan::AlreadyRunning(s.clone())
        } else {
            StartPlan::Steps(vec![open(s.worktree.clone())])
        });
    }
    if let Some(w) = obs.worktrees.iter().find(|w| w.path.as_path() == target) {
        let Some(branch) = &w.branch else { return Err(StartConflict::PathTaken(target)) };
        if let Some(&key) = obs.markers.get(branch) {
            return Err(StartConflict::BranchBelongsTo { branch: branch.clone(), key });
        }
        return Ok(StartPlan::Steps(vec![mark(branch.clone()), open(w.path.clone())]));
    }
    if obs.target_dir == TargetDir::Taken {
        return Err(StartConflict::PathTaken(target));
    }
    if let Some((branch, _)) = obs.markers.iter().find(|(_, n)| **n == req.key) {
        return Ok(StartPlan::Steps(vec![add(branch.clone(), None), mark(branch.clone()), open(planned)]));
    }
    if let Some(&key) = obs.markers.get(&req.branch) {
        return Err(StartConflict::BranchBelongsTo { branch: req.branch.clone(), key });
    }
    if let Some(w) = obs.worktrees.iter().find(|w| w.branch.as_ref() == Some(&req.branch)) {
        return Err(StartConflict::BranchCheckedOut {
            branch: req.branch.clone(),
            path: w.path.as_path().to_path_buf(),
        });
    }
    let mut steps = Vec::new();
    let from = match (obs.branch, &req.from) {
        (LocalBranch::Exists, _) => None,
        (LocalBranch::Missing, StartFrom::Base) => Some(layout.base.clone()),
        (LocalBranch::Missing, StartFrom::Origin) => Some(OriginRef::of(req.branch.clone())),
        (LocalBranch::Missing, StartFrom::Fork { repo, branch }) => {
            steps.push(Step::FetchFork { repo: repo.clone(), head: branch.clone(), branch: req.branch.clone() });
            None
        }
    };
    if let Some(remote_ref) = &from {
        steps.push(Step::Fetch(remote_ref.clone()));
    }
    steps.extend([add(req.branch.clone(), from), mark(req.branch.clone()), open(planned)]);
    Ok(StartPlan::Steps(steps))
}
