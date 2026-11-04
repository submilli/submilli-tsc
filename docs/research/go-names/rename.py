#!/usr/bin/env python3
"""ARC-008's rename by token, from the table of docs/work-items/ARC-008-renames.md.

    rename.py forward <dir>...   old names to new (what ARC-008 applied)
    rename.py reverse <dir>...   new names to old (the erase check)

Each `.rs` file under the directories is rewritten in place, every whole-word
match at once, longest name first. The erase check: copy the candidate's
`crates/` and `tools/` with the workspace manifest to a scratch directory, move
`byte_text.rs` back to `gostring.rs` (and its `mod` line), run `reverse` on
`crates`, `cargo fmt --all`, and diff with the base's `crates/` (`git diff
--no-index -w`). What is left is the change that is not a rename; `debug.rs`
shows as a rename of `gostd/debug.rs`.
"""

import pathlib
import re
import sys

TABLE = pathlib.Path(__file__).resolve().parents[3] / "docs/work-items/ARC-008-renames.md"
ROW = re.compile(r"^\| `([A-Za-z_][A-Za-z0-9_]*)`(?: \(([a-z]+)\))? \| `([A-Za-z_][A-Za-z0-9_]*)` \|$")


def table(direction="reverse"):
    """The (old, new) rows. A `(method)` row renames a method whose old name
    the table gives a function as its new name (`text_bytes`), so it was made
    by hand and only `reverse` applies it."""
    pairs = []
    for line in TABLE.read_text().splitlines():
        m = ROW.match(line)
        if m and not (direction == "forward" and m.group(2) == "method"):
            pairs.append((m.group(1), m.group(3)))
    return pairs


def main():
    if len(sys.argv) < 3 or sys.argv[1] not in ("forward", "reverse"):
        sys.exit(__doc__)
    pairs = table(sys.argv[1])
    names = dict(pairs) if sys.argv[1] == "forward" else {new: old for old, new in pairs}
    pattern = re.compile(
        r"\b(" + "|".join(sorted(map(re.escape, names), key=len, reverse=True)) + r")\b"
    )
    files = sites = 0
    for root in sys.argv[2:]:
        for path in pathlib.Path(root).rglob("*.rs"):
            if "target" in path.parts:
                continue
            text = path.read_text()
            count = [0]

            def replace(m):
                count[0] += 1
                return names[m.group(1)]

            new = pattern.sub(replace, text)
            if new != text:
                path.write_text(new)
                files += 1
                sites += count[0]
    print(f"{len(pairs)} names; {files} files, {sites} sites")


if __name__ == "__main__":
    main()
