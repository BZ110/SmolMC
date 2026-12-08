#!/bin/sh
# Run the vanilla-likeness suite with its own target directory.
#
# smolmc-world and smolmc-chunks are compiled at opt-level 2 for this run
# only (command-line --config; workspace Cargo.toml is untouched). Setup
# then drops from ~1 s to ~50 ms per test (terrain generation + chunk
# template encoding). Only optimisation changes: debug-assertions and
# overflow-checks stay at the dev-profile defaults (on), Rust floating
# point has no fast-math mode, and the code compiled is identical, so test
# semantics and determinism are unchanged.
#
# Usage: scripts/vanilla_likeness/test.sh [test filter] [-- test-binary args]
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
filter=${1:-vanilla_likeness::}
[ $# -gt 0 ] && shift
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/vanilla-likeness-opt}"
# Inside an isolated copy (no .tools/), use the toolchain from the
# environment printed by `isolated_copy.sh --env`.
if [ -d "$root/.tools/cargo" ]; then cargo_cmd="$root/scripts/cargo-local.sh"; else cargo_cmd=cargo; fi
exec $cargo_cmd test -p smolmc-sessions --features vanilla-likeness \
  --config 'profile.dev.package.smolmc-world.opt-level=2' \
  --config 'profile.dev.package.smolmc-chunks.opt-level=2' \
  "$filter" "$@"
