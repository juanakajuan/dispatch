# dispatch verification map

This directory is the maintained source for verifying what a dispatch user sees and does. Read this index, then use the matching feature file as the recipe. The harness is `verify.sh` from [../SKILL.md](../SKILL.md).

## Baseline preconditions

- Build and launch with `V=.claude/skills/verify/scripts/verify.sh; $V build; $V up`. Keep the printed `RUN=` path.
- `$V doctor "$RUN"` shows no `FAIL`.
- The data is live GitHub data of the run's repo. It changes while you work: issues close, PRs merge. Pick targets from the screen at run time, never from numbers in this map.
- The journeys need at least one open issue, and the merge journey needs an open PR. If the default repo has none, `down` and `up --repo OWNER/NAME` with a repo that has them. Report which repo you used.
- The repo must have fewer than about 50 PRs in total, or the PR fetch times out (see [../SKILL.md](../SKILL.md)). Check a repo before `up` with dispatch's own fields. If this command fails with `HTTP 502` or `HTTP 504`, dispatch fails too:

  ```sh
  gh pr list -R OWNER/NAME --state all --limit 100 \
    --json number,state,isDraft,isCrossRepository,maintainerCanModify,mergeStateStatus,statusCheckRollup,mergeable,closingIssuesReferences \
    -q '.[] | select(.state == "OPEN") | "#\(.number) draft=\(.isDraft) fork=\(.isCrossRepository) edits=\(.maintainerCanModify) \(.mergeStateStatus) closes=\([.closingIssuesReferences[].number])"'
  ```

  A direct merge needs a `CLEAN` PR with `draft=false`. The merge new-session and handoff journeys need a PR with `draft=false`, `fork=false` (or `fork=true edits=true`), and a state such as `UNSTABLE`, `DIRTY`, `BEHIND`, or `BLOCKED`. With a `closes=` issue the fix session is for that issue. With `closes=[]` it is a PR session (`PR #P`). A PR session from `s` needs only an open PR.
- Never drive a dispatch that this run did not start.

## Driving conventions

- Send keys only with `$V keys "$RUN" …` and `$V type "$RUN" …`. They go to the dispatch pane by its pane id, even when another window is active.
- After each key that changes state, `$V wait` for the text that proves the change. Do not sleep.
- Number keys switch tabs: `1` Issues, `2` Pull requests, `3` Sessions. The prompt tells which tab has focus (`/ to filter issues`, `/ to filter pull requests`, `/ to filter sessions`), and `enter to go to issue` shows only on tab 2 for a PR that closes an issue.
- Find a row by `#<number> `. Move to it with `j` and `k`. The selected row starts with `❯`. The selection of each tab stays when you leave the tab and come back.

## Proof and skip reporting

- Save a `shot` before and after each action that you prove.
- Save a `state` after each action that changes git or tmux (start, stop, resume, merge handoff).
- Quote the log line that proves a side effect: `claude-calls.log` for a start or a sent prompt, `browser.log` for open, `gh-blocked.log` for a merge.
- Name the repo, the issue or PR number, and the evidence file for each claim.
- If a precondition is missing (no open issue, no open PR), report the journey as not verified and say why. Do not prove it through a different path.

## Keep the recipes true

If you change a key, a screen, or a flow, update its recipe here in the same commit. No check catches a stale recipe. `verify_test.sh` checks only the shape of a feature file.

## Features

- [Issue and PR lists](./lists.md): tabs, fetch freshness, refresh, filter, sort, PR icons on issue rows.
- [Start a session](./start-session.md): the start dialog for an issue or a PR, its fields, and the worktree, marker, and window it makes.
- [Start several sessions](./batch-start.md): Space marks issues, and one dialog starts a session for each.
- [Describe a new issue](./new-issue.md): `n` opens a dialog, and an agent session files the issue.
- [Sessions](./sessions.md): session states, attach, stop, resume, remove, archive and restore, and bulk clean.
- [Merge](./merge.md): the two-press `m` flow, direct merge, the fix session (for an issue or for the PR), and the handoff to an agent.
- [Open on GitHub](./open-on-github.md): `o` on an issue, a PR, or a session.
- [Settings and keys](./settings-and-keybinds.md): the `,` settings menu, the `?` keys menu, and the key bar.
