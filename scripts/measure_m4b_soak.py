#!/usr/bin/env python3
"""Run the private encrypted Play soak on Linux with one long-lived server PID."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import signal
import subprocess
import time


PROBE = ["m1d_probe::active_play_resource_probe", "--ignored", "--exact", "--nocapture"]
NETWORK_ERRORS = ("protocol_errors", "timeouts", "task_failures", "io_errors")


def counters(snapshot, group, names):
    return {name: int(re.search(rf"\b{name}: (\d+)", snapshot[group])[1]) for name in names}


def drained(snapshot):
    return {
        **counters(snapshot, "network", ("active", "frame_bytes_retained", *NETWORK_ERRORS)),
        **counters(snapshot, "sessions", ("active_replicas", "visible_edges", "slow_viewers")),
    }


def wait_for(path, process, seconds):
    deadline = time.monotonic() + seconds
    while not path.exists():
        if process.poll() is not None:
            raise RuntimeError(f"probe exited {process.returncode} before writing {path.name}")
        if time.monotonic() >= deadline:
            raise TimeoutError(path.name)
        time.sleep(0.05)


def sample(pid):
    proc = Path(f"/proc/{pid}")
    stat = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    status = (proc / "status").read_text()
    return {
        "cpu_seconds": (int(stat[11]) + int(stat[12])) / os.sysconf("SC_CLK_TCK"),
        "rss_kib": int(re.search(r"^VmRSS:\s+(\d+)", status, re.M)[1]),
        "threads": int(re.search(r"^Threads:\s+(\d+)", status, re.M)[1]),
    }


def p99(before, after):
    timing = {}
    for name, histogram in after.items():
        if not isinstance(histogram, list):
            continue
        weights = [new - old for old, new in zip(before[name], histogram)]
        count = sum(weights)
        cumulative = 0
        for exponent, weight in enumerate(weights):
            cumulative += weight
            if count and cumulative * 100 >= count * 99:
                timing[name] = {"samples": count, "p99_us_upper": 2**exponent}
                break
    return timing


def run(args, root):
    ready = root / "server.ready"
    live = ready.with_suffix(".sample")
    churn = ready.with_suffix(".churn")
    client_ready = ready.with_suffix(".clients")
    server_result = root / "server.json"
    command = [str(args.executable.resolve()), *PROBE]
    env = {
        **os.environ,
        "SMOLMC_PROBE_READY": str(ready),
        "SMOLMC_PROBE_REPORT": str(server_result),
        "SMOLMC_PROBE_ROLE": "server",
        "SMOLMC_PROBE_WORLDS": "2",
        "SMOLMC_PROBE_SOAK": "1",
        "SMOLMC_PROBE_ACCOUNT_POOL": str(args.accounts),
        "SMOLMC_PROBE_COMBAT": "1",
    }
    env.pop("SMOLMC_PROBE_IMPORT", None)
    env.pop("SMOLMC_PROBE_BRIDGE_DIRECTORY", None)
    report = {
        "status": "RUNNING",
        "host": platform.platform(),
        "logical_cpus": os.cpu_count(),
        "source_revision": args.revision,
        "probe_sha256": hashlib.sha256(args.executable.read_bytes()).hexdigest(),
        "started_unix": time.time(),
        "duration_seconds": args.duration,
        "active_seconds_per_round": args.round_seconds,
        "players_per_round": args.players,
        "reused_accounts": args.accounts,
        "worlds": 2,
        "scope": "Synthetic post-auth encrypted Play, Linux server PID only, Java disabled",
        "rounds": [],
    }

    def write_report():
        temp = root / "progress.tmp"
        temp.write_text(json.dumps(report, indent=2) + "\n")
        temp.replace(root / "progress.json")

    write_report()
    with (root / "server.log").open("w") as log, (root / "clients.log").open("w") as client_log:
        server = subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT)

        def snapshot():
            live.unlink(missing_ok=True)
            server.send_signal(signal.SIGUSR1)
            wait_for(live, server, 10)
            return json.loads(live.read_text())

        try:
            wait_for(ready, server, 30)
            report["initial"] = sample(server.pid)
            deadline = time.monotonic() + args.duration
            while time.monotonic() < deadline:
                client_result = root / "client.json"
                client_ready.unlink(missing_ok=True)
                client_result.unlink(missing_ok=True)
                before = snapshot()
                client_env = {
                    **env,
                    "SMOLMC_PROBE_ROLE": "client",
                    "SMOLMC_PROBE_PLAYERS": str(args.players),
                    "SMOLMC_PROBE_SECONDS": str(args.round_seconds),
                    "SMOLMC_PROBE_REPORT": str(client_result),
                }
                client = subprocess.Popen(command, env=client_env, stdout=client_log, stderr=subprocess.STDOUT)
                try:
                    wait_for(client_ready, client, 60)
                    started = time.monotonic()
                    active = [sample(server.pid)]
                    while client.poll() is None:
                        if time.monotonic() - started > args.round_seconds + 15:
                            raise TimeoutError("active Play round")
                        time.sleep(0.5)
                        active.append(sample(server.pid))
                    active_elapsed = time.monotonic() - started
                    if client.returncode or json.loads(client_result.read_text())["closed_clients"]:
                        raise RuntimeError("client probe failed or an active player disconnected")
                finally:
                    if client.poll() is None:
                        client.kill()
                        client.wait()
                churn.unlink(missing_ok=True)
                server.send_signal(signal.SIGUSR2)
                wait_for(churn, server, 15)
                after = snapshot()
                cleanup = drained(after)
                if any(cleanup.values()):
                    raise RuntimeError(f"dirty state after lifecycle round: {cleanup}")
                report["rounds"].append({
                    "cpu_one_core_percent": 100 * (active[-1]["cpu_seconds"] - active[0]["cpu_seconds"])
                    / active_elapsed,
                    "active_rss_peak_kib": max(row["rss_kib"] for row in active),
                    "post_reset_process": sample(server.pid),
                    "post_reset_counters": cleanup,
                    "timing": p99(before["perf"], after["perf"]),
                    "clients": json.loads(client_result.read_text()),
                })
                write_report()
                print(f"Completed round {len(report['rounds'])}", flush=True)
            server.send_signal(signal.SIGTERM)
            if server.wait(timeout=10):
                raise RuntimeError("server failed during shutdown")
            report["final"] = drained(json.loads(server_result.read_text()))
            if any(report["final"].values()):
                raise RuntimeError(f"dirty state after shutdown: {report['final']}")
            report["status"] = "PASS"
        except BaseException as error:
            report.update(status="FAIL", error=str(error))
            raise
        finally:
            report["finished_unix"] = time.time()
            write_report()
            if server.poll() is None:
                server.kill()
                server.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--executable", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--duration", type=int, default=8 * 3600)
    parser.add_argument("--round-seconds", type=int, default=30)
    parser.add_argument("--players", type=int, default=16)
    parser.add_argument("--accounts", type=int, help="evenly shared reconnect pool across complete rounds")
    args = parser.parse_args()
    if platform.system() != "Linux":
        parser.error("run within Linux for /proc server sampling")
    if not 4 <= args.players <= 32 or args.players % 2:
        parser.error("--players must be even and between 4 and 32")
    if min(args.duration, args.round_seconds) <= 0:
        parser.error("duration and round length must be positive")
    per_round = args.players + 4
    if args.accounts is None:
        args.accounts = (800 // per_round) * per_round
    if not per_round <= args.accounts <= 1024 or args.accounts % per_round:
        parser.error("--accounts must be a multiple of players plus four and at most 1024")
    root = args.output.resolve()
    root.mkdir(parents=True, exist_ok=False)
    run(args, root)


if __name__ == "__main__":
    main()
