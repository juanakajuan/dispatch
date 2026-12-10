#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
scripts/structure.sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
.agents/skills/verify/scripts/verify_test.sh
scripts/media-gate_test.sh
