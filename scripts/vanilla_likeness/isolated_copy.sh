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
  echo "export CARGO_HOME=$src/.tools/cargo RUSTUP_HOME=$src/.tools/rustup PATH=$src/.tools/cargo/bin:\$PATH CARGO_TARGET_DIR=\$PWD/target"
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
