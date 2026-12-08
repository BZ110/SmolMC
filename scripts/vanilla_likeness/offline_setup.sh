#!/bin/sh
# Unpack an offline bundle (see offline_bundle.sh) into a build directory
# with a vendored crates.io source, so `cargo test` needs no network.
# Verified 2026-12-06 on x86_64 Linux with stable Rust 1.97.0 (the
# workspace pins 1.99.1; `--ignore-rust-version` is required) and the
# system OpenSSL 3 headers. Test results matched the macOS run exactly for
# `vanilla_likeness::world::` once the harness transport fix was in place.
#
# Usage: scripts/vanilla_likeness/offline_setup.sh <vendor-crates.tar> <src-snapshot.tgz> <build-dir>
# Then:  scripts/vanilla_likeness/offline_test.sh <build-dir> [filter] [-- args]
set -eu
crates=$1; src=$2; build=$3
mkdir -p "$build/vendor" "$build/.cargo"
tar xzf "$src" -C "$build"
work=$(mktemp -d)
tar xf "$crates" -C "$work"
for f in "$work"/*.crate; do
  name=$(basename "$f" .crate)
  mkdir -p "$build/vendor/$name"
  tar xzf "$f" -C "$build/vendor/$name" --strip-components=1
  sum=$(sha256sum "$f" | cut -d' ' -f1)
  printf '{"files":{},"package":"%s"}' "$sum" > "$build/vendor/$name/.cargo-checksum.json"
done
rm -rf "$work"
cat > "$build/.cargo/config.toml" <<'CFG'
[source.crates-io]
replace-with = "vendored"
[source.vendored]
directory = "vendor"
[net]
offline = true
CFG
echo "vendored $(ls "$build/vendor" | wc -l) crates into $build"
