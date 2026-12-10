# Describe a new issue

A user presses `n` on the Issues tab, types or pastes a description, and an agent session writes and files the GitHub issue. dispatch never runs `gh issue create`. The session is keyed `Draft N`, shows on the Sessions tab with the title `New issue`, and runs on its own branch `dispatch/new-issue-N` in its own worktree.

## Sub-features

- `new-issue-open` opens the `Describe the issue` dialog with `n` on the Issues tab. On another tab the message row shows `Press n on the Issues tab to describe a new issue.`.
- `new-issue-type` types into one multi-line field. Enter adds a line. ctrl+s, ctrl+enter, or `[ Start ]` confirm. Esc or `[ Cancel ]` closes.
- `new-issue-empty` keeps the dialog open with `The description is empty.` when the text is blank.
- `new-issue-start` starts a session with the lowest free number. dispatch goes to the Sessions tab and the message row shows `Starting Draft N…`.
- `new-issue-refuse` makes `o` show `A new-issue session has no GitHub page yet.` and `m` show `A new-issue session has no PR.`.

## How to get to it (user POV)

- On the Issues tab, press `n`.

## Driving it with verify.sh

Preconditions:

- A run is up and `$V doctor "$RUN"` shows no `FAIL`.

- **Open.** Run `$V keys "$RUN" 1 n`. The dialog title is `Describe the issue` and the key bar is `ctrl+s to create · esc to cancel`. Run `$V shot "$RUN" new-issue-dialog`.
- **Empty.** Run `$V keys "$RUN" C-s`. The dialog stays open and shows `The description is empty.`.
- **Start.** Run `$V type "$RUN" 'a first line'`, `$V keys "$RUN" Enter`, `$V type "$RUN" 'a second line'`, then `$V keys "$RUN" C-s`. Run `$V wait "$RUN" 'Draft 1' 20`. The Sessions tab lists `Draft 1 New issue`.
- **Side effects.** `$V state "$RUN" after-new-issue` shows the worktree `.claude/worktrees/new-1` and a window `Draft 1`. `git config --get-regexp 'dispatch-new'` in the clone shows `branch.dispatch/new-issue-1.dispatch-new 1`. The argv in `$RUN/evidence/claude-calls.log` ends with `The description:` and the typed text between `"""` fences.
- **Restart.** `$V restart "$RUN"`, then `$V keys "$RUN" 3`. The session is still listed as `Draft 1 New issue`.

## Gotchas

- The fake claude never runs `gh`, so no issue is filed. The prompt in `claude-calls.log` is the proof of what a real agent is told.
- A start that fails shows `Starting Draft N failed: <error>.`.
