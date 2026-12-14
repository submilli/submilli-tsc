#!/usr/bin/env python3
"""The hook table of docs/divergences.md is complete (PRF-000, D-853).

Run by the `interventions` stage of scripts/check.sh. The placement table
under `## Hook table` places each row that changes what `submilli` mode
reports or computes: every `strict`, `model`, `relax` and `unsound` row of
sections 2 and 4 to 11, every rejection of section 2 (`design`,
`runtime-gap`), every Cargo feature of section 3 (as `feature:<name>`),
every rule of section 13 and `not-lowered`, unless its status is `Dropped`,
`Proposed` or `Rejected`. This script fails when such a row is not placed,
is placed twice, is placed with another class or status than its own, or
when a placement names no such row; when a placement is `none` but names a
decision, or names no decision but is not `none`; when a placement that is
a Submilli site (not `pin`, `engine` or `none`) names no decision id
(`O-…`, `D-…`); and when a built
placement (`Done`) of a `layer` names no existing path of the facade, or
of an `intervention` no decision that `docs/interventions.md` lists.

usage: check-hook-table.py [check|selftest]
"""

import contextlib
import io
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIVERGENCES = ROOT / "docs" / "divergences.md"
INTERVENTIONS = ROOT / "docs" / "interventions.md"

PLACED_SECTIONS = {"2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "13"}
PLACED_CLASSES = {"strict", "model", "relax", "unsound", "design", "runtime-gap", "flag", "rule"}
UNPLACED_STATUS = re.compile(r"^(Dropped|Proposed|Rejected)\b")
PLACEMENTS = {
    "layer", "intervention", "gate", "lowering", "scope", "resolver",
    "options", "pin", "engine", "removed", "none",
}
# The placements that are no Submilli site: the pin's own diagnostic, the
# engine's, or none. Every other is a site, which only a decision may give a
# row (an operator review row `O-…`, or a decision `D-…` recording it).
NO_SITE = {"pin", "engine", "none"}
HEADER = ["Row", "Class", "Decision", "Placement", "Site", "Status"]
CELL = re.compile(r"(?<!\\)\|")
PATH = re.compile(r"`(crates/[^`]+)`")
DECISION = re.compile(r"\b([OD]-\d+)\b")
MARKER_ROW = re.compile(r"^\|\s*([A-Z]+-\d+)\s*\|")


def cells(line):
    """The cells of a markdown table line, split at unescaped pipes."""
    return [c.strip() for c in CELL.split(line.strip()[1:-1])]


def tables(text):
    """(section, header, [(line number, cells)]) for each table of `text`;
    a section is the text after `## ` up to its first `.`, or the whole
    heading for a heading without a number."""
    lines = text.splitlines()
    section = ""
    found = []
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("## "):
            section = line[3:].split(".")[0].strip()
        elif line.startswith("|") and i + 1 < len(lines) and lines[i + 1].startswith("|---"):
            header = cells(line)
            body = []
            i += 2
            while i < len(lines) and lines[i].startswith("|"):
                body.append((i + 1, cells(lines[i])))
                i += 1
            found.append((section, header, body))
            continue
        i += 1
    return found


def row_class(section, record):
    """The class a row is placed with: `flag` for a Cargo feature, `rule` for
    section 13, `runtime-gap` for `reject (runtime-gap)`, else the first
    word of its Class or Kind cell."""
    if section == "3":
        return "flag"
    if section == "13":
        return "rule"
    text = record.get("Class", record.get("Kind", ""))
    if text.startswith("reject (runtime-gap)"):
        return "runtime-gap"
    return text.split(" ")[0]


def status_word(status):
    """A row's status as the placement table states it."""
    if status.startswith("Not in this compiler"):
        return "Elsewhere"
    return status.split(" ")[0]


def required_rows(text):
    """{row id: (class, status, line)} of the rows that must be placed, and
    the problems found reading them (a malformed table line)."""
    rows, problems = {}, []
    for section, header, body in tables(text):
        if section not in PLACED_SECTIONS:
            continue
        for number, line in body:
            if len(line) != len(header):
                problems.append(
                    f"docs/divergences.md:{number}: {len(line)} cells where the table has "
                    f"{len(header)} (escape a `|` in a cell as `\\|`)"
                )
                continue
            record = dict(zip(header, line))
            ident = record.get("ID", record.get("Cargo feature", "")).strip("`")
            if section == "3":
                ident = f"feature:{ident}"
            klass = row_class(section, record)
            status = record.get("Status", "")
            wanted = klass in PLACED_CLASSES or ident == "not-lowered"
            if not wanted or UNPLACED_STATUS.match(status):
                continue
            if ident in rows:
                problems.append(f"docs/divergences.md:{number}: row `{ident}` twice")
                continue
            rows[ident] = (klass, status_word(status), number)
    return rows, problems


def placements(text):
    """([(line, record)], problems) of the placement table under `## Hook table`."""
    found = []
    problems = []
    for section, header, body in tables(text):
        if section != "Hook table" or header != HEADER:
            continue
        for number, line in body:
            if len(line) != len(header):
                problems.append(
                    f"docs/divergences.md:{number}: {len(line)} cells where the hook table has "
                    f"{len(header)} (escape a `|` in a cell as `\\|`)"
                )
                continue
            found.append((number, dict(zip(header, line))))
    return found, problems


def listed_decisions(text):
    """The decisions of the markers `docs/interventions.md` lists."""
    return {m.group(1) for line in text.splitlines() if (m := MARKER_ROW.match(line))}


def compare(rows, placed, decisions, exists):
    errors = []
    seen = {}
    for number, record in placed:
        where = f"docs/divergences.md:{number}"
        ident = record["Row"]
        if ident in seen:
            errors.append(f"{where}: `{ident}` placed twice (also line {seen[ident]})")
            continue
        seen[ident] = number
        if ident not in rows:
            errors.append(f"{where}: `{ident}` is no row that is placed")
            continue
        klass, status, _ = rows[ident]
        if record["Class"] != klass:
            errors.append(f"{where}: `{ident}` placed as `{record['Class']}`, its class is `{klass}`")
        if record["Status"] != status:
            errors.append(f"{where}: `{ident}` placed as `{record['Status']}`, its status is `{status}`")
        placement = record["Placement"]
        if placement not in PLACEMENTS:
            errors.append(f"{where}: `{ident}`: no placement `{placement}`")
            continue
        decided = record["Decision"] not in ("", "—")
        if (placement == "none") == decided:
            errors.append(
                f"{where}: `{ident}`: placement `none` is for a row with no decision, and only it"
            )
        if placement not in NO_SITE and not DECISION.search(record["Decision"]):
            errors.append(
                f"{where}: `{ident}`: placement `{placement}` is a Submilli site, which needs a "
                "decision (`O-…` or `D-…`); a row TypeScript decides is placed `pin`"
            )
        if record["Status"] != "Done":
            continue
        if placement == "layer":
            paths = PATH.findall(record["Site"])
            if not paths or not all(exists(path) for path in paths):
                errors.append(f"{where}: `{ident}`: a built layer site names no existing path")
        if placement == "intervention":
            named = set(DECISION.findall(record["Decision"]))
            if not named & decisions:
                errors.append(
                    f"{where}: `{ident}`: a built intervention whose decision no marker of "
                    "docs/interventions.md names"
                )
    for ident in sorted(set(rows) - set(seen)):
        errors.append(f"docs/divergences.md:{rows[ident][2]}: row `{ident}` is not placed in the hook table")
    return errors


def problems_of(divergences, interventions, exists):
    """(problems, rows placed) of the documents' texts; `exists` says
    whether a repository path exists."""
    rows, errors = required_rows(divergences)
    placed, malformed = placements(divergences)
    errors += malformed
    errors += compare(rows, placed, listed_decisions(interventions), exists)
    return errors, len(rows)


def report(errors, placed):
    """Print `errors` and return the exit status: 1 with any, else 0."""
    for error in errors:
        print(error)
    if errors:
        print(f"check-hook-table: {len(errors)} problem(s)")
        return 1
    print(f"check-hook-table: {placed} row(s) placed")
    return 0


def check():
    errors, placed = problems_of(
        DIVERGENCES.read_text(encoding="utf-8"),
        INTERVENTIONS.read_text(encoding="utf-8"),
        lambda path: (ROOT / path).exists(),
    )
    return report(errors, placed)


DOC = """## 2. Rejected constructs

| ID | Construct | Kind | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| var | `var` | design | STC0005 | PRF-001 | Planned |
| hashbang | `#!` | runtime-gap | — | PRF-001 | Dropped (D-174) |
| for-in | `for…in` | keep | — | INT-022 | Done |

## 3. Feature flags

| Cargo feature | Gates | Off diagnostic | Spec status | Owner | Status |
|---|---|---|---|---|---|
| `async` | `async` | STC0015 | Deferred | PRF-001 | Planned |

## 7. Narrowing

| ID | Rule | Class | Diagnostic and repair | Owner | Status |
|---|---|---|---|---|---|
| m | a `x \\| y` | model | — | PRF-005 | Done |
| p | proposed | model | — | PRF-005 | Proposed (rule 4) |
| j | rejected | relax | — | PRF-005 | Rejected (operator) |
| c | a cast | reject (runtime-gap) | — | INT-001 | Planned |
| not-lowered | refused | compiler-gap | — | INT-001 | Planned |
| g | a gap | compiler-gap | — | INT-002 | Planned |
| s | suffixed | strict | — | PRF-005 | Planned (D-1) |

## 13. Submilli rules

| ID | Rule | Severity | Owner | Status |
|---|---|---|---|---|
| e | elsewhere | error | — | Not in this compiler (operator, O-104) |

## Hook table

| Row | Class | Decision | Placement | Site | Status |
|---|---|---|---|---|---|
"""

GOOD = [
    "| var | design | O-76 | gate | the syntax gate | Planned |",
    "| feature:async | flag | D-010 | gate | the syntax gate | Planned |",
    "| m | model | O-1 | intervention | `hook_m` | Done |",
    "| e | rule | O-104 | engine | the engine | Elsewhere |",
    "| c | runtime-gap | O-2 | lowering | the lowering | Planned |",
    "| not-lowered | compiler-gap | D-173 | lowering | the lowering | Planned |",
    "| s | strict | O-1 | pin | the pin's | Planned |",
]


def run(lines, decisions=frozenset({"O-1"}), doc=DOC):
    text = doc + "\n".join(lines) + "\n"
    rows, problems = required_rows(text)
    placed, malformed = placements(text)
    return problems + malformed + compare(rows, placed, set(decisions), lambda path: path == "crates/x.rs")


def selftest():
    failures = []

    def expect(name, errors, needle):
        if needle is None:
            if errors:
                failures.append(f"{name}: unexpected {errors}")
        elif not any(needle in e for e in errors):
            failures.append(f"{name}: expected an error with {needle!r}, got {errors}")

    expect("complete", run(GOOD), None)
    expect("missing row", run(GOOD[1:]), "row `var` is not placed")
    expect("twice", run(GOOD + [GOOD[0]]), "placed twice")
    expect("unknown row", run(GOOD + ["| for-in | keep | O-57 | pin | x | Done |"]), "is no row that is placed")
    expect("proposed is unplaced", run(GOOD + ["| p | model | O-1 | intervention | x | Proposed |"]), "is no row that is placed")
    expect("rejected is unplaced", run(GOOD + ["| j | relax | O-1 | intervention | x | Rejected |"]), "is no row that is placed")
    expect("a compiler-gap is unplaced", run(GOOD + ["| g | compiler-gap | O-1 | lowering | x | Planned |"]), "is no row that is placed")
    expect("not-lowered is placed", run([line for line in GOOD if not line.startswith("| not-lowered")]), "row `not-lowered` is not placed")
    expect("runtime-gap is placed", run([line for line in GOOD if not line.startswith("| c |")]), "row `c` is not placed")
    expect("runtime-gap class", run([line.replace("| c | runtime-gap |", "| c | reject |") for line in GOOD]), "its class is `runtime-gap`")
    expect("class", run([GOOD[0].replace("design", "strict")] + GOOD[1:]), "its class is `design`")
    expect("status", run([GOOD[0].replace("Planned", "Done")] + GOOD[1:]), "its status is `Planned`")
    expect("placement", run([GOOD[0].replace("gate", "hook")] + GOOD[1:]), "no placement `hook`")
    expect("none with decision", run([GOOD[0].replace("gate", "none")] + GOOD[1:]), "placement `none`")
    expect("no decision", run([GOOD[0].replace("O-76", "—")] + GOOD[1:]), "placement `none`")
    expect(
        "site without a decision id",
        run([GOOD[0].replace("O-76", "TypeScript's (the pin reports it)")] + GOOD[1:]),
        "needs a decision",
    )
    expect(
        "pin without a decision id",
        run([GOOD[0].replace("O-76", "TypeScript's (the pin reports it)").replace("| gate |", "| pin |")] + GOOD[1:]),
        None,
    )
    expect("intervention unlisted", run(GOOD, decisions=frozenset()), "no marker")
    built_layer = "| var | design | O-76 | layer | `crates/y.rs` | Planned |"
    expect("planned layer needs no path", run([built_layer] + GOOD[1:]), None)
    doc_done = DOC.replace("| STC0005 | PRF-001 | Planned |", "| STC0005 | PRF-001 | Done |")

    def built(site):
        text = doc_done + "\n".join([f"| var | design | O-76 | layer | {site} | Done |"] + GOOD[1:]) + "\n"
        rows, problems = required_rows(text)
        placed, malformed = placements(text)
        return problems + malformed + compare(rows, placed, {"O-1"}, lambda path: path == "crates/x.rs")

    expect("built layer path", built("`crates/y.rs`"), "names no existing path")
    expect("built layer without a path", built("the layer"), "names no existing path")
    expect("built layer with its path", built("`crates/x.rs`"), None)
    expect("built layer with one path missing", built("`crates/x.rs`, `crates/y.rs`"), "names no existing path")
    expect("hook line short", run(GOOD + ["| m2 | model | O-1 | gate | x |"]), "cells where the hook table has")
    expect("hook line long", run(GOOD + ["| m2 | model | O-1 | gate | x | Done | stray |"]), "cells where the hook table has")
    expect("hook line unescaped pipe", run([GOOD[0].replace("the syntax gate", "a `x | y` gate")] + GOOD[1:]), "cells where the hook table has")
    twice = DOC.replace("| hashbang |", "| var |").replace("Dropped (D-174)", "Planned")
    rows, problems = required_rows(twice + "\n".join(GOOD) + "\n")
    expect("row twice", problems, "row `var` twice")
    malformed = DOC.replace("a `x \\| y`", "a `x | y`")
    rows, problems = required_rows(malformed + "\n".join(GOOD) + "\n")
    expect("malformed line", problems, "cells where the table has")
    expect("a status that only starts like Dropped", run(GOOD, doc=DOC.replace("Dropped (D-174)", "Droppedish")), "row `hashbang` is not placed")
    for name, text in [
        ("no separator", "## 2. X\n| a | b |\n| c | d |\n"),
        ("a pipe line at the end", "## 2. X\ntext\n| a |"),
        ("a separator under prose", "## 2. X\ntext\n|---|\n| c |\n"),
    ]:
        if tables(text) != []:
            failures.append(f"tables, {name}: {tables(text)}")
    other = DOC.replace("## 13. Submilli rules", "## 12. Elsewhere\n\n| Row | Class | Decision | Placement | Site | Status |\n|---|---|---|---|---|---|\n| zz | model | O-1 | gate | x | Planned |\n\n## 13. Submilli rules")
    expect("a placement table of another section", run(GOOD, doc=other), None)
    expect("a status is placed by its first word", run([line.replace("| the pin's | Planned |", "| the pin's | Planned (D-1) |") for line in GOOD]), "its status is `Planned`")
    expect("a table after the placement table is not read", run(GOOD + ["", "### Hooks", "", "| Hook | Row |", "|---|---|", "| x | y |"]), None)
    expect("an empty decision is none", run(["| var | design |  | none | x | Planned |"] + GOOD[1:]), None)
    expect("engine needs no decision id", run([line.replace("| O-104 | engine |", "| upstream's | engine |") for line in GOOD]), None)
    expect("a decision id is a whole word", run([GOOD[0].replace("O-76", "FOO-76")] + GOOD[1:]), "needs a decision")
    expect("a decision id ends at a word", run([GOOD[0].replace("O-76", "O-76x")] + GOOD[1:]), "needs a decision")
    errors, placed = problems_of(DOC + "\n".join(GOOD) + "\n", "| O-1 | `hook_m` |\n", lambda path: False)
    expect("the documents", errors, None)
    errors, _ = problems_of(DOC + "\n".join(GOOD) + "\n", "no marker\n", lambda path: False)
    expect("the documents name no marker", errors, "no marker")
    with contextlib.redirect_stdout(io.StringIO()):
        statuses = (report(["x"], 0), report([], placed), main(["check-hook-table.py", "nonsense"]))
    if statuses != (1, 0, 2):
        failures.append(f"exit statuses (problems, none, unknown mode): {statuses}")
    for failure in failures:
        print(failure)
    if failures:
        return 1
    print("check-hook-table selftest: ok")
    return 0


def main(argv):
    mode = argv[1] if len(argv) > 1 else "check"
    if mode == "selftest":
        return selftest()
    if mode == "check":
        return check()
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
