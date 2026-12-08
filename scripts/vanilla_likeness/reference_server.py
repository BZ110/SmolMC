#!/usr/bin/env python3
"""Isolated vanilla 26.3 reference server for differential vanilla-likeness runs.

Inputs (all inside the repository, git-ignored):
  .tools/jdk25/OpenJDK25U-jdk_x64_linux_hotspot_*.tar.gz   (see .tools/jdk25/SOURCE.md)
  .tools/mc-26.3/                                       (scripts/vanilla_likeness/reference_import.sh)

Everything the server writes goes to a scratch work directory (default
target/vl-reference/<profile>-<port>), never into the repository sources.

Profiles (server.properties overrides; everything else stays vanilla default):
  smolmc-flat   flat world whose surface matches SmolMC's built-in flat preset
                (grass at y = 63, dirt 61-62, bedrock 60, air below), so harness
                scenarios written for `Spec::survival()` coordinates transfer.
  vanilla-flat  minecraft:flat with the default preset layers.
  smolmc-flat-hardcore  smolmc-flat with server.properties hardcore=true
                (combat-edge_death2 harness request: hardcore respawn tests).

Common overrides, each needed for a harness client to behave like a test:
  online-mode=false, enforce-secure-profile=false  (no Mojang session; the
      harness client does not authenticate)
  spawn-protection=0     (vanilla default 16 blocks the non-op edits most
      block tests perform at spawn)
  max-tick-time=-1       (no watchdog while ticks are frozen and stepped)
  pause-when-empty-seconds=0, server-ip=127.0.0.1
After start, the console runs `setworldspawn 0 64 0` (smolmc-flat) and
`gamerule respawn_radius 0`, so joins land at the harness's assumed spawn
cell. `tick freeze` / `tick step N` (TickCommand, level ADMINS; the console is
OWNER) let a client step the server deterministically.

Usage:
  reference_server.py smoke [--port 25599] [--profile smolmc-flat]
  reference_server.py serve [--port 25599] [--profile smolmc-flat]   # console on stdin
"""
import argparse, glob, json, os, queue, subprocess, sys, tarfile, threading, time

# VL_REFERENCE_ROOT overrides the repository root (used to dry-run this
# script and harness::stock against a stand-in server).
ROOT = os.environ.get("VL_REFERENCE_ROOT") or os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
VERSION = "26.3"

SMOLMC_FLAT = {
    "biome": "minecraft:plains",
    "layers": [
        {"block": "minecraft:air", "height": 124},
        {"block": "minecraft:bedrock", "height": 1},
        {"block": "minecraft:dirt", "height": 2},
        {"block": "minecraft:grass_block", "height": 1},
    ],
    "lakes": False,
    "features": False,
    "structure_overrides": [],
}


def ensure_jdk(work_root):
    override = os.environ.get("VL_JAVA")
    if override and os.path.exists(override):
        return override
    if sys.platform == "darwin":
        try:
            home = subprocess.check_output(["/usr/libexec/java_home", "-v", "25"], text=True, stderr=subprocess.DEVNULL).strip()
            java = os.path.join(home, "bin", "java")
            if os.path.exists(java):
                return java
        except (OSError, subprocess.CalledProcessError):
            pass
        for cand in [
            "/opt/homebrew/opt/openjdk@25/bin/java",
            "/usr/local/opt/openjdk@25/bin/java",
        ]:
            if os.path.exists(cand):
                return cand
    tars = sorted(glob.glob(os.path.join(ROOT, ".tools/jdk25/OpenJDK25U-jdk_x64_linux_hotspot_*.tar.gz")))
    if not tars:
        sys.exit("missing JDK 25: set VL_JAVA, install JDK 25 on macOS, or add .tools/jdk25 tarball (see .tools/jdk25/SOURCE.md)")
    dest = os.path.join(work_root, "jdk25")
    java = glob.glob(os.path.join(dest, "*", "bin", "java"))
    if java:
        return java[0]
    os.makedirs(dest, exist_ok=True)
    with tarfile.open(tars[-1]) as t:
        t.extractall(dest)
    return glob.glob(os.path.join(dest, "*", "bin", "java"))[0]


