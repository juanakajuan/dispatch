//! `refs/dispatch/archive/<dir>/<seconds>`: a session that `D` removed while
//! it held work that no remote has, kept so that it can come back.
//!
//! The ref points to one commit that dispatch makes. Its parent is the tip
//! of the session branch, and its tree is every file of the worktree,
//! untracked files too, but not ignored ones. Its subject holds what a
//! restore needs to mark the branch again. The ref keeps the commits from
//! `git gc`, so an archive costs only the uncommitted files.

use super::git::git;
use super::markers::{mode_from_label, mode_label};
use crate::config::Harness;
use crate::domain::{BranchName, DraftNumber, IssueNumber, Mode, ModelName, PrNumber, SessionKey};
use crate::proc::ProcError;
use std::collections::BTreeMap;
use std::path::Path;

const ARCHIVE_REFS: &str = "refs/dispatch/archive/";
const SUBJECT: &str = "dispatch-archive";

/// One archive: the session it was, and the second it was made. Two
/// archives of one session are two seconds apart at least, because a
/// session must be restored before it can be removed again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArchiveId {
    pub key: SessionKey,
    pub at: jiff::Timestamp,
}

impl ArchiveId {
    /// An archive of `key` made now, to the second, as its ref stores it.
    pub(super) fn now(key: SessionKey) -> ArchiveId {
        let at = jiff::Timestamp::from_second(jiff::Timestamp::now().as_second()).unwrap_or_default();
        ArchiveId { key, at }
    }

    fn ref_name(self) -> String {
        format!("{ARCHIVE_REFS}{}/{}", self.key.dir_name(), self.at.as_second())
    }
}

/// A removed session and the work it held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    pub id: ArchiveId,
    pub branch: BranchName,
    pub harness: Harness,
    pub mode: Mode,
    pub model: Option<ModelName>,
    /// Commits of the branch that were on no remote.
    pub unpushed: u32,
    /// Paths that `git status` listed.
    pub uncommitted: u32,
}

pub type Archives = BTreeMap<ArchiveId, Archive>;

pub(super) fn list(root: &Path) -> Result<Archives, ProcError> {
    git(root, ["for-each-ref", "--format=%(refname) %(subject)", ARCHIVE_REFS]).map(|t| parse(&t))
}

pub(super) fn read(root: &Path, id: ArchiveId) -> Result<Option<Archive>, ProcError> {
    git(root, ["for-each-ref".to_string(), "--format=%(refname) %(subject)".to_string(), id.ref_name()])
        .map(|t| parse(&t).remove(&id))
}

/// Lines like `refs/dispatch/archive/pr-7/1700000000 dispatch-archive
/// branch=fix/7-x harness=codex mode=plan unpushed=2 uncommitted=1`. A line
/// that does not parse is not an archive of dispatch's, and is dropped.
fn parse(text: &str) -> Archives {
    text.lines().filter_map(parse_line).map(|a| (a.id, a)).collect()
}

fn parse_line(line: &str) -> Option<Archive> {
    let (name, subject) = line.split_once(' ')?;
    let (dir, seconds) = name.strip_prefix(ARCHIVE_REFS)?.split_once('/')?;
    let key = match (dir.strip_prefix("pr-"), dir.strip_prefix("new-")) {
        (Some(n), _) => SessionKey::Pr(PrNumber(n.parse().ok()?)),
        (_, Some(n)) => SessionKey::NewIssue(DraftNumber(n.parse().ok()?)),
        _ => SessionKey::Issue(IssueNumber(dir.parse().ok()?)),
    };
    let at = jiff::Timestamp::from_second(seconds.parse().ok()?).ok()?;
    let mut words = subject.split(' ');
    if words.next() != Some(SUBJECT) {
        return None;
    }
    let fields: BTreeMap<&str, &str> = words.filter_map(|w| w.split_once('=')).collect();
    Some(Archive {
        id: ArchiveId { key, at },
        branch: BranchName::parse(fields.get("branch")?).ok()?,
        harness: Harness::from_label(fields.get("harness")?)?,
        mode: mode_from_label(fields.get("mode")?)?,
        model: match fields.get("model") {
            Some(name) => Some(ModelName::parse(name).ok()?),
            None => None,
        },
        unpushed: fields.get("unpushed")?.parse().ok()?,
        uncommitted: fields.get("uncommitted")?.parse().ok()?,
    })
}

/// `model=` is left out for the default model, as archives made before it
/// have none.
fn subject(archive: &Archive) -> String {
    let model = archive.model.as_ref().map(|m| format!(" model={m}")).unwrap_or_default();
    format!(
        "{SUBJECT} branch={} harness={} mode={}{model} unpushed={} uncommitted={}",
        archive.branch.as_str(),
        archive.harness.label(),
        mode_label(archive.mode),
        archive.unpushed,
        archive.uncommitted
    )
}

