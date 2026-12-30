#!/usr/bin/env python3
"""The diagnostics parity table (principle 8 of docs/diagnostics.md, D-089;
started by DIA-002).

Lists every compile diagnostic the runtime reports at the contract pin
(`CONTRACT_PIN` of scripts/fetch-references.sh) in
docs/diagnostics-parity.tsv: each call of its typechecker's, parser's and
lexer's reporting functions (`error`, `error_with_help`,
`error_with_help_and_notes`, `error_with_narrowing_hint`,
`error_with_fact`, `error_type_mismatch`, `error_argument_mismatch`,
`report_mismatch`, `warning`, `error_at*`) and each `Diagnostic` it builds
with a severity, outside its tests, with the message's text and the runtime's
fixtures whose `// expect-error:` needle holds the message's longest literal
part. The text is the first string literal of the message's argument, or the
one that upstream's function of TypeScript's messages
(`typescript_messages.rs`, SUB-2691) fills in; a message another function
writes is that function's name (`<argument_count_message>`), and of several
that the arms of one `match` or `if` write, the first is read. It reads
upstream's checkout (`~/git/submilli-public`, or `$SUBMILLI_PUBLIC_DIR`) at the
pin by `git show`, never its working tree.

The table's own columns (family, code, facts, repairs, carried, owner,
check) are written by hand and kept: a row is known again by its file,
message and occurrence in the file, so a re-pin that moves a line keeps
it; a site the pin no longer has drops out, and a new one gets the next
id and no owner: the re-pin fills it in, and until then the test
`hints::tests::every_parity_row_is_carried` fails.

    scripts/diagnostics-parity.py write     # regenerate the table in place
    scripts/diagnostics-parity.py check     # fail if the table is not the pin's
    scripts/diagnostics-parity.py selftest  # the readers on fixed snippets
"""

import argparse
import os
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TABLE = ROOT / "docs" / "diagnostics-parity.tsv"
COLUMNS = [
    "id", "site", "severity", "message", "upstream_tests",
    "family", "code", "facts", "repairs", "carried", "owner", "check",
]
GENERATED = {"site", "severity", "message", "upstream_tests"}
MANUAL = [c for c in COLUMNS if c not in GENERATED and c != "id"]

# Where the runtime reports compile diagnostics.
SOURCES = (
    "crates/interpreter/src/typechecker/",
    "crates/interpreter/src/parser.rs",
    "crates/interpreter/src/lexer.rs",
    "crates/interpreter/src/doc_directives.rs",
    "crates/interpreter/src/lower_local_types.rs",
    "crates/interpreter/src/stdlib/mod.rs",
    "crates/submilli-front-end/src/doc_comment.rs",
)
MESSAGES = "crates/interpreter/src/typescript_messages.rs"
FIXTURES = ("crates/interpreter/tests/fixtures/", "crates/conformance/cases/")

CALL = re.compile(
    r"\b(error|error_with_help|error_with_fact|error_with_help_and_notes|error_with_narrowing_hint|"
    r"error_type_mismatch|error_argument_mismatch|report_mismatch|warning|error_at|"
    r"error_at_peek|error_at_with_help|error_at_peek_with_help)\s*\("
)
BUILT = re.compile(r"severity:\s*(?:crate::)?(?:Severity::)(Error|Warning)\b")
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"', re.DOTALL)
NEEDLE = re.compile(r"//\s*expect-error:\s*(.*\S)")


def pin():
    text = (ROOT / "scripts" / "fetch-references.sh").read_text()
    match = re.search(r"^CONTRACT_PIN=([0-9a-f]{40})", text, re.M)
    if not match:
        sys.exit("diagnostics-parity: no CONTRACT_PIN in scripts/fetch-references.sh")
    return match.group(1)


def git(repo, *args):
    return subprocess.run(
        ["git", "-C", str(repo), *args], check=True, capture_output=True, text=True
    ).stdout


