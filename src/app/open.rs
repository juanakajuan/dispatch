use super::list::selected_row;
use super::msg::{Cmd, Job, ReadJob};
use super::toast;
use super::{OpenWith, State};
use crate::clipboard::CopyError;
use crate::domain::GithubRef;
use crate::github::GhError;
use crate::viewer::Viewer;

/// `o`: the target is fixed at the key press, so a refresh before the job
/// runs can not change what opens.
pub(super) fn open_key(state: &mut State) -> Vec<Cmd> {
    let Some(target) = page_of_selection(state) else { return Vec::new() };
    match state.context.open_with {
        OpenWith::Browser => open(state, target),
        OpenWith::Clipboard => copy(state, target),
        OpenWith::Herdr => vec![Cmd::Job(Job::Read(ReadJob::FindViewer(target)))],
    }
}

/// `y`: copy the URL wherever the screen is.
pub(super) fn copy_key(state: &mut State) -> Vec<Cmd> {
    page_of_selection(state).map_or_else(Vec::new, |target| copy(state, target))
}

/// A browser opened here would be on the wrong machine when the herdr app is
/// on another one, so the URL goes to that app's clipboard instead.
pub(super) fn viewer_found(state: &mut State, target: GithubRef, viewer: Viewer) -> Vec<Cmd> {
    match viewer {
        Viewer::Local => open(state, target),
        Viewer::RemoteHerdrApp => {
            toast::info(state, format!("The herdr app is on another machine, so copying the {target} URL…"));
            vec![Cmd::Job(Job::Read(ReadJob::FetchPageUrl(target)))]
        }
    }
}

fn page_of_selection(state: &mut State) -> Option<GithubRef> {
    let Some(row) = selected_row(state) else {
        toast::info(state, "Nothing to open.".to_string());
        return None;
    };
    let target = row.github_ref();
    if target.is_none() {
        toast::info(state, "A new-issue session has no GitHub page yet.".to_string());
    }
    target
}

fn open(state: &mut State, target: GithubRef) -> Vec<Cmd> {
    toast::info(state, format!("Opening {target} on GitHub…"));
    vec![Cmd::Job(Job::Read(ReadJob::Open(target)))]
}

fn copy(state: &mut State, target: GithubRef) -> Vec<Cmd> {
    toast::info(state, format!("Copying the {target} URL…"));
    vec![Cmd::Job(Job::Read(ReadJob::FetchPageUrl(target)))]
}

pub(super) fn opened(state: &mut State, target: GithubRef, result: Result<(), GhError>) -> Vec<Cmd> {
    if let Err(e) = result {
        toast::error(state, toast::failed(format!("Opening {target}"), e));
    }
    Vec::new()
}

pub(super) fn page_url(state: &mut State, target: GithubRef, result: Result<String, GhError>) -> Vec<Cmd> {
    match result {
        Ok(text) => vec![Cmd::Copy { target, text }],
        Err(e) => {
            toast::error(state, toast::failed(format!("Copying the {target} URL"), e));
            Vec::new()
        }
    }
}

pub(super) fn copied(state: &mut State, target: GithubRef, result: Result<String, CopyError>) -> Vec<Cmd> {
    match result {
        Ok(url) => toast::info(state, format!("Copied {url}.")),
        Err(e) => toast::error(state, toast::failed(format!("Copying the {target} URL"), e)),
    }
    Vec::new()
}
