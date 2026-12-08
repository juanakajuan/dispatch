//! UI state and the reducer. `update` is the only writer of `State`; it does
//! no I/O and returns `Cmd`s for the shell to run. Every key, click, tick, and
//! worker result is a `Msg`, so each behaviour is a unit test:
//! "given this state, this msg -> this state and these cmds".

use crate::config::Config;
use crate::domain::{Issue, IssueNumber, MergeMethod, OriginRef, PrNumber, PullRequest, SessionKey};
use crate::session::{Diff, Sessions};
use crossterm::event::KeyEventKind;
use ratatui::layout::Position;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use batch::{BatchStart, batch_key};
use commands::{CommandPalette, palette_key};
use dialog::{StartDialog, dialog_key};
use diff::{diff_overlay_key, read_diff};
use feed::{Due, Feed, Poll, observed, tick};
use filter::{Viewer, filter_key};
use keys::{act, action_for};
use list::{Tab, Tabs};
use menus::{SettingsMenu, keybinds_key, settings_key};
use merge::{Armed, handed_off_merged, merged, removed_after_merge};
use message::{message_key, sent};
use mouse::{HitMap, HitTarget, on_mouse};
use msg::{Cmd, Msg, ReadJob, SESSIONS_EVERY};
use new_issue::{NewIssueDialog, new_issue_dialog_key};
use open::{copied, opened, page_url, viewer_found};
use remove::{archives_pruned, cleaned, removed, restored};
use sessions::{attached, resumed, started, stopped};
use summary::summary_overlay_key;
use text_field::TextField;
use toast::Toast;

pub mod batch;
pub mod commands;
pub mod complete;
pub mod dialog;
pub mod diff;
pub mod feed;
pub mod filter;
pub mod keys;
pub mod list;
pub mod menus;
pub mod merge;
pub mod message;
pub mod mouse;
pub mod msg;
pub mod new_issue;
pub mod open;
pub mod rebase;
pub mod remove;
pub mod scrollbar;
pub mod sessions;
pub mod summary;
#[cfg(test)]
mod tests;
pub mod text_field;
pub mod toast;

/// Where keys go. One enum, so "dialog open while typing a filter" can not
/// be represented.
pub enum Focus {
    List,
    Filter,
    Dialog(Box<StartDialog>),
    /// The "Describe the issue" dialog, from `n` on the Issues tab.
    NewIssue(Box<NewIssueDialog>),
    /// The start dialog for every marked issue.
    Batch(Box<BatchStart>),
    Settings(Box<SettingsMenu>),
    /// The one-line message field for a running session, from `t`.
    Message {
        key: SessionKey,
        text: Box<TextField>,
    },
    /// The command palette, from `:` or `ctrl+p`.
    Palette(Box<CommandPalette>),
    /// The keybinds overlay, scrolled down by `scroll` lines.
    Keybinds {
        scroll: u16,
    },
    /// All of what the session's Claude last said, scrolled down by `scroll` lines.
    Summary {
        key: SessionKey,
        scroll: u16,
    },
    /// The session's worktree diff, scrolled down by `scroll` lines.
    Diff {
        key: SessionKey,
        scroll: u16,
        body: DiffBody,
    },
}

/// What the diff overlay holds: the read is in flight, or it landed.
pub enum DiffBody {
    Reading,
    Read(Diff),
}

/// Facts about the repo that the view shows, resolved once at startup.
#[derive(Clone, Debug)]
pub struct Context {
    pub repo_name: String,
    pub open_with: OpenWith,
    pub start_preview: crate::session::StartPreview,
    /// The default branch that sessions are behind.
    pub base: OriginRef,
}

#[cfg(test)]
impl Default for Context {
    fn default() -> Context {
        Context {
            repo_name: String::new(),
            open_with: OpenWith::default(),
            start_preview: crate::session::StartPreview::default(),
            base: OriginRef::parse("origin/main").expect("ref"),
        }
    }
}

