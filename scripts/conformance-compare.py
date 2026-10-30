#!/usr/bin/env python3
"""Compare a corpus run with the conformance floor (D-003, D-030).

conformance/baseline.tsv.gz holds the fork point's result for every
(baseline kind, configuration); its passes are the floor. A run keeps the
floor when it has no regression, or each regression is covered by a row of
conformance/exclusions.tsv whose owner issue is `In progress`, `Review` or
`Done` in docs/plan.md. New passes never compensate for regressions.

    scripts/conformance-compare.py [--report FILE] RESULTS
    scripts/conformance-compare.py --write-baseline OUT RESULTS

RESULTS is the compiler runner's results file (COMPILER_RUNNER_RESULTS):
`<status>\\t<kind>\\t<configuration>\\t<escaped message>` per subtest and
`baseline\\t<path>` per compared reference file, which is ignored.

Fails (exit 1) on a regression that no exclusion covers, and on an invalid
exclusion: a missing cell, a kind the floor or the runner does not have, an
owner that is not a plan issue or not `In progress`, `Review` or `Done`. A
regression is a lost pass (a floor pass that now fails, is skipped or is
missing), a lost entry (any other fork-point result that is now missing, so
a configuration the runner can no longer enumerate counts) or a new failure
(a failing result that did not fail at the fork point, including the
runner's `crash` and `test` results, which report a panic or a test file it
could not enumerate). Reports, without failing, new passes, unused
exclusions and the other changes. Exit 2 on a usage error or a malformed
input file.

Options:
  --baseline FILE    the floor (default conformance/baseline.tsv.gz)
  --exclusions FILE  the exclusions (default conformance/exclusions.tsv)
  --plan FILE        the plan holding the owner statuses (default docs/plan.md)
  --report FILE      also write every regression, with the exclusion line that
                     covers it or `-`, as `kind configuration now was exclusion`
  --write-baseline OUT
                     write RESULTS as a floor file instead of comparing; the
                     committed floor is the fork point's and changes only by
                     a recorded decision
"""

import fnmatch
import gzip
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BASELINE = ROOT / "conformance/baseline.tsv.gz"
DEFAULT_EXCLUSIONS = ROOT / "conformance/exclusions.tsv"
DEFAULT_PLAN = ROOT / "docs/plan.md"

STATUSES = ("pass", "fail", "skip")
EXCLUSION_COLUMNS = ("kind", "configuration", "feature", "owner", "evidence")
# `Review`: the reviewers run the gate while the owner waits for them.
OWNER_STATUSES = ("In progress", "Review", "Done")
ANY_KIND = "*"
# Result kinds of the runner that report a panic: `crash` (a child ended
# without `done`) and `test` (a panic between subtests). Never in a floor
# without failures, but an exclusion may name them.
PANIC_KINDS = ("crash", "test")
MISSING = ("missing", "")
PLAN_ROW = re.compile(r"^\|\s*([A-Z]+-[0-9]+)\s*\|\s*([^|]*?)\s*\|")
BASELINE_HEADER = (
    "# Conformance floor (D-003, D-030): every configuration x baseline kind of the\n"
    "# compiler runner with its status at the fork point. Written by\n"
    "# scripts/conformance-compare.py --write-baseline; changed only by a recorded decision.\n"
    "# status\tkind\tconfiguration\tmessage (results other than pass)\n"
)
# Lines of each report section shown before the count of the rest.
SHOWN = 40


class InputError(Exception):
    """A malformed input file (exit 2)."""


def read_text(path):
    try:
        if path.suffix == ".gz":
            with gzip.open(path, "rt", encoding="utf-8") as handle:
                return handle.read()
        return path.read_text(encoding="utf-8")
    except (OSError, EOFError, UnicodeDecodeError) as error:
        raise InputError(f"cannot read {path}: {error}") from error


def lines_of(text):
    """Split on `\\n` only: the runner escapes `\\n`, `\\r` and `\\t` in a
    message but not U+2028, NEL or a form feed, which `str.splitlines` would
    split on. CRLF needs nothing here: `read_text` reads in text mode, which
    turns `\\r\\n` into `\\n`."""
    return text.split("\n")