def classpath(mc_dir):
    meta = json.load(open(os.path.join(mc_dir, f"versions/{VERSION}/{VERSION}.json")))
    cp = []
    for lib in meta["libraries"]:
        art = lib.get("downloads", {}).get("artifact")
        if art:
            p = os.path.join(mc_dir, "libraries", art["path"])
            if os.path.exists(p):
                cp.append(p)
    jar = os.path.join(mc_dir, f"versions/{VERSION}/{VERSION}.jar")
    if not os.path.exists(jar):
        sys.exit(f"missing {jar}: run scripts/vanilla_likeness/reference_import.sh on the Mac")
    cp.append(jar)
    return ":".join(cp)


def prepare(work, port, profile):
    os.makedirs(work, exist_ok=True)
    open(os.path.join(work, "eula.txt"), "w").write("eula=true\n")
    props = {
        "online-mode": "false",
        "enforce-secure-profile": "false",
        "white-list": "false",
        "spawn-protection": "0",
        "max-tick-time": "-1",
        "pause-when-empty-seconds": "0",
        "server-ip": "127.0.0.1",
        "server-port": str(port),
        "level-name": "world",
        "level-type": "minecraft:flat",
    }
    if profile == "smolmc-flat-hardcore":
        props["hardcore"] = "true"
    if profile.startswith("smolmc-flat"):
        props["generator-settings"] = json.dumps(SMOLMC_FLAT, separators=(",", ":"))
    with open(os.path.join(work, "server.properties"), "w") as f:
        for k, v in props.items():
            f.write(f"{k}={v}\n")


class Reference:
    def __init__(self, port=25599, profile="smolmc-flat", work=None):
        self.port, self.profile = port, profile
        work_root = os.path.join(ROOT, "target", "vl-reference")
        self.work = work or os.path.join(work_root, f"{profile}-{port}")
        self.java = ensure_jdk(work_root)
        self.cp = classpath(os.path.join(ROOT, f".tools/mc-{VERSION}"))
        prepare(self.work, port, profile)
        self.lines = queue.Queue()
        self.proc = None

    def start(self, timeout=300):
        self.proc = subprocess.Popen(
            [self.java, "-Xms512m", "-Xmx1536m", "-cp", self.cp, "net.minecraft.server.Main", "--nogui"],
            cwd=self.work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True, bufsize=1,
        )
        threading.Thread(target=self._pump, daemon=True).start()
        self.wait_for("Done (", timeout)
        if self.profile.startswith("smolmc-flat"):
            self.command("setworldspawn 0 64 0")
        self.command("gamerule respawn_radius 0")
        time.sleep(1)
        if self.proc.poll() is not None:
            raise RuntimeError("reference server exited during configuration")

    def _pump(self):
        for line in self.proc.stdout:
            sys.stdout.write("[ref] " + line)
            sys.stdout.flush()
            self.lines.put(line)

    def wait_for(self, needle, timeout=60):
        end = time.time() + timeout
        while time.time() < end:
            try:
                line = self.lines.get(timeout=max(0.05, end - time.time()))
            except queue.Empty:
                break
            if needle in line:
                return line
            if self.proc.poll() is not None:
                break
        raise TimeoutError(f"reference server: `{needle}` not seen within {timeout}s")

    def command(self, cmd, expect=None, timeout=30):
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()
        if expect:
            return self.wait_for(expect, timeout)

    def stop(self):
        if self.proc and self.proc.poll() is None:
            self.command("stop")
            try:
                self.proc.wait(timeout=60)
            except subprocess.TimeoutExpired:
                self.proc.kill()


def main():
    # Line-buffered so a parent process (harness::stock) sees each console
    # line as soon as the server prints it.
    sys.stdout.reconfigure(line_buffering=True)
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["smoke", "serve"])
    ap.add_argument("--port", type=int, default=25599)
    ap.add_argument("--profile", default="smolmc-flat", choices=["smolmc-flat", "vanilla-flat", "smolmc-flat-hardcore"])
    a = ap.parse_args()
    ref = Reference(a.port, a.profile)
    ref.start()
    if a.mode == "smoke":
        for cmd in ["tick query", "tick freeze", "tick step 5", "tick unfreeze"]:
            ref.command(cmd)
        time.sleep(2)
        alive = ref.proc.poll() is None
        ref.stop()
        if not alive:
            sys.exit("reference server died during the smoke commands")
        print("reference smoke test passed")
        return
    print(f"reference server ready on 127.0.0.1:{a.port}; console commands on stdin, `stop` to end")
    try:
        for line in sys.stdin:
            if line.strip() == "stop":
                break
            ref.command(line.rstrip("\n"))
    finally:
        ref.stop()


if __name__ == "__main__":
    main()