/// Commits every file of `worktree` on top of its `HEAD`, and points the
/// archive's ref at that commit. It stages all files in the worktree's own
/// index, which only the remove that follows reads. The commit is
/// dispatch's, so it has dispatch's name: the user may have none set. Fails,
/// and changes no ref, when the archive exists.
pub(super) fn save(root: &Path, worktree: &Path, archive: &Archive) -> Result<(), ProcError> {
    git(worktree, ["add", "--all"])?;
    let tree = git(worktree, ["write-tree"])?;
    let identity = ["-c", "user.name=dispatch", "-c", "user.email=dispatch@localhost"];
    let commit_tree = ["commit-tree", "--no-gpg-sign", tree.trim(), "-p", "HEAD", "-m", &subject(archive)];
    let commit = git(worktree, identity.iter().chain(&commit_tree))?;
    git(root, ["update-ref", &archive.id.ref_name(), commit.trim(), ""]).map(|_| ())
}

/// Makes `branch` at the tip the archive kept.
pub(super) fn branch_at_tip(root: &Path, archive: &Archive) -> Result<(), ProcError> {
    let tip = format!("{}^", archive.id.ref_name());
    git(root, ["branch", archive.branch.as_str(), &tip]).map(|_| ())
}

/// Puts the archived files back in `worktree`, which has the archived tip
/// checked out, and leaves them uncommitted and unstaged.
pub(super) fn restore_files(worktree: &Path, id: ArchiveId) -> Result<(), ProcError> {
    let source = format!("--source={}", id.ref_name());
    git(worktree, ["restore", &source, "--staged", "--worktree", "--", ":/"])?;
    git(worktree, ["reset", "--quiet"]).map(|_| ())
}

pub(super) fn delete(root: &Path, id: ArchiveId) -> Result<(), ProcError> {
    git(root, ["update-ref", "-d", &id.ref_name()]).map(|_| ())
}

/// Deletes each archive made before `cutoff`, and returns them.
pub(super) fn prune(root: &Path, cutoff: jiff::Timestamp) -> Result<Vec<ArchiveId>, ProcError> {
    let old: Vec<ArchiveId> = list(root)?.into_keys().filter(|id| id.at < cutoff).collect();
    for id in &old {
        delete(root, *id)?;
    }
    Ok(old)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_refs_parse_and_foreign_lines_are_dropped() {
        let text = "refs/dispatch/archive/142/1700000000 dispatch-archive branch=fix/142-x harness=claude \
                    mode=implement unpushed=2 uncommitted=3\n\
                    refs/dispatch/archive/pr-7/1700000060 dispatch-archive branch=fork/pr-7 harness=codex \
                    mode=plan unpushed=0 uncommitted=1\n\
                    refs/dispatch/archive/x/1 dispatch-archive branch=a harness=claude mode=plan unpushed=0 uncommitted=0\n\
                    refs/dispatch/archive/9/1 something else\n\
                    refs/dispatch/archive/9/2 dispatch-archive branch=a harness=gemini mode=plan unpushed=0 uncommitted=0\n";
        let got = parse(text);
        assert_eq!(got.len(), 2, "{got:?}");
        let issue = &got[&ArchiveId {
            key: SessionKey::Issue(IssueNumber(142)),
            at: jiff::Timestamp::from_second(1_700_000_000).expect("time"),
        }];
        assert_eq!(issue.branch.as_str(), "fix/142-x");
        assert_eq!(
            (issue.harness, issue.mode, issue.model.clone(), issue.unpushed, issue.uncommitted),
            (Harness::Claude, Mode::Implement, None, 2, 3),
            "an archive with no model= runs the default model"
        );
        let pr = got.values().find(|a| a.id.key == SessionKey::Pr(PrNumber(7))).expect("the PR archive");
        assert_eq!((pr.harness, pr.mode), (Harness::Codex, Mode::PlanFirst));
    }

    #[test]
    fn a_new_issue_archive_reads_back_from_its_new_dir() {
        let archive = Archive {
            id: ArchiveId {
                key: SessionKey::NewIssue(DraftNumber(3)),
                at: jiff::Timestamp::from_second(60).expect("time"),
            },
            branch: BranchName::parse("dispatch/new-issue-3").expect("branch"),
            harness: Harness::Claude,
            mode: Mode::Implement,
            model: None,
            unpushed: 0,
            uncommitted: 1,
        };
        let line = format!("{} {}", archive.id.ref_name(), subject(&archive));
        assert!(line.starts_with("refs/dispatch/archive/new-3/60 "), "{line}");
        assert_eq!(parse_line(&line), Some(archive));
        assert_eq!(
            parse_line(
                "refs/dispatch/archive/new-x/60 dispatch-archive branch=a harness=claude mode=plan unpushed=0 uncommitted=0"
            ),
            None
        );
    }

    #[test]
    fn the_subject_reads_back_as_the_archive() {
        let archive = Archive {
            id: ArchiveId { key: SessionKey::Pr(PrNumber(7)), at: jiff::Timestamp::from_second(60).expect("time") },
            branch: BranchName::parse("fork/pr-7").expect("branch"),
            harness: Harness::Pi,
            mode: Mode::PlanFirst,
            model: Some(ModelName::parse("gpt-5.5").expect("model")),
            unpushed: 4,
            uncommitted: 0,
        };
        assert_eq!(parse_line(&format!("{} {}", archive.id.ref_name(), subject(&archive))), Some(archive));
    }
}