def parse_results(path, text):
    """Map (kind, configuration) -> (status, message) of a results or floor file."""
    results = {}
    for number, line in enumerate(lines_of(text), 1):
        if not line or line.startswith("#"):
            continue
        cells = line.split("\t")
        if cells[0] == "baseline":
            continue
        if len(cells) < 3 or cells[0] not in STATUSES or not cells[1] or not cells[2]:
            raise InputError(f"{path}:{number}: expected <status>\\t<kind>\\t<configuration>[\\t<message>]")
        status, kind, configuration = cells[:3]
        message = "\t".join(cells[3:])
        key = (kind, configuration)
        if key in results:
            raise InputError(f"{path}:{number}: duplicate result for {kind} {configuration}")
        results[key] = (status, message)
    if not results:
        raise InputError(f"{path}: no results")
    return results


def plan_statuses(path):
    """Map issue id -> status from the issue table of the plan."""
    statuses = {}
    for line in lines_of(read_text(path)):
        match = PLAN_ROW.match(line)
        if match:
            statuses[match.group(1)] = match.group(2)
    return statuses


class Exclusion:
    def __init__(self, line, kind, pattern, feature, owner, evidence):
        self.line = line
        self.kind = kind
        self.pattern = pattern
        # Compiled here: fnmatchcase's own cache holds fewer patterns than the
        # exclusions, so it would recompile on nearly every call.
        self.match = re.compile(fnmatch.translate(pattern)).match
        self.feature = feature
        self.owner = owner
        self.evidence = evidence
        self.covered = 0

    def covers(self, kind, configuration):
        return self.kind in (ANY_KIND, kind) and self.match(configuration) is not None

    def label(self):
        return f"line {self.line}: {self.kind} {self.pattern} ({self.feature}, {self.owner})"


def parse_exclusions(path, kinds, owners, problems):
    """Read the exclusions; an invalid row goes to `problems` and covers nothing."""
    exclusions = []
    header_seen = False
    for number, line in enumerate(lines_of(read_text(path)), 1):
        if not line.strip() or line.startswith("#"):
            continue
        cells = [cell.strip() for cell in line.split("\t")]
        if not header_seen:
            if tuple(cells) != EXCLUSION_COLUMNS:
                raise InputError(f"{path}:{number}: expected the header {' '.join(EXCLUSION_COLUMNS)}")
            header_seen = True
            continue
        where = f"{path}:{number}"
        if len(cells) != len(EXCLUSION_COLUMNS):
            problems.append(f"{where}: {len(cells)} cells, expected {len(EXCLUSION_COLUMNS)}")
            continue
        kind, pattern, feature, owner, evidence = cells
        empty = [name for name, cell in zip(EXCLUSION_COLUMNS, cells) if not cell]
        if empty:
            problems.append(f"{where}: empty {', '.join(empty)}")
            continue
        if kind != ANY_KIND and kind not in kinds:
            problems.append(f"{where}: kind {kind!r} is not a kind of the floor or the runner")
            continue
        if owner not in owners:
            problems.append(f"{where}: owner {owner!r} is not an issue of the plan")
            continue
        if owners[owner] not in OWNER_STATUSES:
            problems.append(f"{where}: owner {owner} is {owners[owner]!r}, not {' or '.join(OWNER_STATUSES)}")
            continue
        exclusions.append(Exclusion(number, kind, pattern, feature, owner, evidence))
    if not header_seen:
        raise InputError(f"{path}: no header line")
    return exclusions


def show(title, lines):
    if not lines:
        return
    print(f"{title}: {len(lines)}")
    for line in lines[:SHOWN]:
        print(f"  {line}")
    if len(lines) > SHOWN:
        print(f"  ... and {len(lines) - SHOWN} more")


def describe(result):
    if result is None:
        return "missing"
    status, message = result
    return f"{status}: {message}" if message else status