def is_test_path(path):
    name = path.rsplit("/", 1)[-1]
    return "/tests/" in path or name in ("tests.rs", "test_support.rs") or name.endswith("_tests.rs")


def production_lines(text):
    """The lines before the file's test module (`#[cfg(test)]` then `mod`)."""
    lines = text.split("\n")
    for index, line in enumerate(lines):
        if line.strip() == "#[cfg(test)]":
            following = " ".join(l.strip() for l in lines[index + 1:index + 3])
            if re.match(r"(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s", following):
                return lines[:index]
    return lines


def call_text(lines, index, start):
    """The text of the call at `lines[index][start:]` up to its closing
    parenthesis (at most 30 lines), string literals skipped."""
    text = without_char_quotes("\n".join([lines[index][start:]] + lines[index + 1:index + 30]))
    depth = 0
    position = 0
    while position < len(text):
        char = text[position]
        if char == '"':
            match = LITERAL.match(text, position)
            position = match.end() if match else position + 1
            continue
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
            if depth == 0:
                return text[: position + 1]
        position += 1
    return text


CHAR_QUOTE = re.compile(r"'\\?\"'")
LET = re.compile(r"\blet\s*\(?\s*(?:mut\s+)?(\w+)")


def without_char_quotes(text):
    """`text` with each character literal of a double quote (`'"'`) blanked,
    so that no string literal starts there."""
    return CHAR_QUOTE.sub("' '", text)


def first_literal(text):
    match = LITERAL.search(without_char_quotes(text))
    # A line continuation (`\` at a line's end) drops the line break and
    # the next line's indentation.
    return re.sub(r"\\\n\s*", "", match.group(1)) if match else None


def arguments(call):
    """The arguments of `call`, a text in parentheses, split at its commas
    outside brackets and string literals."""
    text = without_char_quotes(call)
    found, depth, start, position = [], 0, 1, 0
    while position < len(text):
        char = text[position]
        literal = LITERAL.match(text, position) if char == '"' else None
        if literal:
            position = literal.end()
            continue
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        if (char == "," and depth == 1) or (char == ")" and depth == 0):
            found.append(call[start:position].strip())
            start = position + 1
        position += 1
    return [argument for argument in found if argument]


def message_argument(function, call):
    """The argument of `call` that is the message: the first of a function
    that reports at the next token, else the one after the span; a list of
    diagnostics that a plain function is given stands before both."""
    if function.endswith("_mismatch"):
        # Its arguments are the two types: `mismatch_message` writes it.
        return "mismatch_message()"
    given = arguments(call)
    position = 0 if function.startswith("error_at_peek") else 1
    if given and SINK.match(given[0]):
        position += 1
    return given[position] if position < len(given) else call


def message_field(window):
    """The `message` field of the `Diagnostic` that `window` builds: what it
    is given, or its name where a local of that name is."""
    field = re.search(r"\bmessage\s*(:|,)", window)
    if not field:
        return ""
    if field.group(1) == ",":
        return "message"
    given = arguments("(" + window[field.end():] + ")")
    return given[0] if given else ""


SINK = re.compile(r"(?:&mut\s+)?(?:\w+\.)*diagnostics$")
TYPESCRIPT = re.compile(r"\b(?:ts|typescript_messages)::([a-z_]\w*)")
ENTRY = re.compile(r"^\s*TS\d+\s+(\w+)\([^)]*\)\s*=\s*" + LITERAL.pattern + ";", re.M)
WRITER = re.compile(r"^&?(?:self\.|Self::|\w+::)*(\w+)\s*\(")


def typescript_messages(text):
    """The text each function of upstream's `typescript_messages.rs` fills in."""
    return dict(ENTRY.findall(text))


def spelled(text, messages):
    """The message `text` spells: the text of the first of `messages` it
    calls, else its first string literal where that is a sentence."""
    called = TYPESCRIPT.search(text)
    if called:
        return messages.get(called.group(1), f"<{called.group(1)}>")
    literal = first_literal(text)
    # A sentence, not an operator or a name the statement compares with.
    return literal if literal is not None and " " in literal.strip() else None


