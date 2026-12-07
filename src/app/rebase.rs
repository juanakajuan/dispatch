//! `R`: ask the session's agent to rebase its branch onto the base.

use super::list::current_session;
use super::msg::{Cmd, Job, SendKind, WriteJob};
use super::sessions::{no_session, start_again};
use super::{State, toast};
use crate::session::rebase_prompt;
use crate::session::request::Launch;

/// A live session gets the prompt typed into it. An exited one resumes with
/// the prompt as its next message.
pub(super) fn rebase_key(state: &mut State) -> Vec<Cmd> {
    let Some(session) = current_session(state) else {
        no_session(state);
        return Vec::new();
    };
    let (key, harness, live) = (session.key, session.harness, session.state.is_live());
    let behind = state.work.get(&key).map_or(0, |w| w.behind);
    let base = state.context.base.clone();
    if behind == 0 {
        toast::info(state, format!("{key} is not behind {base}."));
        return Vec::new();
    }
    let text = rebase_prompt(&base, behind);
    if live {
        toast::info(state, format!("Asking {key}'s agent to rebase onto {base}…"));
        vec![Cmd::Job(Job::Write(WriteJob::Send { key, kind: SendKind::Rebase, text }))]
    } else if harness.has_transcript() && !state.transcripts.contains_key(&key) {
        start_again(state, key);
        Vec::new()
    } else {
        let launch = Launch::for_session(&state.config, harness);
        toast::info(state, format!("Resuming {key} and asking its agent to rebase onto {base}…"));
        vec![Cmd::Job(Job::Write(WriteJob::Resume(key, launch, Some(text))))]
    }
}
