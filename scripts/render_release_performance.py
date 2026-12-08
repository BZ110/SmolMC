#!/usr/bin/env python3
"""Render the README performance cards from a recorded benchmark snapshot."""

import argparse
import json
from html import escape
from pathlib import Path
from statistics import median


def stress_metrics(activity):
    measured = [run for run in activity["runs"] if run.get("start_live_clients")]
    all_actions = [
        run for run in measured
        if run.get("client_counts", {}).get("clients_with_all_actions") == run["start_live_clients"]
    ]
    peak = max(measured, key=lambda run: run["start_live_clients"])
    full = max(all_actions, key=lambda run: run["start_live_clients"])
    clean = max((run for run in all_actions if run["result"] == "PASS"),
                key=lambda run: run["start_live_clients"])
    peak_outcome = {
        "PASS": "Gameplay completed",
        "FAIL": "Gameplay trial failed",
        "INCOMPLETE": "Gameplay window incomplete",
    }[peak["result"]]
    full_timeouts = full["cleanup"]["timeouts"]
    timeout_phase = "Play" if full["end_network_errors"]["timeouts"] else "teardown"
    full_outcome = (
        f"{full_timeouts:,} {timeout_phase} timeouts" if full_timeouts
        else "Clean gameplay run" if full["result"] == "PASS" else "Gameplay trial failed"
    )
    return [
        ("Peak live connections", f'{peak["start_live_clients"]:,}',
         f'{peak["worlds"]:,} worlds · pre-activity peak', peak_outcome, peak["result"]),
        ("All clients sent every action", f'{full["start_live_clients"]:,}',
         f'{full["observed_hold_seconds"]:.0f} s hold · {full["client_counts"]["confirmed_breaks"]:,} confirmed breaks',
         full_outcome, full["result"]),
        ("Clean gameplay run", f'{clean["start_live_clients"]:,}',
         f'{clean["movements_during_hold"] / clean["observed_hold_seconds"]:,.0f} movement packets/s',
         f'{clean["client_counts"]["confirmed_breaks"]:,} confirmed breaks · 0 timeouts', clean["result"]),
    ]


def render(snapshot, activity=None):
    status = snapshot["status_trials"]
    dense = [trial for trial in snapshot["play_trials"]
             if (trial["clients"], trial["worlds"]) == (256, 1)]
    parked = snapshot["parked_trials"]
    idle_rss = median(trial["idle_rss_kib"] for trial in status) / 1024
    ping = median(trial["status_median_ms"] for trial in status)
    packets = median(trial["position_packets_per_second"] for trial in dense)
    worlds = parked[0]["worlds"]
    parked_rss = median(trial["parked_rss_kib"] for trial in parked) / 1024
    idle_threads = max(trial["idle_threads"] for trial in status)
    metrics = [
        ("Idle server RSS", f"{idle_rss:.1f} MiB", f"Standalone release · {idle_threads} thread"),
        ("Status + ping", f"{ping:.2f} ms", "Median local TCP exchange"),
        ("Position packets", f"{packets / 1_000_000:.2f}M/s", "256 synthetic clients · 1 world"),
        ("Parked worlds", f"{worlds:,}", f"{parked_rss:.1f} MiB RSS · empty worlds"),
    ]
    date = escape(snapshot["date_toronto"])
    host = escape(snapshot["host"]["cpu_model"])
    highlights = [f"{label} {value}, {scope}" for label, value, scope in metrics]
    stress = stress_metrics(activity) if activity else []
    highlights.extend(f"{label} {value}, {scope}, {outcome}" for label, value, scope, outcome, _ in stress)
    description = escape(". ".join(highlights))
    height = 350 if stress else 186
    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="880" height="{height}" '
        f'viewBox="0 0 880 {height}" role="img" aria-labelledby="title description">',
        '<title id="title">SmolMC release performance</title>',
        f'<desc id="description">{description}. Measured {date} on {host}.</desc>',
        f'<rect x="1" y="1" width="878" height="{height - 2}" rx="7" fill="#0d1117" stroke="#38516b"/>',
        '<g font-family="system-ui, sans-serif">',
        f'<text x="16" y="28" fill="#e6edf3" font-size="16" font-weight="700">{host} · macOS arm64</text>',
        f'<text x="864" y="28" fill="#aebdcc" font-size="12" text-anchor="end">{date}</text>',
    ]
    for index, (label, value, scope) in enumerate(metrics):
        x = 16 + index * 215
        lines.extend([
            f'<rect x="{x}" y="44" width="203" height="113" rx="5" fill="#151c24" stroke="#34404c"/>',
            f'<text x="{x + 12}" y="67" fill="#d8e0e9" font-size="13" font-weight="600">{label}</text>',
            f'<text x="{x + 12}" y="111" fill="#78dba2" font-size="30" font-weight="750">{value}</text>',
            f'<text x="{x + 12}" y="139" fill="#aebdcc" font-size="10.5">{scope}</text>',
        ])
    lines.append(
        f'<text x="16" y="175" fill="#aebdcc" font-size="11">Release-mode loopback and lifecycle probes · '
        f'{len(status)} status, {len(dense)} dense Play, {len(parked)} parked-world trials</text>'
    )
    if stress:
        lines.extend([
            '<path d="M16 190H864" stroke="#34404c"/>',
            '<text x="16" y="213" fill="#e6edf3" font-size="16" font-weight="700">Scale stress tests</text>',
            '<text x="864" y="213" fill="#aebdcc" font-size="12" text-anchor="end">'
            'Raised-cap release probe · synthetic encrypted Play</text>',
        ])
        for index, (label, value, scope, outcome, result) in enumerate(stress):
            x = 16 + index * 286
            accent = "#78dba2" if result == "PASS" else "#f0c36e"
            lines.extend([
                f'<rect x="{x}" y="227" width="276" height="107" rx="5" fill="#151c24" stroke="#34404c"/>',
                f'<text x="{x + 12}" y="248" fill="#d8e0e9" font-size="13" font-weight="600">{escape(label)}</text>',
                f'<text x="{x + 12}" y="282" fill="{accent}" font-size="30" font-weight="750">{value}</text>',
                f'<text x="{x + 12}" y="303" fill="#aebdcc" font-size="11">{escape(scope)}</text>',
                f'<text x="{x + 12}" y="320" fill="{accent}" font-size="11">{escape(outcome)}</text>',
            ])
    lines.extend(["</g>", "</svg>"])
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("svg", type=Path)
    parser.add_argument("--activity", type=Path, help="recorded all-client stress snapshot")
    args = parser.parse_args()
    snapshot = json.loads(args.snapshot.read_text(encoding="utf-8"))
    activity = json.loads(args.activity.read_text(encoding="utf-8")) if args.activity else None
    args.svg.write_text(render(snapshot, activity), encoding="utf-8")


if __name__ == "__main__":
    main()
