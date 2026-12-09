use super::batch::mark_key;
use super::commands::open_palette;
use super::diff::diff_key;
use super::feed::{observe_now, refresh_github};
use super::list::{Move, Tab, go_to_issue_of_pr, move_selection, select, selected_row};
use super::menus::SettingsMenu;
use super::merge::{Armed, merge_key};
use super::message::open_message;
use super::msg::Cmd;
use super::new_issue::new_issue_key;
use super::open::{copy_key, open_key};
use super::rebase::rebase_key;
use super::remove::{clean_key, remove_key, restore_key};
use super::sessions::{attach_key, shell_key, start_key, stop_key};
use super::summary::summary_key;
use super::{Focus, State};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

mod bar;

#[cfg(test)]
pub(in crate::app) use bar::key_bar;
pub use bar::{Hint, applies, footer_hints, prompt_hint};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Ctrl(char),
    Code(KeyCode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    GoTab(Tab),
    Down,
    Up,
    Start,
    NewIssue,
    Mark,
    Enter,
    Attach,
    Stop,
    Remove,
    Clean,
    Restore,
    Open,
    CopyUrl,
    Merge,
    Refresh,
    Filter,
    ClearFilter,
    Sort,
    Settings,
    Keybinds,
    Summary,
    Diff,
    Shell,
    Message,
    Rebase,
    Palette,
    Quit,
}

/// The heading a binding shows under in the keybinds menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyGroup {
    Navigation,
    Sessions,
    PullRequests,
    View,
    App,
}

impl KeyGroup {
    /// The menu order.
    pub const ALL: [Self; 5] = [Self::Navigation, Self::Sessions, Self::PullRequests, Self::View, Self::App];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Navigation => "Navigation",
            Self::Sessions => "Sessions",
            Self::PullRequests => "Pull requests",
            Self::View => "View",
            Self::App => "App",
        }
    }
}

/// When a key bar entry shows. Key handling does not use it: a key always
/// reaches its action, and the action explains when it does not apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    OnIssuesTab,
    CanStart,
    /// `s` goes to the session the selected row already has.
    GoesToSession,
    Markable,
    PrClosesIssue,
    SessionLive,
    SessionExited,
    HasTranscriptSummary,
    /// The selection has a session.
    HasSession,
    /// The selection has a session whose branch lacks commits of the base.
    SessionBehind,
    HasDiff,
    /// The session exited, or its PR is merged.
    Removable,
    /// The selection is an archived session.
    Restorable,
    HasMergedSessions,
    /// The selection has an open or draft PR.
    Mergeable,
    /// The selection has a GitHub page, and `o` opens it in a browser, or
    /// asks the herdr app first.
    PageOpens,
    /// The selection has a GitHub page, and `o` copies its URL.
    PageCopies,
}

pub struct BarEntry {
    pub desc: &'static str,
    pub when: When,
}

pub struct Binding {
    pub keys: &'static [Key],
    pub action: Action,
    pub group: KeyGroup,
    /// What the keybinds menu says the keys do.
    pub desc: &'static str,
    pub bar: &'static [BarEntry],
}

impl Key {
    /// The key press that `key_of` reads back as this key.
    pub fn event(self) -> KeyEvent {
        match self {
            Self::Char(c) => KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
            Self::Ctrl(c) => KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL),
            Self::Code(code) => KeyEvent::new(code, KeyModifiers::NONE),
        }
    }

    /// How the key bar and the keybinds menu write the key: `j`, `down`, `ctrl+c`.
    pub fn label(self) -> String {
        match self {
            Self::Char(' ') => "space".to_string(),
            Self::Char(c) => c.to_string(),
            Self::Ctrl(c) => format!("ctrl+{c}"),
            // crossterm names these three differently on macOS: https://github.com/crossterm-rs/crossterm/blob/0.28.1/src/event.rs#L1114
            Self::Code(KeyCode::Enter) => "enter".to_string(),
            Self::Code(KeyCode::Backspace) => "backspace".to_string(),
            Self::Code(KeyCode::Delete) => "del".to_string(),
            Self::Code(code) => code.to_string().to_lowercase(),
        }
    }
}

/// Keys that do one thing, written as one hint: `j/down`.
pub fn labels(keys: &[Key]) -> String {
    keys.iter().map(|k| k.label()).collect::<Vec<_>>().join("/")
}

pub(super) const fn bar(desc: &'static str, when: When) -> BarEntry {
    BarEntry { desc, when }
}

