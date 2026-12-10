#!/usr/bin/env bash
# Check a shell command before it creates a PR or issue: a PR that changes what
# a user sees must carry an image.
#
#   media-gate.sh CWD COMMAND
#
# - `gh pr create` whose diff against origin/main touches src/ui/ or src/app/
#   (not their tests/) prints the reason to stderr and exits 2 when the body
#   has no Markdown image.
# - `gh issue create` with no image prints a reminder to stdout and exits 0:
#   a script cannot tell whether a bug is visible.
# - A body line `No images: <reason>` lets a PR or issue through silently.
set -euo pipefail

cwd="${1:-.}"
cmd="${2:-}"

kind=""
if grep -Eq '(^|[^[:alnum:]_-])gh[[:space:]]+pr[[:space:]]+create([[:space:]]|$)' <<<"$cmd"; then kind=pr
elif grep -Eq '(^|[^[:alnum:]_-])gh[[:space:]]+issue[[:space:]]+create([[:space:]]|$)' <<<"$cmd"; then kind=issue
else exit 0
fi

# The body is in the command (--body/-b) or in a file (--body-file/-F).
body="$cmd"
file="$(grep -Eo -- '(--body-file|-F)[ =]+[^ ;&|]+' <<<"$cmd" | head -1 | sed -E 's/^(--body-file|-F)[ =]+//; s/^["'\'']//; s/["'\'']$//')" || true
if [[ -n $file ]]; then
  [[ $file == /* ]] || file="$cwd/$file"
  [[ -f $file ]] && body+=$'\n'"$(cat "$file")"
fi

has_image() { grep -Eq '!\[[^]]*\]\([^)]+\)' <<<"$body"; }
opted_out() { grep -Eiq 'no images:[[:space:]]*[^[:space:]]' <<<"$body"; }

has_image && exit 0
opted_out && exit 0

how='Show one state with a PNG and a flow (press a key, then see the result) with a GIF. GitHub cannot play an mp4 that gh uploads. Do not make up a screen: use the shots of a verify.sh run. Make images with .agents/skills/verify/scripts/media.sh (`png` or `gif` on the .ansi shots), run `media.sh publish <kind>-<n> FILE...`, and paste the lines it prints into the body.'

if [[ $kind == issue ]]; then
  echo "Reminder: if this issue reports a visible bug, add a screenshot or GIF. Words alone are not sufficient. $how"
  exit 0
fi

visible="$(git -C "$cwd" diff --name-only origin/main...HEAD 2>/dev/null |
  grep -E '^src/(ui|app)/' | grep -v '/tests/' || true)"
[[ -z $visible ]] && exit 0

{
  echo "Blocked: this PR changes what a user sees, but its body has no image. If the change replaces something a user already saw, show the screen before the change and after it."
  echo "Files:"; sed 's/^/  /' <<<"$visible"
  echo "$how"
  echo 'If nothing visible changed, add a body line "No images: <reason>".'
} >&2
exit 2
