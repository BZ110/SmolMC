#!/bin/sh
# Create (or refresh) an isolated working copy of the repository for
# authoring or mutation-testing vanilla-likeness tests without touching the
# shared working tree or its target directory.
#
# Usage: scripts/vanilla_likeness/isolated_copy.sh <name>
# Prints the copy path. Build inside it with:
#   cd <copy> && scripts/vanilla_likeness/isolated_copy.sh --env
#   (or export the variables printed by --env)
set -eu
src=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
if [ "${1:-}" = "--env" ]; then
  tools_root=$src
  # Copies omit .tools but link unz to the original checkout. Resolve that
  # link to find the existing Cargo and rustup caches without copying them.
  if { [ ! -d "$tools_root/.tools/cargo" ] || [ ! -d "$tools_root/.tools/rustup" ]; } && [ -d "$src/unz" ]; then
    reference=$(CDPATH= cd -P -- "$src/unz/.." && pwd)
    if [ -d "$reference/.tools/cargo" ] && [ -d "$reference/.tools/rustup" ]; then
      tools_root=$reference
    fi
  fi
  echo "export CARGO_HOME=$tools_root/.tools/cargo RUSTUP_HOME=$tools_root/.tools/rustup PATH=$tools_root/.tools/cargo/bin:\$PATH CARGO_TARGET_DIR=\$PWD/target"
  exit 0
fi
name=${1:?name required}
dst="/tmp/vl-work/$name"
mkdir -p "$dst"
rsync -a --delete \
  --exclude /target --exclude /.tools --exclude /unz --exclude /unz.zip \
  --exclude /evidence --exclude /logs --exclude '.git' \
  "$src/" "$dst/"
# The vanilla sources stay read-only in the original checkout.
ln -sfn "$src/unz" "$dst/unz"
echo "$dst"
