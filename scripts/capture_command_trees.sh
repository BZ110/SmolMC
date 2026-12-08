#!/bin/sh
# Regenerate crates/sessions/data/commands/ (level0..4.bin, golden-chat.txt)
# from stock vanilla 26.3: the exact ClientboundCommandsPacket payload sent
# to a player at each permission level, and SystemChat captures used by the
# command-core encoder tests. Needs the reference server files (see
# docs/vanilla-likeness/README.md). Review the diff before committing.
#
# Usage: scripts/capture_command_trees.sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
export VL_REFERENCE_ROOT="${VL_REFERENCE_ROOT:-$root}"
exec "$root/scripts/vanilla_likeness/test.sh" commands::capture -- --ignored --nocapture --test-threads=1