/// What `o` does with a page. `gh --web` opens a browser on the machine that
/// runs dispatch, so where the screen is on another machine, dispatch copies
/// the URL to that screen's clipboard instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenWith {
    #[default]
    Browser,
    /// Over SSH.
    Clipboard,
    /// In a herdr-core terminal: a herdr app on another machine can connect
    /// or leave at any time, so each press asks first (`ReadJob::FindViewer`).
    Herdr,
}

pub struct State {
    pub context: Context,
    /// The live config. The settings menu edits a copy. `enter` puts the copy
    /// here, and `WriteJob::SaveConfig` writes the changes to the file.
    pub config: Config,
    pub tab: Tab,
    pub issues: Feed<Issue>,
    pub prs: Feed<PullRequest>,
    /// Last observation from `Workspace::observe`. Replaced whole on each
    /// observation. A finished start adds its own session at once, so the row
    /// does not blink out until the next observation.
    pub sessions: Sessions,
    pub observe: Poll,
    /// When the first observation saw each session waiting on the user. In
    /// memory only: a restart starts the wait again.
    pub waiting_since: BTreeMap<SessionKey, Instant>,
    /// Sessions with a `WriteJob::Start` in flight. The only session-ish state the
    /// app owns; it covers the gap before the next observation shows the window.
    pub starting: BTreeSet<SessionKey>,
    /// Issues marked with Space for a batch start.
    pub marked: BTreeSet<IssueNumber>,
    pub tabs: Tabs,
    /// Tab completion under way in the filter.
    pub completion: Option<complete::Completion>,
    pub viewer: Viewer,
    pub focus: Focus,
    pub toast: Option<Toast>,
    pub due: Due,
    pub hits: HitMap,
    pub last_click: Option<(HitTarget, Instant)>,
    /// The cell under the mouse pointer, from the last mouse event. `None`
    /// until the mouse moves, and after the terminal loses focus. The view
    /// tints the target under it.
    pub pointer: Option<Position>,
    /// The scrollbar thumb held by the left button, from its press to its release.
    pub grab: Option<scrollbar::Grab>,
    /// Set by an `m` or `D` that waits for one more press of the same key on
    /// the same PR or issue. Any other key clears it.
    pub armed: Option<Armed>,
    /// The actions that the command palette ran, the last one first. The
    /// palette lists them first.
    pub recent: Vec<keys::Action>,
    /// PRs that `m` gave to an agent to fix and merge, with the method it was
    /// told to use. The agent merges, so the PR refresh that shows one merged
    /// does what a direct merge does.
    pub handed_off: BTreeMap<PrNumber, MergeMethod>,
    pub transcripts: std::collections::BTreeMap<SessionKey, crate::transcript::Transcript>,
    /// What each session committed, left uncommitted, and pushed.
    pub work: crate::session::Works,
    /// Sessions that `D` removed with work that no remote had. The Sessions
    /// tab lists them only for `state:archived`.
    pub archives: crate::session::Archives,
}

pub fn init(now: Instant, config: Config, context: Context) -> (State, Vec<Cmd>) {
    let mut state = State {
        context,
        tab: Tab::Issues,
        issues: Feed::new(),
        prs: Feed::new(),
        sessions: Sessions::new(),
        observe: Poll::default(),
        starting: BTreeSet::new(),
        marked: BTreeSet::new(),
        tabs: Tabs::default(),
        completion: None,
        viewer: Viewer::Unknown,
        focus: Focus::List,
        toast: None,
        due: Due {
            github: now + config.github_refresh,
            github_soon: false,
            github_sent: now,
            sessions: now + SESSIONS_EVERY,
        },
        hits: HitMap::default(),
        last_click: None,
        pointer: None,
        grab: None,
        armed: None,
        recent: Vec::new(),
        handed_off: BTreeMap::new(),
        transcripts: std::collections::BTreeMap::new(),
        work: crate::session::Works::new(),
        archives: crate::session::Archives::new(),
        waiting_since: BTreeMap::new(),
        config,
    };
    let cmds = [
        state.issues.poll.request(ReadJob::FetchIssues),
        state.prs.poll.request(ReadJob::FetchPrs),
        state.observe.request(ReadJob::ObserveSessions),
        Some(Cmd::Job(msg::Job::Read(ReadJob::FetchViewer))),
        Some(Cmd::Job(msg::Job::Write(msg::WriteJob::PruneArchives(state.config.archive_days)))),
    ];
    (state, cmds.into_iter().flatten().collect())
}

