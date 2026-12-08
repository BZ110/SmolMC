#!/bin/sh
# Pack what an offline Linux machine needs to build and run the
# vanilla-likeness suite: the workspace sources and every registry crate
# named in Cargo.lock, taken from the project-local cargo cache
# (.tools/cargo/registry/cache). Run from any shell that can read the
# repository (for example the linked desktop VM). Writes two files under
# target/vl-recovered/ and touches nothing else.
#
# Usage: scripts/vanilla_likeness/offline_bundle.sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$root"
cache=$(ls -d .tools/cargo/registry/cache/*/ | head -1)
out=target/vl-recovered
mkdir -p "$out"
list=$(mktemp)
python3 - "$cache" "$list" <<'PY'
import os, re, sys
cache, out = sys.argv[1], sys.argv[2]
lock = open("Cargo.lock").read()
pkgs = re.findall(r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"\nsource = "registry', lock)
missing = [f"{n}-{v}" for n, v in pkgs if not os.path.exists(f"{cache}/{n}-{v}.crate")]
if missing:
    sys.exit(f"missing from {cache}: {missing}")
open(out, "w").write("\n".join(f"{n}-{v}.crate" for n, v in pkgs) + "\n")
print(f"{len(pkgs)} registry crates")
PY
(cd "$cache" && tar cf "$root/$out/vendor-crates.tar" -T "$list")
tar czf "$out/src-snapshot.tgz" Cargo.toml Cargo.lock rust-toolchain.toml crates scripts
rm -f "$list"
ls -l "$out/vendor-crates.tar" "$out/src-snapshot.tgz"
