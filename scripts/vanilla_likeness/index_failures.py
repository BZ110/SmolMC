#!/usr/bin/env python3
"""Index a complete vanilla-likeness libtest run without loading its log into memory."""

import argparse
import csv
import gzip
import re
import sys
from collections import Counter
from pathlib import Path


SUMMARY = re.compile(r"^test result: .+? (\d+) passed; (\d+) failed; (\d+) ignored;")
PANIC = re.compile(r"^thread '(vanilla_likeness::[^']+)' \(\d+\) panicked at (.+):$")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path, help="complete libtest log, plain or .gz")
    parser.add_argument("index", type=Path, help="output TSV path")
    args = parser.parse_args()

    read = gzip.open if args.log.suffix == ".gz" else open
    rows = {}
    totals = None
    counters = Counter()
    with read(args.log, "rt", encoding="utf-8", errors="replace") as log:
        for line in log:
            if summary := SUMMARY.match(line):
                totals = tuple(map(int, summary.groups()))
            if panic := PANIC.match(line):
                test, location = panic.groups()
                message = next(log, "").strip()
                rows.setdefault(test, (location, message))
            if "VANILLA-LIKENESS WATCHDOG:" in line:
                counters["watchdog aborts"] += 1
    if totals is None:
        sys.exit("no completed libtest summary found")
    passed, failed, ignored = totals
    if len(rows) != failed:
        sys.exit(f"summary has {failed} failures, but only {len(rows)} panic records were found")

    with args.index.open("w", newline="", encoding="utf-8") as output:
        writer = csv.writer(output, delimiter="\t", lineterminator="\n")
        writer.writerow(("test", "location", "first_message"))
        for test, (location, message) in sorted(rows.items()):
            writer.writerow((test, location, message))

    for test, (_, message) in rows.items():
        counters[test.split("::")[1]] += 1
        if "HARNESS DEADLOCK GUARD" in message or "HARNESS TIMEOUT" in message:
            counters["harness guard failures"] += 1
    print(f"{passed} passed, {failed} failed, {ignored} ignored")
    for name, count in sorted(counters.items()):
        print(f"{name}\t{count}")


if __name__ == "__main__":
    main()
