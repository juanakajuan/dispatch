# dispatch: notes for agents

The checks hold the rules, and their errors name the fix. This file holds only what no check can say.

- Before you commit, run `scripts/check.sh`. There is no CI, so this is the only gate.
- If you change what a user sees or does (keys, screens, toasts, start, attach, stop, merge), prove it in the real app with `.claude/skills/verify/scripts/verify.sh`. `cargo test` alone is not proof.
- A change to a user-visible sentence (a refusal, an error, a toast) is a behavior change: make it a `fix` or `feat` commit, not a `refactor`.
