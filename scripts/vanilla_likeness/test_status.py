#!/usr/bin/env python3
"""Capture a vanilla-likeness run and render the README badges, grid, and history."""

import argparse
import csv
import json
import re
from collections import Counter
from datetime import date
from html import escape
from itertools import accumulate
from math import ceil, sqrt
from pathlib import Path

from generate_report import SUMMARY, classify_failure, file_sha256, read_outcomes

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "docs/vanilla-likeness/test-status"
PREFIX = "vanilla_likeness::"
COLORS = {"passed": "#3fbf76", "failed": "#f76a70", "missing": "#818a99"}
LABELS = {"passed": "Passed", "failed": "Re-implementation required", "missing": "Possibly missing"}
LARGE_CATEGORY = 1_000
AREA_LABELS = {
    "blocks": "Blocks",
    "combat": "Combat",
    "crafting": "Crafting",
    "entities": "Entities",
    "items": "Items",
    "protocol": "Protocol",
    "survival": "Survival",
    "world": "World",
    "other": "Harness & core",
}


def capture(log, index, registrations=None):
    """Return counts and optional named results from one completed run."""
    with index.open(encoding="utf-8", newline="") as source:
        failures = {}
        for row in csv.DictReader(source, delimiter="\t"):
            name = row["test"]
            if not name.startswith(PREFIX) or name in failures:
                raise ValueError(f"invalid or duplicate failure identifier: {name}")
            kind, _ = classify_failure(row["first_message"])
            failures[name] = "missing" if kind == "MISSING" else "failed"

    with log.open(encoding="utf-8", errors="replace") as source:
        if registrations is None:
            summaries = [m.groups() for line in source if (m := SUMMARY.match(line))]
            if len(summaries) != 1:
                raise ValueError("expected one completed libtest summary")
            passed, failed, ignored = map(int, summaries[0])
            if failed != len(failures):
                raise ValueError("failure index disagrees with libtest summary")
            counts = Counter(failures.values())
            counts.update(passed=passed, ignored=ignored)
            return counts, None
        outcomes, completed = read_outcomes(source)

    registered = {
        line.removesuffix(": test")
        for line in registrations.read_text(encoding="utf-8").splitlines()
        if line.startswith(PREFIX) and line.endswith(": test")
    }
    if not completed or not registered or outcomes.keys() != registered:
        raise ValueError("named run must account for every registered parity test")
    if failures.keys() != {name for name, result in outcomes.items() if result == "failed"}:
        raise ValueError("failure index identifiers disagree with the named run")
    results = {
        name.removeprefix(PREFIX): failures.get(name, result)
        for name, result in sorted(outcomes.items())
    }
    return Counter(results.values()), results


def source_record(path):
    resolved = path.resolve()
    name = resolved.relative_to(ROOT) if resolved.is_relative_to(ROOT) else resolved.name
    return {"path": str(name), "sha256": file_sha256(path)}


def svg(height, title, description, body):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="880" height="{height}" '
        f'viewBox="0 0 880 {height}" role="img" aria-labelledby="title desc">\n'
        f'<title id="title">{escape(title)}</title>\n'
        f'<desc id="desc">{escape(description)}</desc>\n'
        f'<rect width="880" height="{height}" rx="12" fill="#121923"/>\n'
        '<g fill="#d8e0e9" font-family="system-ui, sans-serif" font-size="12">\n'
        + "\n".join(body) + "\n</g>\n</svg>\n"
    )


def category_counts(results):
    counts = {area: Counter() for area in AREA_LABELS}
    for name, status in results.items():
        area = name.partition("::")[0]
        counts[area if area in AREA_LABELS else "other"][status] += 1
    return {area: totals for area, totals in counts.items() if totals}


def outcome_stats(counts):
    executed = sum(counts.get(status, 0) for status in COLORS)
    values = {}
    for status in COLORS:
        count = counts.get(status, 0)
        values[status] = f"{count:,} ({count / executed:.1%})" if executed else f"{count:,}"
    return executed, values


def badge_svg(label, counts):
    executed = sum(counts.get(status, 0) for status in COLORS)
    passed = counts.get("passed", 0)
    rate = f"{passed / executed:.1%}" if executed else "no run"
    title = f"{label} · {passed:,} of {executed:,} tests passed ({rate})" if executed else f"{label} · No executed tests"
    label_width = ceil(len(label) * 6.5) + 12
    rate_width = len(rate) * 7 + 12
    width = label_width + rate_width
    accent = "#267347" if executed else "#616973"
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="20" '
        f'viewBox="0 0 {width} 20" role="img" aria-labelledby="badge-title">\n'
        f'<title id="badge-title">{escape(title)}</title>\n'
        f'<clipPath id="badge-shape"><rect width="{width}" height="20" rx="3"/></clipPath>\n'
        '<g clip-path="url(#badge-shape)">\n'
        f'<rect width="{width}" height="20" fill="#424a53"/>\n'
        f'<rect x="{label_width}" width="{rate_width}" height="20" fill="{accent}"/>\n'
        '</g>\n'
        '<g fill="#fff" text-anchor="middle" font-family="Verdana, sans-serif" font-size="11">\n'
        f'<text x="{label_width / 2:g}" y="14">{escape(label)}</text>\n'
        f'<text x="{label_width + rate_width / 2:g}" y="14">{rate}</text>\n'
        '</g>\n</svg>\n'
    )


