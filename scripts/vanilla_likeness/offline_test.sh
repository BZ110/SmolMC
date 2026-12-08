#!/bin/sh
# Offline equivalent of test.sh for a build directory made by
# offline_setup.sh. Uses whatever stable toolchain is installed.
# Usage: scripts/vanilla_likeness/offline_test.sh <build-dir> [filter] [-- test-binary args]
set -eu
build=$(CDPATH= cd -- "$1" && pwd); shift
filter=${1:-vanilla_likeness::}
[ $# -gt 0 ] && shift
cd "$build"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$build/target}"
exec cargo test -q -p smolmc-sessions --features vanilla-likeness --ignore-rust-version \
  --config 'profile.dev.package.smolmc-world.opt-level=2' \
  --config 'profile.dev.package.smolmc-chunks.opt-level=2' \
  "$filter" "$@"
