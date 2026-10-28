#!/usr/bin/env python3
"""Self-tests of scripts/conformance-compare.py (the selftest stage of
scripts/check.sh). Each test runs the script as the gate does, on the
committed floor or on a small one written here, and checks its exit status
and report.

    scripts/conformance-compare-test.py
"""

import gzip
import hashlib
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts/conformance-compare.py"
BASELINE = ROOT / "conformance/baseline.tsv.gz"
EXCLUSIONS = ROOT / "conformance/exclusions.tsv"
PLAN = ROOT / "docs/plan.md"
# The fork point's floor, uncompressed (D-030).
FLOOR_SHA256 = "a27caa5358759b56d69c8cfb585a8217c33b2b86060a913ca77212a25bceb970"

HEADER = "kind\tconfiguration\tfeature\towner\tevidence\n"
SMALL_PLAN = """\
| ID | Status | Issue | Depends on | Acceptance |
|---|---|---|---|---|
| DEL-101 | Done | x | — | x |
| DEL-102 | In progress | x | DEL-101 | x |
| DEL-103 | Planned | x | DEL-102 | x |
| DEL-104 | Review | x | DEL-101 | x |
| DEL-105 | Ready | x | DEL-101 | x |
| DEL-106 | Blocked | x | DEL-101 | x |
"""
SMALL_FLOOR = [
    ("pass", "error", "local/compiler/a.ts"),
    ("pass", "types", "local/compiler/a.ts"),
    ("pass", "error", "local/conformance/b(jsx=preserve).tsx"),
    ("pass", "types", "local/conformance/b(jsx=preserve).tsx"),
    ("skip", "config", "local/compiler/c(target=es5).ts", "unsupported target ES5"),
]


def results_text(rows):
    """A results file as the runner writes it, with a compared-baseline line."""
    lines = ["baseline\tcompiler/a.errors.txt"]
    for row in rows:
        status, kind, configuration = row[:3]
        message = row[3] if len(row) > 3 else ""
        lines.append(f"{status}\t{kind}\t{configuration}\t{message}")
    return "\n".join(lines) + "\n"


def run(*args):
    return subprocess.run([sys.executable, "-I", str(SCRIPT), *map(str, args)],
                          capture_output=True, text=True)