/// The one table behind key handling, the key bar, and the keybinds menu.
pub static BINDINGS: &[Binding] = &[
    Binding {
        keys: &[Key::Char('?')],
        action: Action::Keybinds,
        group: KeyGroup::App,
        desc: "show all keys",
        bar: &[bar("show keys", When::Always)],
    },
    Binding {
        keys: &[Key::Char('j'), Key::Code(KeyCode::Down)],
        action: Action::Down,
        group: KeyGroup::Navigation,
        desc: "move down",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('k'), Key::Code(KeyCode::Up)],
        action: Action::Up,
        group: KeyGroup::Navigation,
        desc: "move up",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('1')],
        action: Action::GoTab(Tab::Issues),
        group: KeyGroup::Navigation,
        desc: "go to the issues tab",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('2')],
        action: Action::GoTab(Tab::Prs),
        group: KeyGroup::Navigation,
        desc: "go to the pull requests tab",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('3')],
        action: Action::GoTab(Tab::Sessions),
        group: KeyGroup::Navigation,
        desc: "go to the sessions tab",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('s')],
        action: Action::Start,
        group: KeyGroup::Sessions,
        desc: "start a session, or go to the row's session",
        bar: &[bar("start session", When::CanStart), bar("go to session", When::GoesToSession)],
    },
    Binding {
        keys: &[Key::Char('n')],
        action: Action::NewIssue,
        group: KeyGroup::Sessions,
        desc: "describe a new issue, and an agent files it",
        bar: &[bar("describe an issue", When::OnIssuesTab)],
    },
    Binding {
        keys: &[Key::Char(' ')],
        action: Action::Mark,
        group: KeyGroup::Sessions,
        desc: "mark the issue to start several at once",
        bar: &[bar("mark", When::Markable)],
    },
    Binding {
        keys: &[Key::Code(KeyCode::Enter)],
        action: Action::Enter,
        group: KeyGroup::Navigation,
        desc: "start, go to the PR's issue, or attach",
        bar: &[bar("go to issue", When::PrClosesIssue)],
    },
    Binding {
        keys: &[Key::Char('a')],
        action: Action::Attach,
        group: KeyGroup::Sessions,
        desc: "attach to the session, or resume it",
        bar: &[bar("attach", When::SessionLive), bar("resume", When::SessionExited)],
    },
    Binding {
        keys: &[Key::Char('x')],
        action: Action::Stop,
        group: KeyGroup::Sessions,
        desc: "stop the session",
        bar: &[bar("stop", When::SessionLive)],
    },
    Binding {
        keys: &[Key::Char('t')],
        action: Action::Message,
        group: KeyGroup::Sessions,
        desc: "send a message to the session",
        bar: &[bar("send message", When::SessionLive)],
    },
    Binding {
        keys: &[Key::Char('R')],
        action: Action::Rebase,
        group: KeyGroup::Sessions,
        desc: "ask the agent to rebase the branch",
        bar: &[bar("rebase", When::SessionBehind)],
    },
    Binding {
        keys: &[Key::Char('i')],
        action: Action::Summary,
        group: KeyGroup::Sessions,
        desc: "show all of what Claude last said",
        bar: &[bar("read summary", When::HasTranscriptSummary)],
    },
    Binding {
        keys: &[Key::Char('d')],
        action: Action::Diff,
        group: KeyGroup::Sessions,
        desc: "show the diff of the session's worktree",
        bar: &[bar("show diff", When::HasDiff)],
    },
    Binding {
        keys: &[Key::Char('!')],
        action: Action::Shell,
        group: KeyGroup::Sessions,
        desc: "open a shell in the session's worktree",
        bar: &[bar("open shell", When::HasSession)],
    },
    Binding {
        keys: &[Key::Char('D')],
        action: Action::Remove,
        group: KeyGroup::Sessions,
        desc: "remove the worktree and branch (press twice)",
        bar: &[bar("remove", When::Removable)],
    },
    Binding {
        keys: &[Key::Char('c')],
        action: Action::Clean,
        group: KeyGroup::Sessions,
        desc: "remove all merged sessions (press twice)",
        bar: &[bar("clean merged", When::HasMergedSessions)],
    },
    Binding {
        keys: &[Key::Char('u')],
        action: Action::Restore,
        group: KeyGroup::Sessions,
        desc: "restore an archived session",
        bar: &[bar("restore", When::Restorable)],
    },
    Binding {
        keys: &[Key::Char('m')],
        action: Action::Merge,
        group: KeyGroup::PullRequests,
        desc: "merge the PR (press twice)",
        bar: &[bar("merge", When::Mergeable)],
    },
    Binding {
        keys: &[Key::Char('o')],
        action: Action::Open,
        group: KeyGroup::PullRequests,
        desc: "open on GitHub, or copy the URL from afar",
        bar: &[bar("open on GitHub", When::PageOpens), bar("copy URL", When::PageCopies)],
    },
    Binding {
        keys: &[Key::Char('y')],
        action: Action::CopyUrl,
        group: KeyGroup::PullRequests,
        desc: "copy the GitHub URL",
        bar: &[bar("copy URL", When::PageOpens)],
    },
    Binding {
        keys: &[Key::Char('r')],
        action: Action::Refresh,
        group: KeyGroup::App,
        desc: "load issues and PRs from GitHub now",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('/')],
        action: Action::Filter,
        group: KeyGroup::View,
        desc: "filter the list",
        bar: &[],
    },
    Binding {
        keys: &[Key::Code(KeyCode::Esc)],
        action: Action::ClearFilter,
        group: KeyGroup::View,
        desc: "clear the filter",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('S')],
        action: Action::Sort,
        group: KeyGroup::View,
        desc: "change the sort order",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char(':'), Key::Ctrl('p')],
        action: Action::Palette,
        group: KeyGroup::App,
        desc: "find and run an action",
        bar: &[],
    },
    Binding {
        keys: &[Key::Char('q'), Key::Ctrl('c')],
        action: Action::Quit,
        group: KeyGroup::App,
        desc: "quit",
        bar: &[bar("quit", When::Always)],
    },
    Binding {
        keys: &[Key::Char(',')],
        action: Action::Settings,
        group: KeyGroup::App,
        desc: "open the settings menu",
        bar: &[],
    },
];

