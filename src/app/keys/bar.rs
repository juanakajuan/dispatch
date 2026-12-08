use super::{BINDINGS, Binding, Key, When, labels};
use crate::app::batch::markable;
use crate::app::dialog::DialogField;
use crate::app::list::{RowKey, Tab, closed_issue_of_pr, current_session, is_behind, selected_row};
use crate::app::merge::merge_target;
use crate::app::remove::{has_merged_sessions, removable, restorable};
use crate::app::sessions::{can_start, s_goes_to_session};
use crate::app::summary::has_transcript_summary;
use crate::app::{Focus, OpenWith, State};
use crate::session::SessionState;
use crossterm::event::KeyCode;

/// One footer hint, shown as `<keys> to <desc>`: `keys` is written with
/// `Key::label`, and `key` is the key a click on it presses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub keys: String,
    pub desc: &'static str,
    pub key: Key,
}

fn hint(key: Key, desc: &'static str) -> Hint {
    Hint { keys: key.label(), desc, key }
}

/// A hint for two keys that do the same thing; a click presses the first.
fn hint2(key: Key, other: Key, desc: &'static str) -> Hint {
    Hint { keys: labels(&[key, other]), desc, key }
}

/// The hints the footer shows for the focus.
pub fn footer_hints(state: &State) -> Vec<Hint> {
    let (enter, esc) = (Key::Code(KeyCode::Enter), Key::Code(KeyCode::Esc));
    let (j, k, tab) = (Key::Char('j'), Key::Char('k'), Key::Code(KeyCode::Tab));
    match &state.focus {
        Focus::Filter => {
            let mut hints = vec![hint(enter, "keep"), hint(tab, "complete"), hint(esc, "clear")];
            if !state.config.saved_filters.is_empty() {
                hints.push(hint2(Key::Code(KeyCode::Down), Key::Code(KeyCode::Up), "pick a saved filter"));
            }
            hints
        }
        Focus::Message { .. } => vec![hint(enter, "send"), hint(esc, "cancel")],
        Focus::Palette(_) => {
            vec![
                hint(enter, "run"),
                hint2(Key::Code(KeyCode::Down), Key::Code(KeyCode::Up), "move"),
                hint(esc, "close"),
            ]
        }
        Focus::Dialog(dialog) => {
            let enter_adds_a_line = dialog.field == DialogField::Prompt;
            let start = if enter_adds_a_line { Key::Ctrl('s') } else { enter };
            vec![hint(start, "start"), hint(tab, "go to next field"), hint(esc, "cancel")]
        }
        Focus::NewIssue(_) => vec![hint(Key::Ctrl('s'), "create"), hint(esc, "cancel")],
        Focus::Batch(_) => {
            vec![hint(enter, "start"), hint(Key::Char(' '), "change mode"), hint(esc, "cancel")]
        }
        Focus::Settings(menu) if menu.edit.is_some() => vec![hint(enter, "save"), hint(esc, "cancel")],
        Focus::Settings(menu) if menu.at.is_typed() => {
            vec![hint2(j, k, "move"), hint(enter, "edit"), hint(esc, "cancel")]
        }
        Focus::Settings(_) => {
            let change = Hint { keys: labels(&[Key::Char('h'), Key::Char('l')]), desc: "change", key: Key::Char('l') };
            vec![hint2(j, k, "move"), change, hint(enter, "save"), hint(esc, "cancel")]
        }
        Focus::Keybinds { .. } | Focus::Summary { .. } | Focus::Diff { .. } => {
            vec![hint2(j, k, "scroll"), hint(esc, "close")]
        }
        Focus::List => key_bar(state),
    }
}

pub fn prompt_hint(state: &State) -> &'static str {
    match state.tab {
        Tab::Issues if can_start(state) => "/ to filter issues · s to start a session",
        Tab::Issues if s_goes_to_session(state) => "/ to filter issues · s to go to session",
        Tab::Issues => "/ to filter issues",
        Tab::Prs if can_start(state) => "/ to filter pull requests · s to start a session",
        Tab::Prs if s_goes_to_session(state) => "/ to filter pull requests · s to go to session",
        Tab::Prs => "/ to filter pull requests",
        Tab::Sessions => match current_session(state).map(|s| s.state) {
            Some(SessionState::Running | SessionState::NeedsYou) => "/ to filter sessions · a to attach",
            Some(SessionState::Exited) => "/ to filter sessions · a to resume",
            None => "/ to filter sessions",
        },
    }
}

/// Whether `when` holds for the selected row. The key bar shows an entry
/// only when it holds.
fn holds(state: &State, when: When) -> bool {
    let current = current_session(state);
    let session = current.map(|s| s.state);
    match when {
        When::Always => true,
        When::OnIssuesTab => state.tab == Tab::Issues,
        When::CanStart => can_start(state),
        When::GoesToSession => s_goes_to_session(state),
        When::Markable => markable(state),
        When::PrClosesIssue => closed_issue_of_pr(state).is_some(),
        When::SessionLive => session.is_some_and(SessionState::is_live),
        When::SessionExited => session == Some(SessionState::Exited),
        When::HasTranscriptSummary => has_transcript_summary(state),
        When::HasSession => current.is_some(),
        When::SessionBehind => current.is_some_and(|s| is_behind(state, s.key)),
        When::HasDiff => current.and_then(|s| state.work.get(&s.key)).is_some_and(|w| w.has_changes()),
        When::Removable => removable(state),
        When::Restorable => restorable(state),
        When::HasMergedSessions => state.tab == Tab::Sessions && has_merged_sessions(state),
        When::Mergeable => merge_target(state).is_ok(),
        When::PageOpens => has_page(state) && state.context.open_with != OpenWith::Clipboard,
        When::PageCopies => has_page(state) && state.context.open_with == OpenWith::Clipboard,
    }
}

/// Whether the binding does something on the selected row: one of its key
/// bar entries shows, or it has none, so it always applies.
pub fn applies(state: &State, binding: &Binding) -> bool {
    binding.bar.is_empty() || binding.bar.iter().any(|e| holds(state, e.when))
}

/// The key bar for the list. A click on an entry presses its binding's first key.
pub(in crate::app) fn key_bar(state: &State) -> Vec<Hint> {
    BINDINGS
        .iter()
        .filter_map(|b| Some((b, *b.keys.first()?)))
        .flat_map(|(b, key)| b.bar.iter().map(move |e| (e, key)))
        .filter(|(e, _)| holds(state, e.when))
        .map(|(e, key)| hint(key, e.desc))
        .collect()
}

fn has_page(state: &State) -> bool {
    selected_row(state).and_then(RowKey::github_ref).is_some()
}