def compare(results_path, baseline_path, exclusions_path, plan_path, report_path):
    floor = parse_results(baseline_path, read_text(baseline_path))
    results = parse_results(results_path, read_text(results_path))
    kinds = {kind for kind, _ in floor} | set(PANIC_KINDS)
    problems = []
    exclusions = parse_exclusions(exclusions_path, kinds, plan_statuses(plan_path), problems)

    # A regression (D-030): a floor pass that no longer passes, any other
    # fork-point result that is gone, or a failure new since the fork point.
    regressions = sorted(
        [key for key, (status, _) in floor.items()
         if key not in results or (status == "pass" and results[key][0] != "pass")]
        + [key for key, (status, _) in results.items()
           if status == "fail" and floor.get(key, MISSING)[0] not in ("pass", "fail")])
    lost, excluded, report = [], [], []
    for key in regressions:
        kind, configuration = key
        covering = [exclusion for exclusion in exclusions if exclusion.covers(kind, configuration)]
        for exclusion in covering:
            exclusion.covered += 1
        line = f"{kind}\t{configuration}\t{describe(results.get(key))} (was {describe(floor.get(key))})"
        if covering:
            excluded.append(f"{line} [line {covering[0].line}]")
        else:
            lost.append(line)
        # A message holds no tab or line break (the runner escapes them).
        report.append("\t".join([kind, configuration, describe(results.get(key)), describe(floor.get(key)),
                                 str(covering[0].line) if covering else "-"]))
    if report_path is not None:
        try:
            report_path.write_text("".join(f"{line}\n" for line in report), encoding="utf-8")
        except OSError as error:
            raise InputError(f"cannot write {report_path}: {error}") from error
    regression_set = set(regressions)
    new_passes, changed = [], []
    for key in sorted(set(floor) | set(results)):
        before, after = floor.get(key, MISSING), results.get(key, MISSING)
        if before[0] == after[0] or key in regression_set:
            continue
        kind, configuration = key
        line = f"{kind}\t{configuration}\t{describe(results.get(key))} (was {describe(floor.get(key))})"
        (new_passes if after[0] == "pass" else changed).append(line)

    counts = {}
    for (kind, _configuration), (status, _message) in results.items():
        counts[(kind, status)] = counts.get((kind, status), 0) + 1
    for (kind, status), count in sorted(counts.items()):
        print(f"{count}\t{status}\t{kind}")
    floor_size = sum(1 for status, _ in floor.values() if status == "pass")
    print(f"floor: {floor_size} passes; {len(regressions)} regressions, "
          f"{len(excluded)} of them excluded, {len(lost)} not")

    for exclusion in exclusions:
        if exclusion.covered:
            print(f"exclusion {exclusion.label()}: covers {exclusion.covered}")
    show("regressions covered by an exclusion [its line]", excluded)
    show("new passes (not in the floor; they do not compensate for regressions)", new_passes)
    show("other changes", changed)
    show("unused exclusions", [exclusion.label() for exclusion in exclusions if not exclusion.covered])
    show("invalid exclusions", problems)
    show("regressions without an exclusion", lost)
    if lost or problems:
        print("conformance: FAILED")
        return 1
    print("conformance: floor kept")
    return 0


def write_baseline(results_path, out_path):
    results = parse_results(results_path, read_text(results_path))
    lines = [BASELINE_HEADER]
    # By configuration, then kind: neighbouring lines share the key, which
    # roughly halves the compressed size.
    for (kind, configuration), (status, message) in sorted(results.items(), key=lambda item: item[0][::-1]):
        cells = [status, kind, configuration]
        if status != "pass" and message:
            cells.append(message)
        lines.append("\t".join(cells) + "\n")
    data = "".join(lines).encode("utf-8")
    try:
        Path(out_path).write_bytes(gzip.compress(data, compresslevel=9, mtime=0))
    except OSError as error:
        raise InputError(f"cannot write {out_path}: {error}") from error
    print(f"{out_path}: {len(results)} results")
    return 0


def main(args):
    options = {"--baseline": DEFAULT_BASELINE, "--exclusions": DEFAULT_EXCLUSIONS,
               "--plan": DEFAULT_PLAN, "--write-baseline": None, "--report": None}
    positional = []
    while args:
        arg = args.pop(0)
        if arg in options:
            if not args:
                print(f"{arg} needs a value", file=sys.stderr)
                return 2
            options[arg] = Path(args.pop(0))
        elif arg in ("-h", "--help"):
            print(__doc__)
            return 0
        elif arg.startswith("-"):
            print(f"unknown option {arg} (use --help)", file=sys.stderr)
            return 2
        else:
            positional.append(Path(arg))
    if len(positional) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        if options["--write-baseline"] is not None:
            return write_baseline(positional[0], options["--write-baseline"])
        return compare(positional[0], options["--baseline"], options["--exclusions"], options["--plan"],
                       options["--report"])
    except InputError as error:
        print(f"conformance: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
