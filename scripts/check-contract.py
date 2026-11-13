#!/usr/bin/env python3
"""The `contract` stage of scripts/check.sh (INT-001, D-022, D-090).

The contract crate (crates/submilli-tsc-contract) mirrors upstream's contract
files at a pinned commit of submilli-public. This stage fails when:

- a mirrored upstream file's blob at the pin differs from PROVENANCE.tsv, or
  the pin is missing from the upstream checkout;
- the pin in PROVENANCE.tsv differs from the crate's `UPSTREAM_COMMIT`;
- a module of the crate has no provenance row, or a row names no module;
- NOT-MIRRORED.tsv differs from the upstream items that the crate's modules
  do not have (top-level items, and the methods, associated constants and
  types of each `impl` block, of the upstream file at the pin, without the
  items under `#[cfg(test)]`);
- an item the crate mirrors has another visibility than upstream's.

usage: check-contract.py [check|selftest]

Environment: SUBMILLI_PUBLIC_DIR, the submilli-public checkout (default
~/git/submilli-public). It is read with `git rev-parse` and `git show` only.
"""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATE = ROOT / "crates" / "submilli-tsc-contract"


def upstream_dir():
    return Path(os.environ.get("SUBMILLI_PUBLIC_DIR", Path.home() / "git" / "submilli-public"))


def git(upstream, *args):
    result = subprocess.run(
        ["git", "-C", str(upstream), *args], capture_output=True, text=True, check=False
    )
    return result.returncode, result.stdout


# --- Rust items -------------------------------------------------------------

HEAD = re.compile(
    r"^(pub(\([^)]*\))?\s+)?((const|async|unsafe)\s+)*(?P<kind>struct|enum|fn|impl|mod|const|static|type|trait|use|macro_rules!)(?:(?<=!)|\b)\s*(?P<rest>.*)"
)

CHAR_LITERAL = re.compile(r"'(\\u\{[0-9a-fA-F]+\}|\\x[0-9a-fA-F]{2}|\\.|[^'\\\n])'")


def code_of_text(text):
    """`text` with the contents of its comments and of its string, byte
    string, raw string and char literals blanked (newlines kept), so that
    braces and item heads are read from code only, across lines."""
    out = []
    i = 0
    n = len(text)

    def blank(chunk):
        out.append("".join(c if c == "\n" else " " for c in chunk))

    while i < n:
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            blank(text[i:j])
            i = j
            continue
        if text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            blank(text[i:j])
            i = j
            continue
        raw = re.match(r'b?r(#*)"', text[i:])
        if raw and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            close = '"' + raw.group(1)
            j = text.find(close, i + len(raw.group(0)))
            j = n if j < 0 else j + len(close)
            out.append(raw.group(0))
            blank(text[i + len(raw.group(0)) : j])
            i = j
            continue
        if text[i] == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append('"')
            blank(text[i + 1 : j])
            i = j + 1
            continue
        if text[i] == "'":
            m = CHAR_LITERAL.match(text, i)
            if m:
                blank(m.group(0))
                i = m.end()
                continue
        out.append(text[i])
        i += 1
    return "".join(out)


def extent(lines, i):
    """The index after the item that starts at `lines[i]`: its first line
    and, when it opens a brace, every line to the matching close."""
    depth = lines[i].count("{") - lines[i].count("}")
    opened = "{" in lines[i]
    ended = depth == 0 and (lines[i].rstrip().endswith(";") or opened)
    j = i + 1
    while not ended and j < len(lines):
        depth += lines[j].count("{") - lines[j].count("}")
        opened = opened or "{" in lines[j]
        ended = depth == 0 and (opened or lines[j].rstrip().endswith(";"))
        j += 1
    return j


def items(text):
    """The top-level items of Rust source `text` but those under
    `#[cfg(test)]`, as (kind, name, lines of code). An `impl` is named by
    its header. `#[cfg(test)]` removes the next item, whatever it is."""
    lines = code_of_text(text).split("\n")
    result = []
    i = 0
    in_attribute = 0
    test_only = False
    while i < len(lines):
        line = lines[i]
        if line.startswith("#[cfg(test)]"):
            test_only = True
        if in_attribute or line.startswith("#["):
            in_attribute += line.count("[") - line.count("]")
            in_attribute = max(in_attribute, 0)
            i += 1
            continue
        if not line.strip():
            i += 1
            continue
        m = HEAD.match(line)
        if test_only:
            test_only = False
            i = extent(lines, i)
            continue
        if not m:
            i += 1
            continue
        kind, rest = m.group("kind"), m.group("rest")
        name = rest.split("{")[0].strip() if kind == "impl" else re.split(r"[\s<({:;=!]", rest, maxsplit=1)[0]
        j = extent(lines, i)
        result.append((kind, name, lines[i:j]))
        i = j
    return result


MEMBER = re.compile(
    r"\s{4}(?P<vis>pub(\([^)]*\))? )?(((const|async|unsafe) )*fn|const|type) (?P<name>\w+)"
)


