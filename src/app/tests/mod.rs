use super::batch::*;
use super::dialog::*;
use super::feed::*;
use super::keys::*;
use super::list::*;
use super::menus::*;
use super::mouse::*;
use super::msg::*;
use super::toast::*;
use super::*;
use crate::config::Config;
use crate::config::settings::{SETTINGS, Setting};
use crate::domain::{
    BranchName, GithubRef, IssueNumber, MergeMethod, Mode, PrNumber, PrState, PullRequest, SessionKey,
};
use crate::domain::{Mergeability, WorktreePath};
use crate::github::GhError;
use crate::glyphs::IconSet;
use crate::merge::job::{MergeOutcome, MergeRun};
use crate::merge::plan::{self, MergeProblem};
use crate::session::error::SessionError;
use crate::session::request::{Launch, StartFrom, StartRequest};
use crate::session::{AttachTo, Diff, Session, SessionState, StartOutcome};
use crate::sort::{Cycle, IssueSort};
use crate::testutil::{issue, issue_key, pr, pr_key};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod archive;
mod batch;
mod commands;
mod complete;
mod dialog;
mod diff;
mod filter;
mod handed_off;
mod hover;
mod keys;
mod list;
mod menus;
mod merge;
mod message;
mod new_issue;
mod open;
mod pr_session;
mod races;
mod rebase;
mod refresh;
mod remove;
mod scrollbar;
mod sessions;
mod sort;
mod summary;
mod text_field;
mod toast;

pub(super) fn key(c: char) -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE))
}

pub(super) fn code(c: KeyCode) -> Msg {
    Msg::Key(KeyEvent::new(c, KeyModifiers::NONE))
}

pub(super) fn ctrl(c: char) -> Msg {
    Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

pub(super) fn click(col: u16, row: u16, at: Instant) -> Msg {
    Msg::Mouse(
        MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: col, row, modifiers: KeyModifiers::NONE },
        at,
    )
}

pub(super) fn session(n: u32, state: SessionState) -> Session {
    Session {
        key: issue_key(n),
        branch: BranchName::parse(&format!("fix/{n}-x")).expect("branch"),
        checkout: crate::session::Checkout::SessionBranch,
        worktree: WorktreePath::planned(PathBuf::from(format!("/w/orbit-{n}"))),
        harness: crate::config::Harness::Claude,
        mode: crate::domain::Mode::Implement,
        model: None,
        state,
    }
}

/// Three issues (#3 bug, #2 docs, #1 feature) and two open PRs (#10
/// newer, #11), idle jobs.
pub(super) fn app() -> (State, Instant) {
    let now = Instant::now();
    let (mut state, _) = init(now, Config::default(), Context::default());
    state.issues.items = vec![
        issue(3, "Retry queue drops jobs", &["bug"]),
        issue(2, "Docs for plugins", &["docs"]),
        issue(1, "Add json output", &["feature"]),
    ];
    state.issues.last = LastFetch::Fresh { at: now };
    let newer = jiff::Timestamp::from_second(60).expect("in range");
    let items = vec![PullRequest { created_at: newer, ..pr(10, "fix/3-x", &[3]) }, pr(11, "other", &[])];
    state.prs.items = items;
    state.prs.last = LastFetch::Fresh { at: now };
    state.issues.poll.done();
    state.prs.poll.done();
    state.observe.done();
    (state, now)
}

pub(super) fn press(state: &mut State, msg: Msg) -> Vec<Cmd> {
    update(state, msg)
}

pub(super) fn dialog(state: &State) -> &StartDialog {
    match &state.focus {
        Focus::Dialog(d) => d,
        _ => panic!("no dialog is open"),
    }
}

pub(super) fn starts(cmds: &[Cmd]) -> Vec<&StartRequest> {
    cmds.iter()
        .filter_map(|c| match c {
            Cmd::Job(Job::Write(WriteJob::Start(r, _))) => Some(&**r),
            _ => None,
        })
        .collect()
}

pub(super) fn batch(state: &State) -> &BatchStart {
    match &state.focus {
        Focus::Batch(b) => b,
        _ => panic!("no batch dialog is open"),
    }
}

pub(super) fn sends(cmds: &[Cmd]) -> Vec<(SessionKey, &str)> {
    cmds.iter()
        .filter_map(|c| match c {
            Cmd::Job(Job::Write(WriteJob::Send { key, text, .. })) => Some((*key, text.as_str())),
            _ => None,
        })
        .collect()
}

pub(super) fn toast(state: &State) -> String {
    state.toast.as_ref().map(|t| t.text().to_string()).unwrap_or_default()
}

fn gh_error(stderr: &str) -> GhError {
    GhError::Run(crate::proc::fake::fail("gh", 1, stderr))
}

fn git_error(stderr: &str) -> SessionError {
    SessionError::Git(crate::proc::fake::fail("git", 128, stderr))
}

pub(super) fn shows(state: &State, keys: &str, desc: &str) -> bool {
    key_bar(state).iter().any(|b| b.keys == keys && b.desc == desc)
}

/// A state whose hit map holds one target at (0,0).
pub(super) fn with_target(target: HitTarget) -> (State, Instant) {
    let (mut state, now) = app();
    state.hits.targets = vec![(Rect::new(0, 0, 10, 1), target)];
    (state, now)
}

pub(super) fn wheel(kind: MouseEventKind, now: Instant) -> Msg {
    Msg::Mouse(MouseEvent { kind, column: 0, row: 0, modifiers: KeyModifiers::NONE }, now)
}
