//! `n` on the Issues tab: describe a new issue in your own words, and an
//! agent session writes and files it. dispatch never calls `gh issue create`.

use super::keys::{Key, key_of};
use super::list::Tab;
use super::msg::Cmd;
use super::sessions::{begin_start, goto_session};
use super::toast;
use super::{Focus, State};
use crate::domain::{BranchName, DraftNumber, Mode, SessionKey};
use crate::session::request::{StartFrom, StartRequest, prompt_for_new_issue};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub struct NewIssueDialog {
    pub text: tui_textarea::TextArea<'static>,
    /// Inline validation error. The dialog stays open.
    pub error: Option<String>,
}

pub(super) fn new_issue_key(state: &mut State) -> Vec<Cmd> {
    if state.tab == Tab::Issues {
        state.focus =
            Focus::NewIssue(Box::new(NewIssueDialog { text: tui_textarea::TextArea::default(), error: None }));
    } else {
        toast::info(state, "Press n on the Issues tab to describe a new issue.".to_string());
    }
    Vec::new()
}

/// The lowest number that no session, start in flight, or archive uses.
fn next_draft(state: &State) -> DraftNumber {
    let used: std::collections::BTreeSet<DraftNumber> = state
        .sessions
        .keys()
        .chain(state.starting.iter())
        .chain(state.archives.keys().map(|id| &id.key))
        .filter_map(|key| match key {
            SessionKey::NewIssue(n) => Some(*n),
            SessionKey::Issue(_) | SessionKey::Pr(_) => None,
        })
        .collect();
    (1..=u32::MAX).map(DraftNumber).find(|n| !used.contains(n)).unwrap_or(DraftNumber(u32::MAX))
}

pub(super) fn new_issue_dialog_key(state: &mut State, ev: &KeyEvent) -> Vec<Cmd> {
    let Focus::NewIssue(dialog) = &mut state.focus else { return Vec::new() };
    match key_of(ev) {
        Some(Key::Code(KeyCode::Esc)) => state.focus = Focus::List,
        Some(Key::Ctrl('s')) => return confirm(state),
        Some(Key::Code(KeyCode::Enter)) if ev.modifiers.contains(KeyModifiers::CONTROL) => return confirm(state),
        _ => {
            dialog.text.input(*ev);
            dialog.error = None;
        }
    }
    Vec::new()
}

fn confirm(state: &mut State) -> Vec<Cmd> {
    let Focus::NewIssue(dialog) = &mut state.focus else { return Vec::new() };
    let description = dialog.text.lines().join("\n").trim().to_string();
    if description.is_empty() {
        dialog.error = Some("The description is empty.".to_string());
        return Vec::new();
    }
    let draft = next_draft(state);
    let key = SessionKey::NewIssue(draft);
    let req = StartRequest {
        key,
        branch: BranchName::new_issue(draft),
        mode: Mode::Implement,
        model: None,
        prompt: prompt_for_new_issue(&description),
        from: StartFrom::Base,
    };
    let cmd = begin_start(state, req);
    state.focus = Focus::List;
    goto_session(state, key);
    toast::info(state, format!("Starting {key}…"));
    vec![cmd]
}
