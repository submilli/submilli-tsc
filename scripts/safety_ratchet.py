#!/usr/bin/env python3
"""The panic ratchet (D-016, SAF-001; lints/README.md "Ratchet").

Counts the production panic surface per file and lint with Clippy, and keeps
the counts in lints/ratchet.tsv. No count may rise, a new file starts at
zero, and the file must match the code exactly. A module whose whole subtree
is at zero carries the graduation `#![deny(...)]`, which is never removed.

    scripts/safety-ratchet.sh check      # measure and compare (the gate)
    scripts/safety-ratchet.sh update     # measure and write lints/ratchet.tsv
                                         # (fails, writing nothing, on a rise)
    scripts/safety-ratchet.sh selftest   # the ratchet's own tests
    scripts/safety-ratchet.sh report     # totals per lint family

The counting pass runs `cargo clippy --lib --bins` on the production crates
with lints/production/clippy.toml and every counted lint at --force-warn,
which no `allow` in the source can lower. It runs once per configuration of
CONFIGURATIONS (fixed target triples, so every host counts the same code,
platform branches included) and counts each site once: a site is the lint,
its item and the chain of spans from the lint to the outermost macro call.
The file of a site is that outermost call site: the line someone wrote.
"""

import argparse
import collections
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RATCHET = "lints/ratchet.tsv"
MACROS = "lints/exported-macros.tsv"
EXEMPTIONS = "lints/exemptions.tsv"
CONFIG_DIR = "lints/production"
FIXTURE = "lints/ratchet-fixture"
VIOLATIONS = "lints/production/fixtures/violations"
ACCEPTED = "lints/production/fixtures/accepted"

# The workspace members that are not production code: the dev harness and
# the code generators are test infrastructure (D-066). Every other member is
# counted, so a new crate starts at zero.
NOT_PRODUCTION = {"submilli-tsc-conformance", "ts_ast_codegen", "ts_diagnostics_codegen"}

# The restriction set of submilli-tsc2's production gate (its workspace deny
# table). HRD-003 moves it to Cargo.toml.
RESTRICTION = [
    "unwrap_used",
    "expect_used",
    "panic",
    "unreachable",
    "todo",
    "unimplemented",
    "indexing_slicing",
    "arithmetic_side_effects",
    "dbg_macro",
    "exit",
    "string_slice",
    "cast_possible_truncation",
    "cast_possible_wrap",
    "cast_sign_loss",
    "cast_precision_loss",
]
DISALLOWED = ["disallowed_macros", "disallowed_methods", "disallowed_types"]
COUNTED = RESTRICTION + DISALLOWED

# Target triples, each with extra cargo arguments. Together they compile every
# platform and feature branch of the production crates: macOS (unix, not
# Linux, aarch64), Linux with every feature (the `test-support` code), Windows on
# x86_64. rust-toolchain.toml installs the three targets.
CONFIGURATIONS = [
    ("aarch64-apple-darwin", []),
    ("aarch64-unknown-linux-musl", ["--all-features"]),
    ("x86_64-pc-windows-msvc", []),
]

# The one permitted suppression of the production gate (lints/README.md). The
# counting pass forces every lint on, so it skips this form by its text.
EXEMPTION = '#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]'

DISALLOWED_ITEM = re.compile(r"^use of a disallowed (?:macro|method|type) `([^`]+)`")
GO_ENTRY = re.compile(r'\{ path = "([a-z_]+(?:::[A-Za-z_][A-Za-z0-9_]*)+)",[^}]*allow-invalid = true')


class Measurement:
    """Sites per (file, lint, item), the production files and the roots."""

    def __init__(self):
        self.sites = collections.defaultdict(set)
        self.files = set()
        self.roots = set()
        self.messages = set()
        self.problems = []

    def counts(self):
        return {key: len(sites) for key, sites in self.sites.items()}


def clippy_command(manifest_args, packages, target, extra, target_dir):
    command = ["cargo", "clippy", "--locked", "--color", "never", "--target", target]
    command += ["--target-dir", str(target_dir), *manifest_args]
    for package in packages:
        command += ["-p", package]
    # The ordinary groups are off (the crate roots allow them too); a
    # configuration problem has no lint code and still fails the pass.
    command += ["--lib", "--bins", *extra, "--message-format=json", "--", "-A", "clippy::all", "-A", "clippy::pedantic"]
    for lint in COUNTED:
        command += ["--force-warn", f"clippy::{lint}"]
    return command


def span_id(span):
    return (span["file_name"], span["byte_start"], span["byte_end"])


def outermost(span):
    chain = [span_id(span)]
    while span.get("expansion"):
        span = span["expansion"]["span"]
        chain.append(span_id(span))
    return span, tuple(chain)


def exempted(workspace, span):
    """A `std::assert` hit inside the exempt compile-time assertion form."""
    path = workspace / span["file_name"]
    try:
        lines = path.read_text().splitlines()
    except OSError:
        return False
    line = span["line_start"] - 1
    if not 0 < line < len(lines):
        return False
    text = lines[line]
    stripped = text.lstrip()
    head = len(text) - len(stripped) + len("const _: () = ")
    # Only the `assert!` that opens the item, and only on a line that is the
    # whole item: no other code may share the exempt line.
    return (
        lines[line - 1].strip() == EXEMPTION
        and stripped.startswith("const _: () = assert!(")
        and span["column_start"] - 1 == head
        and stripped.rstrip().endswith(");")
        and stripped.count(";") == 1
    )


def dep_info_files(rmeta):
    """The source files of a compilation, from its cargo dep-info file."""
    name = os.path.basename(rmeta)
    if not (name.startswith("lib") and name.endswith(".rmeta")):
        return []
    dep_info = os.path.join(os.path.dirname(rmeta), name[3:-6] + ".d")
    files = []
    with open(dep_info) as handle:
        for line in handle:
            head, sep, deps = line.partition(": ")
            if sep and head == rmeta:
                files += re.split(r"(?<!\\) ", deps.strip())
    return [f.replace("\\ ", " ") for f in files]


