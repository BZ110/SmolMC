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

Per-start options (harness::stock::StockOptions; none changes a default run):
  --prop KEY=VALUE   extra server.properties entry, applied after the profile's
                     (e.g. op-permission-level=2, view-distance=6; keys from
                     DedicatedServerProperties).
  --op NAME:LEVEL    ops.json entry written before start, level 0-4
                     (ServerOpListEntry(JsonObject): uuid, name, level,
                     bypassesPlayerLimit). The uuid is the offline-mode one
                     (UUIDUtil.createOfflinePlayerUUID: UUID.nameUUIDFromBytes
                     of "OfflinePlayer:" + name), since the server keys ops by
                     uuid (ServerOpList.getKeyForUser).
  --management       enable the JSON-RPC management server (JsonRpc.create):
                     management-server-enabled=true, host 127.0.0.1, port 0
                     (ephemeral; read back from ManagementServer's "Json-RPC
                     Management connection listening on" line), plain
                     WebSocket (management-server-tls-enabled=false) and a
                     fresh 40-character secret (SecurityConfig.isValid).
                     In `serve` mode a stdin line
                       !rpc <tag> <method> <json params>
                     is NOT sent to the console: it performs one JSON-RPC
                     request over a WebSocket on "/" with
                     "Authorization: Bearer <secret>" (AuthenticationHandler)
                     and prints `[rpc] <tag> <json response>` on stdout.
  --work DIR         work directory (default target/vl-reference/<profile>-<port>).
  --restart          start again on an existing work directory: keeps the world,
                     ops.json and the rest (only server.properties, eula.txt and
                     ops.json when --op is given are rewritten) and skips the
                     setworldspawn / gamerule set-up, which the world already
                     holds from its first start.

Usage:
  reference_server.py smoke [--port 25599] [--profile smolmc-flat]
  reference_server.py serve [--port 25599] [--profile smolmc-flat] [options]   # console on stdin
"""
import argparse, base64, glob, hashlib, json, os, queue, re, secrets, socket, string, struct, subprocess, sys, tarfile, threading, time, uuid

# One lock for every stdout line (server output pump and this script's own
# lines), so `[rpc]` replies never interleave with `[ref]` lines.
OUT_LOCK = threading.Lock()


def out(line):
    with OUT_LOCK:
        sys.stdout.write(line if line.endswith("\n") else line + "\n")
        sys.stdout.flush()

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


def offline_uuid(name):
    """UUIDUtil.createOfflinePlayerUUID: Java UUID.nameUUIDFromBytes (MD5,
    version 3, IETF variant) of "OfflinePlayer:" + name."""
    return str(uuid.UUID(bytes=hashlib.md5(("OfflinePlayer:" + name).encode("utf-8")).digest(), version=3))


def write_ops(work, ops):
    entries = []
    for spec in ops:
        name, _, level = spec.rpartition(":")
        level = int(level)
        if not name or not 0 <= level <= 4:
            sys.exit(f"--op {spec!r}: expected NAME:LEVEL with LEVEL 0-4 (PermissionLevel ids)")
        entries.append({"uuid": offline_uuid(name), "name": name, "level": level, "bypassesPlayerLimit": False})
    with open(os.path.join(work, "ops.json"), "w") as f:
        json.dump(entries, f, indent=2)


def prepare(work, port, profile, extra=(), ops=(), management=None):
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
    if management:
        props.update({
            "management-server-enabled": "true",
            "management-server-host": "127.0.0.1",
            "management-server-port": "0",
            "management-server-secret": management,
            "management-server-tls-enabled": "false",
        })
    for kv in extra:
        key, sep, value = kv.partition("=")
        if not sep or not key or "\n" in kv:
            sys.exit(f"--prop {kv!r}: expected KEY=VALUE on one line")
        props[key] = value
    if ops:
        write_ops(work, ops)
    with open(os.path.join(work, "server.properties"), "w") as f:
        for k, v in props.items():
            f.write(f"{k}={v}\n")


class Reference:
    def __init__(self, port=25599, profile="smolmc-flat", work=None, extra=(), ops=(), management=False, restart=False):
        self.port, self.profile, self.restart = port, profile, restart
        work_root = os.path.join(ROOT, "target", "vl-reference")
        self.work = work or os.path.join(work_root, f"{profile}-{port}")
        if restart and not os.path.isdir(os.path.join(self.work, "world")):
            sys.exit(f"--restart: no world in {self.work}")
        self.java = ensure_jdk(work_root)
        self.cp = classpath(os.path.join(ROOT, f".tools/mc-{VERSION}"))
        alphabet = string.ascii_letters + string.digits
        self.secret = "".join(secrets.choice(alphabet) for _ in range(40)) if management else None
        self.rpc_port = None
        prepare(self.work, port, profile, extra, ops, self.secret)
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
        if self.secret and self.rpc_port is None:
            raise RuntimeError("management server enabled but its listening line was not seen")
        if not self.restart:
            if self.profile.startswith("smolmc-flat"):
                self.command("setworldspawn 0 64 0")
            self.command("gamerule respawn_radius 0")
        time.sleep(1)
        if self.proc.poll() is not None:
            raise RuntimeError("reference server exited during configuration")

    def _pump(self):
        for line in self.proc.stdout:
            # ManagementServer.start: "Json-RPC Management connection listening on {host}:{port}".
            m = re.search(r"Json-RPC Management connection listening on [^\s:]+:(\d+)", line)
            if m:
                self.rpc_port = int(m.group(1))
            out("[ref] " + line)
            self.lines.put(line)

    def rpc(self, tag, method, params_json, timeout=20):
        """One JSON-RPC 2.0 request; prints `[rpc] <tag> <response object>`."""
        try:
            if not self.secret or self.rpc_port is None:
                raise RuntimeError("management server not enabled (start with --management)")
            request = {"jsonrpc": "2.0", "id": 1, "method": method, "params": json.loads(params_json)}
            response = ws_request(self.rpc_port, self.secret, request, timeout)
        except Exception as e:  # reported to the harness as a JSON-RPC style error
            response = {"error": {"code": None, "message": f"harness: {type(e).__name__}: {e}"}}
        out(f"[rpc] {tag} " + json.dumps(response, separators=(",", ":")))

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


WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"  # RFC 6455 section 1.3


def ws_frame(opcode, payload):
    """A masked client frame (RFC 6455 5.2; clients must mask)."""
    head = bytes([0x80 | opcode])
    n = len(payload)
    if n < 126:
        head += bytes([0x80 | n])
    elif n < 1 << 16:
        head += bytes([0x80 | 126]) + struct.pack(">H", n)
    else:
        head += bytes([0x80 | 127]) + struct.pack(">Q", n)
    mask = os.urandom(4)
    return head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))


def ws_read_exact(sock, buf, n):
    while len(buf) < n:
        chunk = sock.recv(65536)
        if not chunk:
            raise ConnectionError("management connection closed")
        buf += chunk
    return buf[:n], buf[n:]


def ws_read_message(sock, buf):
    """Next complete data message (opcode, payload), answering pings."""
    data, opcode = b"", None
    while True:
        h, buf = ws_read_exact(sock, buf, 2)
        fin, op, masked, n = h[0] & 0x80, h[0] & 0x0F, h[1] & 0x80, h[1] & 0x7F
        if n == 126:
            ext, buf = ws_read_exact(sock, buf, 2)
            n = struct.unpack(">H", ext)[0]
        elif n == 127:
            ext, buf = ws_read_exact(sock, buf, 8)
            n = struct.unpack(">Q", ext)[0]
        mask = b""
        if masked:
            mask, buf = ws_read_exact(sock, buf, 4)
        payload, buf = ws_read_exact(sock, buf, n)
        if masked:
            payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        if op == 0x9:
            sock.sendall(ws_frame(0xA, payload))
            continue
        if op == 0xA:
            continue
        if op == 0x8:
            raise ConnectionError("management server closed the WebSocket")
        if op != 0x0:
            opcode = op
        data += payload
        if fin:
            return opcode, data, buf


def ws_request(port, secret, request, timeout):
    """Opens the management WebSocket ("/", WebSocketServerProtocolHandler),
    sends `request` as one text frame and returns the response object with the
    same id; notifications (no id) in between are skipped."""
    deadline = time.time() + timeout
    with socket.create_connection(("127.0.0.1", port), timeout=timeout) as sock:
        key = base64.b64encode(os.urandom(16)).decode()
        sock.sendall((
            "GET / HTTP/1.1\r\n"
            f"Host: 127.0.0.1:{port}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n"
            f"Authorization: Bearer {secret}\r\n"
            "\r\n").encode())
        buf = b""
        while b"\r\n\r\n" not in buf:
            chunk = sock.recv(65536)
            if not chunk:
                raise ConnectionError(f"management handshake closed: {buf!r}")
            buf += chunk
        head, buf = buf.split(b"\r\n\r\n", 1)
        lines = head.decode("latin-1").split("\r\n")
        if " 101 " not in lines[0] + " ":
            raise ConnectionError(f"management handshake refused: {head.decode('latin-1')!r} {buf[:200]!r}")
        headers = {l.split(":", 1)[0].strip().lower(): l.split(":", 1)[1].strip() for l in lines[1:] if ":" in l}
        accept = base64.b64encode(hashlib.sha1((key + WS_GUID).encode()).digest()).decode()
        if headers.get("sec-websocket-accept") != accept:
            raise ConnectionError(f"bad Sec-WebSocket-Accept: {headers}")
        sock.sendall(ws_frame(0x1, json.dumps(request).encode()))
        while True:
            sock.settimeout(max(0.05, deadline - time.time()))
            opcode, data, buf = ws_read_message(sock, buf)
            if opcode != 0x1:
                continue
            message = json.loads(data)
            if isinstance(message, dict) and message.get("id") == request["id"]:
                try:
                    sock.sendall(ws_frame(0x8, b""))
                except OSError:
                    pass
                return message


def main():
    # Line-buffered so a parent process (harness::stock) sees each console
    # line as soon as the server prints it.
    sys.stdout.reconfigure(line_buffering=True)
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["smoke", "serve"])
    ap.add_argument("--port", type=int, default=25599)
    ap.add_argument("--profile", default="smolmc-flat", choices=["smolmc-flat", "vanilla-flat", "smolmc-flat-hardcore"])
    ap.add_argument("--work", help="work directory (default target/vl-reference/<profile>-<port>)")
    ap.add_argument("--restart", action="store_true", help="start again on an existing work directory")
    ap.add_argument("--prop", action="append", default=[], metavar="KEY=VALUE", help="extra server.properties entry")
    ap.add_argument("--op", action="append", default=[], metavar="NAME:LEVEL", help="ops.json entry written before start")
    ap.add_argument("--management", action="store_true", help="enable the JSON-RPC management server (`!rpc` stdin lines)")
    a = ap.parse_args()
    ref = Reference(a.port, a.profile, a.work, a.prop, a.op, a.management, a.restart)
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
    out(f"reference server ready on 127.0.0.1:{a.port}; console commands on stdin, `stop` to end")
    try:
        for line in sys.stdin:
            if line.strip() == "stop":
                break
            if line.startswith("!rpc "):
                parts = line.rstrip("\n").split(" ", 3)
                if len(parts) == 4:
                    ref.rpc(parts[1], parts[2], parts[3])
                else:
                    out(f"[rpc] {parts[1] if len(parts) > 1 else '?'} " + json.dumps({"error": {"code": None, "message": "harness: expected `!rpc <tag> <method> <json params>`"}}))
                continue
            ref.command(line.rstrip("\n"))
    finally:
        ref.stop()


if __name__ == "__main__":
    main()