def statement(lines, index):
    """The text of the `let` statement at `lines[index]`, up to its `;`
    outside brackets and string literals (at most 30 lines)."""
    text = without_char_quotes("\n".join(lines[index:index + 30]))
    depth, position = 0, 0
    while position < len(text):
        char = text[position]
        literal = LITERAL.match(text, position) if char == '"' else None
        if literal:
            position = literal.end()
            continue
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        elif char == ";" and depth == 0:
            return text[:position]
        position += 1
    return text


def message_of(lines, index, argument, messages, depth=3):
    """What the message's argument spells; else the name of the function
    that writes it; else, for a message held in a local (`let message =
    format!(…)`), what the nearest `let` before the call (60 lines) of a name
    the argument holds spells, through at most `depth` such locals."""
    found = spelled(argument, messages)
    if found is not None:
        return found
    writer = WRITER.match(argument)
    if writer and writer.group(1) == "message_and_help":
        # The sentence is its first argument.
        given = arguments(argument[writer.end() - 1:])
        return message_of(lines, index, given[0], messages, depth) if given else "<computed>"
    if writer and writer.group(1) != "match" and not argument.startswith("String::"):
        return f"<{writer.group(1)}>"
    for name in re.findall(r"(?<![.:\w])[a-z_]\w*\b(?!\s*[(:!])", argument) if depth else ():
        for back in range(index, max(index - 60, -1), -1):
            match = LET.search(lines[back])
            if match and match.group(1) == name:
                value = statement(lines, back).partition("=")[2].strip()
                found = message_of(lines, back - 1, value, messages, depth - 1)
                if found != "<computed>":
                    return found
                break
    return "<computed>"


def sites(repo, rev):
    files = [
        path for path in git(repo, "ls-tree", "-r", "--name-only", rev).split("\n")
        if path.endswith(".rs") and path.startswith(SOURCES) and not is_test_path(path)
    ]
    found = []
    messages = typescript_messages(git(repo, "show", f"{rev}:{MESSAGES}"))
    for path in sorted(files):
        lines = production_lines(git(repo, "show", f"{rev}:{path}"))
        for index, line in enumerate(lines):
            stripped = line.strip()
            if stripped.startswith("//") or re.search(r"\bfn\s+\w+\s*[<(]", line):
                continue
            for match in CALL.finditer(line):
                # A method of another receiver (`io::Error`, `tracing`): only
                # bare calls, `self.` calls and `.error(` on a diagnostics sink.
                before = line[: match.start()]
                if before.endswith("::"):
                    continue
                severity = "warning" if match.group(1) == "warning" else "error"
                message = message_of(
                    lines, index,
                    message_argument(match.group(1), call_text(lines, index, match.end() - 1)),
                    messages,
                )
                found.append((path, index + 1, severity, message))
            built = BUILT.search(line)
            if built:
                window = "\n".join(lines[index:index + 30])
                message = message_of(lines, index, message_field(window), messages)
                found.append((path, index + 1, built.group(1).lower(), message))
    return found


def needles(repo, rev):
    out = git(repo, "grep", "-n", "expect-error:", rev, "--", *FIXTURES)
    by_fixture = defaultdict(list)
    for line in out.split("\n"):
        if not line:
            continue
        _, path, _, rest = line.split(":", 3)
        match = NEEDLE.search(rest)
        if match:
            by_fixture[path].append(match.group(1))
    return by_fixture


def longest_part(message):
    parts = re.split(r"\{[^}]*\}", message.replace("\\n", "\n"))
    parts = [part.strip(" `.:,'\"\n") for part in parts]
    return max(parts, key=len, default="")


def tests_of(message, fixtures):
    part = longest_part(message)
    if message == "<computed>" or len(part) < 8:
        return "-"
    hits = sorted(path for path, list_ in fixtures.items() if any(part in n for n in list_))
    if not hits:
        return "-"
    shown = ", ".join(hits[:3])
    return shown if len(hits) <= 3 else f"{shown} (+{len(hits) - 3})"


