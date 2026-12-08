#!/usr/bin/env python3
"""Generate machine-readable parity failure & coverage accounting JSON for
future local implementation agents.

Usage:
  python3 scripts/vanilla_likeness/generate_report.py \
      --list-file target/vl-recovered/logs/tests-list.txt \
      --run-log target/vl-recovered/logs/full-pretty.log \
      --failures-tsv target/vl-recovered/logs/full-failures.tsv \
      --out target/vl-recovered/reports/parity_report.json \
      [--ledger docs/vanilla-likeness/PARITY_LEDGER.json]
"""
import argparse, collections, csv, datetime, hashlib, json, os, re


def classify_failure(msg: str):
    # These are only triage hints, not independent source/fixture verdicts.
    if "ENV:" in msg or "HARNESS TIMEOUT" in msg or "HARNESS DEADLOCK" in msg or "WATCHDOG" in msg:
        return "INFRA_OR_ENV", "harness_or_env"
    if "precondition" in msg.lower():
        return "INVESTIGATE", "failed_precondition:downstream_unobserved"
    if "MISSING FUNCTIONALITY: cannot grant operator" in msg or "cannot execute console command" in msg:
        return "MISSING", "PRM-01:operator_or_console_gate"
    m = re.search(r"MISSING FUNCTIONALITY: implementation cannot represent block (\w+)", msg)
    if m:
        return "MISSING", f"missing_block:{m.group(1)}"
    m = re.search(r"MISSING FUNCTIONALITY: implementation cannot represent item (\w+)", msg)
    if m:
        return "MISSING", f"missing_item:{m.group(1)}"
    m = re.search(r"MISSING FUNCTIONALITY:.*(?:mob|entity) (\w+)", msg)
    if m:
        return "MISSING", f"missing_entity:{m.group(1)}"
    if "MISSING FUNCTIONALITY:" in msg:
        return "MISSING", "missing_functionality:other"
    if "The chest is in use" in msg:
        return "POLICY", "single_viewer_chest_lock"
    if "items-keep policy" in msg or "CMB-10" in msg:
        return "POLICY", "CMB-10:keep_inventory_policy"
    if "starter kit" in msg.lower():
        return "POLICY", "JOIN-03:starter_kit_policy"
    if "result slot" in msg.lower() and ("empty" in msg.lower() or "got empty" in msg.lower()):
        return "INVESTIGATE", "crafting:empty_result_precondition_or_recipe"
    if "litTotalTime reported not reached" in msg:
        return "INVESTIGATE", "furnace:unreached_burn_state"
    if "condition `" in msg and "not reached within" in msg:
        m = re.search(r"condition `([^`]+)`", msg)
        label = m.group(1)[:64] if m else "until_timeout"
        return "DISCREPANCY_OR_MISSING", f"until:{label}"
    if "set_game_mode: InvalidRequest" in msg:
        return "MISSING", "missing_gamemode:spectator_or_adventure"
    return "INVESTIGATE", "unclassified_assertion"


# Pretty libtest output includes the name of each passing test; terse output
# does not. Never infer a pass from absence of a failure record.
OUTCOME = re.compile(r"^test (vanilla_likeness::\S+)(?: - should panic)? \.\.\. (ok|FAILED|ignored)(?:, .*)?$")
SUMMARY = re.compile(r"^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;")


def read_outcomes(lines):
    outcomes = {}
    summary = None
    for line in lines:
        line = line.rstrip("\r\n")
        if m := OUTCOME.fullmatch(line):
            name, result = m.groups()
            if name in outcomes:
                raise ValueError(f"duplicate test result: {name}")
            outcomes[name] = {"ok": "passed", "FAILED": "failed", "ignored": "ignored"}[result]
        if m := SUMMARY.match(line):
            if summary is not None:
                raise ValueError("multiple libtest summaries; supply one filtered run")
            summary = tuple(map(int, m.groups()))
    counts = collections.Counter(outcomes.values())
    if summary is not None and summary != tuple(counts[k] for k in ("passed", "failed", "ignored")):
        raise ValueError("named results disagree with libtest summary; use --format pretty without --nocapture")
    return outcomes, summary is not None


