"""Regression checks for explicit-result accounting (not gameplay contracts)."""
import unittest
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from generate_report import read_outcomes
from test_status import COLORS, capture, category_counts, category_tiles, grid_svg

class ReportOutcomeTests(unittest.TestCase):
    def test_completed_named_results(self):
        rows = ['test vanilla_likeness::a - should panic ... ok', 'test vanilla_likeness::b ... FAILED',
                'test vanilla_likeness::c ... ignored, needs stock',
                'test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out;']
        results, complete = read_outcomes(rows)
        self.assertTrue(complete)
        self.assertEqual(list(results.values()), ['passed', 'failed', 'ignored'])

    def test_incomplete_run_only_records_observed(self):
        self.assertEqual(read_outcomes(['test vanilla_likeness::a ... ok']),
                         ({'vanilla_likeness::a': 'passed'}, False))

    def test_terse_cannot_infer_passes(self):
        with self.assertRaises(ValueError):
            read_outcomes(['....', 'test result: ok. 4 passed; 0 failed; 0 ignored;'])

    def test_duplicate_outcome_rejected(self):
        with self.assertRaises(ValueError):
            read_outcomes(['test vanilla_likeness::a ... ok'] * 2)

    def test_report_does_not_promote_unobserved_or_historical_failures(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            (d/'list').write_text('vanilla_likeness::a: test\nvanilla_likeness::b: test\n')
            (d/'log').write_text('test vanilla_likeness::a ... ok\n')
            (d/'failures').write_text('test\tlocation\tfirst_message\nvanilla_likeness::b\tfixture.rs:1:2\told failure\n')
            cmd = [sys.executable, str(Path(__file__).with_name('generate_report.py')),
                   '--list-file', str(d/'list'), '--out', str(d/'report')]
            subprocess.run(cmd + ['--run-log', str(d/'log')], check=True, capture_output=True)
            report = json.loads((d/'report').read_text())
            self.assertEqual(report['totals'], {'total': 2, 'passed': 1, 'failed': 0, 'ignored': 0, 'unknown': 1})
            self.assertFalse(report['sources']['full_registration_observed'])
            subprocess.run(cmd + ['--failures-tsv', str(d/'failures')], check=True, capture_output=True)
            report = json.loads((d/'report').read_text())
            self.assertEqual(report['totals']['unknown'], 2)
            self.assertIn('historical_failure_unverified', report['tests'][1])
            self.assertIsNone(report['by_area']['a']['observed_pass_rate'])
            result = subprocess.run(cmd + ['--run-log', str(d/'log'), '--failures-tsv', str(d/'failures')], capture_output=True)
            self.assertNotEqual(result.returncode, 0)


class ReadmeStatusTests(unittest.TestCase):
    def test_grid_has_one_square_per_executed_test(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            names = [f"vanilla_likeness::blocks::{name}" for name in ("a", "b", "c", "d")]
            registrations, log, index = d / "list", d / "log", d / "index"
            registrations.write_text("".join(f"{name}: test\n" for name in names))
            log.write_text(
                "".join(f"test {name} ... {status}\n"
                        for name, status in zip(names, ("ok", "FAILED", "FAILED", "ignored")))
                + "test result: FAILED. 1 passed; 2 failed; 1 ignored;\n"
            )
            index.write_text("test\tlocation\tfirst_message\n"
                             f"{names[1]}\tfixture.rs:1:1\twrong result\n"
                             f"{names[2]}\tfixture.rs:2:1\tMISSING FUNCTIONALITY: unsupported item\n")

            counts, results = capture(log, index, registrations)
            self.assertEqual(counts, {"passed": 1, "failed": 1, "missing": 1, "ignored": 1})
            grid = ET.fromstring(grid_svg({"date": "2026-12-07", **counts}, category_counts(results)))
            paths = list(grid.find(".//*[@id='area-blocks']").iterfind("{http://www.w3.org/2000/svg}path"))
            self.assertEqual([path.get("fill") for path in paths], list(COLORS.values()))
            self.assertEqual(sum(path.get("d").count("M") for path in paths), 3)

            registrations.write_text(registrations.read_text() + "vanilla_likeness::blocks::e: test\n")
            with self.assertRaisesRegex(ValueError, "every registered parity test"):
                capture(log, index, registrations)

    def test_status_order_restarts_in_each_category(self):
        results = {
            "combat::a": "missing", "blocks::a": "failed", "combat::b": "passed",
            "blocks::b": "missing", "blocks::c": "passed", "combat::c": "failed",
            "combat::d": "passed", "blocks::d": "ignored",
        }
        run = {"date": "2026-12-07", "passed": 3, "failed": 2, "missing": 2, "ignored": 1}
        grid = ET.fromstring(grid_svg(run, category_counts(results)))
        groups = grid.findall(".//*[@id='area-blocks']") + grid.findall(".//*[@id='area-combat']")
        svg = "{http://www.w3.org/2000/svg}"
        for group, passed in zip(groups, (1, 2), strict=True):
            paths = group.findall(f"{svg}path")
            self.assertEqual([path.get("fill") for path in paths], list(COLORS.values()))
            self.assertEqual([path.get("d").count("M") for path in paths], [passed, 1, 1])
        self.assertIn("50.0% · 2/4", [label.text for label in groups[1].findall(f"{svg}text")])

    def test_mosaic_reserves_label_space_for_small_categories(self):
        sizes = (419187, 263770, 66483, 1095, 42, 6)
        tiles = list(category_tiles(list(enumerate(sizes)), 0, 0, 421, 321))
        self.assertEqual([count for _, count, *_ in tiles], list(sizes))
        for _, _, x, y, width, height in tiles:
            self.assertGreaterEqual(width, 108)
            self.assertGreaterEqual(height, 64)
            self.assertLessEqual(x + width, 421)
            self.assertLessEqual(y + height, 321)


if __name__ == '__main__':
    unittest.main()
