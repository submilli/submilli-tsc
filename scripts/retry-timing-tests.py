#!/usr/bin/env python3
"""Run a `cargo test` command; rerun alone the wall-clock tests that failed in it (D-870).

Many tests compare the time of a small and a large program (linear work,
D-204). The workspace run executes each test binary on every core at once,
so such a test can fail because a sibling took its CPU, not because the work
grew. When every failure of the run is such a test, each one is run again
alone, single-threaded, from the binary cargo built (at most twice); the
command passes if each passes alone. Any other failure (an assertion of a
test that measures no time, a crashed binary, a build error, a doc test, an
unparsed output) fails as before, and so does a timing test that fails alone:
superlinear work fails alone too. Terminal escape codes (CI sets
CARGO_TERM_COLOR=always, so cargo colors its "Running" and "error: N targets
failed:" lines) are removed before the output is parsed.

Usage:
  scripts/retry-timing-tests.py run -- <cargo test command...>
  scripts/retry-timing-tests.py selftest
"""

import os
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

ATTEMPTS = 2
# CSI sequences (colors, `\x1b[1m\x1b[92m`) and OSC sequences (hyperlinks, `\x1b]8;;url\x1b\\`).
ESCAPE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)")
RUNNING = re.compile(r"^\s+Running (?:unittests )?(\S+) \((\S+)\)\s*$")
DOC_TESTS = re.compile(r"^\s+Doc-tests ")
FAILURE = re.compile(r"^---- (\S+) stdout ----\s*$")
PANIC = re.compile(r"panicked at (\S+?):\d+:\d+:\s*$")
RESULT = re.compile(r"^test result: (ok|FAILED)\. \d+ passed; (\d+) failed;")
TARGETS_FAILED = re.compile(r"^error: (\d+) targets? failed:\s*$")
TIMING = ("Instant::now", ".elapsed()")


@dataclass
class Target:
    source: str
    binary: str
    failures: list = field(default_factory=list)  # [name, panic file or None]
    failed: int = 0
    finished: bool = False


def parse(lines):
    """The test targets of a cargo test output and cargo's count of failed targets."""
    targets, current, targets_failed = [], None, None
    last_failure = None
    for line in lines:
        line = ESCAPE.sub("", line)
        if m := RUNNING.match(line):
            current = Target(m.group(1), m.group(2))
            targets.append(current)
            last_failure = None
        elif DOC_TESTS.match(line):
            current, last_failure = None, None
        elif current is not None and (m := FAILURE.match(line)):
            last_failure = [m.group(1), None]
            current.failures.append(last_failure)
        elif last_failure is not None and last_failure[1] is None and (m := PANIC.search(line)):
            last_failure[1] = m.group(1)
        elif current is not None and (m := RESULT.match(line)):
            current.failed, current.finished = int(m.group(2)), True
            last_failure = None
        elif m := TARGETS_FAILED.match(line):
            targets_failed = int(m.group(1))
    return targets, targets_failed


def crate_dir(root, path):
    """The nearest directory holding a Cargo.toml above a file, under the root."""
    d = (root / path).resolve().parent
    root = root.resolve()
    while d == root or root in d.parents:
        if (d / "Cargo.toml").is_file():
            return d
        if d == root:
            break
        d = d.parent
    return None


ITEM_START = re.compile(r"^\s*(#\[|(pub(\([^)]*\))? )?(const |async |unsafe )*fn )", re.M)
IMPORT = re.compile(r"^use crate::([a-z0-9_]+(?:::[a-z0-9_]+)*)::([a-z0-9_]+|\{[^{}]*\});", re.M)
CALLED = re.compile(r"\b([a-z_][a-z0-9_]*)\s*\(")


def helper_body(text, name):
    """The text of a function `fn name(` (a test or a helper) up to the next item or attribute, or None."""
    m = re.search(r"\bfn " + re.escape(name) + r"\s*[(<]", text)
    if not m:
        return None
    rest = text[m.end():]
    n = ITEM_START.search(rest)
    return rest[: n.start()] if n else rest