def members(body):
    """The functions, constants and types of an `impl` block (its lines of
    code, `items`), by name, with their visibility."""
    found = {}
    depth = 0
    for line in body:
        if depth == 1:
            m = MEMBER.match(line)
            if m:
                found[m.group("name")] = (m.group("vis") or "").strip()
        depth += line.count("{") - line.count("}")
    return found


def methods(body):
    return list(members(body))


def visibility(line):
    m = re.match(r"(pub(\([^)]*\))?)\s", line)
    return m.group(1) if m else ""


def visibility_differences(upstream_text, here_text):
    """The items both files have whose visibilities differ."""
    def table(text):
        found = {}
        for kind, name, body in items(text):
            if kind == "impl":
                for member, vis in members(body).items():
                    found[f"{name}::{member}"] = vis
            elif kind != "use":
                found[f"{kind} {name}"] = visibility(body[0])
        return found

    upstream, here = table(upstream_text), table(here_text)
    return [
        f"{item}: `{upstream[item] or 'private'}` upstream, `{here[item] or 'private'}` here"
        for item in upstream
        if item in here and upstream[item] != here[item]
    ]


def missing_items(upstream_text, here_text):
    """The items of upstream's file that the mirrored file lacks, by name. The
    methods of every `impl` block with the same header count together, on
    both sides (a file may split a type's methods over several blocks)."""
    here_items = set()
    here_methods = {}
    for kind, name, body in items(here_text):
        if kind == "use":
            continue
        here_items.add((kind, name))
        if kind == "impl":
            here_methods.setdefault(name, set()).update(methods(body))
    missing = []
    for kind, name, body in items(upstream_text):
        if kind == "use":
            continue
        if kind == "impl" and methods(body):
            have = here_methods.get(name, set())
            missing += [f"{name}::{m}" for m in methods(body) if m not in have]
        elif (kind, name) not in here_items:
            missing.append(f"{kind} {name}")
    return missing


# --- The check --------------------------------------------------------------


def parse_provenance(text):
    pin = None
    rows = []
    for line in text.splitlines():
        if line.startswith("# pin\t"):
            pin = line.split("\t", 1)[1].strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 3:
            raise ValueError(f"PROVENANCE.tsv: bad row {line!r}")
        rows.append(tuple(fields))
    return pin, rows


def parse_not_mirrored(text):
    rows = set()
    for line in text.splitlines():
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 4 or not fields[2] or not fields[3]:
            raise ValueError(f"NOT-MIRRORED.tsv: bad row {line!r}")
        rows.add((fields[0], fields[1]))
    return rows


def check(crate, upstream):
    """The errors of the contract crate at `crate` against `upstream`."""
    errors = []
    try:
        pin, rows = parse_provenance((crate / "PROVENANCE.tsv").read_text())
        listed = parse_not_mirrored((crate / "NOT-MIRRORED.tsv").read_text())
    except (OSError, ValueError) as error:
        return [str(error)]
    if pin is None:
        return ["PROVENANCE.tsv names no pin"]
    constant = re.search(r'pub const UPSTREAM_COMMIT: &str = "([0-9a-f]+)";', (crate / "src" / "lib.rs").read_text())
    if constant is None or constant.group(1) != pin:
        errors.append(f"UPSTREAM_COMMIT in src/lib.rs is not the pin {pin}")
    code, _ = git(upstream, "cat-file", "-e", f"{pin}^{{commit}}")
    if code != 0:
        return errors + [f"{upstream} has no commit {pin}; run scripts/fetch-references.sh"]
    modules = {
        str(path.relative_to(crate))
        for path in (crate / "src").rglob("*.rs")
        if path.name not in ("lib.rs", "mod.rs")
    }
    named = {row[0] for row in rows}
    errors += [f"{module} has no PROVENANCE.tsv row" for module in sorted(modules - named)]
    errors += [f"PROVENANCE.tsv names {file}, which does not exist" for file in sorted(named - modules)]
    computed = set()
    for file, upstream_path, blob in rows:
        code, out = git(upstream, "rev-parse", f"{pin}:{upstream_path}")
        if code != 0:
            errors.append(f"{upstream_path} does not exist at {pin}")
            continue
        if out.strip() != blob:
            errors.append(f"{upstream_path} at {pin} is blob {out.strip()}, PROVENANCE.tsv says {blob}")
        if file not in modules:
            continue
        _, upstream_text = git(upstream, "show", f"{pin}:{upstream_path}")
        short = upstream_path.removeprefix("crates/interpreter/src/")
        here_text = (crate / file).read_text()
        computed |= {(short, item) for item in missing_items(upstream_text, here_text)}
        errors += [f"{file}: {difference}" for difference in visibility_differences(upstream_text, here_text)]
    errors += [f"NOT-MIRRORED.tsv lacks {f}\t{i}" for f, i in sorted(computed - listed)]
    errors += [f"NOT-MIRRORED.tsv lists {f}\t{i}, which is mirrored or not upstream's" for f, i in sorted(listed - computed)]
    return errors