def clean(cell):
    return cell.replace("\t", " ").replace("\n", " ")


def read_table():
    if not TABLE.exists():
        return []
    rows = []
    lines = TABLE.read_text().split("\n")
    header = lines[0].split("\t")
    for line in lines[1:]:
        if line.strip():
            rows.append(dict(zip(header, line.split("\t"))))
    return rows


def key_of(path, message, occurrence):
    return (path, message, occurrence)


def keyed(rows):
    """Each row by its file, message and occurrence in the file."""
    seen = defaultdict(int)
    out = {}
    for row in rows:
        path = row["site"].rsplit(":", 1)[0]
        seen[(path, row["message"])] += 1
        out[key_of(path, row["message"], seen[(path, row["message"])])] = row
    return out


def generate(repo):
    rev = pin()
    fixtures = needles(repo, rev)
    old = keyed(read_table())
    next_id = 1 + max((int(r["id"][2:]) for r in old.values()), default=0)
    seen = defaultdict(int)
    rows = []
    for path, line, severity, message in sites(repo, rev):
        message = clean(message)
        seen[(path, message)] += 1
        previous = old.get(key_of(path, message, seen[(path, message)]))
        row = {
            "site": f"{path}:{line}",
            "severity": severity,
            "message": message,
            "upstream_tests": tests_of(message, fixtures),
        }
        if previous:
            row["id"] = previous["id"]
            for column in MANUAL:
                row[column] = previous.get(column, "-")
        else:
            row["id"] = f"P-{next_id:04d}"
            next_id += 1
            for column in MANUAL:
                row[column] = "-"
        rows.append(row)
    text = "\t".join(COLUMNS) + "\n"
    for row in rows:
        text += "\t".join(clean(row[column]) for column in COLUMNS) + "\n"
    return text


