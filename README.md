# dispatch

dispatch is a terminal app for one GitHub project. It lists the open issues and the pull requests. You pick an issue and start an agent session for it. The agent is Claude Code by default. Codex CLI, OpenCode, Antigravity CLI, and pi also work (see [Config](#config)). Each session gets its own git worktree and its own tmux window.

## Requirements

- `git`
- `tmux`
- `gh`, logged in (`gh auth status`)
- `claude`, the Claude Code CLI, or the program of the harness you choose: `codex`, `opencode`, `agy`, or `pi`
- A Rust toolchain to build it

Run dispatch inside a git checkout that has a GitHub remote called `origin`. The remote must have a default branch ref. If `git symbolic-ref refs/remotes/origin/HEAD` fails, run `git remote set-head origin --auto`.

## Install

```
cargo install --path .
```

Then run `dispatch` in the checkout. It takes no arguments. `dispatch --help` (or `-h`) prints the usage and the config file path, and `dispatch --version` (or `-V`) prints the version. Both work outside a git checkout. Any other argument is an error, and dispatch exits with code 2.

## Use

There are three tabs: Issues, Pull requests, and Sessions. Each tab shows its rows in groups, for example `Needs you`, `Working`, and `Open` on the Issues tab.

dispatch fetches the issues and the pull requests every 60 seconds. Press `r` to fetch them now. On the Issues and Pull requests tabs, the header shows how old the list is, after the repo name:

| Text | Meaning |
|---|---|
| `loading…` | The first fetch has not finished |
| `updated 12s ago` gray | The last fetch worked. The time counts from when the response arrived |
| `refreshing…` | A fetch is running. The list stays until the new data arrives |
| `refresh failed 40s ago` yellow | The last fetch failed. The list shows the data from the last fetch that worked, and the message row shows the error |

To start a session, select an issue and press `s`, press Enter, or double-click it. A dialog opens with these fields:

- Branch, for example `fix/142-retry-queue-drops-jobs`.
- Mode: plan first, or implement directly.
- Model: `default`, or a model from the list of the configured harness. For Claude the list is `opus`, `sonnet`, and `haiku`. Left, Right, and Space change it. `default` adds no flag, so the harness uses its own default model. Any other choice adds `--model <model>`. See `models` in [Config](#config).
- Prompt. You can edit it.

The dialog shows the exact commands. Press Ctrl-S (or Enter on a one-line field) to start.

dispatch then does this:

1. It fetches the default branch.
2. It runs `git worktree add .claude/worktrees/<issue> -b <branch> origin/<default>` in the main checkout. Before the first worktree, it adds `.claude/worktrees/` to `.git/info/exclude`, so `git status` in the main checkout does not show the worktrees. dispatch does not change your `.gitignore`.
3. It opens a tmux window named `#<issue>` that runs the harness with the prompt in the worktree. For Claude this is `claude [--permission-mode plan] "<prompt>"`. The prompt has no `/skill` prefix. A SessionStart hook, such as pstack's, picks the workflow.

Each worktree is a new directory inside the repo. Claude Code asks if you trust the directory the first time, unless you trusted a parent directory before. If you trusted the repo, the question does not show. Otherwise, attach to the session with `a` to answer. With tmux and `detect_waiting`, the session shows `needs you` until Claude starts, so it shows `needs you` during this question.

Worktrees that an older dispatch made next to the repo, at `../<repo>-<issue>`, still show as sessions and still resume. Only new worktrees go to `.claude/worktrees/`.

### Start a session for a PR

A session does not need an issue. On the Pull requests tab, select an open or draft PR and press `s`. The dialog opens on the PR's own branch. The branch line reads `<branch> (PR branch)` and you cannot edit it. You can change the mode and the prompt. The prompt tells Claude to read the PR with `gh pr view <n> --comments` and `gh pr diff <n>`, to fix what needs fixing, and to push to the PR's branch.

- A PR from this repo starts from `origin/<branch>`.
- A PR from a fork starts on the local branch `fork/pr-<n>`, only when the PR lets maintainers push to it. dispatch never puts the fork's branch name in the prompt.
- If a session already runs on the PR's branch, `s` goes to that session.
- A merged or closed PR shows `PR #<n> is not open.`

A PR session has the key `PR #<n>`. It uses the tmux window `PR #<n>` and the worktree `.claude/worktrees/pr-<n>`, so PR 7 and issue 7 never share a session. It shows in the Sessions list with the PR's title, and `a`, `x`, `t`, `i`, `D`, `m`, and `o` work on it. `o` opens the PR.

If dispatch runs inside tmux, the window goes into your current tmux session. If not, dispatch creates a detached session named `dispatch-<repo>`. In that case `a` suspends dispatch and runs `tmux attach`. Detach with `Ctrl-b d` to come back.

An issue row without a session shows the state of the pull request that closes it, before the number. A row on the Pull requests tab shows the same icon for its PR. Each icon has one meaning in this column: `●` is always a running session, never a PR.

| Icon | Meaning |
|---|---|
| `·` gray | No PR, or only closed PRs |
| `◌` gray | Draft PR |
| `◉` yellow | Open PR, checks running |
| `◉` red | Open PR, checks failing |
| `◉` green | Open PR, checks passing |
| `◉` white | Open PR, no checks |
| `✓` purple | Merged PR |
| `✗` gray | Closed PR (Pull requests tab) |

If more than one PR closes the issue, the row shows the most advanced one: merged, then open, then draft. A PR counts when GitHub links it to the issue, for example with `Closes #5` in its description. Press `r` to refresh.

dispatch loads issues and PRs again every 60 seconds and when you press `r`. It also loads them a few seconds after these events, because they often change GitHub data:

- A session starts or stops.
- A session's Claude goes from working to `needs you`, or exits.
- The terminal gets focus back, for example after you merge a PR in the browser. Inside tmux, this needs `set -g focus-events on`.

A burst of events makes one load, at most one each 5 seconds.

## Keys

| Key | Action |
|---|---|
| `j` / `k`, arrows | Move the selection |
| `1` `2` `3` | Switch tab |
| `s`, Enter | Start a session for the selected issue (or go to its session). `s` also starts a session for the selected PR on the Pull requests tab |
| Enter on a PR | Go to the issue the PR closes |
| `a` | Attach to the session. If the agent has exited, resume it with its resume command (`claude --continue`, `codex resume --last`, and so on). Only a Claude session with no conversation starts again instead |
| `R` | Ask the session's agent to rebase its branch onto the default branch. It works when the row shows `⇣N`. A live session gets the request as a message. An exited session resumes with the request as its next message. See [Behind the default branch](#behind-the-default-branch) |
| `x` | Stop the session. The window closes. The worktree stays |
| `i` | Show all of what the session's Claude said last. Other harnesses show `<Name> does not report what it said.` `j` / `k` scroll it. `i` or Esc closes it. See [What Claude said](#what-claude-said) |
| `d` | Show the diff of the session's worktree against the default branch: commits ahead, uncommitted changes, and untracked files. `j` / `k` scroll it. `d` or Esc closes it |
| `!` | Open a plain shell in the session's worktree, in a new window of the multiplexer. Claude's window stays as it is. It works for an exited session too. With hc, the shell joins the worktree's space |
| `D` | Remove the worktree and the branch of a session that has exited or whose PR is merged. Press `D` twice to confirm. See [Remove a session's worktree](#remove-a-sessions-worktree) |
| `c` | Remove all clean merged sessions. Press `c` twice to confirm. See [Remove a session's worktree](#remove-a-sessions-worktree) |
| `u` | Restore the selected archived session. Filter with `state:archived` to list them. See [Restore an archived session](#restore-an-archived-session) |
| `m` | Merge the selected PR, or the PR of the selected issue or session. Press `m` twice to confirm. A draft is marked ready first. A merge closes the session on the PR's branch. See [Merge](#merge) |
| `o` | Open the selected issue or PR on GitHub. On the Sessions tab, open the session's issue. Where the screen is on another machine, `o` copies the URL instead, because a browser would open on the machine that runs dispatch: over SSH, and in a herdr app terminal while a herdr app on another machine is connected to this machine's core |
| `y` | Copy the URL of the selected issue or PR to the clipboard of the terminal you look at, on any connection |
| `r` | Fetch the issues and pull requests now |
| `/` | Filter the tab. Enter keeps it, Esc clears it. Up and Down put your saved filters in the prompt. See [Filter](#filter) |
| `S` | Change the sort order of the tab. See [Order](#order) |
| `q`, Ctrl-C | Quit |
| `,` | Open the settings menu. See [Config](#config) |
| `?` | Show all keys. `j` / `k` scroll the list. `?` or Esc closes it |
| `:`, Ctrl-P | Open the command palette. Type to find an action by its name, and press Enter to run it on the selected row, as its key would. Up and Down (or Ctrl-N and Ctrl-P) move the selection, and Esc closes it. Each entry shows its key. An action that does not apply to the selected row is dim and listed last. The actions that you ran from the palette are listed first |

In the dialog: Tab and Shift-Tab change the field, Left and Right change the mode, Esc cancels.

Mouse: every action works with a click. A click selects a row or a tab, and a double-click acts like Enter on the row. A click on a key bar entry, the `S sort` footer, or the filter prompt presses that key. In the start dialog, click a field to focus it, a mode to pick it, a text input to place the cursor, and `Start` or `Cancel`. In the settings menu, click a row to select it and click it again to change it. `esc ✕` closes a menu. In the keys menu (`?`) and the command palette (`:`), click an entry to close it and run that binding, which reaches settings, refresh and the rest. The wheel moves the selection and scrolls the menus. Keyboard bindings are unchanged.

A session that waits for you shows `needs you`, with how long it has waited, for example `needs you 14m`. The time counts up each second. dispatch keeps it in memory only: when you restart dispatch, the wait starts again from the moment dispatch first sees the session. This needs the hooks that dispatch adds (see `detect_waiting`).

### Behind the default branch

A session row shows the work that needs action: `±N` for uncommitted files, `↑N` for commits to push, `↓N` for commits to pull, and `⇣N` for commits that the default branch has and the session's branch lacks. `⇣N` is in yellow, and a branch that is behind shows no green `✓`. dispatch does not fetch. `⇣N` counts against the last `origin/<default>` that git fetched, so it moves when you run `git fetch`, or when the agent does.

Press `R` to ask the agent to fetch and rebase. The request names the number of commits and the base, asks the agent to fix conflicts and run the project's checks, and asks it to push again with `--force-with-lease` if the branch was pushed before. `R` shows `#N is not behind origin/main.` when the row has no `⇣N`. Filter with `is:behind` to list the sessions that need it.

## Filter

Press `/` and type to filter the tab that you see. Free text matches the number, the title, and the labels or the branch of a row, without case. A term matches one fact about a row. A row shows only when the text and every term match.

| Term | Matches |
|---|---|
| `label:bug` | A row with this label |
| `assignee:octo`, `assignee:@me` | A row assigned to this login. `@me` is the login of `gh` |
| `author:octo`, `author:@me` | A row that this login opened |
| `milestone:v1` | A row in this milestone |
| `state:open` | A row in this state. The words are `open`, `draft`, `merged`, `closed`, `needs-you`, `working`, `exited`, `in-review`, and `archived`. Archived sessions show only for `state:archived` |
| `checks:pass` | A PR, or an issue with a PR, with these checks: `pass`, `fail`, `pending`, or `none` |
| `has:pr`, `has:session` | A row with a PR, or with a session |
| `is:fork`, `is:marked`, `is:behind` | A row from a fork PR, an issue that you marked with Space, or a row whose session is behind the default branch |

Put `-` before a term to keep the rows that it does not match, for example `-label:wontfix` or `-has:pr`. A term matches its field exactly, without case. Put a value with spaces in double quotes: `label:"good first issue"`. A value outside the fixed words, such as `state:bogus`, shows red and matches no row.

On the Sessions tab, terms read the issue of the session. On the Issues tab, `checks:` and `is:fork` read the lead PR of the issue.

Press Tab to complete the word that you type. It completes a term key, or a value from the items that the tab already shows. Press Tab again for the next choice, and Shift-Tab for the previous one. When a key is the only choice, the next Tab completes its values. Any other key ends the completion. Completion makes no call to GitHub.

Each tab keeps its own filter. A filter on the Issues tab does not hide pull requests or sessions, and when you go back to a tab, its filter is still there. Another tab with a filter shows `/` after its count, for example ` 2  Pull requests 10 /`.

Enter on an issue goes to its session, and Enter on a PR goes to its issue. The filter of the tab you leave stays. If the filter of the tab you go to hides the row, dispatch clears that filter.

To keep filters that you use often, add them to `saved_filters` in the config file (see [Config](#config)). In the filter prompt, Down puts the next saved filter in the prompt, and Up puts the one before. At the end of the list, it goes back to the start. Edit the filter or press Enter to keep it.

## Order

Each tab opens in the `attention` order. Items that need you come first:

- **Issues.** Issues whose session shows `needs you`, then issues with a running session, then all other issues. In the `needs you` group, the issue that has waited longest comes first. In the other groups, the newest issue comes first.
- **Pull requests.** Open PRs with failing checks or a merge conflict, then other open PRs, then drafts, then merged PRs, then closed PRs. In each group, the newest PR comes first.
- **Sessions.** Sessions that show `needs you`, then running sessions, then exited sessions, then merged sessions. In the `needs you` group, the session that has waited longest comes first. In the other groups, the lowest issue number comes first, so `#9` comes before `#10`.

A session that is starting counts as running.

Press `S` to change the order of the tab that you see. Each tab keeps its own order. The footer shows the order, for example `S sort: newest`. The order applies inside each group. The groups stay in their order. The order applies to the rows that the `/` filter keeps. The selected row stays selected.

| Order | Issues | Pull requests | Sessions |
|---|---|---|---|
| `attention` | yes | yes | yes |
| `newest` (newest created first) | yes | yes | no |
| `oldest` (oldest created first) | yes | yes | no |
| `recently updated` (last updated first) | yes | yes | no |
| `number` (lowest number first) | yes | yes | yes |
| `most comments` | yes | no | no |

`S` goes through the orders from top to bottom, then starts again at `attention`.

## Merge

Press `m` twice on a PR, on an issue that has a PR, or on a session that has a PR. You do not need a session. The first press says what dispatch expects to do. The second press reads the PR from GitHub again, because the list can be a minute old. Then:

- If the PR is a draft, the first `m` says that dispatch will mark it ready. The second `m` runs `gh pr ready <n>`, reads the PR again, and goes on with the rules below. dispatch does not undo this. If the PR then can not merge now, it stays ready, and the toast says so.
- If the PR is clean, dispatch runs `gh pr merge <n> --<method> --match-head-commit <sha>` itself. No agent turn. The toast shows the result. If a push lands after the check, GitHub refuses the merge. If a session on the PR's branch is running or waits for you, dispatch stops it, the same as `x`. The worktree stays by default. With `remove_on_merge` set to `true`, dispatch also removes the worktree and branch if the worktree is clean and sits on the session branch with no commits beyond the merged PR head. A worktree with uncommitted changes or extra local commits stays intact. If the repo uses a merge queue, the toast says the PR is in the queue, and the session stays open, because the PR can still drop out of the queue.
- If the PR has a merge conflict, failing checks, is behind a base that must be up to date, or is blocked by a branch rule, an agent fixes it. See [Fix a PR that can not merge](#fix-a-pr-that-can-not-merge).
- If checks are still running, if a blocked PR has no checks yet, or if GitHub has not yet worked out if the PR can merge, dispatch does nothing and says so. Press `m` twice again later.

### Fix a PR that can not merge

If a running session is on the PR's branch, dispatch sends its agent a prompt. The prompt names the problem and the merge method, for example: "PR #12 has a merge conflict with main. Fix it and push. When the checks pass, merge it with `gh pr merge 12 --squash`."

If no running session is on the PR's branch, dispatch starts a new session to fix the PR. A new session is a big step, so it needs its own `m`:

- If the list already shows the problem, the first `m` says so, for example: "PR #12 has a merge conflict with main. Press m again to start a session for #5 that fixes it." The second `m` checks GitHub. If the problem is still there, the session starts. If the PR is now clean, dispatch merges it.
- If the list showed a clean PR but GitHub finds a problem, the toast names the problem and asks you to press `m` once more. Any other key cancels.

The new session is for an issue that the PR closes, or for the PR itself when it closes no issue or when every issue it closes already has a session. It runs on the PR's branch. If the branch is not in your checkout, dispatch fetches it from `origin`. The prompt tells the agent to run `gh pr checkout <n>` first, so it has the latest commits. If a session for that issue exited on the PR's branch, the new Claude runs in that session's worktree.

For a PR that closes no issue, the first `m` says, for example: "PR #12 has a merge conflict with main. Press m again to start a session for PR #12 that fixes it." A PR from a fork gets a session only when it lets maintainers push to it. If a session already runs on the PR's branch, or one is starting for the PR, dispatch says so and starts nothing.

dispatch never passes `--delete-branch`, because the session's worktree still has the branch checked out.

### Merge method

The merge method is a setting of the project, kept in the repo's git config. From the checkout:

```
git config dispatch.mergeMethod squash     # merge, squash, or rebase
```

Without the setting, dispatch uses the first method the repo allows, in the order `merge`, `squash`, `rebase`. So a repo that allows one method gets that one. If the setting names a method the repo does not allow, the merge stops with a message that lists the allowed methods. dispatch reads the setting on each merge, so a change needs no restart.

## Colors

dispatch uses the Gruvbox dark colors for text. It paints no background, so the background of your terminal shows through.

## Config

The file is optional. Its path is `$XDG_CONFIG_HOME/dispatch/config.json`, or `~/.config/dispatch/config.json`. Every field is optional. A field you set replaces the default.

```json
{
  "detect_waiting": true,
  "harness": "claude",
  "command": ["claude"],
  "icons": "unicode",
  "multiplexer": "auto",
  "remove_on_merge": false,
  "archive_days": 14,
  "saved_filters": [],
  "models": {},
  "prices": {}
}
```

- `detect_waiting` is on by default. dispatch passes `--settings` with five hooks to `claude`. They set a flag on the tmux window when Claude waits for you. A new window has the flag until Claude starts. Set it to `false` if the hooks conflict with yours.
- `harness` is the agent that new sessions run: `"claude"` (the default), `"codex"`, `"opencode"`, `"antigravity"`, or `"pi"`. dispatch writes the harness of each session to `branch.<name>.dispatch-harness`, and a resume uses that value, so a change here never resumes a Claude session with Codex. A session with no value is a Claude session. dispatch also writes the mode to `branch.<name>.dispatch-mode` (`plan` or `implement`), so a resume of a plan-first session keeps the plan flag. A session with no value resumes without it. dispatch writes the model to `branch.<name>.dispatch-model` when you pick one, so a resume adds the same `--model <model>`. A session with no value resumes on the default model.
- `command` is the program and its leading arguments for `harness`. dispatch appends its own arguments. The default is the program of the harness. The old key `claude_command` still loads, as `"harness": "claude"` with that command. A file with both `claude_command` and `command`, or with `claude_command` and another harness, is an error.

  | `harness` | Program | Start | Plan first | Resume |
  |---|---|---|---|---|
  | `claude` | `claude` | `[--permission-mode plan] [--settings <hooks>] "<prompt>"` | `--permission-mode plan` | `--continue [--permission-mode plan] [--settings <hooks>]` |
  | `codex` | `codex` | `[--sandbox read-only] "<prompt>"` | `--sandbox read-only` | `resume --last [--sandbox read-only]` |
  | `opencode` | `opencode` | `--prompt "<prompt>"` | no flag, so the prompt starts with `Plan first. Do not change any files until I approve the plan.` | `--continue` |
  | `antigravity` | `agy` | `[--mode plan] --prompt-interactive "<prompt>"` | `--mode plan` | `--continue [--mode plan]` |
  | `pi` | `pi` | `-- "<prompt>"` | no flag, so the prompt starts with `Plan first. Do not change any files until I approve the plan.` | `--continue` |

  Only Claude has these features. `detect_waiting` hooks: the other harnesses show a running session as `running`, never `needs you`, on tmux. Summaries (`i` and the text on a row): they come from a Claude transcript. With herdr and the herdr app, the app reads the agent status itself, so every harness works. pi asks whether to trust the project's own files the first time it runs in a worktree. dispatch does not pass `--approve`, because those files can run code and a PR from a fork can bring them. Attach with `a` to answer, as with Claude's trust question. Session worktrees stay in `.claude/worktrees/<issue>` for every harness. It is only a folder name, and a move would orphan the sessions you already have.
- `icons` selects the symbols that mark states. `"unicode"` is the default. `"nerdfont"` uses Nerd Font icons. It needs a Nerd Font in your terminal. If the terminal has no Nerd Font, each icon shows as a box.

- `multiplexer` selects where sessions run. `"auto"` is the default: herdr when dispatch runs inside herdr (`HERDR_ENV=1`), the herdr app when it runs inside the app (`HC_TERMINAL_SOCKET` is set), else tmux. `"tmux"` always uses tmux. `"herdr"` always uses herdr. `"herdr-app"` uses the herdr desktop app (herdr-core, the `hc` CLI). Outside herdr it keeps the sessions in a workspace named `dispatch-<repo>`, starts the herdr server when none runs, and attach opens herdr on that workspace. dispatch reads this setting at start, so a change applies the next time you start dispatch.

  With `"herdr-app"`, each issue runs as a terminal in the app, labelled so the app shows the issue's worktree as its own space under the repo. dispatch makes the worktree with `git worktree add`. Attach in the app switches the app to the issue's space with `herdr-app do space.select`, and dispatch keeps running in its own terminal. Outside the app, or when `herdr-app` is not on `PATH` (dispatch runs on another machine than the app), attach runs `hc attach` and takes over the current terminal. ctrl+\ detaches. A resume removes the exited terminal and starts a new one in the same space.

- `remove_on_merge` is off by default (`false`). When enabled, a direct `m` merge stops the session on the PR's branch and removes its worktree and branch if the worktree is clean, sits on the session branch, and has no local commits beyond the merged PR head. If the worktree has uncommitted changes or extra local commits, the session window still closes, the worktree and branch stay intact, and one toast reports both. This setting applies at once to the next direct merge.

- `archive_days` is how many days an archive of a removed session stays. The default is `14`. Each start of dispatch deletes the older archives. `0` deletes all of them at the next start. The settings menu does not change this value. See [Restore an archived session](#restore-an-archived-session).

- `models` sets the models that the start dialog offers, per harness, for example `{"codex": ["gpt-5.5", "gpt-5.5-mini"]}`. The dialog shows the list of the configured harness after `default`. A harness that the file does not name has its built-in list: `opus`, `sonnet`, and `haiku` for Claude, and no models for the other harnesses, because their model names change often. An empty list offers only `default`. Each name must be one word that does not start with `-`. Claude, Codex, Antigravity, and pi take `--model <model>` at the start and at a resume. The OpenCode TUI has no model flag, so a non-empty `opencode` list is an error. The settings menu does not change this field.

- `saved_filters` is a list of filters, for example `["assignee:@me", "label:bug"]`. It is empty by default. Up and Down in the `/` prompt go through them in this order. A filter that is empty or only spaces is an error. The settings menu does not change this list. Edit the file, then start dispatch again.

- `prices` gives the price of each model, in dollars per million tokens. It is empty by default, because prices change. With a price for each model that a session used, the session shows its cost. See [Tokens and cost](#tokens-and-cost). Each model needs all four prices, with at most 6 decimals:

  ```json
  "prices": {
    "claude-opus-5-5": { "input": 5, "output": 25, "cache_read": 0.5, "cache_write": 6.25 }
  }
  ```

  The key is the model name in the transcript. The settings menu does not change this table. Edit the file, then start dispatch again.

An invalid file stops dispatch at start with a message. Unknown fields are errors. The one exception is `split`, which an older dispatch used for the width of the list. dispatch ignores it.

### Settings menu

Press `,` to see each setting with its default and to change it. Use `j` and `k` to move, Enter to change the value, and Esc to close. Enter toggles `detect_waiting` and `remove_on_merge`, and cycles `icons`, `multiplexer`, and `harness`. Cycling `harness` clears the `command` override, so the command of one harness never runs with another. For `command`, Enter opens a text field with the command that runs now. Enter saves it and Esc cancels. A command equal to the harness default is not stored. `command` is one line of words. Use `'...'` or `"..."` around a word that has spaces.

Each change is written to the config file at once. The menu keeps the fields you did not change, in their order. A field that you set back to its default is removed from the file. If the file is invalid, the menu does not write to it, and a message tells you why. `icons` and `remove_on_merge` apply at once. `detect_waiting`, `harness`, and `command` apply to sessions you start or resume after the change. `multiplexer` applies at the next start of dispatch.

## What Claude said

A session row shows the first line of what its Claude said last, after the title. Press `i` to read all of it in a box. dispatch reads it from the newest transcript of the worktree, at `~/.claude/projects/<worktree path>/<session>.jsonl` (or under `CLAUDE_CONFIG_DIR`). The path has each character that is not a letter or a digit changed to `-`. The newest of these two entries shows:

- A recap, which Claude Code writes when you step away. The row shows it after `※`, and the box title is `#N recap`. dispatch removes the `(disable recaps in /config)` note.
- The text of an assistant message. Tool calls, thinking, and subagent messages do not count. The box title is `#N last message`.

dispatch reads only the last 512 KB of the transcript. It reads the file again only when its size or its modification time changes, so an idle session costs one `stat` each 2 seconds.

## Tokens and cost

A Claude session row shows the tokens that its Claude used and how long the session has run, before the age, for example `1.2M tok in 2h13m`. The header shows the total of all sessions, for example `1.2M tok used`. With a price for each model in `prices` (see [Config](#config)), they show dollars, for example `$4.10 in 2h13m` and `$12.40 used`. If one model has no price, they show tokens.

- The tokens are the input, output, cache read, and cache write tokens of each assistant message. Claude Code writes one entry for each part of a message, and each entry has the usage of the whole message, so dispatch counts each message once.
- dispatch adds up all the transcripts of the worktree, so a resumed session (`--continue`) counts each conversation. Subagent transcripts (`<session>/subagents/*.jsonl`) count too.
- The time starts at the first assistant message. A running session counts to now. An exited session stops at its last activity.
- dispatch reads only the new lines of a transcript on each poll.
- Other harnesses show nothing.

## How sessions are tracked

dispatch writes no state file. A session is derived from git and tmux each time:

- A branch that dispatch made has `branch.<name>.dispatch-issue` and `branch.<name>.dispatch-harness` in `.git/config`. A branch made for a PR session has `branch.<name>.dispatch-pr` in place of `dispatch-issue`. If a branch has both, the issue marker wins.
- The worktree of that branch is the session's directory. A worktree at `.claude/worktrees/<issue>` is also that issue's session, if a branch is marked for the issue. A worktree at `.claude/worktrees/pr-<n>` is the same for PR `n`. So the session stays when the worktree has a different branch checked out.
- A tmux window with the option `@dispatch-worktree` set to that directory is the session's window.

A session that `D` archived is a ref under `refs/dispatch/archive/`. See [Restore an archived session](#restore-an-archived-session).

So you can quit dispatch, kill it, or restart the machine, and the sessions are still listed. A start is safe to repeat. dispatch looks at what exists and runs only the missing steps. A second start for the same issue does not make a second worktree.

If a session's window is gone, the session shows as `exited`. If the PR on the session's branch is merged, the session shows a purple `✓` and sits in the `Merged` group, even when its window still runs. Its work is done, and `D` removes it. If you check out another branch inside the worktree, the session stays on the list. Its row shows `on <branch>, not <session branch>` in yellow. The PR and `D` still use the session branch. `D` refuses such a session while it has uncommitted changes, or while the commit that the worktree has checked out is on no remote.

## Remove a session's worktree

Press `D` twice on a session that has exited, or whose PR is merged. The first press says what dispatch will remove. The second press does it:

1. It checks the worktree again for changes that are not committed, and for commits of the branch that no remote has.
2. It closes the session's window, if the window still exists.
3. If step 1 found such work, dispatch archives it. See [Restore an archived session](#restore-an-archived-session).
4. It runs `git worktree remove <path>`. It adds `--force` only after an archive saved the changes.
5. It runs `git branch -D <branch>`. Each commit is on a remote or in the archive. `-D` also removes the markers in `.git/config`, so the session leaves the list.
6. It runs `git worktree prune` to clean up stale worktree metadata.

If the worktree has another branch or a detached `HEAD` checked out, dispatch does not archive. It does nothing if step 1 found work, and the toast says what to commit or push.

If a PR was squash-merged or rebase-merged and its remote branch was deleted, `D` removes the session without an archive when the worktree is clean, is on the session branch, and has no local commits beyond the merged PR head commit. Uncommitted changes and commits added after the PR head go to an archive.

Press `c` twice to remove all clean merged sessions in one step. The key bar shows `c to clean merged` on the Sessions tab when at least one merged session is listed. dispatch skips sessions with uncommitted changes or unpushed commits, and does not archive them. It continues past per-session errors, runs `git worktree prune` once, and reports removed, skipped, and failed counts in one toast.

A session that is running or waits for you is not removed. Press `x` to stop it first. The exception is a session whose PR is merged: `D` and `c` close its window too. Any other key between the two presses cancels.

## Restore an archived session

When `D` removes a session that has work no remote has, dispatch keeps that work first. It runs `git add --all` in the worktree, and makes one commit of every file in the worktree, untracked files too, on top of the branch tip. Ignored files are not kept. The commit is under `refs/dispatch/archive/<issue>/<seconds>` (`pr-<n>` for a PR session), so `git gc` keeps it. It holds the branch name, the harness, the mode, and the model. The toast says `Removed #N's worktree and branch, and archived its unsaved work. Filter with state:archived and press u to restore it.`

To see the archives, type `/state:archived` on the Sessions tab. They show in the `Archived` group at the bottom, newest first. A row shows the branch, the uncommitted files (`±N`), the commits that no remote had (`↑N`), and the age of the archive. Without `state:archived`, the tab does not list them.

Press `u` on an archived row to restore it. dispatch:

1. Makes the branch again at the archived tip.
2. Writes the markers again: `dispatch-issue` or `dispatch-pr`, `dispatch-harness`, `dispatch-mode`, and `dispatch-model`.
3. Makes the worktree again at `.claude/worktrees/<issue>`, the same path as before.
4. Puts back the uncommitted files, unstaged. A file that was staged comes back unstaged.
5. Deletes the archive.

The session is then `exited`. Press `a` to resume it. Claude keeps its transcripts by worktree path, so `claude --continue` goes on with the same conversation. A PR session from a fork does not get its fork remote back.

A restore does nothing, and the toast says why, if the key already has a session, if the branch exists, or if the worktree directory exists.

Each start of dispatch deletes the archives older than `archive_days` days (14 by default). See [Config](#config). To delete one by hand, run `git update-ref -d refs/dispatch/archive/<issue>/<seconds>`. `git for-each-ref refs/dispatch/archive/` lists them.

## Check the code

The project has no CI. Run the checks on your machine before you push:

```
scripts/check.sh
```

The script stops at the first failure. It runs:

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

`rust-toolchain.toml` pins the Rust version, so `rustup` installs the same `rustfmt` and `clippy` on each machine. To fix the format, run `cargo fmt`.

To run the checks on each `git push`, turn on the hook once per clone:

```
git config core.hooksPath .githooks
```

The hook checks the files in your working tree, not only the commits that you push. To skip it one time, run `git push --no-verify`.

The commit that formatted all of the code is in `.git-blame-ignore-revs`. GitHub skips it in blame. To skip it in a local `git blame`, run:

```
git config blame.ignoreRevsFile .git-blame-ignore-revs
```
