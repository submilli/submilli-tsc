#!/usr/bin/env python3
"""The `interventions` stage of scripts/check.sh (D-231).

A change to a crate ported from the pin is an intervention: marked at the
site by `SUBMILLI INTERVENTION (<id>)` and listed as one row of the table in
docs/interventions.md (`| <id> | `<file>` | ... |`). This stage fails when,
for any file and id, the number of markers in the file differs from the
number of rows, or when a row names a file that does not exist.

usage: check-interventions.py [check|selftest]
"""

import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TABLE = ROOT / "docs" / "interventions.md"
PORTED = [
    "crates/submilli-tsc-checker",
    "crates/submilli-tsc-binder",
    "crates/submilli-tsc-syntax",
    "crates/submilli-tsc-program",
]
SUFFIXES = {".rs", ".toml"}
MARKER = re.compile(r"SUBMILLI INTERVENTION \(([A-Z]+-\d+)\)")
ROW = re.compile(r"^\|\s*([A-Z]+-\d+)\s*\|\s*`([^`]+)`\s*\|")


def table_rows(text):
    """Counter of (file, id) over the rows of the `## Interventions` table."""
    rows = Counter()
    in_section = False
    for line in text.splitlines():
        if line.startswith("## "):
            in_section = line.strip() == "## Interventions"
            continue
        if in_section:
            m = ROW.match(line)
            if m:
                rows[(m.group(2), m.group(1))] += 1
    return rows


def markers(files):
    """Counter of (file, id) over the markers in `files`: {path: text}."""
    found = Counter()
    for path, text in files.items():
        for m in MARKER.finditer(text):
            found[(path, m.group(1))] += 1
    return found


def compare(rows, found, exists):
    errors = []
    for key in sorted(set(rows) | set(found)):
        path, ident = key
        if key in rows and not exists(path):
            errors.append(f"{path}: listed for {ident} in docs/interventions.md, but no such file")
            continue
        if rows[key] != found[key]:
            errors.append(
                f"{path}: {found[key]} marker(s) SUBMILLI INTERVENTION ({ident}), "
                f"{rows[key]} row(s) in docs/interventions.md"
            )
    return errors


def ported_files():
    files = {}
    for crate in PORTED:
        for p in sorted((ROOT / crate).rglob("*")):
            if p.suffix in SUFFIXES and p.is_file() and "target" not in p.parts:
                files[str(p.relative_to(ROOT))] = p.read_text(encoding="utf-8")
    return files


def check():
    errors = compare(
        table_rows(TABLE.read_text(encoding="utf-8")),
        markers(ported_files()),
        lambda path: (ROOT / path).is_file(),
    )
    for e in errors:
        print(f"interventions: {e}")
    return 1 if errors else 0


def selftest():
    table = (
        "# T\n\n## Interventions\n\n| Marker | File |\n|---|---|\n"
        "| D-1 | `a.rs` | x |\n| D-1 | `a.rs` | y |\n| O-2 | `b.rs` | z |\n\n"
        "## Other\n\n| D-9 | `c.rs` | ignored |\n"
    )
    rows = table_rows(table)
    assert rows == Counter({("a.rs", "D-1"): 2, ("b.rs", "O-2"): 1}), rows
    good = {
        "a.rs": "// SUBMILLI INTERVENTION (D-1): one\n// SUBMILLI INTERVENTION (D-1): two\n",
        "b.rs": "# SUBMILLI INTERVENTION (O-2): three\n",
    }
    yes = lambda path: True
    assert compare(rows, markers(good), yes) == []
    # A marker without a row.
    extra = dict(good, **{"c.rs": "// SUBMILLI INTERVENTION (D-3): new\n"})
    assert len(compare(rows, markers(extra), yes)) == 1
    # A row without its marker.
    missing = dict(good, **{"a.rs": "// SUBMILLI INTERVENTION (D-1): one\n"})
    assert len(compare(rows, markers(missing), yes)) == 1
    # A marker under another id than its row.
    other = dict(good, **{"b.rs": "// SUBMILLI INTERVENTION (O-5): three\n"})
    assert len(compare(rows, markers(other), yes)) == 2
    # A row naming a file that does not exist.
    assert len(compare(rows, markers(good), lambda path: path != "b.rs")) == 1
    print("check-interventions selftest: ok")
    return 0


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    if mode == "selftest":
        sys.exit(selftest())
    if mode == "check":
        sys.exit(check())
    print(__doc__)
    sys.exit(2)