def selftest():
    """The readers on fixed snippets of the runtime's forms."""
    failures = []

    def expect(name, got, want):
        if got != want:
            failures.append(f"{name}: got {got!r}, want {want!r}")

    # A test module ends the production lines; an attribute on `mod` too.
    expect("production_lines", production_lines("a\n#[cfg(test)]\nmod tests {\nb\n}"), ["a"])
    expect("production_lines attribute",
           production_lines("a\n#[cfg(test)]\n#[allow(x)]\npub(crate) mod t;"), ["a"])
    # A `#[cfg(test)]` item that is no module does not.
    expect("production_lines item", len(production_lines("a\n#[cfg(test)]\nfn f() {}\nb")), 4)
    # A call up to its closing parenthesis, past a literal's parenthesis.
    lines = ['self.error(span, format!("a ({x}", y), z);', "after"]
    expect("call_text", call_text(lines, 0, 10), '(span, format!("a ({x}", y), z)')
    # A call over several lines.
    expect("call_text lines", call_text(["error(", '  "m",', ")", "x"], 0, 5), '(\n  "m",\n)')
    # A character literal of a quote starts no string.
    expect("first_literal char", first_literal("""(span, c == '"', "the message")"""), "the message")
    expect("first_literal escaped char", first_literal("""('\\"', "m")"""), "m")
    # A line continuation joins the lines.
    expect("first_literal continuation", first_literal('("a \\\n     b")'), "a b")
    # A message in a local: the nearest `let` of a name the call passes.
    lines = ['let other = "no";', 'let message = format!("yes {x}");', "self.error(span, message);"]
    expect("message_of let", message_of(lines, 2, "message", {}), "yes {x}")
    expect("message_of computed", message_of(["self.error(span, m);"], 0, "m", {}), "<computed>")
    expect("message_of writer", message_of([""], 0, "self.count_message(1)", {}), "<count_message>")
    expect("statement", statement(['let s = f("a;b", {', "  x; y", "});", 'g("no");'], 0), 'let s = f("a;b", {\n  x; y\n})')
    # A message of TypeScript's, by the function that fills it in, not the
    # help beside it.
    table = typescript_messages('messages! {\n    TS1 bad(name) = "Bad \'{name}\'.";\n}')
    expect("typescript_messages", table, {"bad": "Bad '{name}'."})
    call = '(span(a, b), ts::bad("x, y"), vec!["the help".to_string()])'
    expect("arguments", arguments(call), ["span(a, b)", 'ts::bad("x, y")', 'vec!["the help".to_string()]'])
    expect("message_argument", message_argument("error_with_help", call), 'ts::bad("x, y")')
    expect("message_argument peek", message_argument("error_at_peek_with_help", '(ts::bad(x), h)'), "ts::bad(x)")
    expect("message_argument mismatch", message_argument("error_type_mismatch", "(s, a, b, h)"), "mismatch_message()")
    expect("message_of typescript", message_of([""], 0, 'ts::bad("x, y")', table), "Bad '{name}'.")
    lines = ['let sentence = (t != "x").then(|| ts::bad(t));', "self.error_with_fact(s, sentence, f, h);"]
    expect("message_of sentence", message_of(lines, 1, "sentence", table), "Bad '{name}'.")
    lines = ["let (message, help) = message_and_help(ts::bad(t), fact, vec![]);", "self.error(s, message);"]
    expect("message_of message_and_help", message_of(lines, 1, "message", table), "Bad '{name}'.")
    # A writer's name goes before a local's that it is given.
    lines = ["let arity = required_count(f);", 'self.error(s, count_message(arity), vec![]);']
    expect("message_of writer first", message_of(lines, 1, "count_message(arity)", table), "<count_message>")
    # A plain function is given the list of diagnostics before the span.
    expect("message_argument sink", message_argument("error", '(diagnostics, span, "m", h)'), '"m"')
    # The field of a `Diagnostic` that is built.
    built = '    severity: Severity::Error,\n    span,\n    message: ts::bad(a, b),\n    help: vec!["no".into()],\n}'
    expect("message_field", message_field(built), "ts::bad(a, b)")
    expect("message_field shorthand", message_field("severity: x,\nmessage,\nhelp: h }"), "message")
    # The longest literal part, and the fixtures whose needle holds it.
    expect("longest_part", longest_part("field `{name}` does not exist on `{ty}`"), "does not exist on")
    fixtures = {"a.ts": ["field `x` does not exist on `T`"], "b.ts": ["other"]}
    expect("tests_of", tests_of("field `{}` does not exist on `{}`", fixtures), "a.ts")
    expect("tests_of short", tests_of("`{}`", fixtures), "-")
    # Rows known again by file, message and occurrence.
    rows = [{"site": "f.rs:1", "message": "m"}, {"site": "f.rs:9", "message": "m"}]
    expect("keyed", sorted(keyed(rows)), [("f.rs", "m", 1), ("f.rs", "m", 2)])
    for failure in failures:
        print(f"diagnostics-parity selftest: {failure}", file=sys.stderr)
    if not failures:
        print("diagnostics-parity: selftest passed")
    return 1 if failures else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("command", choices=["write", "check", "selftest"])
    args = parser.parse_args()
    if args.command == "selftest":
        return selftest()
    repo = Path(os.environ.get("SUBMILLI_PUBLIC_DIR", Path.home() / "git" / "submilli-public"))
    text = generate(repo)
    if args.command == "write":
        TABLE.write_text(text)
        print(f"diagnostics-parity: {text.count(chr(10)) - 1} rows in {TABLE.relative_to(ROOT)}")
        return 0
    if TABLE.exists() and TABLE.read_text() == text:
        print("diagnostics-parity: the table is the pin's")
        return 0
    print("diagnostics-parity: docs/diagnostics-parity.tsv is not the pin's; run "
          "scripts/diagnostics-parity.py write and review the rows", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
