#!/bin/sh
# Dry run of the stock reference tooling without the 26.3 game files.
# Builds a throwaway root with the real .tools/jdk25 tarball and a stand-in
# "26.3" jar (Main.java, NOT vanilla), then runs
#   1. reference_server.py smoke   (JDK unpack, properties, classpath, console)
#   2. the harness::stock console self-test (start, freeze, step, game time,
#      stop), via VL_REFERENCE_ROOT.
# Usage: scripts/vanilla_likeness/standin/dry_run.sh [scratch-dir]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
scratch=${1:-$repo/target/vl-reference-standin}
rm -rf "$scratch" 2>/dev/null || true
mkdir -p "$scratch/root/.tools/jdk25" "$scratch/root/.tools/mc-26.3/versions/26.3" "$scratch/build"
if [ "$(uname -s)" = "Darwin" ]; then
  jhome=$(/usr/libexec/java_home -v 25 2>/dev/null || echo "/opt/homebrew/opt/openjdk@25/libexec/openjdk.jdk/Contents/Home")
  jbin="$jhome/bin"
  if ls "$repo"/.tools/jdk25/OpenJDK25U-jdk_x64_linux_hotspot_*.tar.gz >/dev/null 2>&1; then
    cp "$(ls "$repo"/.tools/jdk25/OpenJDK25U-jdk_x64_linux_hotspot_*.tar.gz | tail -1)" "$scratch/root/.tools/jdk25/"
  fi
else
  tarball=$(ls "$repo"/.tools/jdk25/OpenJDK25U-jdk_x64_linux_hotspot_*.tar.gz | tail -1)
  cp "$tarball" "$scratch/root/.tools/jdk25/"
  mkdir -p "$scratch/jdk"
  tar -xzf "$tarball" -C "$scratch/jdk"
  jbin=$(ls -d "$scratch"/jdk/*/bin)
fi
"$jbin/javac" -d "$scratch/build" "$here/Main.java"
"$jbin/jar" --create --file "$scratch/root/.tools/mc-26.3/versions/26.3/26.3.jar" -C "$scratch/build" .
printf '{"id":"26.3","libraries":[]}\n' > "$scratch/root/.tools/mc-26.3/versions/26.3/26.3.json"
VL_REFERENCE_ROOT="$scratch/root" python3 "$repo/scripts/vanilla_likeness/reference_server.py" smoke --port 25601
cd "$repo"
VL_REFERENCE_ROOT="$scratch/root" scripts/vanilla_likeness/test.sh \
  vanilla_likeness::harness::stock::tests::stock_console_driver_against_standin -- --ignored --exact