pub(super) fn key_of(ev: &KeyEvent) -> Option<Key> {
    let plain = ev.modifiers.difference(KeyModifiers::SHIFT).is_empty();
    match ev.code {
        KeyCode::Char(c) if ev.modifiers.contains(KeyModifiers::CONTROL) => Some(Key::Ctrl(c.to_ascii_lowercase())),
        KeyCode::Char(c) if plain => Some(Key::Char(c)),
        KeyCode::Char(_) => None,
        code => Some(Key::Code(code)),
    }
}

pub(super) fn action_for(ev: &KeyEvent) -> Option<Action> {
    let key = key_of(ev)?;
    BINDINGS.iter().find(|b| b.keys.contains(&key)).map(|b| b.action)
}

/// `armed` is what a previous `m` or `D` armed; only the next press of that key uses it.
pub(super) fn act(state: &mut State, action: Action, armed: Option<&Armed>) -> Vec<Cmd> {
    match action {
        Action::GoTab(tab) => state.tab = tab,
        Action::Down => move_selection(state, Move::Down),
        Action::Up => move_selection(state, Move::Up),
        Action::Start => return start_key(state),
        Action::NewIssue => return new_issue_key(state),
        Action::Mark => mark_key(state),
        Action::Enter => match state.tab {
            Tab::Issues => return start_key(state),
            Tab::Prs => go_to_issue_of_pr(state),
            Tab::Sessions => return attach_key(state),
        },
        Action::Attach => return attach_key(state),
        Action::Stop => return stop_key(state),
        Action::Remove => return remove_key(state, armed),
        Action::Clean => return clean_key(state, armed),
        Action::Restore => return restore_key(state),
        Action::Open => return open_key(state),
        Action::CopyUrl => return copy_key(state),
        Action::Merge => return merge_key(state, armed),
        Action::Refresh => {
            let mut cmds = Vec::new();
            refresh_github(state, &mut cmds);
            cmds.extend(observe_now(state));
            return cmds;
        }
        Action::Filter => state.focus = Focus::Filter,
        Action::ClearFilter => state.filter_mut().clear(),
        Action::Sort => {
            if let Some(key) = selected_row(state) {
                select(state, key);
            }
            state.tabs.cycle_sort(state.tab);
        }
        Action::Settings => state.focus = Focus::Settings(Box::new(SettingsMenu::new(&state.config))),
        Action::Keybinds => state.focus = Focus::Keybinds { scroll: 0 },
        Action::Summary => return summary_key(state),
        Action::Diff => return diff_key(state),
        Action::Shell => return shell_key(state),
        Action::Message => return open_message(state),
        Action::Rebase => return rebase_key(state),
        Action::Palette => open_palette(state),
        Action::Quit => return vec![Cmd::Quit],
    }
    Vec::new()
}
