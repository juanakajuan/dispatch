use crate::config::{AgentCommand, Config, Harness};
use crate::domain::{BranchName, Issue, Mode, ModelName, PullRequest, RepoSlug, SessionKey};

/// What the start dialog hands over after validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartRequest {
    pub key: SessionKey,
    pub branch: BranchName,
    pub mode: Mode,
    /// `None` runs the harness's default model and adds no flag.
    pub model: Option<ModelName>,
    pub prompt: String,
    pub from: StartFrom,
}

/// Where a new branch starts. Used only when `branch` does not exist locally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartFrom {
    /// The default branch, for new work on an issue.
    Base,
    /// The branch of the same name on origin, for work on an open PR.
    Origin,
    /// `branch` in the fork `repo`, for work on an open PR from a fork that
    /// allows edits from maintainers. The new branch tracks it.
    Fork { repo: RepoSlug, branch: BranchName },
}

/// The config that shapes a start or resume. It is a value the caller passes
/// per call, so a settings change reaches the next session with no shared
/// state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub detect_waiting: bool,
    pub harness: Harness,
    pub command: AgentCommand,
}

impl Launch {
    pub fn from_config(config: &Config) -> Launch {
        Launch::for_session(config, config.harness)
    }

    /// For a session that already runs `harness`, which may not be the
    /// configured one.
    pub fn for_session(config: &Config, harness: Harness) -> Launch {
        Launch { detect_waiting: config.detect_waiting, harness, command: config.agent_command(harness) }
    }
}

/// The editable defaults the start dialog opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartDefaults {
    pub branch: BranchName,
    pub mode: Mode,
    pub prompt: String,
}

pub fn start_defaults(issue: &Issue) -> StartDefaults {
    StartDefaults { branch: branch_for(issue), mode: Mode::Implement, prompt: prompt_for(issue) }
}

/// `fix/142-retry-queue-drops-jobs`. Prefix from the first matching label
/// (bug -> fix, docs/documentation -> docs, chore -> chore, else feat).
/// Slug: lowercase ASCII alnum words, first 4, joined by `-`.
/// Always yields a valid `BranchName` (the slug can be empty: `feat/142`).
pub(super) fn branch_for(issue: &Issue) -> BranchName {
    let prefix = issue
        .labels
        .iter()
        .find_map(|l| match l.to_ascii_lowercase().as_str() {
            "bug" => Some("fix"),
            "docs" | "documentation" => Some("docs"),
            "chore" => Some("chore"),
            _ => None,
        })
        .unwrap_or("feat");
    let slug = issue
        .title
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join("-");
    let name = if slug.is_empty() {
        format!("{prefix}/{}", issue.number.0)
    } else {
        format!("{prefix}/{}-{slug}", issue.number.0)
    };
    BranchName::parse(&name).unwrap_or_else(|_| BranchName::numbered(issue.number))
}

pub(super) fn prompt_for(issue: &Issue) -> String {
    let n = issue.number.0;
    format!(
        "Implement GitHub issue #{n}: {}\n\nRead the issue and its comments with `gh issue view {n} --comments`.\nAdd or update tests. Open a ready-for-review PR (not a draft) that closes #{n} when the tests pass.",
        issue.title
    )
}

/// The prompt for a session that files a new issue from the user's own
/// words. The agent creates the issue with `gh`; dispatch never does.
pub fn prompt_for_new_issue(description: &str) -> String {
    format!(
        "Create a new GitHub issue in this repo from the description below. It is the user's own words and may be dictated, so expect rough wording.\n\n\
1. Read the repo as needed to understand it: the code, the README, and AGENTS.md or CLAUDE.md if they exist.\n\
2. Search the existing issues for a duplicate with `gh issue list --search \"<keywords>\" --state all`. If one already covers it, stop and report its URL. Do not create another.\n\
3. Write a clear title and a body that states the problem or idea, what the user wants, and any open questions.\n\
4. Run `gh label list` and pick the existing labels that fit. Do not invent labels.\n\
5. Create the issue with `gh issue create --title ... --body ... --label ...`.\n\
6. Report the new issue's URL.\n\n\
Do not change any code, commit, or open a PR.\n\n\
The description:\n\n\"\"\"\n{description}\n\"\"\""
    )
}

/// The prompt for a session on an open PR. The branch name stays out of it,
/// because a fork's author chose that name; the worktree is already on it.
pub fn prompt_for_pr(pr: &PullRequest) -> String {
    let n = pr.number.0;
    format!(
        "Work on GitHub PR #{n}: {}\n\nRead the PR and its comments with `gh pr view {n} --comments`, and its diff with `gh pr diff {n}`. This worktree is on the PR's branch. Review the change, then fix what needs fixing, add or update tests, and push to the PR's branch.",
        pr.title
    )
}