def category_tiles(areas, x, y, width, height):
    """Split a panel into tiles, giving smaller categories room for their labels."""
    if len(areas) == 1:
        area, count = areas[0]
        yield area, count, x + 2, y + 2, width - 4, height - 4
        return

    weights = list(accumulate(sqrt(count) for _, count in areas))
    total = weights[-1]
    splits = sorted(range(1, len(areas)), key=lambda index: abs(2 * weights[index - 1] - total))
    min_width, min_height = 112, 68
    axes = ((width, height // min_height, min_width, True),
            (height, width // min_width, min_height, False))
    for length, slots_across, minimum, split_width in sorted(axes, key=lambda axis: -axis[0]):
        for split in splits:
            # Reserve enough room on both sides to tile the remaining categories.
            lower = ceil(split / slots_across) * minimum
            upper = length - ceil((len(areas) - split) / slots_across) * minimum
            if lower > upper:
                continue
            first = min(upper, max(lower, round(length * weights[split - 1] / total)))
            if split_width:
                yield from category_tiles(areas[:split], x, y, first, height)
                yield from category_tiles(areas[split:], x + first, y, width - first, height)
            else:
                yield from category_tiles(areas[:split], x, y, width, first)
                yield from category_tiles(areas[split:], x, y + first, width, height - first)
            return
    raise ValueError("category tiles do not fit in the panel")


def tile_svg(area, count, x, y, width, height, counts):
    label = escape(AREA_LABELS[area])
    passed = counts.get("passed", 0)
    body = [
        f'<g id="area-{area}">',
        f'<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="#151c24" stroke="#34404c"/>',
        f'<text x="{x + 6}" y="{y + 15}" font-size="13" font-weight="700">{label}</text>',
        f'<text x="{x + 6}" y="{y + 29}" fill="#afbac7" font-size="11">'
        f'{passed / count:.1%} · {passed:,}/{count:,}</text>',
    ]

    grid_width, grid_height = width - 10, height - 39
    pitch, columns = max(
        (min(grid_width / columns, grid_height / ceil(count / columns)), columns)
        for columns in range(1, count + 1)
    )
    rows = ceil(count / columns)
    left = x + (width - columns * pitch) / 2
    top = y + 34 + (grid_height - rows * pitch) / 2
    side = 1 - min(0.18, 1.25 / pitch)
    transform = f"translate({left:.3f} {top:.3f}) scale({pitch:.5f})"
    start = 0
    for status, color in COLORS.items():
        stop = start + counts.get(status, 0)
        if stop > start:
            cells = []
            for index in range(start, stop):
                row, column = divmod(index, columns)
                cells.append(f"M{column} {row}h{side:.3f}v{side:.3f}h-{side:.3f}z")
            body.append(f'<path fill="{color}" transform="{transform}" shape-rendering="crispEdges" '
                        f'd="{"".join(cells)}"/>')
        start = stop
    body.append('</g>')
    return body


def grid_svg(run, categories):
    executed, stats = outcome_stats(run)
    registered = executed + run["ignored"]
    totals = f"{executed:,} executed · {registered:,} registered · {run['ignored']:,} ignored"
    body = [
        '<rect x="1" y="1" width="878" height="438" rx="5" fill="#0d1117" stroke="#38516b"/>',
        '<text x="16" y="28" font-size="18" font-weight="700">Vanilla parity tests</text>',
        f'<text x="16" y="47" fill="#afbac7">{totals}</text>',
        f'<text x="864" y="28" fill="#afbac7" text-anchor="end">{run["date"]}</text>',
    ]
    for x, (status, color) in zip((16, 226, 554), COLORS.items()):
        body.append(f'<rect x="{x}" y="59" width="9" height="9" fill="{color}"/>')
        body.append(f'<text x="{x + 15}" y="67">{LABELS[status]} {stats[status]}</text>')

    areas = sorted(
        ((area, sum(counts.get(status, 0) for status in COLORS)) for area, counts in categories.items()),
        key=lambda entry: -entry[1],
    )
    panels = [
        (f"{LARGE_CATEGORY:,}+ tests per category", [(area, count) for area, count in areas if count >= LARGE_CATEGORY]),
        (f"Under {LARGE_CATEGORY:,} tests per category", [(area, count) for area, count in areas if 0 < count < LARGE_CATEGORY]),
    ]
    panels = [(label, entries) for label, entries in panels if entries]
    width = 421 if len(panels) == 2 else 852
    for index, (label, entries) in enumerate(panels):
        x = 14 + index * (width + 10)
        body.append(f'<text x="{x + 2}" y="94" font-size="14" font-weight="600">{label}</text>')
        for area, count, tx, ty, tw, th in category_tiles(entries, x, 103, width, 321):
            body.extend(tile_svg(area, count, tx, ty, tw, th, categories[area]))

    summary = ", ".join(f"{label.lower()} {stats[status]}" for status, label in LABELS.items())
    return svg(440, "Vanilla parity test status",
               f'{run["date"]}. {totals}. {summary}. The mosaic shows green, red, then gray within each category.', body)


def history_svg(runs):
    top, bottom = 51, 203
    left, right = 73, 856
    peak = max(sum(run[status] for status in COLORS) for run in runs)
    tick = max(1, (peak + 3999) // 4000 * 1000)
    scale = (bottom - top) / (tick * 4)
    body = [
        '<text x="20" y="28" font-size="17" font-weight="700">Executed tests by run</text>',
    ]
    for level in range(5):
        value = level * tick
        y = bottom - value * scale
        body.append(f'<path d="M{left} {y:g}H{right}" stroke="#2c3848"/>')
        body.append(f'<text x="63" y="{y + 4:g}" text-anchor="end">{value:,}</text>')

    interval = (right - left) / len(runs)
    width = min(65, interval * .68)
    label_stride = max(1, (len(runs) + 11) // 12)
    for number, run in enumerate(runs, start=1):
        x = left + (number - .5) * interval
        y = bottom
        for status, color in COLORS.items():
            height = run[status] * scale
            y -= height
            body.append(f'<rect x="{x - width / 2:.2f}" y="{y:.2f}" width="{width:.2f}" '
                        f'height="{height:.2f}" fill="{color}"/>')
        if (number - 1) % label_stride == 0:
            body.append(f'<text x="{x:.2f}" y="224" text-anchor="middle">{number}</text>')
    return svg(242, "Vanilla parity test history",
               f"Stacked counts of passed, re-implementation required, and possibly missing tests "
               f"over {len(runs)} runs. "
               "Exact counts are in the accompanying run table.", body)


def render(output, runs):
    latest = runs[-1]
    with (output / latest["results"]).open(encoding="utf-8", newline="") as source:
        rows = list(csv.DictReader(source, delimiter="\t"))
    results = {row["test"]: row["status"] for row in rows}
    expected = Counter({status: latest[status] for status in (*COLORS, "ignored")})
    if len(results) != len(rows) or Counter(results.values()) != expected:
        raise ValueError("latest results disagree with the history manifest")
    categories = category_counts(results)
    badges = output / "badges"
    badges.mkdir(exist_ok=True)
    for area, label in AREA_LABELS.items():
        (badges / f"{area}.svg").write_text(badge_svg(label, categories.get(area, {})), encoding="utf-8")
    (output / "grid.svg").write_text(grid_svg(latest, categories), encoding="utf-8")
    (output / "history.svg").write_text(history_svg(runs), encoding="utf-8")

    lines = [
        "# Vanilla test history",
        "",
        "Each square in the [README grid](../../../README.md#vanilla-test-status) is one test "
        "from the latest complete default parity run on protocol 777. The mosaic groups category "
        f"tiles by whether they have at least {LARGE_CATEGORY:,} executed tests. Within each tile, "
        "green squares come first, then red, then gray.",
        "",
        "- **Green.** SmolMC matched the test’s assertion.",
        f"- **Red ({LABELS['failed']}).** A failed test flagged for review of SmolMC’s behavior.",
        "- **Gray.** The failure diagnostic points to missing functionality. "
        "A missing prerequisite can hide the behavior the test was written to check.",
        "",
        "Percentages use the number of executed tests in the row. Ignored cases, including opt-in "
        "stock reference checks, count toward registrations. "
        "Red and gray are triage signals based on the first failure diagnostic. "
        "The number of registered tests changes as the suite grows.",
        "",
        "## Latest results by category",
        "",
        f"| Category | Executed | Passed | {LABELS['failed']} (red) | Possibly missing (gray) | Ignored |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for area, counts in categories.items():
        executed, values = outcome_stats(counts)
        lines.append(
            f'| {AREA_LABELS[area]} | {executed:,} | {values["passed"]} | '
            f'{values["failed"]} | {values["missing"]} | {counts["ignored"]:,} |'
        )
    executed, values = outcome_stats(latest)
    lines.extend([
        f'| **Total** | **{executed:,}** | **{values["passed"]}** | **{values["failed"]}** | '
        f'**{values["missing"]}** | **{latest["ignored"]:,}** |',
        "",
        "## Run history",
        "",
        "![Completed runs with bars for passed, re-implementation required, and possibly missing tests](history.svg)",
        "",
        "Bars are numbered in run order. Dates use America/Toronto.",
        "",
        f"| Run | Date | Snapshot | Executed | Passed | {LABELS['failed']} (red) | "
        "Possibly missing (gray) | Ignored | Test results |",
        "| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ])
    for number, run in enumerate(runs, start=1):
        detail = f'[TSV]({run["results"]})' if "results" in run else "Totals only"
        executed, values = outcome_stats(run)
        lines.append(
            f'| {number} | {run["date"]} | {run["label"]} | {executed:,} | {values["passed"]} | '
            f'{values["failed"]} | {values["missing"]} | {run["ignored"]:,} | {detail} |'
        )
    lines.extend([
        "",
        "TSVs use test IDs without the shared `vanilla_likeness::` prefix. "
        "Older runs with aggregate evidence have no named results here. "
        "Source log names and checksums are in [history.json](history.json). "
        "See the [suite handoff](../HANDOFF.md) for the original validation records.",
        "",
        "## Record another run",
        "",
        "From the repository root, run the suite twice through the same build to list the "
        "registrations and capture named outcomes. A completed run can exit with failures.",
        "",
        "```sh",
        "mkdir -p target/vl-status",
        "scripts/vanilla_likeness/test.sh vanilla_likeness:: --locked -- --list > target/vl-status/tests.txt",
        "scripts/vanilla_likeness/test.sh vanilla_likeness:: --locked -- --format pretty > target/vl-status/run.log",
        "python3 scripts/vanilla_likeness/index_failures.py target/vl-status/run.log target/vl-status/failures.tsv",
        "python3 scripts/vanilla_likeness/test_status.py --log target/vl-status/run.log \\",
        "  --failures target/vl-status/failures.tsv --list-file target/vl-status/tests.txt \\",
        "  --id your-run-id --date YYYY-MM-DD --label 'Short snapshot name'",
        "```",
        "",
        "Run `python3 scripts/vanilla_likeness/test_status.py` to regenerate the badges, charts, "
        "and this page from the recorded data.",
        "",
    ])
    (output / "README.md").write_text("\n".join(lines), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--log", type=Path)
    parser.add_argument("--failures", type=Path)
    parser.add_argument("--list-file", type=Path, help="required for a new named snapshot")
    parser.add_argument("--id", help="unique snapshot ID used in its TSV filename")
    parser.add_argument("--date", type=date.fromisoformat, help="run date in America/Toronto")
    parser.add_argument("--label")
    args = parser.parse_args()
    manifest = OUTPUT / "history.json"
    runs = json.loads(manifest.read_text(encoding="utf-8")) if manifest.exists() else []
    inputs = (args.log, args.failures, args.list_file, args.id, args.date, args.label)
    if any(inputs):
        if not all(inputs) or not re.fullmatch(r"[a-z0-9][a-z0-9-]*", args.id):
            parser.error("recording needs --log, --failures, --list-file, --id, --date and --label")
        if re.search(r"[|<>\r\n]", args.label):
            parser.error("the label must fit on one Markdown table line")
        counts, results = capture(args.log, args.failures, args.list_file)
        if not any(counts[status] for status in COLORS):
            parser.error("the run has no executed tests")
        entry = {
            "id": args.id, "date": args.date.isoformat(), "label": args.label,
            **{status: counts[status] for status in (*COLORS, "ignored")},
            "evidence": {
                "log": source_record(args.log),
                "failure_index": source_record(args.failures),
                "registrations": source_record(args.list_file),
            },
            "results": f"runs/{args.id}.tsv",
        }
        existing = next((run for run in runs if run["id"] == args.id), None)
        if existing and existing != entry:
            parser.error("snapshot ID already belongs to a different capture")
        if not existing:
            if runs and entry["date"] < runs[-1]["date"]:
                parser.error("append snapshots in date order")
            runs.append(entry)
        result_path = OUTPUT / entry["results"]
        result_path.parent.mkdir(parents=True, exist_ok=True)
        with result_path.open("w", encoding="utf-8", newline="") as out:
            writer = csv.writer(out, delimiter="\t", lineterminator="\n")
            writer.writerow(("test", "status"))
            writer.writerows(results.items())
        manifest.write_text(json.dumps(runs, indent=2) + "\n", encoding="utf-8")
    if not runs or "results" not in runs[-1]:
        parser.error("capture a named snapshot to render the latest status grid")
    render(OUTPUT, runs)


if __name__ == "__main__":
    main()