class SmallFloor(unittest.TestCase):
    """The comparison rules on a five-entry floor."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        (self.dir / "results.tsv").write_text(results_text(SMALL_FLOOR))
        written = run("--write-baseline", self.dir / "floor.tsv.gz", self.dir / "results.tsv")
        self.assertEqual(written.returncode, 0, written.stdout + written.stderr)
        (self.dir / "plan.md").write_text(SMALL_PLAN)
        self.set_exclusions([])

    def tearDown(self):
        self.tmp.cleanup()

    def set_exclusions(self, rows):
        text = "# comment\n" + HEADER + "".join("\t".join(row) + "\n" for row in rows)
        (self.dir / "exclusions.tsv").write_text(text)

    def compare(self, rows, *extra):
        (self.dir / "run.tsv").write_text(results_text(rows))
        return run("--baseline", self.dir / "floor.tsv.gz", "--exclusions", self.dir / "exclusions.tsv",
                   "--plan", self.dir / "plan.md", *extra, self.dir / "run.tsv")

    def lose_jsx(self):
        rows = [row for row in SMALL_FLOOR if "jsx" not in row[2]]
        rows.append(("fail", "error", "local/conformance/b(jsx=preserve).tsx", "diff"))
        return rows

    def test_unchanged_run_keeps_the_floor(self):
        done = self.compare(SMALL_FLOOR)
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("floor: 4 passes; 0 regressions", done.stdout)

    def test_lost_pass_fails(self):
        rows = [("fail", "types", "local/compiler/a.ts", "diff") if row[1:3] == ("types", "local/compiler/a.ts")
                else row for row in SMALL_FLOOR]
        done = self.compare(rows)
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("regressions without an exclusion: 1", done.stdout)
        self.assertIn("types\tlocal/compiler/a.ts\tfail: diff (was pass)", done.stdout)

    def test_skipped_floor_entry_fails(self):
        rows = [("skip", *row[1:3], "skipped") if row[1:3] == ("error", "local/compiler/a.ts")
                else row for row in SMALL_FLOOR]
        self.assertEqual(self.compare(rows).returncode, 1)

    def test_missing_floor_entry_fails(self):
        done = self.compare([row for row in SMALL_FLOOR if row[1:3] != ("types", "local/compiler/a.ts")])
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("types\tlocal/compiler/a.ts\tmissing (was pass)", done.stdout)

    def test_panic_fails(self):
        done = self.compare(SMALL_FLOOR + [("fail", "crash", "local/compiler/a.ts", "SIGABRT")])
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("crash\tlocal/compiler/a.ts", done.stdout)

    def test_exclusion_with_done_owner_covers(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-101", ".tsx units, 1")])
        done = self.compare(self.lose_jsx())
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("covers 2", done.stdout)

    def test_exclusion_with_owner_in_progress_covers(self):
        self.set_exclusions([("error", "local/*/*.tsx", "jsx", "DEL-102", ".tsx")])
        rows = [row for row in self.lose_jsx() if row[1:3] != ("types", "local/conformance/b(jsx=preserve).tsx")]
        rows.append(("pass", "types", "local/conformance/b(jsx=preserve).tsx"))
        self.assertEqual(self.compare(rows).returncode, 0)

    def test_exclusion_of_another_kind_does_not_cover(self):
        self.set_exclusions([("error", "local/*/*.tsx", "jsx", "DEL-102", ".tsx")])
        done = self.compare(self.lose_jsx())
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("types\tlocal/conformance/b(jsx=preserve).tsx\tmissing", done.stdout)

    def test_exclusion_with_planned_owner_fails(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-103", ".tsx")])
        done = self.compare(self.lose_jsx())
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("owner DEL-103 is 'Planned'", done.stdout)

    def test_unused_exclusion_with_planned_owner_fails(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-103", ".tsx")])
        self.assertEqual(self.compare(SMALL_FLOOR).returncode, 1)

    def test_exclusion_without_owner_fails(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "", ".tsx")])
        done = self.compare(self.lose_jsx())
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("empty owner", done.stdout)

    def test_exclusion_with_unknown_owner_fails(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-999", ".tsx")])
        done = self.compare(self.lose_jsx())
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("owner 'DEL-999' is not an issue of the plan", done.stdout)

    def test_exclusion_without_evidence_fails(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-101", "")])
        self.assertEqual(self.compare(self.lose_jsx()).returncode, 1)

    def test_exclusion_with_unknown_kind_fails(self):
        self.set_exclusions([("errors", "local/*/*.tsx", "jsx", "DEL-101", ".tsx")])
        done = self.compare(SMALL_FLOOR)
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("kind 'errors' is not a kind", done.stdout)

    def test_exclusion_with_missing_cell_fails(self):
        (self.dir / "exclusions.tsv").write_text(HEADER + "*\tlocal/*\tjsx\tDEL-101\n")
        done = self.compare(SMALL_FLOOR)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("4 cells, expected 5", done.stdout)

    def test_unused_exclusion_is_reported(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-101", ".tsx")])
        done = self.compare(SMALL_FLOOR)
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("unused exclusions: 1", done.stdout)

    def test_new_pass_is_reported_and_does_not_compensate(self):
        rows = [("pass", "config", "local/compiler/c(target=es5).ts") if row[1] == "config"
                else row for row in SMALL_FLOOR]
        done = self.compare(rows)
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("new passes (not in the floor; they do not compensate for regressions): 1", done.stdout)
        rows = [row for row in rows if row[1:3] != ("types", "local/compiler/a.ts")]
        self.assertEqual(self.compare(rows).returncode, 1)

    def test_new_failure_outside_the_floor_fails(self):
        rows = [("fail", "config", "local/compiler/c(target=es5).ts", "diff") if row[1] == "config"
                else row for row in SMALL_FLOOR]
        done = self.compare(rows)
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("config\tlocal/compiler/c(target=es5).ts\tfail: diff (was skip", done.stdout)
        done = self.compare(SMALL_FLOOR + [("fail", "error", "local/compiler/new.ts", "diff")])
        self.assertEqual(done.returncode, 1, done.stdout)
        self.set_exclusions([("error", "local/compiler/new.ts", "option:target", "DEL-102", "new configuration")])
        self.assertEqual(self.compare(SMALL_FLOOR + [("fail", "error", "local/compiler/new.ts", "diff")]).returncode, 0)

    def test_other_change_is_reported(self):
        done = self.compare(SMALL_FLOOR + [("skip", "config", "local/compiler/e(module=umd).ts", "UMD")])
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("other changes: 1", done.stdout)
        self.assertIn("config\tlocal/compiler/e(module=umd).ts\tskip: UMD (was missing)", done.stdout)

    def test_owner_statuses(self):
        for owner, expected in (("DEL-101", 0), ("DEL-102", 0), ("DEL-104", 0),
                                ("DEL-103", 1), ("DEL-105", 1), ("DEL-106", 1)):
            self.set_exclusions([("*", "local/*/*.tsx", "jsx", owner, ".tsx")])
            done = self.compare(self.lose_jsx())
            self.assertEqual(done.returncode, expected, (owner, done.stdout))

    def test_exclusion_pattern_must_match(self):
        self.set_exclusions([("*", "local/*/*(jsx=react)*", "jsx", "DEL-101", "jsx=react")])
        self.assertEqual(self.compare(self.lose_jsx()).returncode, 1)
        # The pattern matches the whole key: not a prefix, suffix or substring.
        rows = [row for row in SMALL_FLOOR if row[1:3] != ("types", "local/compiler/a.ts")]
        for pattern in ("a.ts", "compiler/a.ts", "local/compiler/a", "compiler", "local/compiler/a.ts?"):
            self.set_exclusions([("types", pattern, "x", "DEL-101", "x")])
            self.assertEqual(self.compare(rows).returncode, 1, pattern)
        self.set_exclusions([("types", "local/compiler/a.ts", "x", "DEL-101", "x")])
        self.assertEqual(self.compare(rows).returncode, 0)
        self.set_exclusions([("*", "local/*/*(jsx=*)*", "jsx", "DEL-101", "jsx directive")])
        self.assertEqual(self.compare(self.lose_jsx()).returncode, 0)

    def test_crash_exclusion_covers_a_panic(self):
        rows = SMALL_FLOOR + [("fail", "crash", "local/compiler/a.ts", "SIGABRT")]
        self.set_exclusions([("crash", "local/compiler/a.ts", "x", "DEL-101", "crash")])
        self.assertEqual(self.compare(rows).returncode, 0)

    def test_enumeration_failure_fails(self):
        done = self.compare(SMALL_FLOOR + [("fail", "test", "local/compiler/d.ts", "Unknown value")])
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("test\tlocal/compiler/d.ts\tfail: Unknown value (was missing)", done.stdout)

    def test_lost_skip_fails(self):
        """A configuration the runner no longer enumerates is a regression,
        whatever its fork-point status."""
        done = self.compare([row for row in SMALL_FLOOR if row[1] != "config"])
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("config\tlocal/compiler/c(target=es5).ts\tmissing (was skip: unsupported target ES5)",
                      done.stdout)
        self.set_exclusions([("config", "local/*/*(target=es5)*", "option:target", "DEL-101", "target=es5")])
        self.assertEqual(self.compare([row for row in SMALL_FLOOR if row[1] != "config"]).returncode, 0)

    def test_exclusion_with_six_cells_fails(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-101", ".tsx", "extra")])
        done = self.compare(self.lose_jsx())
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("6 cells, expected 5", done.stdout)

    def test_exclusions_with_only_comments_are_an_input_error(self):
        (self.dir / "exclusions.tsv").write_text("# only a comment\n")
        self.assertEqual(self.compare(SMALL_FLOOR).returncode, 2)

    def test_line_separators_in_a_message_stay_in_the_line(self):
        for separator in ("\u2028", "\u2029", "\x85", "\x0c", "\x1c"):
            rows = [("fail", "types", "local/compiler/a.ts", f"one{separator}two")
                    if row[1:3] == ("types", "local/compiler/a.ts") else row for row in SMALL_FLOOR]
            done = self.compare(rows)
            self.assertEqual(done.returncode, 1, (repr(separator), done.stdout, done.stderr))
            self.assertIn("regressions without an exclusion: 1", done.stdout)

    def test_crlf_results_are_read(self):
        # Three cells, as the floor writes a pass: the `\r` ends the key.
        text = "".join("\t".join(row[:3]) + "\r\n" for row in SMALL_FLOOR)
        (self.dir / "run.tsv").write_text(text)
        done = run("--baseline", self.dir / "floor.tsv.gz", "--exclusions", self.dir / "exclusions.tsv",
                   "--plan", self.dir / "plan.md", self.dir / "run.tsv")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_report_lists_every_regression_and_its_exclusion(self):
        self.set_exclusions([("*", "local/*/*.tsx", "jsx", "DEL-101", ".tsx")])
        rows = [row for row in self.lose_jsx() if row[1:3] != ("types", "local/compiler/a.ts")]
        report = self.dir / "regressions.tsv"
        done = self.compare(rows, "--report", report)
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("regressions covered by an exclusion [its line]: 2", done.stdout)
        self.assertEqual(report.read_text().splitlines(), [
            "error\tlocal/conformance/b(jsx=preserve).tsx\tfail: diff\tpass\t3",
            "types\tlocal/compiler/a.ts\tmissing\tpass\t-",
            "types\tlocal/conformance/b(jsx=preserve).tsx\tmissing\tpass\t3",
        ])

    def test_malformed_results_are_an_input_error(self):
        for text in ("", "baseline\tcompiler/a.errors.txt\n", "pass\terror\n", "ok\terror\tlocal/a.ts\t\n",
                     "pass\terror\tlocal/a.ts\t\npass\terror\tlocal/a.ts\t\n"):
            (self.dir / "run.tsv").write_text(text)
            done = run("--baseline", self.dir / "floor.tsv.gz", "--exclusions", self.dir / "exclusions.tsv",
                       "--plan", self.dir / "plan.md", self.dir / "run.tsv")
            self.assertEqual(done.returncode, 2, (text, done.stdout, done.stderr))

    def test_exclusions_without_header_are_an_input_error(self):
        (self.dir / "exclusions.tsv").write_text("*\tlocal/*\tjsx\tDEL-101\t.tsx\n")
        self.assertEqual(self.compare(SMALL_FLOOR).returncode, 2)

    def test_written_floor_is_deterministic(self):
        again = self.dir / "again.tsv.gz"
        self.assertEqual(run("--write-baseline", again, self.dir / "results.tsv").returncode, 0)
        self.assertEqual(again.read_bytes(), (self.dir / "floor.tsv.gz").read_bytes())
        # No timestamp in the gzip header (bytes 4 to 7, RFC 1952).
        self.assertEqual(again.read_bytes()[4:8], b"\0\0\0\0")
        lines = gzip.decompress(again.read_bytes()).decode().splitlines()
        self.assertIn("skip\tconfig\tlocal/compiler/c(target=es5).ts\tunsupported target ES5", lines)
        self.assertIn("pass\terror\tlocal/compiler/a.ts", lines)


class CommittedFloor(unittest.TestCase):
    """The committed floor, exclusions and plan."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.lines = [line for line in gzip.decompress(BASELINE.read_bytes()).decode().splitlines()
                      if not line.startswith("#")]

    def tearDown(self):
        self.tmp.cleanup()

    def compare(self, lines):
        (self.dir / "run.tsv").write_text("\n".join(lines) + "\n")
        return run("--baseline", BASELINE, "--exclusions", EXCLUSIONS, "--plan", PLAN, self.dir / "run.tsv")

    def test_floor_reproduces_itself(self):
        done = self.compare(self.lines)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("floor: 135954 passes; 0 regressions", done.stdout)

    def test_doctored_run_losing_one_pass_fails(self):
        index = next(i for i, line in enumerate(self.lines) if line.startswith("pass\terror\t"))
        configuration = self.lines[index].split("\t")[2]
        doctored = list(self.lines)
        doctored[index] = f"fail\terror\t{configuration}\tdoctored"
        done = self.compare(doctored)
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn(f"error\t{configuration}\tfail: doctored (was pass)", done.stdout)

    def test_floor_is_the_recorded_one(self):
        """The floor changes only by a recorded decision (D-030), which names
        the SHA-256 of its uncompressed text."""
        text = gzip.decompress(BASELINE.read_bytes())
        self.assertEqual(hashlib.sha256(text).hexdigest(), FLOOR_SHA256)

    def test_floor_holds_the_fork_point_counts(self):
        passes = {}
        for line in self.lines:
            status, kind = line.split("\t")[:2]
            if status == "pass":
                passes[kind] = passes.get(kind, 0) + 1
        self.assertEqual(passes["compile"], 13728)
        self.assertEqual(passes["error"], 13728)
        self.assertEqual(passes["types"], 13021)
        self.assertEqual(sum(passes.values()), 135954)


if __name__ == "__main__":
    unittest.main(verbosity=1)
