---
name: reducer-races
description: Check that dispatch never sends a second start for a session key, under every order of user keys and clicks, late job results, and GitHub changes, up to 9 events. Use it when `scripts/check.sh` says that a file the race check covers changed, or when the check fails.
---

# Reducer races

dispatch never sends a `WriteJob::Start` for a session key that already has a session or a start in flight. `src/app/tests/races/` proves it: it runs the real reducer through every sequence of up to 9 events.

```sh
cargo test --release races -- --ignored --nocapture
```

`scripts/structure.sh` tells you when to run it and how to record the run.

## Read a failure

A failure prints the shortest counterexample, one line per event. Replay it by hand in a unit test in `src/app/tests/` with `press`, `click`, and the `Msg` that each "The writer runs" or "read job" line sends. If the real reducer sends the second start, the failure is a real bug. Report it in the counterexample's words, and do not loosen the check.

The failure is a modeling error only when a step can not happen in the real app. One example is a `World` result that `ws.start` or `merge::job::merge` can never return. Fix `races/world.rs` to match the real job in that case, and name the job's code in the fix.

A new key, `Msg`, or job that the explorer does not model panics with "model it before adding that key". Add it to `Event` and `World`, and keep each result true to the job in `src/jobs.rs`. A new property or a new event needs a break that the explorer catches, run once and reverted.

## Limits

A pass is not proof for these cases:

- Fixtures other than `app()`, and configs other than the Claude harness with default settings.
- A race that needs more than 9 events.
- A stale read: a read job's result is the world at the time it finishes, not at the time it starts.
- Error results. Every job succeeds, except that the merge job refuses a merged PR.
- Typing in the dialog or filter, the batch start, `D`, `c`, `x`, `t`, settings, and mouse clicks other than tabs and rows.
