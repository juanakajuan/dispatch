use super::{DraftNumber, GithubRef, IssueNumber, PrNumber};

/// What a session is for. An issue session keeps the legacy markers and
/// dirs; a PR session has its own, so PR #7 and issue #7 never collide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SessionKey {
    Issue(IssueNumber),
    Pr(PrNumber),
    /// A session that files a new issue. It has no GitHub page until the
    /// agent creates one.
    NewIssue(DraftNumber),
}

impl SessionKey {
    /// The worktree directory name: `<n>` for an issue, `pr-<n>` for a PR,
    /// `new-<n>` for a new-issue session.
    pub fn dir_name(self) -> String {
        match self {
            SessionKey::Issue(n) => n.0.to_string(),
            SessionKey::Pr(n) => format!("pr-{}", n.0),
            SessionKey::NewIssue(n) => format!("new-{}", n.0),
        }
    }

    /// The GitHub page this session works on. A new-issue session has none.
    pub fn github_ref(self) -> Option<GithubRef> {
        match self {
            SessionKey::Issue(n) => Some(GithubRef::Issue(n)),
            SessionKey::Pr(n) => Some(GithubRef::Pr(n)),
            SessionKey::NewIssue(_) => None,
        }
    }
}

impl std::fmt::Display for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionKey::Issue(n) => write!(f, "{n}"),
            SessionKey::Pr(n) => write!(f, "PR {n}"),
            SessionKey::NewIssue(n) => write!(f, "{n}"),
        }
    }
}

impl From<IssueNumber> for SessionKey {
    fn from(n: IssueNumber) -> SessionKey {
        SessionKey::Issue(n)
    }
}

impl From<PrNumber> for SessionKey {
    fn from(n: PrNumber) -> SessionKey {
        SessionKey::Pr(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_keys_display_order_and_name_their_dir() {
        let issue = SessionKey::Issue(IssueNumber(7));
        let pr = SessionKey::Pr(PrNumber(7));
        assert_eq!((issue.to_string(), pr.to_string()), ("#7".to_string(), "PR #7".to_string()));
        assert_eq!((issue.dir_name(), pr.dir_name()), ("7".to_string(), "pr-7".to_string()));
        assert!(issue < pr && pr < SessionKey::Pr(PrNumber(8)));
        assert_ne!(issue, pr);
        assert_eq!(issue.github_ref(), Some(GithubRef::Issue(IssueNumber(7))));
        assert_eq!(pr.github_ref(), Some(GithubRef::Pr(PrNumber(7))));
        let draft = SessionKey::NewIssue(DraftNumber(2));
        assert_eq!(
            (draft.to_string(), draft.dir_name(), draft.github_ref()),
            ("Draft 2".to_string(), "new-2".to_string(), None)
        );
        assert!(pr < draft);
    }
}