def imported_from(text, name, crate):
    """The text of the file of the crate that `use crate::a::b::name;` (or `{.., name, ..}`) names, or None."""
    for m in IMPORT.finditer(text):
        names = [n.strip() for n in m.group(2).strip("{}").split(",")]
        if name not in names:
            continue
        module = crate / "src" / Path(*m.group(1).split("::"))
        for path in (module.with_suffix(".rs"), module / "mod.rs"):
            if path.is_file():
                return path.read_text(errors="replace")
    return None


def measures_time(text, body, crate, panicked):
    """The body reads the clock, itself or through a function it calls of its file, of one the file imports,
    or of `panicked`, the text of the file whose assertion failed (a module of `tests/`; D-870)."""
    if any(t in body for t in TIMING):
        return True
    for called in sorted(set(CALLED.findall(body))):
        helper = helper_body(text, called)
        if helper is None:
            imported = imported_from(text, called, crate)
            helper = helper_body(imported, called) if imported is not None else None
        if helper is None:
            helper = helper_body(panicked, called)
        if helper is not None and any(t in helper for t in TIMING):
            return True
    return False


def is_timing(root, crate, target, name, panic_file):
    short = name.rsplit("::", 1)[-1]
    try:
        panicked = (root / panic_file).read_text(errors="replace")
    except OSError:
        panicked = ""
    for path in (root / panic_file, crate / target.source):
        try:
            text = path.read_text(errors="replace")
        except OSError:
            continue
        body = helper_body(text, short)
        if body is not None:
            return measures_time(text, body, crate, panicked)
    return False


def retry_plan(root, lines, code):
    """The (crate dir, binary, test name) to rerun, or a reason not to retry."""
    if code == 0:
        return None, "passed"
    targets, targets_failed = parse(lines)
    failing = [t for t in targets if not t.finished or t.failed]
    if not failing:
        return None, "no failed test target (a build error?)"
    if targets_failed != len(failing):
        return None, f"cargo counts {targets_failed} failed targets, the output shows {len(failing)}"
    plan = []
    for t in failing:
        if not t.finished:
            return None, f"{t.binary} gave no result (a crash?)"
        if t.failed != len(t.failures):
            return None, f"{t.binary}: {t.failed} failed, {len(t.failures)} reported"
        for name, panic_file in t.failures:
            crate = crate_dir(root, panic_file) if panic_file else None
            if crate is None or not is_timing(root, crate, t, name, panic_file):
                return None, f"{name} is not a timing test"
            plan.append((crate, root / t.binary, name))
    return plan, None


def rerun(plan):
    ok = True
    for crate, binary, name in plan:
        env = dict(os.environ, CARGO_MANIFEST_DIR=str(crate))
        passed = False
        for attempt in range(1, ATTEMPTS + 1):
            r = subprocess.run(
                [str(binary), "--exact", name, "--test-threads=1"],
                cwd=crate, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
            )
            if r.returncode == 0:
                passed = True
                break
            sys.stdout.write(r.stdout)
        verdict = f"passed alone (attempt {attempt})" if passed else f"FAILED alone {ATTEMPTS} times"
        print(f"timing-retry: {name} ({binary.name}): failed under load, {verdict}", flush=True)
        ok = ok and passed
    return ok


def run(root, command):
    proc = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    lines = []
    for line in proc.stdout:
        sys.stdout.write(line)
        lines.append(line.rstrip("\n"))
    code = proc.wait()
    plan, reason = retry_plan(root, lines, code)
    if plan is None:
        if code != 0:
            print(f"timing-retry: no retry: {reason}", flush=True)
        return code
    return 0 if rerun(plan) else code


