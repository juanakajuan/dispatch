#!/bin/sh
# Structure rules that clippy cannot express. Run by scripts/check.sh.
set -eu
cd "$(dirname "$0")/.."
limit=500
fail=0

for f in $(find src -name '*.rs' | sort); do
  lines=$(wc -l <"$f")
  if [ "$lines" -gt "$limit" ]; then
    echo "$f: $lines lines, over $limit. Split it into a module directory (src/<name>/mod.rs plus one file per job)."; fail=1
  fi
  if grep -nE '^[[:space:]]*// ?(-{3,}|={3,})' "$f" >/dev/null; then
    grep -nE '^[[:space:]]*// ?(-{3,}|={3,})' "$f" | sed "s|^|$f:|"
    echo "$f: a section banner comment. A file with sections wants to be a module: make each section its own file."; fail=1
  fi
  case "$f" in
    src/main.rs | */mod.rs) ;;
    *)
      name=$(basename "$f" .rs)
      dir=$(dirname "$f")
      if [ -f "$dir/mod.rs" ]; then parent="$dir/mod.rs"; elif [ "$dir" = src ]; then parent=src/main.rs; else parent="$dir.rs"; fi
      if ! grep -qE "^[[:space:]]*(#\[[^]]*\][[:space:]]*)?(pub(\([a-z]+\))? )?mod $name;" "$parent" 2>/dev/null; then
        echo "$f: no \`mod $name;\` in $parent, so it never compiles and its tests never run. Declare it or delete it."; fail=1
      fi
      ;;
  esac
done

# `WorktreePath::from_observed` canonicalizes, which is what makes every
# `WorktreePath` canonical. `proc::fake::fail` only builds a `ProcError` value.
pure="src/app src/ui src/domain src/merge/plan.rs src/session/join.rs src/session/plan.rs src/session/start_argv.rs src/session/worktree.rs"
# shellcheck disable=SC2086
if grep -rnE 'crate::proc|std::process|std::fs|std::env|jobs::' $pure |
  grep -vE '^src/domain/mod\.rs:[0-9]+: +std::fs::canonicalize\(raw\)|crate::proc::fake::fail\(' ; then
  echo "A pure module runs a process, reads a file, or reads the environment. In app, return a Cmd (Cmd::Job with a ReadJob or WriteJob) and let jobs.rs run it; in ui, take the value as a parameter, or move the code to the boundary module that already does that IO (proc, jobs, session/git, config, github)."; fail=1
fi

if grep -rnE 'Result<.*,[[:space:]]*String[[:space:]]*>|impl[[:space:]<].*From<String>' src; then
  echo "A String error loses which failure happened, so no caller can match on it. Return a typed error enum with a Display impl instead."; fail=1
fi

if grep -rnE 'Job::Read\(ReadJob::(FetchIssues|FetchPrs|ObserveSessions)' src --exclude-dir=tests; then
  echo "A poll job sent around its Poll can stack a second gh call. Send it with feed.poll.request(ReadJob::...) or state.observe.request(...)."; fail=1
fi

if grep -rnE 'toast\.text(\(\))?\.contains\(|text(\(\))?\.contains\("failed"\)' src/ui; then
  echo "The view colours a toast by its words, so a warning that says \"failed\" turns red. Match on toast.level() instead."; fail=1
fi

if grep -rnE '^[[:space:]]*mod [a-z_]+[[:space:]]*\{' src/app src/ui --exclude-dir=tests; then
  echo "An inline module in app or ui. If it holds tests, put them in the tests/ folder of that module, one file per feature (src/app/tests/<feature>.rs), and declare the file in tests/mod.rs. If it holds code, make it a file."; fail=1
fi

if grep -rnE '(Instant|Timestamp|SystemTime|Zoned)::now\(' src/app src/ui --exclude-dir=tests |
  grep -vE '^src/ui/(mod|header)\.rs:'; then
  echo "app or ui reads the clock, so no test can set the time. In app, take the time from the Msg that carries it (Msg::Tick, or an \`at\` field that jobs.rs stamps). In ui, use the \`now\` that draw passes down."; fail=1
fi

approved_deps="crossterm jiff pulldown-cmark ratatui serde serde_json tui-textarea"
deps=$(awk '/^\[(dev-|build-)?dependencies\]/ { d = 1; next } /^\[/ { d = 0 } d && /^[A-Za-z0-9_-]+[[:space:]]*=/ { sub(/[[:space:]]*=.*/, ""); print }' Cargo.toml | sort -u | tr '\n' ' ')
if [ "${deps% }" != "$approved_deps" ]; then
  echo "Cargo.toml: the dependencies are \"${deps% }\", but the approved list is \"$approved_deps\". Ask the user before you add a dependency. After the user agrees, change approved_deps in scripts/structure.sh in the same commit."; fail=1
fi

races_covered="src/app/merge.rs src/app/sessions.rs src/app/dialog.rs src/app/mod.rs src/app/mouse.rs src/jobs.rs src/session/plan.rs src/merge/job.rs"
# shellcheck disable=SC2086
races_now=$(cat $races_covered | cksum | tr ' ' '-')
if [ "$races_now" != "$(cat src/app/tests/races/synced)" ]; then
  echo "A file that the race check covers changed ($races_covered). Run \`cargo test --release races -- --ignored\` (about 60 s). When it passes and races/world.rs still copies the jobs in src/jobs.rs, write \"$races_now\" to src/app/tests/races/synced. A failure prints the shortest counterexample."; fail=1
fi

# A run of full-line `//` comments passes when one of its lines has a link.
# shellcheck disable=SC2016
if ! find src -name '*.rs' | sort | xargs awk '
  function flush() { if (run != "" && !linked) { printf "%s", run; bad = 1 } run = ""; linked = 0 }
  FNR == 1 { flush() }
  /^[[:space:]]*\/\/([^\/!]|$)/ { run = run FILENAME ":" FNR ": " $0 "\n"; if (/https:\/\//) linked = 1; next }
  { flush() }
  /[],;{})][[:space:]]+\/\/([^\/!]|$)/ && !/\/\/.*https:\/\// { print FILENAME ":" FNR ": " $0; bad = 1 }
  /(^|[[:space:]])\/\*([^*!]|$)/ { print FILENAME ":" FNR ": " $0; bad = 1 }
  END { flush(); exit bad }'; then
  echo "A plain comment. Make the code say it: name a function, a constant, or a variable, or put the rule in a test. A comment about a tool that dispatch cannot change stays only with an https:// link to the issue or doc that forces it. Doc comments (/// and //!) are not affected."; fail=1
fi

exit "$fail"
