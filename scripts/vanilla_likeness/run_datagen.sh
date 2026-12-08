#!/bin/sh
# Run the operator-installed vanilla 26.3 data generator (--reports) into a
# private temporary directory. Nothing produced here is committed; derive.py
# reduces it to identifier facts for the vanilla-likeness suite.
#
# Usage: scripts/vanilla_likeness/run_datagen.sh [output-dir]
# Default Minecraft directory: macOS launcher location. Override with MC_DIR.
set -eu
out="${1:-/tmp/vl-reports}"
mc="${MC_DIR:-$HOME/Library/Application Support/minecraft}"
version=26.3
mkdir -p "$out"
cp_file="$out/classpath.txt"
python3 - "$mc" "$version" > "$cp_file" <<'EOF'
import json, os, sys
mc, version = sys.argv[1], sys.argv[2]
meta = json.load(open(f"{mc}/versions/{version}/{version}.json"))
cp = []
for lib in meta["libraries"]:
    art = lib.get("downloads", {}).get("artifact")
    if art:
        p = f"{mc}/libraries/{art['path']}"
        if os.path.exists(p):
            cp.append(p)
cp.append(f"{mc}/versions/{version}/{version}.jar")
print(":".join(cp))
EOF
java -Xmx2g -cp "$(cat "$cp_file")" net.minecraft.data.Main --reports --output "$out/out" > "$out/datagen.log" 2>&1
echo "reports written to $out/out/reports"
