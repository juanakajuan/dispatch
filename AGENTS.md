# dispatch: notes for agents

The checks hold the rules, and their errors name the fix. This file holds only what no check can say.

- Before you commit, run `scripts/check.sh`. There is no CI, so this is the only gate.
- If you change what a user sees or does (keys, screens, toasts, start, attach, stop, merge), prove it in the real app with `.agents/skills/verify/scripts/verify.sh`. `cargo test` alone is not proof.
- If a PR changes what a user sees in `src/ui/` or `src/app/` outside `tests/`, include a PNG for one state or a GIF for a flow from a `verify.sh` run using `.agents/skills/verify/scripts/media.sh`. Show before and after when replacing existing UI, or add `No images: <reason>` to the PR body if nothing visible changed. Do the same for an issue that reports a visible bug.
- A change to a user-visible sentence (a refusal, an error, a toast) is a behavior change: make it a `fix` or `feat` commit, not a `refactor`.
