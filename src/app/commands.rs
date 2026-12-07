//! The command palette, from `:` or `ctrl+p`: a query field over the actions
//! of `BINDINGS`. A typed query narrows the list by a fuzzy match, and
//! `enter` runs the selected action as its key would.

use super::keys::{Action, BINDINGS, Binding, Key, act, applies, key_of};
use super::msg::Cmd;
use super::text_field::TextField;
use super::{Focus, State};
use crossterm::event::{KeyCode, KeyEvent};

/// The open palette. `at` indexes the entries that `entries` gives for the
/// query, so it is clamped each time they are read.
#[derive(Default)]
pub struct CommandPalette {
    pub query: TextField,
    pub at: usize,
}

/// One action that the palette lists.
pub struct Entry {
    pub binding: &'static Binding,
    /// The action does something on the selected row. The palette dims the
    /// others; `enter` still runs them, and the action says why it did nothing.
    pub applies: bool,
}

/// The actions that the palette can run. The palette itself, and the keys
/// that only move or act on the row as the other entries do, are left out.
fn listed(action: Action) -> bool {
    !matches!(action, Action::Palette | Action::Down | Action::Up | Action::Enter)
}

/// The text a query matches: the keys menu text, and each key bar text.
pub fn haystack(binding: &Binding) -> String {
    std::iter::once(binding.desc).chain(binding.bar.iter().map(|e| e.desc)).collect::<Vec<_>>().join(" ")
}

/// The entries for `query`: the ones that apply first, then the best match,
/// then the most recently run, then the order of `BINDINGS`.
pub fn entries(state: &State, query: &str) -> Vec<Entry> {
    let mut scored: Vec<(Entry, u32, usize, usize)> = BINDINGS
        .iter()
        .enumerate()
        .filter(|(_, b)| listed(b.action))
        .filter_map(|(index, binding)| {
            let score = fuzzy_score(&haystack(binding), query)?;
            let recent = state.recent.iter().position(|a| *a == binding.action).unwrap_or(usize::MAX);
            let applies = applies(state, binding);
            Some((Entry { binding, applies }, score, recent, index))
        })
        .collect();
    scored.sort_by_key(|(entry, score, recent, index)| (!entry.applies, std::cmp::Reverse(*score), *recent, *index));
    scored.into_iter().map(|(entry, ..)| entry).collect()
}

/// How well `query` matches `text`, higher is better, or `None` when the
/// query's characters are not all in the text, in order. Case is ignored and
/// spaces in the query are skipped. A match at the start of a word, and a
/// match just after the previous one, score more.
pub fn fuzzy_score(text: &str, query: &str) -> Option<u32> {
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let mut score = 0;
    let mut from = 0;
    let mut last: Option<usize> = None;
    for q in query.to_lowercase().chars().filter(|c| !c.is_whitespace()) {
        let at = from + text.get(from..)?.iter().position(|c| *c == q)?;
        let word_start = at == 0 || !text[at - 1].is_alphanumeric();
        score += 1 + if word_start { 3 } else { 0 } + if last == Some(at.wrapping_sub(1)) { 2 } else { 0 };
        last = Some(at);
        from = at + 1;
    }
    Some(score)
}

pub(super) fn open_palette(state: &mut State) {
    state.focus = Focus::Palette(Box::default());
}

pub(super) fn palette_key(state: &mut State, ev: &KeyEvent) -> Vec<Cmd> {
    let Focus::Palette(palette) = &state.focus else { return Vec::new() };
    let shown = entries(state, palette.query.text());
    let last = shown.len().saturating_sub(1);
    let chosen = shown.get(palette.at.min(last)).map(|e| e.binding.action);
    let Focus::Palette(palette) = &mut state.focus else { return Vec::new() };
    match key_of(ev) {
        Some(Key::Code(KeyCode::Esc)) => state.focus = Focus::List,
        Some(Key::Code(KeyCode::Down) | Key::Ctrl('n')) => palette.at = (palette.at + 1).min(last),
        Some(Key::Code(KeyCode::Up) | Key::Ctrl('p')) => palette.at = palette.at.min(last).saturating_sub(1),
        Some(Key::Code(KeyCode::Enter)) => {
            if let Some(action) = chosen {
                return run(state, action);
            }
        }
        _ => {
            if palette.query.edit(ev) {
                palette.at = 0;
            }
        }
    }
    Vec::new()
}

/// Closes the palette and runs `action` on the selected row, as its key
/// would. The action goes to the top of the recent list.
pub(super) fn run(state: &mut State, action: Action) -> Vec<Cmd> {
    state.focus = Focus::List;
    state.recent.retain(|a| *a != action);
    state.recent.insert(0, action);
    act(state, action, None)
}