def measure(workspace, packages, configurations, target_dir, manifest_args=(), config_dir=None):
    """Runs the counting pass once per configuration and merges the sites."""
    workspace = Path(workspace).resolve()
    result = Measurement()
    env = dict(os.environ)
    env["CLIPPY_CONF_DIR"] = str(config_dir or (ROOT / CONFIG_DIR))
    for target, extra in configurations:
        command = clippy_command(list(manifest_args), packages, target, extra, target_dir)
        # From the repository root, so rustup takes rust-toolchain.toml's
        # toolchain also for a fixture copied outside the repository.
        process = subprocess.run(command, cwd=ROOT, env=env, capture_output=True, text=True)
        artifacts = 0
        for line in process.stdout.splitlines():
            if not line.startswith("{"):
                continue
            record = json.loads(line)
            reason = record.get("reason")
            if reason == "compiler-artifact" and record["package_id"].startswith("path+"):
                artifacts += 1
                if set(record["target"]["kind"]) & {"lib", "bin", "rlib", "proc-macro"}:
                    result.roots.add(os.path.relpath(os.path.realpath(record["target"]["src_path"]), workspace))
                    for rmeta in record["filenames"]:
                        for source in dep_info_files(rmeta):
                            # cargo writes workspace files relative to the workspace root.
                            absolute = os.path.realpath(os.path.join(workspace, source))
                            relative = os.path.relpath(absolute, workspace)
                            if relative.endswith(".rs") and not relative.startswith(".."):
                                result.files.add(relative)
            elif reason == "compiler-message":
                read_message(workspace, target, record["message"], result)
        if process.returncode != 0 or artifacts == 0:
            tail = "\n".join(process.stderr.splitlines()[-20:])
            result.problems.append(f"the counting pass failed for {target} (exit {process.returncode}):\n{tail}")
    return result


def read_message(workspace, target, message, result):
    level = message["level"]
    if level in ("failure-note", "note", "help"):
        return
    code = (message.get("code") or {}).get("code") or ""
    lint = code.removeprefix("clippy::")
    if level != "warning" or not code.startswith("clippy::") or lint not in COUNTED:
        # An unknown lint, an unresolvable configuration path or a rustc
        # warning would make a count silently wrong: fail on any of them.
        first = message.get("rendered") or message["message"]
        result.problems.append(f"{target}: unexpected {level} {code or '(no code)'}: {first.strip()[:400]}")
        return
    primary = next((s for s in message["spans"] if s["is_primary"]), None)
    if primary is None:
        result.problems.append(f"{target}: {code} without a primary span: {message['message']}")
        return
    item = "-"
    if lint in DISALLOWED:
        found = DISALLOWED_ITEM.match(message["message"])
        if not found:
            result.problems.append(f"{target}: cannot read the item of: {message['message']}")
            return
        item = found.group(1)
    call, chain = outermost(primary)
    if lint == "disallowed_macros" and item == "std::assert" and exempted(workspace, call):
        return
    file = call["file_name"]
    if os.path.isabs(file) or file.startswith(".."):
        result.problems.append(f"{target}: {code} outside the workspace: {file}")
        return
    result.sites[(file, lint, item)].add(chain)
    result.messages.add(message["message"])