impl State {
    /// The `/` filter of the shown tab.
    pub fn filter(&self) -> &str {
        self.tabs.filter(self.tab)
    }

    fn filter_mut(&mut self) -> &mut TextField {
        self.tabs.filter_mut(self.tab)
    }
}

/// The reducer.
pub fn update(state: &mut State, msg: Msg) -> Vec<Cmd> {
    match msg {
        Msg::Key(ev) if ev.kind == KeyEventKind::Release => Vec::new(),
        Msg::Key(ev) => {
            toast::dismiss_error(state);
            match &state.focus {
                Focus::Dialog(_) => dialog_key(state, &ev),
                Focus::Batch(_) => batch_key(state, &ev),
                Focus::NewIssue(_) => new_issue_dialog_key(state, &ev),
                Focus::Filter => filter_key(state, &ev),
                Focus::Message { .. } => message_key(state, &ev),
                Focus::Settings(_) => settings_key(state, &ev),
                Focus::Palette(_) => palette_key(state, &ev),
                Focus::Keybinds { .. } => keybinds_key(state, &ev),
                Focus::Summary { .. } => summary_overlay_key(state, &ev),
                Focus::Diff { .. } => diff_overlay_key(state, &ev),
                Focus::List => {
                    let armed = state.armed.take();
                    match action_for(&ev) {
                        Some(action) => act(state, action, armed.as_ref()),
                        None => Vec::new(),
                    }
                }
            }
        }
        Msg::Mouse(ev, now) => on_mouse(state, ev, now),
        Msg::Tick(now) => tick(state, now),
        Msg::Issues { result, at } => {
            state.issues.landed(result, at);
            Vec::new()
        }
        Msg::Prs { result, at } => {
            state.prs.landed(result, at);
            handed_off_merged(state)
        }
        Msg::Viewer(result) => {
            state.viewer = result.map_or(Viewer::Failed, Viewer::Login);
            Vec::new()
        }
        Msg::Observed { result, at } => observed(state, result, at),
        Msg::Started { key, result } => started(state, key, result),
        Msg::Stopped { key, result } => stopped(state, key, result),
        Msg::Resumed { key, kind, result } => resumed(state, key, kind, result),
        Msg::Removed { key, result } => removed(state, key, result),
        Msg::RemovedAfterMerge { pr, method, key, session, result } => {
            removed_after_merge(state, pr, method, key, session, result)
        }
        Msg::Cleaned(report) => cleaned(state, &report),
        Msg::Restored { id, result } => restored(state, id, result),
        Msg::ArchivesPruned(result) => archives_pruned(state, result),
        Msg::Opened { target, result } => opened(state, target, result),
        Msg::PageUrl { target, result } => page_url(state, target, result),
        Msg::ViewerFound { target, viewer } => viewer_found(state, target, viewer),
        Msg::Copied { target, result } => copied(state, target, result),
        Msg::Sent { key, kind, result } => sent(state, key, kind, result),
        Msg::Merged { ask, run } => merged(state, ask, run),
        Msg::Attached { key, to, result } => attached(state, key, to, result),
        Msg::Diff { key, result } => read_diff(state, key, result),
        Msg::Saved(result) => {
            if let Err(e) = result {
                toast::error(state, toast::failed("Saving settings", e));
            }
            Vec::new()
        }
        Msg::FocusGained => {
            state.due.github_soon = true;
            Vec::new()
        }
        Msg::FocusLost => {
            state.pointer = None;
            Vec::new()
        }
    }
}
