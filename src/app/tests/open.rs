use super::*;
use crate::viewer::Viewer;

fn opens(cmds: &[Cmd]) -> Vec<GithubRef> {
    cmds.iter()
        .filter_map(|c| match c {
            Cmd::Job(Job::Read(ReadJob::Open(t))) => Some(*t),
            _ => None,
        })
        .collect()
}

#[test]
fn o_opens_the_selected_issue_pr_or_session_issue() {
    let (mut state, _) = app();
    press(&mut state, key('j'));
    assert_eq!(opens(&press(&mut state, key('o'))), [GithubRef::Issue(IssueNumber(2))]);
    assert!(state.toast.as_ref().is_some_and(|t| t.text() == "Opening issue #2 on GitHub…"));

    press(&mut state, key('2'));
    press(&mut state, key('j'));
    assert_eq!(opens(&press(&mut state, key('o'))), [GithubRef::Pr(PrNumber(11))]);

    state.sessions.insert(issue_key(7), session(7, SessionState::Running));
    press(&mut state, key('3'));
    assert_eq!(
        opens(&press(&mut state, key('o'))),
        [GithubRef::Issue(IssueNumber(7))],
        "an issue not in the list still opens"
    );
}

#[test]
fn o_on_an_empty_list_sends_nothing() {
    let (mut state, _) = app();
    press(&mut state, key('3'));
    assert!(press(&mut state, key('o')).is_empty());
    assert!(state.toast.as_ref().is_some_and(|t| t.text() == "Nothing to open."));

    press(&mut state, key('1'));
    press(&mut state, key('/'));
    for c in "zzz".chars() {
        press(&mut state, key(c));
    }
    press(&mut state, code(KeyCode::Enter));
    assert!(press(&mut state, key('o')).is_empty(), "a filter that hides every row");
}

#[test]
fn o_while_filtering_types_into_the_filter() {
    let (mut state, _) = app();
    press(&mut state, key('/'));
    assert!(press(&mut state, key('o')).is_empty());
    assert_eq!(state.filter(), "o");
}

#[test]
fn o_over_ssh_copies_the_url_instead_of_opening_a_browser() {
    let (mut state, _) = app();
    state.context.open_with = OpenWith::Clipboard;
    press(&mut state, key('j'));
    let cmds = press(&mut state, key('o'));
    assert!(matches!(cmds.as_slice(), [Cmd::Job(Job::Read(ReadJob::FetchPageUrl(GithubRef::Issue(IssueNumber(2)))))]));
    assert!(state.toast.as_ref().is_some_and(|t| t.text() == "Copying the issue #2 URL…"));
    let bar = key_bar(&state);
    let bar: Vec<_> = bar.iter().filter(|b| b.keys == "o").map(|b| (b.keys.as_str(), b.desc)).collect();
    assert_eq!(bar, [("o", "copy URL")]);

    let target = GithubRef::Issue(IssueNumber(2));
    let url = "https://github.com/o/r/issues/2".to_string();
    let cmds = press(&mut state, Msg::PageUrl { target, result: Ok(url.clone()) });
    assert!(matches!(cmds.as_slice(), [Cmd::Copy { target: t, text }] if *t == target && *text == url));

    press(&mut state, Msg::Copied { target, result: Ok(url) });
    assert!(
        state.toast.as_ref().is_some_and(|t| t.text() == "Copied https://github.com/o/r/issues/2."),
        "the toast shows the URL, because a terminal can ignore OSC 52 without an error"
    );
}

#[test]
fn a_failed_url_lookup_or_copy_shows_the_error() {
    let (mut state, _) = app();
    let target = GithubRef::Pr(PrNumber(10));
    assert!(press(&mut state, Msg::PageUrl { target, result: Err(gh_error("gh down")) }).is_empty());
    assert_eq!(toast(&state), "Copying the PR #10 URL failed: gh failed with code 1: gh down.");
    let no_tmux = crate::clipboard::CopyError::Tmux(crate::proc::fake::fail("tmux", 1, "no tmux"));
    press(&mut state, Msg::Copied { target, result: Err(no_tmux) });
    assert_eq!(toast(&state), "Copying the PR #10 URL failed: tmux failed with code 1: no tmux.");
}

#[test]
fn a_failed_open_shows_the_error_and_a_success_is_quiet() {
    let (mut state, _) = app();
    let target = GithubRef::Pr(PrNumber(10));
    assert!(press(&mut state, Msg::Opened { target, result: Ok(()) }).is_empty());
    assert!(state.toast.is_none());
    press(&mut state, Msg::Opened { target, result: Err(gh_error("no browser")) });
    assert_eq!(toast(&state), "Opening PR #10 failed: gh failed with code 1: no browser.");
}

fn o_and_y_hints(state: &State) -> Vec<(String, &'static str)> {
    key_bar(state).into_iter().filter(|h| h.keys == "o" || h.keys == "y").map(|h| (h.keys, h.desc)).collect()
}

#[test]
fn y_copies_the_url_whatever_o_does() {
    for with in [OpenWith::Browser, OpenWith::Clipboard, OpenWith::Herdr] {
        let (mut state, _) = app();
        state.context.open_with = with;
        press(&mut state, key('j'));
        let cmds = press(&mut state, key('y'));
        assert!(
            matches!(cmds.as_slice(), [Cmd::Job(Job::Read(ReadJob::FetchPageUrl(GithubRef::Issue(IssueNumber(2)))))]),
            "{with:?}"
        );
        assert_eq!(toast(&state), "Copying the issue #2 URL…", "{with:?}");
    }
}

#[test]
fn y_on_an_empty_list_or_a_new_issue_session_sends_nothing() {
    let (mut state, _) = app();
    press(&mut state, key('3'));
    assert!(press(&mut state, key('y')).is_empty());
    assert_eq!(toast(&state), "Nothing to open.");
}

#[test]
fn the_bar_shows_y_beside_an_o_that_opens_and_only_o_when_o_copies() {
    let (mut state, _) = app();
    for with in [OpenWith::Browser, OpenWith::Herdr] {
        state.context.open_with = with;
        let want = [("o".to_string(), "open on GitHub"), ("y".to_string(), "copy URL")];
        assert_eq!(o_and_y_hints(&state), want, "{with:?}");
    }
    state.context.open_with = OpenWith::Clipboard;
    assert_eq!(o_and_y_hints(&state), [("o".to_string(), "copy URL")], "over SSH o already copies");
}

#[test]
fn o_in_herdr_asks_where_the_app_is_first() {
    let (mut state, _) = app();
    state.context.open_with = OpenWith::Herdr;
    press(&mut state, key('j'));
    let target = GithubRef::Issue(IssueNumber(2));
    let cmds = press(&mut state, key('o'));
    assert!(matches!(cmds.as_slice(), [Cmd::Job(Job::Read(ReadJob::FindViewer(t)))] if *t == target));
    assert!(state.toast.is_none(), "the answer picks the toast");

    assert_eq!(opens(&press(&mut state, Msg::ViewerFound { target, viewer: Viewer::Local })), [target]);
    assert_eq!(toast(&state), "Opening issue #2 on GitHub…");

    let cmds = press(&mut state, Msg::ViewerFound { target, viewer: Viewer::RemoteHerdrApp });
    assert!(matches!(cmds.as_slice(), [Cmd::Job(Job::Read(ReadJob::FetchPageUrl(t)))] if *t == target));
    assert_eq!(toast(&state), "The herdr app is on another machine, so copying the issue #2 URL…");
}