def read_tsv(text):
    counts = {}
    for number, line in enumerate(text.splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        cells = line.split("\t")
        if len(cells) != 4 or not cells[3].isdigit():
            raise ValueError(f"line {number}: expected file, lint, item, count: {line!r}")
        counts[(cells[0], cells[1], cells[2])] = int(cells[3])
    return counts


def read_exemptions(text):
    """The audited exemptions (lints/README.md "Exemptions"): exact counts of
    one disallowed item in one file, each with its decision."""
    exemptions = {}
    for number, line in enumerate(text.splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        cells = line.split("\t")
        if len(cells) != 5 or not cells[3].isdigit() or not re.fullmatch(r"D-\d{3}", cells[4]):
            raise ValueError(f"line {number}: expected file, lint, item, count, decision: {line!r}")
        if cells[1] != "disallowed_methods":
            raise ValueError(f"line {number}: only a disallowed method can be exempt: {line!r}")
        key = (cells[0], cells[1], cells[2])
        if key in exemptions:
            raise ValueError(f"line {number}: a second row for {cells[0]} {cells[2]}: {line!r}")
        exemptions[key] = int(cells[3])
    return exemptions


def apply_exemptions(counts, exemptions, path=EXEMPTIONS):
    """`counts` without the exempt sites, and a problem for each exemption
    (of the file `path`) whose measured count is not its exact count."""
    problems = []
    kept = dict(counts)
    for key, count in sorted(exemptions.items()):
        file, lint, item = key
        measured = kept.pop(key, 0)
        if measured != count:
            problems.append(f"{file}: {lint} {item}: measured {measured}, {path} exempts exactly {count}")
    return kept, problems


def write_tsv(counts):
    lines = [
        "# The panic ratchet (scripts/safety-ratchet.sh, lints/README.md): production",
        "# hits per file, lint and item. No count may rise; a file missing here is at",
        "# zero. Written by `scripts/safety-ratchet.sh update`; do not edit by hand.",
        "# file\tlint\titem\tcount",
    ]
    for (file, lint, item), count in sorted(counts.items()):
        if count:
            lines.append(f"{file}\t{lint}\t{item}\t{count}")
    return "\n".join(lines) + "\n"


class GitError(Exception):
    """A git command failed for another reason than a path HEAD lacks."""


def git(workspace, *args):
    process = subprocess.run(["git", *args], cwd=workspace, capture_output=True, text=True)
    if process.returncode != 0:
        raise GitError(f"git {' '.join(args)} failed in {workspace}: {process.stderr.strip()[:300]}")
    return process.stdout


class Head:
    """What HEAD holds: its files, their texts, and the renames since HEAD
    (staged ones, `git mv`), so a renamed file keeps its counts and its deny."""

    def __init__(self, workspace):
        self.workspace = workspace
        self.files = set(git(workspace, "ls-tree", "-r", "-z", "--name-only", "HEAD").split("\0")) - {""}
        self.renames = {}  # path now -> path at HEAD
        fields = git(workspace, "diff", "-M", "--name-status", "-z", "HEAD").split("\0")
        index = 0
        while index < len(fields) and fields[index]:
            status = fields[index]
            if status[0] in "RC":
                if status[0] == "R":
                    self.renames[fields[index + 2]] = fields[index + 1]
                index += 3
            else:
                index += 2

    def origin(self, path):
        return self.renames.get(path, path)

    def text(self, path):
        """The text of `path` (through a rename) at HEAD, or None when HEAD
        lacks it. Any other git failure raises."""
        origin = self.origin(path)
        if origin not in self.files:
            return None
        return git(self.workspace, "show", f"HEAD:{origin}")

    def renamed(self, counts):
        """Counts keyed by HEAD paths, keyed by the paths of now."""
        now = {old: new for new, old in self.renames.items()}
        return {(now.get(file, file), lint, item): count for (file, lint, item), count in counts.items()}


# Graduation: the module tree of the production files.


def module_tree(files, roots, workspace):
    """Parent file of each production file (None for a crate root)."""
    owner = {}
    for file in files:
        base = os.path.basename(file)
        directory = os.path.dirname(file) if base in ("lib.rs", "main.rs", "mod.rs") else file[:-3]
        owner.setdefault(directory, file)
    parents = {}
    for file in files:
        if file in roots:
            parents[file] = None
            continue
        base = os.path.basename(file)
        directory = os.path.dirname(file)
        parent_dir = os.path.dirname(directory) if base == "mod.rs" else directory
        parents[file] = owner.get(parent_dir)
    # `#[path = "..."] mod name;` puts a file under the declaring module.
    declaration = re.compile(r'#\[path = "([^"]+)"\]\s*(?:pub(?:\([a-z]+\))? )?mod [a-z_0-9]+;')
    for file in files:
        text = (workspace / file).read_text()
        for found in declaration.finditer(text):
            child = os.path.normpath(os.path.join(os.path.dirname(file), found.group(1)))
            if child in parents:
                parents[child] = file
    return parents


def leading_inner_attributes(text):
    """The contents of the inner attributes at the head of a file, before
    its first item; only white space and comments may stand between them."""
    attributes = []
    index, size = 0, len(text)
    while True:
        while index < size:
            if text[index].isspace():
                index += 1
            elif text.startswith("//", index):
                newline = text.find("\n", index)
                index = size if newline < 0 else newline + 1
            elif text.startswith("/*", index):
                close = text.find("*/", index + 2)
                if close < 0:
                    return attributes
                index = close + 2
            else:
                break
        if not text.startswith("#![", index):
            return attributes
        depth = 0
        for position in range(index + 2, size):
            if text[position] == "[":
                depth += 1
            elif text[position] == "]":
                depth -= 1
                if depth == 0:
                    attributes.append(text[index + 3 : position])
                    index = position + 1
                    break
        else:
            return attributes


def graduated(text):
    """The file opens with a `#![deny(...)]` that lists the restriction set."""
    lints = set()
    for attribute in leading_inner_attributes(text):
        found = re.fullmatch(r"\s*deny\s*\((.*)\)\s*", attribute, re.S)
        if found:
            body = re.sub(r"//[^\n]*|/\*.*?\*/", "", found.group(1), flags=re.S)
            lints |= {name.strip().removeprefix("clippy::") for name in body.split(",")}
    return set(RESTRICTION) <= lints


def graduation_problems(workspace, measurement, counts, head_texts):
    problems = []
    files = sorted(measurement.files)
    parents = module_tree(files, measurement.roots, workspace)
    totals = collections.Counter()
    for (file, _lint, _item), count in counts.items():
        totals[file] += count
    subtree = collections.Counter()
    for file in files:
        node, seen = file, set()
        while node is not None:
            if node in seen:
                # A wrong tree must fail the check, not hang it.
                return problems + [f"{file}: the module tree has a cycle at {node} (scripts/safety_ratchet.py module_tree)"]
            seen.add(node)
            subtree[node] += totals[file]
            node = parents.get(node)
    for file in files:
        if parents.get(file) is None and file not in measurement.roots:
            problems.append(f"{file}: no parent module found (scripts/safety_ratchet.py module_tree)")
            continue
        parent = parents.get(file)
        maximal = subtree[file] == 0 and (parent is None or subtree[parent] > 0)
        text = (workspace / file).read_text()
        if maximal and not graduated(text):
            problems.append(
                f"{file}: its module is at zero and lacks the graduation #![deny(...)] (lints/README.md)"
            )
    for file, text in head_texts.items():
        if graduated(text) and (workspace / file).exists() and not graduated((workspace / file).read_text()):
            problems.append(f"{file}: the graduation #![deny(...)] was removed; it is never removed")
    return problems


def head_graduated_texts(head, files):
    """HEAD's text of each production file that HEAD had graduated."""
    texts = {}
    for file in files:
        text = head.text(file)
        if text is not None and graduated(text):
            texts[file] = text
    return texts


def listed_entries(config_dir):
    """The allow-invalid paths of the configuration: this port's own items."""
    return GO_ENTRY.findall((Path(config_dir) / "clippy.toml").read_text())


# A small scanner of Rust source: enough to find items, not a parser.


def code_only(text):
    """`text` with comments and string and char literals blanked out (the
    same length and lines), so braces and `fn` in them do not count."""
    out = list(text)
    size, index = len(text), 0

    def blank(start, stop):
        for position in range(start, min(stop, size)):
            if out[position] != "\n":
                out[position] = " "

    while index < size:
        if text.startswith("//", index):
            stop = text.find("\n", index)
            stop = size if stop < 0 else stop
        elif text.startswith("/*", index):
            depth, stop = 1, index + 2
            while stop < size and depth:
                if text.startswith("/*", stop):
                    depth, stop = depth + 1, stop + 2
                elif text.startswith("*/", stop):
                    depth, stop = depth - 1, stop + 2
                else:
                    stop += 1
        elif (raw := re.match(r'b?r(#*)"', text[index : index + 260])) and (
            index == 0 or not (text[index - 1].isalnum() or text[index - 1] == "_")
        ):
            close = '"' + raw.group(1)
            found = text.find(close, index + raw.end())
            stop = size if found < 0 else found + len(close)
        elif text[index] == '"':
            stop = index + 1
            while stop < size and text[stop] != '"':
                stop += 2 if text[stop] == "\\" else 1
            stop += 1
        elif text[index] == "'" and (char := re.match(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'", text[index : index + 12])):
            stop = index + char.end()
        else:
            index += 1
            continue
        blank(index, stop)
        index = stop
    return "".join(out)


FN_ITEM = re.compile(r"\bfn\s+(?:r#)?([A-Za-z_][A-Za-z0-9_]*)")
IMPL_HEADER = re.compile(r"\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(?:impl|trait)\b")


MOD_HEADER = re.compile(r"\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*$")
FN_HEADER = re.compile(r"\bfn\s+(?:r#)?[A-Za-z_]")


def skip_generics(code, index):
    """The index after a generic parameter list starting at `index` (or
    `index` when none does); `->` inside it is no closing bracket."""
    while index < len(code) and code[index].isspace():
        index += 1
    if index >= len(code) or code[index] != "<":
        return index
    depth = 0
    while index < len(code):
        if code.startswith("->", index):
            index += 2
            continue
        depth += {"<": 1, ">": -1}.get(code[index], 0)
        index += 1
        if depth == 0:
            break
    return index


def functions(text):
    """(name, place, diverging) of each `fn` item. `place` is "file" for a
    fn at the file's top level, "impl" directly in an `impl` or `trait`
    block, "nested" inside an inline `mod`, a fn body or another block;
    diverging when it returns `!`."""
    code = code_only(text)
    found = []
    stack, boundary, nesting = [], 0, 0
    events = sorted(
        [(m.start(), "fn", m) for m in FN_ITEM.finditer(code)]
        + [(i, c, None) for i, c in enumerate(code) if c in "{};()[]"]
    )
    for position, kind, match in events:
        if kind in "([":
            nesting += 1
        elif kind in ")]":
            nesting = max(0, nesting - 1)
        elif kind == "{":
            header = code[boundary:position]
            if IMPL_HEADER.match(header):
                stack.append("impl")
            elif MOD_HEADER.match(header):
                stack.append("mod")
            elif FN_HEADER.search(header):
                stack.append("fn")
            else:
                stack.append("block")
            boundary, nesting = position + 1, 0
        elif kind == "}":
            if stack:
                stack.pop()
            boundary, nesting = position + 1, 0
        elif kind == ";":
            # A `;` inside brackets (`[u8; 2]`) does not end a header.
            if nesting == 0:
                boundary = position + 1
        else:
            open_paren = code.find("(", skip_generics(code, match.end()))
            if open_paren < 0:
                continue
            depth = 0
            for close in range(open_paren, len(code)):
                depth += {"(": 1, ")": -1}.get(code[close], 0)
                if depth == 0:
                    break
            diverging = re.match(r"\s*->\s*!", code[close + 1 :]) is not None
            place = "file" if not stack else "impl" if stack[-1] == "impl" else "nested"
            found.append((match.group(1), place, diverging))
    return found


def macro_body(text, name):
    """The body of the exported `macro_rules! name`, comments blanked."""
    code = code_only(text)
    found = re.search(r"#\[macro_export\]\s*macro_rules!\s*" + re.escape(name) + r"\s*\{", code)
    if not found:
        return None
    depth, start = 0, found.end() - 1
    for position in range(start, len(code)):
        if code[position] == "{":
            depth += 1
        elif code[position] == "}":
            depth -= 1
            if depth == 0:
                return code[start : position + 1]
    return None


def module_files(crate, parts):
    module = crate.joinpath(*parts)
    return [module.with_suffix(".rs"), module / "mod.rs"] + ([crate / "lib.rs"] if not parts else [])


def go_entry_problems(config_dir):
    """Each allow-invalid path names a definition (an exported macro, or a
    free `fn` in the module's file), and each listed macro's body calls a
    listed function or `panic!`: a macro entry matches nothing in the
    macro's own crate, so the call in its body counts there."""
    problems = []
    entries = listed_entries(config_dir)
    if not entries:
        problems.append("lints/production/clippy.toml: no Go emulation entries found")
    functions_listed = {path.split("::")[-1] for path in entries if len(path.split("::")) > 2}
    for path in entries:
        parts = path.split("::")
        crate = ROOT / "crates" / parts[0].replace("_", "-") / "src"
        name = parts[-1]
        if len(parts) == 2:
            bodies = [b for b in (macro_body(f.read_text(), name) for f in crate.rglob("*.rs")) if b]
            if not bodies:
                problems.append(f"lints/production/clippy.toml: {path} names no definition")
            elif not any(
                "panic!" in b or any(re.search(r"\b" + f + r"\s*\(", b) for f in functions_listed) for b in bodies
            ):
                problems.append(f"lints/production/clippy.toml: the body of {path} calls no listed function")
            continue
        free = [
            n
            for c in module_files(crate, parts[1:-1])
            if c.exists()
            for (n, place, _d) in functions(c.read_text())
            if place == "file"
        ]
        if name not in free:
            problems.append(f"lints/production/clippy.toml: {path} names no free fn in its module file")
    return problems


def entry_path(workspace, file, name):
    """The configuration path of the free `fn name` in production `file`."""
    parts = Path(file).parts
    if len(parts) < 3 or parts[0] != "crates" or parts[2] != "src":
        return None
    module = list(parts[3:])
    module[-1] = module[-1][:-3]
    if module[-1] in ("mod", "lib"):
        module.pop()
    return "::".join([parts[1].replace("-", "_"), *module, name])


def diverging_problems(workspace, measurement, config_dir):
    """Every production free function that returns `!` has an entry under
    its own path (each call of it is a panic path no lint counts), and no
    method returns `!`, since a method's entry could not be checked here."""
    listed = set(listed_entries(config_dir))
    problems = []
    for file in sorted(measurement.files):
        for name, place, diverging in functions((Path(workspace) / file).read_text()):
            if not diverging:
                continue
            if place == "impl":
                problems.append(f"{file}: method {name} returns !: make it a free function with an entry")
            elif place == "nested":
                problems.append(f"{file}: fn {name} returns ! inside a block or inline module: move it to the file's top level with an entry")
            elif entry_path(workspace, file, name) not in listed:
                problems.append(
                    f"{file}: fn {name} returns ! and has no entry {entry_path(workspace, file, name)} "
                    "in lints/production/clippy.toml"
                )
    return problems


# Exported macros: Clippy skips the expansion of another crate's macro, so
# their bodies are counted from the source (lints/README.md).

MACRO_SITES = re.compile(
    r"\bas\s+[A-Za-z_(\[$]"  # a cast
    r"|[A-Za-z0-9_)\]]\s*\["  # indexing or slicing
    r"|[+\-*/%]"  # arithmetic, compound assignment, unary minus (a deref counts too)
    r"|\.(?:unwrap|expect|unwrap_err|expect_err)\s*\("
    r"|\b(?:panic|unreachable|todo|unimplemented|assert|assert_eq|assert_ne|debug_assert|debug_assert_eq|debug_assert_ne)!"
)


def without_macro_syntax(body):
    """A macro body without what only looks like arithmetic: `->` and `=>`,
    and the `*`, `+` or `?` that close a `$( ... )` repetition (with its
    optional separator)."""
    body = body.replace("->", "  ").replace("=>", "  ")
    out = list(body)
    for start in [m.start() for m in re.finditer(r"\$\(", body)]:
        depth = 0
        for close in range(start + 1, len(body)):
            depth += {"(": 1, ")": -1}.get(body[close], 0)
            if depth == 0:
                marker = re.match(r"\s*[^\s*+?$()\[\]{}A-Za-z0-9_]?\s*([*+?])", body[close + 1 :])
                if marker:
                    out[close + 1 + marker.start(1)] = " "
                break
    return "".join(out)


def exported_macros(workspace, files):
    """{crate::name: (file, sites, digest)} of the exported macros."""
    found = {}
    for file in sorted(files):
        text = (Path(workspace) / file).read_text()
        for match in re.finditer(r"#\[macro_export\]\s*macro_rules!\s*([A-Za-z_][A-Za-z0-9_]*)", code_only(text)):
            body = macro_body(text, match.group(1)) or ""
            crate = Path(file).parts[1] if Path(file).parts[0] == "crates" else "."
            digest = hashlib.sha256(" ".join(body.split()).encode()).hexdigest()[:16]
            found[f"{crate}::{match.group(1)}"] = (file, len(MACRO_SITES.findall(without_macro_syntax(body))), digest)
    return found


def read_macros(text):
    rows = {}
    for number, line in enumerate(text.splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        cells = line.split("\t")
        if len(cells) != 4 or not cells[2].isdigit():
            raise ValueError(f"line {number}: expected macro, file, sites, digest: {line!r}")
        rows[cells[0]] = (cells[1], int(cells[2]), cells[3])
    return rows


def write_macros(macros):
    lines = [
        "# The exported macros of the production crates (scripts/safety-ratchet.sh,",
        "# lints/README.md): Clippy does not lint another crate's macro expansion,",
        "# so each body's panic-capable operations are counted from the source.",
        "# The count may not rise; a changed digest is a body to review. Written by",
        "# `scripts/safety-ratchet.sh update`.",
        "# macro\tfile\tsites\tdigest",
    ]
    lines += [f"{name}\t{file}\t{sites}\t{digest}" for name, (file, sites, digest) in sorted(macros.items())]
    return "\n".join(lines) + "\n"


def macro_problems(now, recorded, base):
    problems = []
    for name in sorted(set(now) | set(recorded)):
        current = now.get(name)
        if current is not None:
            before = base.get(name)
            if before is None and current[1] > 0:
                problems.append(f"{name}: {current[1]} sites, a new exported macro starts at zero")
            elif before is not None and current[1] > before[1]:
                problems.append(f"{name}: {current[1]} sites, above {before[1]} at HEAD (no count may rise)")
        if current != recorded.get(name):
            problems.append(f"{name}: {MACROS} says {recorded.get(name)}, measured {current} (stale: run update)")
    return problems


def compare(counts, recorded, base, head):
    """Rises against HEAD's counts (`base`, keyed by today's paths), and drift
    from the recorded file."""
    problems = []
    for key in sorted(set(counts) | set(recorded) | set(base)):
        file, lint, item = key
        label = f"{file}: {lint}" + ("" if item == "-" else f" {item}")
        now, written, before = counts.get(key, 0), recorded.get(key, 0), base.get(key, 0)
        if now > before:
            origin = "no count may rise" if head.origin(file) in head.files else "a new file starts at zero"
            problems.append(f"{label}: {now}, above {before} at HEAD ({origin})")
        elif written > before:
            problems.append(f"{label}: {RATCHET} raises {before} at HEAD to {written}")
        elif now != written:
            problems.append(f"{label}: measured {now}, {RATCHET} says {written} (stale: run update)")
    return problems


def run_check(workspace, measurement, ratchet, macros, head, config_dir, update=False, exemptions=EXEMPTIONS):
    """All problems of a measurement against the ratchet file `ratchet`, the
    macro inventory `macros` and the exemptions `exemptions` (all relative to
    `workspace`) and HEAD. `update` writes the first two first unless the
    measurement failed or a count rose."""
    workspace = Path(workspace)
    problems = list(measurement.problems)
    exemptions_path = workspace / exemptions
    try:
        exempt = read_exemptions(exemptions_path.read_text()) if exemptions_path.exists() else {}
    except ValueError as error:
        return problems + [f"{exemptions}: {error}"]
    counts, exemption_problems = apply_exemptions(measurement.counts(), exempt, exemptions)
    problems += exemption_problems
    now_macros = exported_macros(workspace, measurement.files)
    path, macros_path = workspace / ratchet, workspace / macros
    try:
        recorded = read_tsv(path.read_text()) if path.exists() else {}
        committed_text = head.text(ratchet)
        base = head.renamed(read_tsv(committed_text)) if committed_text is not None else None
        recorded_macros = read_macros(macros_path.read_text()) if macros_path.exists() else {}
        committed_macros = head.text(macros)
        base_macros = read_macros(committed_macros) if committed_macros is not None else None
    except ValueError as error:
        return problems + [f"{RATCHET} or {MACROS}: {error}"]
    if base is None:
        base = dict(counts)  # HEAD has no ratchet yet: this change starts it
    if base_macros is None:
        base_macros = dict(now_macros)
    if update:
        rises = [p for p in compare(counts, base, base, head) if "above" in p]
        rises += [p for p in macro_problems(now_macros, now_macros, base_macros) if "stale" not in p]
        if not problems and not rises:
            path.write_text(write_tsv(counts))
            macros_path.write_text(write_macros(now_macros))
            recorded = {k: v for k, v in counts.items() if v}
            recorded_macros = dict(now_macros)
    problems += compare(counts, recorded, base, head)
    problems += macro_problems(now_macros, recorded_macros, base_macros)
    problems += graduation_problems(workspace, measurement, counts, head_graduated_texts(head, measurement.files))
    problems += go_entry_problems(config_dir)
    problems += diverging_problems(workspace, measurement, config_dir)
    return problems


def production_packages():
    """The workspace members minus NOT_PRODUCTION, from cargo metadata."""
    process = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    names, problems = production_of(json.loads(process.stdout)["packages"])
    if problems:
        raise SystemExit("\n".join(problems))
    return names


def production_of(packages):
    """The production members of cargo metadata's `packages`, and a problem
    for each normal dependency of one on an uncounted crate: its code would
    run in production without being counted."""
    production = [p for p in packages if p["name"] not in NOT_PRODUCTION]
    problems = [
        f"{package['name']} depends on {dependency['name']}, which the ratchet does not count"
        for package in production
        for dependency in package["dependencies"]
        if dependency["name"] in NOT_PRODUCTION and dependency.get("kind") is None
    ]
    return [p["name"] for p in production], problems


def workspace_measurement(target_dir):
    return measure(ROOT, production_packages(), CONFIGURATIONS, target_dir)


def command_check(args, update=False):
    measurement = workspace_measurement(args.target_dir)
    try:
        problems = run_check(ROOT, measurement, RATCHET, MACROS, Head(ROOT), ROOT / CONFIG_DIR, update=update)
    except GitError as error:
        problems = [f"cannot read HEAD: {error}"]
    report(measurement)
    if problems:
        for problem in problems:
            print(problem)
        print(f"safety-ratchet: {len(problems)} problem(s)")
        return 1
    print("safety-ratchet: " + ("lints/ratchet.tsv written" if update else "counts match lints/ratchet.tsv"))
    return 0


def report(measurement):
    totals = collections.Counter()
    for (_file, lint, _item), count in measurement.counts().items():
        totals[lint] += count
    files = {file for (file, _l, _i) in measurement.counts()}
    print(f"production files: {len(measurement.files)}, with hits: {len(files)}, sites: {sum(totals.values())}")
    for lint in COUNTED:
        print(f"  {lint}: {totals[lint]}")


def command_report(args):
    measurement = workspace_measurement(args.target_dir)
    report(measurement)
    for problem in measurement.problems:
        print(problem)
    return 1 if measurement.problems else 0


# Self-tests.


class SelfTest:
    def __init__(self, target_dir):
        self.target_dir = Path(target_dir)
        self.failures = []

    def expect(self, name, problems, needle):
        hit = [p for p in problems if needle in p]
        if needle == "" and not problems or needle and hit:
            print(f"selftest: {name}: ok")
        else:
            self.failures.append(name)
            print(f"selftest: {name}: FAILED (expected {needle or 'no problem'!r})")
            for problem in problems:
                print(f"    {problem}")

    def fresh(self, name, repository=True):
        """A copy of the fixture with fresh mtimes (cargo must not replay an
        earlier run), committed in a git repository of its own, whose HEAD
        stands for the repository's."""
        crate = self.scratch / name
        shutil.copytree(ROOT / FIXTURE, crate, copy_function=shutil.copy)
        if repository:
            identity = ["-c", "user.name=ratchet", "-c", "user.email=ratchet@invalid", "-c", "commit.gpgsign=false"]
            git(crate, "init", "-q")
            git(crate, "add", "-A")
            git(crate, *identity, "commit", "-q", "--no-verify", "-m", "fixture")
        return crate

    def measure(self, crate):
        return measure(
            crate, ["ratchet-fixture"], CONFIGURATIONS, self.scratch / "target",
            manifest_args=["--manifest-path", str(crate / "Cargo.toml")],
        )

    def check(self, crate, update=False):
        measurement = self.measure(crate)
        try:
            return run_check(
                crate, measurement, "ratchet.tsv", "exported-macros.tsv", Head(crate), ROOT / CONFIG_DIR, update=update,
                exemptions="exemptions.tsv",
            )
        except GitError as error:
            return [f"cannot read HEAD: {error}"]

    def run(self):
        with tempfile.TemporaryDirectory(prefix="safety-ratchet-") as scratch:
            self.scratch = Path(scratch)
            self.cases()
        self.production_fixtures()
        return self.failures

    def cases(self):
        crate = self.fresh("fixture")
        src = crate / "src"
        original = {p: p.read_text() for p in src.rglob("*.rs")}
        recorded = (crate / "ratchet.tsv").read_text()
        added = "\npub fn added(value: Option<u8>) -> u8 {\n    value.unwrap()\n}\n"
        self.expect("the fixture matches its ratchet", self.check(crate), "")

        counted = src / "counted.rs"
        counted.write_text(original[counted] + added)
        self.expect("an added unwrap() fails", self.check(crate), "counted.rs: unwrap_used: 2, above 1 at HEAD (no count may rise)")

        counted.write_text(original[counted] + "\n#[allow(clippy::unwrap_used)]\npub fn hidden(value: Option<u8>) -> u8 {\n    value.unwrap()\n}\n")
        self.expect("an allow does not hide a site", self.check(crate), "counted.rs: unwrap_used: 2, above 1")

        counted.write_text(original[counted].replace("value.unwrap()", "value.unwrap_or(0)"))
        self.expect("a lowered count is stale until updated", self.check(crate), "measured 0, lints/ratchet.tsv says 1")

        counted.write_text(original[counted] + "\npub fn boom() -> ! {\n    loop {}\n}\n")
        self.expect("a function returning ! needs an entry", self.check(crate), "fn boom returns ! and has no entry")
        counted.write_text(original[counted])

        root = src / "lib.rs"
        (src / "fresh.rs").write_text("pub fn fresh(items: &[u8]) -> u8 {\n    items[0]\n}\n")
        root.write_text(original[root] + "pub mod fresh;\n")
        self.expect("a new file starts at zero", self.check(crate), "fresh.rs: indexing_slicing: 1, above 0 at HEAD (a new file starts at zero)")
        (src / "fresh.rs").unlink()
        root.write_text(original[root])

        # Exemptions (lints/README.md "Exemptions"): an exact count of one
        # disallowed method in one file, with its decision.
        deny = re.search(r"#!\[deny\([^\]]*\)\]\n", original[src / "clean.rs"]).group(0)
        call = "    let _ = std::thread::Builder::new().stack_size(1 << 20);\n"
        exempt = crate / "exemptions.tsv"
        root.write_text(original[root] + "pub mod fresh;\n")
        (src / "fresh.rs").write_text(deny + "pub fn fresh() {\n" + call + "}\n")
        exempt.write_text("src/fresh.rs\tdisallowed_methods\tstd::thread::Builder::stack_size\t1\tD-091\n")
        self.expect("an exempt site is not counted", self.check(crate), "")
        (src / "fresh.rs").write_text(deny + "pub fn fresh() {\n" + call + call + "}\n")
        self.expect("an exemption is exact: one more site fails", self.check(crate), "measured 2, exemptions.tsv exempts exactly 1")
        (src / "fresh.rs").write_text(deny + "pub fn fresh() {}\n")
        self.expect("an exemption is exact: a stale one fails", self.check(crate), "measured 0, exemptions.tsv exempts exactly 1")
        exempt.write_text("src/fresh.rs\tindexing_slicing\t-\t1\tD-091\n")
        self.expect("only a disallowed method can be exempt", self.check(crate), "only a disallowed method can be exempt")
        exempt.write_text("src/fresh.rs\tdisallowed_methods\tstd::thread::Builder::stack_size\t1\n")
        self.expect("an exemption names its decision", self.check(crate), "expected file, lint, item, count, decision")
        row = "src/fresh.rs\tdisallowed_methods\tstd::thread::Builder::stack_size\t1\tD-091\n"
        exempt.write_text(row + row)
        self.expect("an exemption has one row", self.check(crate), "a second row for src/fresh.rs")
        exempt.unlink()
        (src / "fresh.rs").unlink()
        root.write_text(original[root])

        clean = src / "clean.rs"
        deny = re.search(r"#!\[deny\([^\]]*\)\]\n", original[clean]).group(0)
        clean.write_text(original[clean].replace(deny, ""))
        problems = self.check(crate)
        self.expect("a module at zero needs the deny", problems, "clean.rs: its module is at zero")
        self.expect("the deny is never removed", problems, "clean.rs: the graduation #![deny(...)] was removed")
        commented = "".join("// " + line + "\n" for line in deny.splitlines())
        clean.write_text(original[clean].replace(deny, commented))
        self.expect("a commented deny does not count", self.check(crate), "clean.rs: its module is at zero")
        clean.write_text(original[clean].replace(deny, "") + "\n#[cfg(test)]\nmod probe {\n    " + deny + "}\n")
        self.expect("a deny in an inner module does not count", self.check(crate), "clean.rs: its module is at zero")
        clean.write_text(original[clean] + added)
        self.expect("a site in a graduated module fails", self.check(crate), "clean.rs: unwrap_used: 1, above 0 at HEAD (no count may rise)")
        clean.write_text(original[clean])

        nested = src / "nested" / "mod.rs"
        nested.write_text(original[nested].replace(deny, ""))
        problems = self.check(crate)
        self.expect("a mod.rs at zero needs the deny", problems, "nested/mod.rs: its module is at zero")
        self.expect(
            "its zero child needs none",
            [p for p in problems if "nested/inner.rs" in p],
            "",
        )
        nested.write_text(original[nested])
        odd = src / "elsewhere" / "odd.rs"
        odd.write_text(original[odd].replace(deny, ""))
        self.expect("a #[path] module at zero needs the deny", self.check(crate), "elsewhere/odd.rs: its module is at zero")
        odd.write_text(original[odd])

        (crate / "ratchet.tsv").write_text(recorded.replace("\tunwrap_used\t-\t1", "\tunwrap_used\t-\t2"))
        self.expect("the file cannot raise a count", self.check(crate), "raises 1 at HEAD to 2")
        (crate / "ratchet.tsv").write_text(recorded)

        counted.write_text(original[counted] + "\n#[allow(clippy::not_a_lint)]\npub fn odd() {}\n")
        self.expect("an unexpected warning fails", self.check(crate), "unexpected warning")
        counted.write_text(original[counted])

        user = src / "user.rs"
        user.write_text(original[user] + "\npub fn third(value: Option<u8>) -> u8 {\n    crate::first_of!(value)\n}\n")
        self.expect("a macro site counts at its call", self.check(crate), "user.rs: disallowed_methods core::option::Option::unwrap: 3, above 2")
        user.write_text(original[user])

        platform = src / "platform.rs"
        platform.write_text(original[platform].replace('value.expect("windows")', 'value.expect("windows").max(value.unwrap())'))
        self.expect("a site only one target compiles counts", self.check(crate), "platform.rs: unwrap_used: 2, above 1")
        platform.write_text(original[platform])

        counted.write_text(original[counted].replace("value.unwrap()", "value.unwrap_or(0)"))
        lowered = [p for p in self.check(crate, update=True) if "graduation" not in p]
        self.expect("update writes a lowered count", lowered, "")
        written = (crate / "ratchet.tsv").read_text()
        self.expect("update removed the lowered row", [] if "src/counted.rs" not in written else ["src/counted.rs is still listed"], "")
        (crate / "ratchet.tsv").write_text(recorded)
        counted.write_text(original[counted] + added)
        problems = self.check(crate, update=True)
        self.expect("update refuses a rise", problems, "above 1")
        self.expect("update reports a rise once", [p for p in problems if "unwrap_used: 2, above 1" in p][1:], "")
        unchanged = (crate / "ratchet.tsv").read_text() == recorded
        self.expect("update wrote nothing on a rise", [] if unchanged else ["ratchet.tsv changed"], "")
        counted.write_text(original[counted])

        macros = src / "macros.rs"
        macros.write_text(original[macros].replace("$value.unwrap()", "$value.unwrap() + [0u8][0]"))
        self.expect("a site added to an exported macro fails", self.check(crate), ".::first_of: 3 sites, above 1 at HEAD")
        macros.write_text(original[macros].replace("$value.unwrap()", "($value).unwrap()"))
        self.expect("a changed macro body is stale until updated", self.check(crate), ".::first_of: lints/exported-macros.tsv says")
        macros.write_text(original[macros] + "\n#[macro_export]\nmacro_rules! narrow {\n    ($value:expr) => {\n        $value as u8\n    };\n}\n")
        self.expect("a new exported macro starts at zero", self.check(crate), ".::narrow: 1 sites, a new exported macro starts at zero")
        macros.write_text(original[macros])

        for name, source, needle in (
            ("a ; in the parameters", "pub fn boom(bytes: [u8; 4]) -> ! {\n    let _ = bytes;\n    loop {}\n}\n", "fn boom returns !"),
            ("a raw name", "pub fn r#boom() -> ! {\n    loop {}\n}\n", "fn boom returns !"),
            ("a listed name in another file", "pub fn fail() -> ! {\n    loop {}\n}\n", "fn fail returns !"),
            ("a method", "pub struct S;\n\nimpl S {\n    pub fn stop(&self) -> ! {\n        loop {}\n    }\n}\n", "method stop returns !"),
            ("an inline module", "pub mod inner {\n    pub fn halt() -> ! {\n        loop {}\n    }\n}\n", "fn halt returns ! inside a block"),
        ):
            counted.write_text(original[counted] + "\n" + source)
            self.expect(f"a function returning ! is found with {name}", self.check(crate), needle)
        counted.write_text(original[counted] + '\npub fn quiet() -> &\'static str {\n    "fn loud() -> ! {"\n}\n')
        self.expect("a fn in a string is no function", self.check(crate), "")
        counted.write_text(original[counted])

        renamed = self.fresh("renamed")
        git(renamed, "mv", "src/counted.rs", "src/moved.rs")
        lib = renamed / "src" / "lib.rs"
        lib.write_text(lib.read_text().replace("pub mod counted;", "pub mod moved;"))
        problems = self.check(renamed)
        self.expect("a staged rename keeps its counts", [p for p in problems if "above" in p], "")
        self.expect("a rename leaves the file stale", problems, "moved.rs: unwrap_used: measured 1, lints/ratchet.tsv says 0")
        self.expect("update writes a rename", self.check(renamed, update=True), "")

        self.expect("a git failure fails", self.check(self.fresh("bare", repository=False)), "cannot read HEAD")

        exempt = self.scratch / "exempt.rs"
        exempt.write_text(
            EXEMPTION + "\nconst _: () = assert!(size_of::<u32>() == 4);\n"
            + EXEMPTION + "\nconst _: () = assert!(size_of::<u32>() == 4); pub fn sneaky(x: bool) { assert!(x) }\n"
            + EXEMPTION + "\nconst _: () = assert!({ fn inner(x: bool) { assert!(x) } true });\n"
        )
        hits = [(2, 15), (4, 15), (4, 76), (6, 15), (6, 45)]
        kept = [h for h in hits if not exempted(self.scratch, {"file_name": "exempt.rs", "line_start": h[0], "column_start": h[1]})]
        want = [(4, 15), (4, 76), (6, 45)]
        self.expect("only the exempt assertion is exempt", [] if kept == want else [f"kept {kept}"], "")

        shapes = {
            "a generic bound with parentheses": ("pub fn boom<F: Fn(u8) -> u8>(f: F) -> ! { loop {} }", [("boom", "file", True)]),
            "a ; in an impl header": ("impl<T: Into<[u8; 2]>> S<T> { fn stop() -> ! { loop {} } }", [("stop", "impl", True)]),
            "an inline module": ("mod inner { pub fn x() -> ! { loop {} } }", [("x", "nested", True)]),
            "a fn in a fn body": ("fn outer() { fn x() -> ! { loop {} } }", [("outer", "file", False), ("x", "nested", True)]),
        }
        for name, (source, want) in shapes.items():
            got = functions(source)
            self.expect(f"the scanner reads {name}", [] if got == want else [f"got {got}"], "")
        counted_ops = len(MACRO_SITES.findall(without_macro_syntax("$x += 1; $x -= 1; $x *= 2; (-$x); $x.0 / $x.1")))
        self.expect("compound assignment and unary minus count", [] if counted_ops == 5 else [f"counted {counted_ops}"], "")
        repetition = len(MACRO_SITES.findall(without_macro_syntax("($($a:expr),*) => { $( f($a); )* $( g($a) )+ }")))
        self.expect("repetition markers do not count", [] if repetition == 0 else [f"counted {repetition}"], "")

        metadata = [
            {"name": "submilli-tsc-core", "dependencies": [{"name": "ts_ast_codegen", "kind": "dev"}]},
            {"name": "submilli-tsc", "dependencies": [{"name": "ts_diagnostics_codegen", "kind": None}]},
            {"name": "ts_ast_codegen", "dependencies": []},
        ]
        names, refused = production_of(metadata)
        self.expect("an uncounted crate is not production", [] if names == ["submilli-tsc-core", "submilli-tsc"] else [f"got {names}"], "")
        self.expect("production may not depend on an uncounted crate", refused, "submilli-tsc depends on ts_diagnostics_codegen")
        self.expect("a dev dependency on one is fine", [p for p in refused if "submilli-tsc-core" in p], "")

        config = self.scratch / "config"
        config.mkdir()
        (config / "clippy.toml").write_text(
            'disallowed-methods = [\n    { path = "submilli_tsc_core::panic_value::go_panik", '
            'reason = "r", allow-invalid = true },\n]\n'
        )
        self.expect("a Go entry must name a definition", go_entry_problems(config), "names no free fn")
        (config / "clippy.toml").write_text(
            'disallowed-methods = [\n    { path = "submilli_tsc_core::debug::kind_string", reason = "r", allow-invalid = true },\n]\n'
            'disallowed-macros = [\n    { path = "submilli_tsc_core::go_assert", reason = "r", allow-invalid = true },\n]\n'
        )
        self.expect("a listed macro must call a listed function", go_entry_problems(config), "calls no listed function")
        (config / "clippy.toml").write_text(
            'disallowed-methods = [\n    { path = "submilli_tsc_core::panic_value::value_text", reason = "r", allow-invalid = true },\n]\n'
        )
        self.expect("a method is no definition", go_entry_problems(config), "names no free fn")

    def production_fixtures(self):
        """Every `// gate:` family of the violations fixture is counted, and
        the permitted forms count nothing."""
        for fixture, name in ((VIOLATIONS, "production-gate-violations"), (ACCEPTED, "production-gate-accepted")):
            crate = ROOT / fixture
            measurement = measure(
                crate, [name], CONFIGURATIONS[:1], self.target_dir / "production",
                manifest_args=["--manifest-path", str(crate / "Cargo.toml")],
            )
            if fixture == ACCEPTED:
                counted = [f"counted {lint} {item} in {file}" for (file, lint, item) in sorted(measurement.sites)]
                self.expect("the permitted forms count nothing", measurement.problems + counted, "")
                continue
            expected = re.findall(r"// gate: (.*)", (crate / "src/lib.rs").read_text())
            missing = [text for text in expected if not any(text in m for m in measurement.messages)]
            self.expect(
                "every family of the violations fixture is counted",
                measurement.problems + [f"not counted: {m}" for m in missing] + ([] if expected else ["no markers"]),
                "",
            )


def command_selftest(args):
    failures = SelfTest(args.target_dir).run()
    if failures:
        print(f"safety-ratchet selftest: {len(failures)} failed")
        return 1
    print("safety-ratchet selftest: all passed")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["check", "update", "selftest", "report"])
    parser.add_argument("--target-dir", default=str(ROOT / "target" / "ratchet"))
    args = parser.parse_args()
    if args.command == "check":
        return command_check(args)
    if args.command == "update":
        return command_check(args, update=True)
    if args.command == "selftest":
        return command_selftest(args)
    return command_report(args)


if __name__ == "__main__":
    sys.exit(main())
