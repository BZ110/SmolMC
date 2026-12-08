#!/bin/sh
# Copy the operator-installed vanilla 26.3 game jar and the libraries its
# version manifest lists into .tools/mc-26.3/ (git-ignored), so isolated
# reference runs (reference_server.py) can use them on any machine.
# Run once on the Mac that has the Minecraft launcher installed:
#   scripts/vanilla_likeness/reference_import.sh
# Override the launcher directory with MC_DIR. Nothing is downloaded and
# nothing outside .tools/mc-26.3 is written.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
mc="${MC_DIR:-$HOME/Library/Application Support/minecraft}"
version=26.3
dest="$root/.tools/mc-$version"
python3 - "$mc" "$version" "$dest" <<'PY'
import hashlib, json, os, shutil, sys
mc, version, dest = sys.argv[1:]
meta_path = f"{mc}/versions/{version}/{version}.json"
meta = json.load(open(meta_path))
os.makedirs(dest, exist_ok=True)
copied, missing = [], []
def put(src, rel):
    out = os.path.join(dest, rel)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    shutil.copy2(src, out)
    copied.append(rel)
put(meta_path, f"versions/{version}/{version}.json")
for lib in meta["libraries"]:
    art = lib.get("downloads", {}).get("artifact")
    if not art:
        continue
    src = f"{mc}/libraries/{art['path']}"
    if os.path.exists(src):
        put(src, f"libraries/{art['path']}")
    else:
        missing.append(art["path"])
put(f"{mc}/versions/{version}/{version}.jar", f"versions/{version}/{version}.jar")
with open(os.path.join(dest, "SHA256SUMS"), "w") as f:
    for rel in copied:
        h = hashlib.sha256(open(os.path.join(dest, rel), "rb").read()).hexdigest()
        f.write(f"{h}  {rel}\n")
print(f"copied {len(copied)} files into {dest}; missing libraries: {missing or 'none'}")
PY