EXTRACTOR_CASES = {
    "an item after a test module": (
        "pub fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\npub struct After;\n",
        "pub fn a() {}\n",
        ["struct After"],
    ),
    "a test-only item is not upstream's surface": (
        "#[cfg(test)]\n#[derive(Debug)]\npub struct Helper;\npub fn a() {}\n",
        "pub fn a() {}\n",
        [],
    ),
    "const, async and unsafe functions": (
        "pub const fn alpha() {}\npub const fn beta() {}\npub async fn gamma() {}\npub unsafe fn delta() {}\n",
        "pub const fn alpha() {}\n",
        ["fn beta", "fn gamma", "fn delta"],
    ),
    "an attribute item after cfg(test) that is no item head": (
        "#[cfg(test)]\nthread_local! {\n    static X: u8 = 0;\n}\n\npub fn after() {}\n",
        "",
        ["fn after"],
    ),
    "a macro after cfg(test), and one that is upstream's": (
        "#[cfg(test)]\nmacro_rules! m { () => {} }\nmacro_rules! kept {\n    () => {};\n}\npub fn after() {}\n",
        "",
        ["macro_rules! kept", "fn after"],
    ),
    "braces in a multi-line string, a raw string, a char and a comment": (
        'pub fn a() {\n    let s = "{\n";\n    let r = r#"}}"#;\n    let c = \'{\';\n    /* { */\n}\npub fn b() {}\n',
        "",
        ["fn a", "fn b"],
    ),
    "const, async and unsafe methods": (
        "impl A {\n    pub const fn a() {}\n    pub async fn b() {}\n    unsafe fn c() {}\n}\n",
        "impl A {\n    pub const fn a() {}\n}\n",
        ["A::b", "A::c"],
    ),
}


def selftest(upstream):
    """Each kind of defect fails the check; the crate itself passes."""
    failures = []
    for name, (upstream_text, here_text, expected) in EXTRACTOR_CASES.items():
        found = missing_items(upstream_text, here_text)
        if found != expected:
            failures.append(f"{name}: missing {found}, expected {expected}")
    real = check(CRATE, upstream)
    if real:
        failures.append(f"the crate itself fails: {real[:3]}")
    mutations = {
        "a changed blob": lambda d: edit(d / "PROVENANCE.tsv", lambda t: re.sub(r"\t[0-9a-f]{40}\n", "\t" + "0" * 40 + "\n", t, count=1)),
        "a missing row": lambda d: edit(d / "PROVENANCE.tsv", lambda t: "\n".join(l for l in t.split("\n") if not l.startswith("src/span.rs"))),
        "another pin": lambda d: edit(d / "src" / "lib.rs", lambda t: t.replace("b13b1727", "88625380", 1)),
        "a stale not-mirrored row": lambda d: edit(d / "NOT-MIRRORED.tsv", lambda t: t + "span.rs\tfn nothing\t—\tselftest\n"),
        "an unlisted item": lambda d: edit(d / "NOT-MIRRORED.tsv", lambda t: "\n".join(l for l in t.split("\n") if not l.startswith("types.rs\tType::primitive_union_members\t"))),
        "a removed item left unlisted": lambda d: edit(d / "src" / "mangle.rs", lambda t: t.replace("pub fn host(", "pub fn host_gone(", 1)),
        "a removed associated constant left unlisted": lambda d: edit(d / "src" / "span.rs", lambda t: re.sub(r"\n[^\n]*pub const URL: FileId[^\n]*", "\n", t, count=1)),
        "a narrowed visibility": lambda d: edit(d / "src" / "mangle.rs", lambda t: t.replace("pub fn host(", "pub(crate) fn host(", 1)),
        "a mirrored item still listed": lambda d: edit(d / "NOT-MIRRORED.tsv", lambda t: t + "mangle.rs\tfn host\t—\tselftest\n"),
    }
    for name, mutate in mutations.items():
        with tempfile.TemporaryDirectory() as scratch:
            copy = Path(scratch) / "crate"
            subprocess.run(["cp", "-R", str(CRATE), str(copy)], check=True)
            subprocess.run(["rm", "-rf", str(copy / "target")], check=True)
            mutate(copy)
            if not check(copy, upstream):
                failures.append(f"{name} passes")
    return failures


def edit(path, change):
    path.write_text(change(path.read_text()))


def main():
    command = sys.argv[1] if len(sys.argv) > 1 else "check"
    upstream = upstream_dir()
    if command == "check":
        errors = check(CRATE, upstream)
    elif command == "selftest":
        errors = selftest(upstream)
    else:
        print(__doc__, file=sys.stderr)
        return 2
    for error in errors:
        print(f"contract: {error}")
    if errors:
        return 1
    print(f"contract: {command} passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