def selftest():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        crate = root / "crates" / "c"
        (crate / "tests").mkdir(parents=True)
        (crate / "Cargo.toml").write_text("[package]\n")
        (crate / "tests" / "t.rs").write_text(
            "#[test]\nfn linear() {\n    let s = Instant::now();\n    assert!(s.elapsed() < LIMIT);\n}\n"
            "#[test]\nfn plain() {\n    assert_eq!(1, 2);\n}\n"
            "fn timed(n: usize) -> Duration {\n    let s = Instant::now();\n    work(n);\n    s.elapsed()\n}\n"
            "fn work(n: usize) -> usize {\n    n\n}\n"
            "#[test]\nfn through_helper() {\n    assert!(timed(8) < timed(2) * 5);\n}\n"
            "#[test]\nfn through_plain_helper() {\n    assert_eq!(work(1), 2);\n}\n"
            "mod common;\nuse common::{decided_within, refused};\n"
            "#[test]\nfn through_module() {\n    decided_within(LIMIT, 8);\n}\n"
            "#[test]\nfn through_plain_module() {\n    refused(8);\n}\n"
        )
        (crate / "tests" / "common").mkdir()
        (crate / "tests" / "common" / "mod.rs").write_text(
            "pub fn decided_within(limit: Duration, n: usize) {\n    let s = Instant::now();\n    assert!(s.elapsed() < limit);\n}\n"
            "pub fn refused(n: usize) {\n    assert_eq!(n, 1);\n}\n"
        )
        (crate / "src" / "clock").mkdir(parents=True)
        (crate / "src" / "lib.rs").write_text("")
        (crate / "src" / "clock" / "mod.rs").write_text(
            "pub(crate) fn clocked(n: usize) -> Duration {\n    let s = Instant::now();\n    s.elapsed()\n}\n"
            "pub(crate) fn counted(n: usize) -> usize {\n    n\n}\n"
        )
        (crate / "src" / "u.rs").write_text(
            "use crate::clock::{counted, clocked};\nuse crate::gone::missing;\n"
            "#[test]\nfn through_import() {\n    assert!(clocked(8) < LIMIT);\n}\n"
            "#[test]\nfn through_plain_import() {\n    assert_eq!(counted(1), missing(2));\n}\n"
        )
        deps = root / "target" / "release" / "deps"
        deps.mkdir(parents=True)
        calls = root / "calls"
        binary = deps / "t-0"
        # The fake binary exits with the code in the file `exit` and logs its arguments and cwd.
        binary.write_text(f'#!/bin/sh\necho "$PWD $*" >> {calls}\nexit $(cat {root}/exit)\n')
        binary.chmod(0o755)

        def colored(lines):
            """Cargo's lines as CARGO_TERM_COLOR=always writes them; libtest's stay plain."""
            green, red, bold, reset = "\x1b[92m", "\x1b[91m", "\x1b[1m", "\x1b[0m"
            out = []
            for line in lines:
                if m := re.match(r"^(\s*)(Compiling|Running|Doc-tests)( .*)$", line):
                    line = f"{bold}{green}{m.group(1)}{m.group(2)}{reset}{m.group(3)}"
                elif line.startswith("error"):
                    word, rest = line.split(":", 1) if ":" in line else (line, "")
                    line = f"{bold}{red}{word}{reset}:{rest}"
                out.append(line)
            return out

        def output(*failures, result=True, targets=1):
            out = ["   Compiling c", "     Running tests/t.rs (target/release/deps/t-0)", "running 2 tests"]
            for name, panic in failures:
                out += [f"---- {name} stdout ----", "", f"thread '{name}' (1) panicked at {panic}:", "big"]
            if result:
                out.append(f"test result: FAILED. 1 passed; {len(failures)} failed; 0 ignored;")
            if targets:
                out += [f"error: {targets} target{'s' if targets > 1 else ''} failed:", "    `-p c --test t`"]
            return out

        linear = ("linear", "crates/c/tests/t.rs:4:5")
        plain = ("plain", "crates/c/tests/t.rs:8:5")
        helper = ("through_helper", "crates/c/tests/t.rs:15:5")
        plain_helper = ("through_plain_helper", "crates/c/tests/t.rs:19:5")
        imported = ("u::through_import", "crates/c/src/u.rs:5:5")
        plain_import = ("u::through_plain_import", "crates/c/src/u.rs:9:5")
        module = ("through_module", "crates/c/tests/common/mod.rs:3:5")
        plain_module = ("through_plain_module", "crates/c/tests/common/mod.rs:6:5")
        cases = [
            ("timing through a module of the tests passes alone", output(module), "0", 0, 1),
            ("a module's helper that reads no clock", output(plain_module), "0", 101, 0),
            ("timing through an imported helper passes alone", output(imported), "0", 0, 1),
            ("an imported helper that reads no clock", output(plain_import), "0", 101, 0),
            ("timing failure passes alone", output(linear), "0", 0, 1),
            ("timing through a helper passes alone", output(helper), "0", 0, 1),
            ("a helper that reads no clock", output(plain_helper), "0", 101, 0),
            ("timing failure fails alone twice", output(linear), "101", 101, 2),
            ("other failure", output(plain), "0", 101, 0),
            ("timing and other failures", output(linear, plain), "0", 101, 0),
            ("binary gave no result", output(linear, result=False), "0", 101, 0),
            ("cargo counts another failed target", output(linear, targets=2), "0", 101, 0),
            ("no failed target (build error)", ["error[E0425]: cannot find value", "error: could not compile"], "0", 101, 0),
            ("doc test failure", ["     Running tests/t.rs (target/release/deps/t-0)",
                                  "test result: ok. 2 passed; 0 failed; 0 ignored;",
                                  "   Doc-tests c", "---- src/lib.rs - linear (line 3) stdout ----",
                                  "test result: FAILED. 0 passed; 1 failed; 0 ignored;",
                                  "error: 1 target failed:"], "0", 101, 0),
            ("panic outside a crate", output(("linear", "/elsewhere/t.rs:4:5")), "0", 101, 0),
            ("colored: timing failure passes alone", colored(output(linear)), "0", 0, 1),
            ("colored: timing failures pass alone", colored(output(linear, helper)), "0", 0, 2),
            ("colored: timing failure fails alone twice", colored(output(linear)), "101", 101, 2),
            ("colored: other failure", colored(output(plain)), "0", 101, 0),
            ("colored: cargo counts another failed target", colored(output(linear, targets=2)), "0", 101, 0),
            ("colored: no failed target (build error)",
             colored(["error[E0425]: cannot find value", "error: could not compile"]), "0", 101, 0),
            ("colored: doc test failure", colored(["     Running tests/t.rs (target/release/deps/t-0)",
                                                   "test result: ok. 2 passed; 0 failed; 0 ignored;",
                                                   "   Doc-tests c", "---- src/lib.rs - linear (line 3) stdout ----",
                                                   "test result: FAILED. 0 passed; 1 failed; 0 ignored;",
                                                   "error: 1 target failed:"]), "0", 101, 0),
            ("hyperlinked path", ["     \x1b]8;;file:///t.rs\x1b\\Running\x1b]8;;\x1b\\ tests/t.rs (target/release/deps/t-0)"]
             + output(linear)[2:], "0", 0, 1),
        ]
        bad, all_calls = 0, []
        for title, lines, exit_alone, want, want_calls in cases:
            (root / "exit").write_text(exit_alone)
            calls.write_text("")
            plan, _ = retry_plan(root, lines, 101)
            got = 101 if plan is None else (0 if rerun_quiet(plan) else 101)
            made = calls.read_text().splitlines()
            all_calls += made
            n = len(made)
            if (got, n) != (want, want_calls):
                print(f"selftest: {title}: exit {got} after {n} reruns, expected {want} after {want_calls}")
                bad += 1
        want_calls = {f"{crate.resolve()} --exact {n} --test-threads=1" for n in ("linear", "through_helper", "through_module", "u::through_import")}
        if not all_calls or any(c not in want_calls for c in all_calls):
            print(f"selftest: reruns {all_calls!r}, expected each one of {sorted(want_calls)!r}")
            bad += 1
        plan, reason = retry_plan(root, ["anything"], 0)
        if plan is not None or reason != "passed":
            print("selftest: a passing command was retried")
            bad += 1
    print(f"retry-timing-tests selftest: {'ok' if not bad else f'{bad} failed'}")
    return 1 if bad else 0


def rerun_quiet(plan):
    saved = sys.stdout
    try:
        sys.stdout = open(os.devnull, "w")
        return rerun(plan)
    finally:
        sys.stdout.close()
        sys.stdout = saved


def main(argv):
    if argv[1:2] == ["selftest"]:
        return selftest()
    if argv[1:3] == ["run", "--"] and len(argv) > 3:
        return run(Path.cwd(), argv[3:])
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
