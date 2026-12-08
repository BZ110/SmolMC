#!/usr/bin/env python3
"""Run the isolated extreme-scale Play patch on loopback and retain its outcome."""

import argparse
from contextlib import ExitStack
import hashlib
from ipaddress import ip_address
import json
import os
from pathlib import Path
import platform
import re
import signal
import subprocess
import time

from measure_m1d_active import wait_file
from measure_replication_short import percentile
from measure_stage1 import sample


def counters(value):
    return {name: int(count) for name, count in re.findall(r"\b(\w+): (\d+)", value)}


def snapshot(server, ready):
    path = ready.with_suffix(".sample")
    path.unlink(missing_ok=True)
    server.send_signal(signal.SIGUSR1)
    wait_file(path, server, 15)
    raw = json.loads(path.read_text())
    return {
        **sample(server.pid),
        "sessions": counters(raw["sessions"]),
        "network": counters(raw["network"]),
        "perf": raw["perf"],
    }


def collect(args, output):
    ready, finish = output / "server.ready", output / "finish"
    activity_start = output / "activity.start"
    executable = args.executable.resolve()
    command = [str(executable), "m1d_probe::active_play_resource_probe", "--ignored", "--exact", "--nocapture"]
    env = {key: value for key, value in os.environ.items() if not key.startswith("SMOLMC_PROBE_")}
    env.update(SMOLMC_PROBE_READY=str(ready), SMOLMC_PROBE_WORLDS=str(args.worlds),
               SMOLMC_PROBE_SERVER_LIMIT=str(args.players))
    report = {
        "host": platform.platform(),
        "requested_players": args.players,
        "worlds": args.worlds,
        "worker_processes": args.workers,
        "client_join_batch": args.join_batch,
        "moving_every": args.moving_every,
        "activity_hz": args.activity_hz,
        "activity_spread_seconds": args.activity_spread,
        "target_hold_seconds": args.seconds,
        "explicit_source_ports": args.source_ports,
        "executable_sha256": hashlib.sha256(executable.read_bytes()).hexdigest(),
        "area": "isolated raised-cap release probe, synthetic post-authentication encrypted Play over loopback",
        "load_samples": [],
    }

    def save():
        (output / "report.json").write_text(json.dumps(report, indent=2) + "\n")

    save()
    processes = []
    try:
        with ExitStack() as stack:
            server_env = dict(env, SMOLMC_PROBE_ROLE="server",
                              SMOLMC_PROBE_REPORT=str(output / "server.json"))
            if args.listeners:
                server_env["SMOLMC_PROBE_LISTENERS"] = str(args.listeners)
            elif args.players > 10_000:
                server_env["SMOLMC_PROBE_DUAL_LISTENER"] = "1"
            if args.activity_hz:
                server_env["SMOLMC_PROBE_FULL_HZ"] = str(args.activity_hz)
            server = subprocess.Popen(command, env=server_env, stdout=stack.enter_context(
                (output / "server.log").open("w")), stderr=subprocess.STDOUT)
            processes.append(server)
            wait_file(ready, server, 30)
            addresses = json.loads(ready.read_text())["addresses"]
            if not addresses or not all(
                ip_address(address.rsplit(":", 1)[0].strip("[]")).is_loopback for address in addresses
            ):
                raise ValueError("the test fixture must listen on loopback")
            expected_listeners = args.listeners or (2 if args.players > 10_000 else 1)
            if len(addresses) != expected_listeners:
                raise ValueError(f"expected {expected_listeners} loopback listeners, got {len(addresses)}")
            report["loopback_listeners"] = len(addresses)
            begin_join = time.monotonic()
            workers = []
            base, extra = divmod(args.players, args.workers)
            moving = 0
            for index in range(args.workers):
                count = base + (index < extra)
                if args.activity_hz:
                    moving += count
                elif args.moving_every:
                    moving += (count + args.moving_every - 1) // args.moving_every
                marker = output / f"client-{index}.ready"
                client_report = output / f"client-{index}.json"
                client_env = dict(
                    env, SMOLMC_PROBE_ROLE="client", SMOLMC_PROBE_PLAYERS=str(count),
                    SMOLMC_PROBE_MOVING_EVERY=str(args.moving_every), SMOLMC_PROBE_SECONDS="720",
                    SMOLMC_PROBE_JOIN_BATCH=str(args.join_batch),
                    SMOLMC_PROBE_ADDRESS_INDEX=str(index % len(addresses)), SMOLMC_PROBE_FINISH=str(finish),
                    SMOLMC_PROBE_CLIENT_READY=str(marker), SMOLMC_PROBE_REPORT=str(client_report),
                )
                if args.activity_hz:
                    client_env["SMOLMC_PROBE_FULL_HZ"] = str(args.activity_hz)
                    client_env["SMOLMC_PROBE_ACTIVITY_START"] = str(activity_start)
                    client_env["SMOLMC_PROBE_ACTIVITY_SPREAD"] = str(args.activity_spread)
                if args.source_ports:
                    families = 1 if len(addresses) == 1 else 2
                    client_env["SMOLMC_PROBE_SOURCE_PORT_SHARD"] = f"{index // families}/{args.workers // families}"
                client = subprocess.Popen(command, env=client_env, stdout=stack.enter_context(
                    (output / f"client-{index}.log").open("w")), stderr=subprocess.STDOUT)
                processes.append(client)
                workers.append((client, marker, client_report, count))
            report["moving_clients"] = moving
            while not all(marker.exists() for _, marker, _, _ in workers):
                state = snapshot(server, ready)
                active = state["sessions"]["active_replicas"]
                report["peak_joined_replicas"] = max(active, report.get("peak_joined_replicas", 0))
                report["load_samples"].append({key: value for key, value in state.items() if key != "perf"})
                save()
                if any(client.poll() is not None for client, _, _, _ in workers):
                    raise RuntimeError("client exited during join; inspect worker logs")
                if time.monotonic() - begin_join > args.join_timeout:
                    raise TimeoutError("clients did not finish joining within the deadline")
                time.sleep(2)
            report["join_seconds"] = time.monotonic() - begin_join
            time.sleep(1)
            before = snapshot(server, ready)
            report["start"] = before
            report["peak_joined_replicas"] = max(report.get("peak_joined_replicas", 0),
                                                 before["sessions"]["active_replicas"])
            save()
            began = time.monotonic()
            if args.activity_hz:
                activity_start.touch()
            time.sleep(args.seconds)
            after = snapshot(server, ready)
            seconds = time.monotonic() - began
            report.update(end=after, observed_hold_seconds=seconds)
            save()
            finish.touch()
            closed_clients = 0
            activity = {}
            failures = []
            for index, (client, _, client_report, _) in enumerate(workers):
                if client.wait(timeout=60):
                    failures.append(index)
                    continue
                observed = json.loads(client_report.read_text())
                closed_clients += observed["closed_clients"]
                for key, value in observed.get("activity", {}).items():
                    activity[key] = activity.get(key, 0) + value
            server.send_signal(signal.SIGTERM)
            if server.wait(timeout=60):
                raise RuntimeError("server shutdown failed")
            raw = json.loads((output / "server.json").read_text())
            final = {**counters(raw["network"]), **counters(raw["sessions"])}
            position_packets = after["perf"]["positions"] - before["perf"]["positions"]
            ages = [end - start for start, end in zip(before["perf"]["publish_to_write_us_sampled"],
                                                       after["perf"]["publish_to_write_us_sampled"], strict=True)]
            errors = ("rejected", "accept_errors", "protocol_errors", "timeouts", "task_failures", "io_errors",
                      "slow_viewers", "active", "active_replicas", "visible_edges", "frame_bytes_retained")
            peers, remainder = divmod(args.players, args.worlds)
            expected_edges = peers * ((peers - 1) * args.worlds + 2 * remainder)
            all_live = all(row["sessions"]["active_replicas"] == row["network"]["active"] == args.players
                           and row["sessions"]["visible_edges"] == expected_edges for row in (before, after))
            all_sent = not args.activity_hz or activity.get("clients_with_all_actions") == args.players
            report.update(
                result="PASS" if all_live and all_sent and not failures and not closed_clients
                and not any(final[k] for k in errors) else "FAIL",
                cleanup=final, early_closures=closed_clients, failed_load_generators=failures,
                activity=activity, expected_visible_edges=expected_edges,
                peak_joined_replicas=max(report.get("peak_joined_replicas", 0), after["sessions"]["active_replicas"]),
                server_rss_kib=max(before["rss_kib"], after["rss_kib"]),
                cpu_one_core_percent=100 * (after["cpu_seconds"] - before["cpu_seconds"]) / seconds,
                position_packets=position_packets, position_packets_per_second=position_packets / seconds,
                publish_to_write_samples=sum(ages), publish_to_write_p99_us_upper=percentile(ages, .99),
            )
    except (OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as error:
        report.update(result="INCOMPLETE", error=str(error))
    finally:
        for child in reversed(processes):
            if child.poll() is None:
                child.kill()
            child.wait()
        save()
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--executable", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--players", type=int, required=True)
    parser.add_argument("--worlds", type=int, required=True)
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--moving-every", type=int, default=1, help="0 parks all clients; 8 moves every eighth client")
    parser.add_argument("--activity-hz", type=int, default=0,
                        help="start movement and gameplay actions on every client after joining")
    parser.add_argument("--activity-spread", type=int, default=0,
                        help="spread the first swing and mining attempt over this many seconds")
    parser.add_argument("--listeners", type=int, default=0, help="explicit IPv4/IPv6 loopback listener count")
    parser.add_argument("--source-ports", action="store_true",
                        help="bind load-generator sockets to distinct local ports")
    parser.add_argument("--join-batch", type=int, default=16, help="concurrent joins per load-generator process")
    parser.add_argument("--seconds", type=int, default=10)
    parser.add_argument("--join-timeout", type=int, default=240)
    args = parser.parse_args()
    if not (1 <= args.players <= 65_536 and 1 <= args.worlds <= 4096 and
            1 <= args.workers <= min(args.players, 16) and
            0 <= args.moving_every <= args.players and 1 <= args.join_batch <= 16 and 1 <= args.seconds <= 60 and
            1 <= args.join_timeout <= 600 and 0 <= args.activity_hz <= 20 and 0 <= args.listeners <= 8):
        parser.error("workload exceeds the probe bounds")
    listeners = args.listeners or (2 if args.players > 10_000 else 1)
    if args.workers % listeners:
        parser.error("split workers evenly across loopback listeners")
    if args.source_ports and listeners > 1 and listeners % 2:
        parser.error("explicit source ports need one listener or an even IPv4/IPv6 listener count")
    if args.activity_hz and (args.seconds < 6 or args.players > args.worlds * 16):
        parser.error("full activity needs at least six seconds and at most 16 clients per world")
    if args.activity_spread and (not args.activity_hz or not 1 <= args.activity_spread <= args.seconds - 6):
        parser.error("leave at least six seconds after the action spread for clients to finish mining")
    output = args.output.resolve()
    output.mkdir(parents=True)
    report = collect(args, output)
    print(report["result"], report.get("peak_joined_replicas", 0),
          report.get("position_packets_per_second"), report.get("error", ""), flush=True)
    return report["result"] != "PASS"


if __name__ == "__main__":
    raise SystemExit(main())