def file_sha256(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--list-file", required=True)
    ap.add_argument("--failures-tsv")
    ap.add_argument("--run-log", help="named libtest output from this exact source/build")
    ap.add_argument("--ignored-list", default=None)
    ap.add_argument("--out", required=True)
    ap.add_argument("--ledger", default=None)
    a = ap.parse_args()

    all_tests = []
    for line in open(a.list_file):
        line = line.strip()
        if line.endswith(": test") and line.startswith("vanilla_likeness::"):
            all_tests.append(line[:-6])
    all_tests = sorted(set(all_tests))

    ignored = set()
    if a.ignored_list and os.path.exists(a.ignored_list):
        for line in open(a.ignored_list):
            line = line.strip()
            if line.endswith(": test") and line.startswith("vanilla_likeness::"):
                ignored.add(line[:-6])

    outcomes, completed = {}, False
    if a.run_log:
        with open(a.run_log, encoding="utf-8", errors="replace") as f:
            outcomes, completed = read_outcomes(f)
    if set(outcomes) - set(all_tests):
        ap.error("run log contains tests absent from registration list")
    failures = {}
    if a.failures_tsv:
        with open(a.failures_tsv, newline="", encoding="utf-8") as f:
            for row in csv.DictReader(f, delimiter="\t"):
                name = row["test"]
                if name in failures:
                    ap.error(f"duplicate failure record: {name}")
                failures[name] = {"location": row["location"], "message": row["first_message"]}
        if a.run_log and set(failures) != {t for t, status in outcomes.items() if status == "failed"}:
            ap.error("failure index does not match observed failed test identifiers")

    by_area = collections.defaultdict(lambda: {"total": 0, "passed": 0, "failed": 0, "ignored": 0, "unknown": 0})
    by_mod = collections.defaultdict(lambda: {"total": 0, "passed": 0, "failed": 0, "ignored": 0, "unknown": 0})
    by_class = collections.Counter()
    blockers = collections.defaultdict(list)
    test_records = []

    for t in all_tests:
        segs = t.split("::")
        area = segs[1] if len(segs) > 1 else "root"
        mod = "::".join(segs[1:3]) if len(segs) > 2 else area
        by_area[area]["total"] += 1
        by_mod[mod]["total"] += 1

        status = outcomes.get(t, "unknown")
        by_area[area][status] += 1
        by_mod[mod][status] += 1
        record = {"test": t, "area": area, "module": mod, "status": status,
                  "registered_ignored": (t in ignored) if a.ignored_list else None,
                  "independent_approval": "not_assessed_by_report",
                  "mutation_validation": "not_assessed_by_report"}
        if status == "failed":
            if t in failures:
                f = failures[t]
                cls, blk = classify_failure(f["message"])
                record.update(location=f["location"], message=f["message"])
            else:
                cls, blk = "INVESTIGATE", "missing_failure_diagnostics"
            by_class[cls] += 1
            blockers[blk].append(t)
            record.update(classification_hint=cls, blocker_hint=blk)
        elif not a.run_log and t in failures:
            record["historical_failure_unverified"] = failures[t]
        test_records.append(record)

    for d in (by_area, by_mod):
        for k, v in d.items():
            denom = v["passed"] + v["failed"]
            v["observed_pass_rate"] = round(v["passed"] / denom, 4) if denom else None

    top_blockers = [
        {"blocker": blk, "count": len(ts), "sample_tests": ts[:5]}
        for blk, ts in sorted(blockers.items(), key=lambda kv: (-len(kv[1]), kv[0]))[:60]
    ]

    summary = {
        "schema_version": "2.0",
        "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "protocol_version": 777,
        "vanilla_version": "26.3",
        "sources": {
            "list_file": a.list_file,
            "failures_tsv": a.failures_tsv,
            "run_log": a.run_log,
            "ignored_list": a.ignored_list,
            "sha256": {label: file_sha256(path)
                       for label, path in {"list_file": a.list_file, "run_log": a.run_log,
                           "failures_tsv": a.failures_tsv, "ignored_list": a.ignored_list}.items() if path},
            "completed_run": completed,
            "full_registration_observed": completed and len(outcomes) == len(all_tests),
        },
        "totals": {
            "total": len(all_tests),
            "passed": sum(v["passed"] for v in by_area.values()),
            "failed": sum(v["failed"] for v in by_area.values()),
            "ignored": sum(v["ignored"] for v in by_area.values()),
            "unknown": sum(v["unknown"] for v in by_area.values()),
        },
        "failure_classes": dict(by_class),
        "by_area": dict(sorted(by_area.items())),
        "by_module": dict(sorted(by_mod.items())),
        "top_blockers": top_blockers,
    }

    full_report = dict(summary)
    full_report["tests"] = test_records

    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    with open(a.out, "w") as f:
        json.dump(full_report, f, indent=2)
    print(f"Wrote full parity report to {a.out}: {summary['totals']}")

    if a.ledger:
        os.makedirs(os.path.dirname(os.path.abspath(a.ledger)), exist_ok=True)
        with open(a.ledger, "w") as f:
            json.dump(summary, f, indent=2)
        print(f"Wrote compact parity ledger to {a.ledger}")


if __name__ == "__main__":
    main()
