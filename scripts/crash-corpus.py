#!/usr/bin/env python3
"""The adversarial crash corpus (D-016, SAF-001; lints/README.md "Crash corpus").

Generates adversarial inputs (submilli-tsc2's shapes, the 2026-10-24
research inputs and the deep shapes SAF-003 names), runs each through the
release CLI (`submilli-tsc check`) in a child process with a CPU-time and a
resident-memory limit, and compares the outcomes with lints/known-crashes.tsv.
Every shape that does not end normally must be listed there with its outcome;
the list may only shrink: a listed shape that now ends normally, or a line
that HEAD's copy lacks, fails the check.

    scripts/crash-corpus.py check [--binary PATH]   # the gate
    scripts/crash-corpus.py run [--shape NAME]...   # print outcomes only
    scripts/crash-corpus.py update                  # rewrite the list (only shrinks)
    scripts/crash-corpus.py write DIR [--shape NAME]...   # write the inputs
    scripts/crash-corpus.py selftest                # classification and comparison

Outcomes: `ok` (exit 0 or 1, within the CPU and memory limits: the check
completed, with or without errors), `unread` (exit 0 or 1 with TS6053 or a
TS5xxx option error: the CLI checked nothing), `slow` (above the slow line, instructions
on macOS and CPU seconds elsewhere, or killed at the CPU limit), `hang` (killed by the wall guard), `memory`
(resident memory above the limit), `panic` (a panic message, whatever the exit status),
`internal` (exit 3 without one), `stack-overflow` (abort after Rust's stack
overflow message), `signal-N` (any other signal) and `exit-N` (any other
exit status), `unmeasured` (macOS could not read the counters). The
evidence column is the same on every run: a panic or
overflow message, or the limit that was passed.
"""

import argparse
import ctypes
import hashlib
import json
import concurrent.futures
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KNOWN = "lints/known-crashes.tsv"
# Outcomes that only exceed a limit. A listed shape may move between them,
# or from one of them to `ok`; a move to any other outcome (a crash) is worse,
# and the list does not take it.
RESOURCE = {"slow", "memory", "hang"}
CANARY = "canary-type-error"

# Per child process (work item SAF-001 has the measures). A shape is `slow`
# above the slow line: SLOW_INSTRUCTIONS instructions retired on macOS,
# which a performance and an efficiency core count alike (CPU time differs
# up to 5.7x between them), and SLOW_SECONDS of CPU elsewhere
# (times SUBMILLI_TSC_TIME_FACTOR, which GitHub's CI sets for its slower runners).
# Normal shapes retire at most 19.4 G and slow ones at least 134 G, so the line
# sits in the widest gap, 2.6x from both sides. The child is killed at
# CPU_SECONDS (also `slow`: that limit only bounds the cost of the run, and
# lets class-chain reach the memory limit first on an efficiency core). The
# wall guard catches a child that waits instead of computing (`hang`). The
# memory limit counts resident bytes, sampled while the child runs and read
# from its rusage at the end; normal shapes peak at 232 MiB.
SLOW_SECONDS = 3.0 * max(1, int(os.environ.get("SUBMILLI_TSC_TIME_FACTOR", "1")))
SLOW_INSTRUCTIONS = 50_000_000_000
CPU_SECONDS = 40
WALL_SECONDS = 300
MEMORY_BYTES = 2 << 30
POLL_SECONDS = 0.05
ALONE_RUNS = 2
JOBS = max(1, min(4, (os.cpu_count() or 2) // 2))


def nest(prefix, open_, inner, close, suffix, depth):
    return prefix + open_ * depth + inner + close * depth + suffix


def chain(head, link, count, tail):
    return head + link * count + tail


def numbered(count, item):
    return "".join(item(index) for index in range(count))


def string_literal_union(members):
    return "type T =\n" + numbered(members, lambda i: f'  | "m{i}"\n') + ';\nconst t: T = "m0";\n'


def narrowing_chain(steps):
    text = "type U =\n" + numbered(steps, lambda i: f'  | {{ k: "k{i}"; v{i}: number }}\n')
    text += ";\nfunction f(u: U): number {\n"
    text += numbered(steps, lambda i: f'  if (u.k === "k{i}") {{\n    return u.v{i};\n  }}\n')
    return text + "  return 0;\n}\n"


def object_literal_keys(keys):
    return "const o = {\n" + numbered(keys, lambda i: f"  k{i}: {i},\n") + "};\n"


def class_chain(classes):
    text = "class C0 {\n  m0(): number {\n    return 0;\n  }\n}\n"
    return text + numbered(
        classes - 1,
        lambda i: f"class C{i + 1} extends C{i} {{\n  m{i + 1}(): number {{\n    return this.m{i}();\n  }}\n}}\n",
    )


def class_dispatch(classes, uses):
    """Reads and writes of a member of a union of `classes` classes (I-381)."""
    members = " | ".join(f"C{i}" for i in range(classes))
    return (
        numbered(classes, lambda i: f"class C{i} {{ v = {i}; k{i} = 1; }}\n")
        + f"function f(u: {members}): number {{\n  let n = 0;\n"
        + "  n += u.v; u.v = n;\n" * uses
        + "  return n;\n}\n"
    )


def object_rests(names, patterns):
    """Patterns whose rests each hold what is left of a wide object (I-545)."""
    fields = ", ".join(f"p{i}: number" for i in range(names))
    return f"function f(o: {{ {fields} }}): void {{\n" + numbered(
        patterns, lambda i: f"  const {{ p{i}, ...r{i} }} = {'o' if i == 0 else f'r{i - 1}'};\n"
    ) + "}\n"


def compared_unions(members, uses):
    """Comparisons of a union of many object types (I-771)."""
    union = " | ".join(f"{{ k: {i}; v{i}: number }}" for i in range(members))
    return f"type U = {union};\nfunction f(a: U, b: U): number {{\n  let n = 0;\n" + (
        "  if (a === b) { n++; }\n" * uses
    ) + "  return n;\n}\n"


def interface_diamonds(levels):
    """2 to the power of `levels` ways from the last interface to the first (I-902)."""
    return (
        "interface I0 { r: number }\n"
        + numbered(
            levels,
            lambda i: f"interface A{i + 1} extends I{i} {{}}\ninterface B{i + 1} extends I{i} {{}}\n"
            f"interface I{i + 1} extends A{i + 1}, B{i + 1} {{}}\n",
        )
        + "class K { o = 1; }\ndeclare function isK(x: unknown): x is K;\n"
        + f"function f(v: I{levels} | K): void {{ if (isK(v)) {{ v.o; }} }}\n"
    )


def huge_numbers():
    digits, hexa = "9" * 10_000, "f" * 10_000
    return "".join(
        [
            f"const a = {digits};\n",
            f"const b = 0.{digits}e-400;\n",
            f"const c = 1e{digits};\n",
            f"const d = 0x{hexa};\n",
            f"const e = 0b{'1' * 10_000};\n",
            f"const f = 0o{'7' * 10_000};\n",
            f"const g = {digits}n;\n",
            f"const g2 = 0x{hexa}n;\n",
            "const h = 1_000_000.000_001e1_0;\n",
            "const i = 1__0 + 1_ + 0x_1 + 0_1 + 08.5 + 09e1 + 01n + 1.5n + 1e3n;\n",
            "const j = 1e + 0x + 0b2 + 0o8 + 1..toString() + .5 + 5.;\n",
        ]
    )


LONE_SURROGATE_ESCAPES = (
    'const a = "\\uD800";\n'
    'const b = "\\uDC00\\uD800";\n'
    'const c = "\\u{D800}\\u{DFFF}";\n'
    "const d = `\\uD83E${a}\\uDD80`;\n"
    "const e = tag`\\uD800${b}\\u{DC00}`;\n"
    "type T = `\\uDBFF`;\n"
    "const f = /\\uD800/u;\n"
    "const \\uD800 = 1;\n"
    "const g\\u{DC00} = 2;\n"
    'const h = { "\\uD800": 1, ["\\uDC00"]: 2 };\n'
)

BYTE_ORDER_MARKS = (
    "const\ufeffa\ufeff=\ufeff1;\n"
    'const b = "b\ufeff\ufeff";\n'
    "// \ufeff in a comment\n"
    "const c = `c\ufeff${a}c\ufeff`;\n"
    "const d\ufeffe = 2;\n"
    "\ufeff\ufeff\ufeff\n"
)

NUL_BYTES = (
    "const a = 1;\0\n"
    'const b = "\0";\n'
    "const c = `\0${a}\0`;\n"
    "// \0 in a comment\n"
    "/* \0 */\n"
    "const d = /\0/;\n"
    "const\0e = 2;\n"
    "\0\0\0\n"
)

# Raw bytes: the CLI reads the file, so the input boundary sees them as they
# are (submilli-tsc2 could only pass their lossy decoding).
INVALID_UTF8 = (
    b"const a\xff = 1;\nconst b = \"\xc3\x28\";\n// \xe2\x82\n"
    b"const c = `\xf0\x28\x8c\xbc`;\n\xed\xa0\x80\xed\xb0\x80\nconst d = 2;\xc0\xaf\n"
)

# A UTF-16 file (the pin's reader decodes a UTF-16 byte order mark) whose
# string holds a lone high surrogate and whose identifier a lone low one.
UTF16_LONE_SURROGATE = (
    b"\xff\xfe"
    + 'const a = "'.encode("utf-16-le")
    + b"\x00\xd8"
    + '";\nconst b'.encode("utf-16-le")
    + b"\x00\xdc"
    + " = 1;\n".encode("utf-16-le")
)

MALFORMED_REGEXES = (
    "const a = /(/;\n"
    "const b = /[/;\n"
    "const c = /a/gg;\n"
    "const d = /\\u{110000}/u;\n"
    "const e = /(?<n>a)(?<n>b)/;\n"
    "const f = /[a-/v;\n"
    "const g = /a{2,1}/;\n"
    "const h = /\\p{Nope}/u;\n"
    "const i = /(?<=a/;\n"
    "const j = /abc\n"
    "const k = 1 / 2 / /3/ / 4;\n"
    "const l = /[\\]/;\n"
    "const m = /a/xyz;\n"
    "const n = /((((((((((a))))))))))\\11/;\n"
)

UNTERMINATED_TEMPLATE = "const a = `abc ${ x ${ `def ${ y\nconst b = `${`${`${`\nconst c = tag`\\u{` + `\\x` + `${\n"

SELF_REFERENCE = (
    "type A = A;\n"
    "type B<T> = B<B<T>>;\n"
    'type C = { c: C }["c"];\n'
    "interface I extends I {}\n"
    "interface J extends K {}\n"
    "interface K extends J {}\n"
    "class D extends D {}\n"
    "let x = x;\n"
    "const f = (): typeof f => f;\n"
    "const g = () => g();\n"
    "type E = typeof e;\n"
    "const e: E = e;\n"
)

EXCLUDED_SYNTAX = (
    "enum E { A, B = A + 1 }\n"
    "namespace N { export const n = 1; }\n"
    "declare global { interface Window {} }\n"
    "@decorator class C { @field f = 1; m(@param p: number) {} }\n"
    'import fs = require("fs");\n'
    'const r = require("r");\n'
    "export = N;\n"
    "var v = 1;\n"
    "delete v;\n"
    "function* gen() { yield 1; yield* gen(); }\n"
    "async function af() { await 1; for await (const x of gen()) {} }\n"
    "async function* ag() { yield 1; }\n"
    "{ using r = resource(); }\n"
    "async function au() { await using r = resource(); }\n"
    "function over(a: string): void;\n"
    "function over(a: number): void;\n"
    "function over(a: unknown) {}\n"
    "interface S { [k: symbol]: number; [t: `x${string}`]: number }\n"
    "const sym = Symbol();\n"
    'eval("1");\n'
    'import("./m");\n'
    "let j: ?number;\n"
)


def single(text):
    return {"input.ts": text.encode() if isinstance(text, str) else text}


def fx_colliding_specifiers(count):
    """`count` relative module specifiers whose rustc-hash 2.1.2 `str` hashes
    (FxHasher: `hash_bytes`, then 0xff) are all equal, whatever the text
    hashed before them (SAF-017, D-080). A 16-byte chunk whose low word
    equals the running `s0` gives `multiply_mix(0, _) == 0` for any high
    word, so its 8 high bytes are free; the chunk before it is chosen so that
    `s0` there is 8 bytes a specifier may hold. Before SAF-017 the resolver's
    and the program's maps of module names were Fx maps, so each insert
    probed every earlier name."""
    mask = (1 << 64) - 1
    seed1, seed2, ptz = 0x243F6A8885A308D3, 0x13198A2E03707344, 0xA4093822299F31D0

    def mix(x, y):
        full = x * y
        return (full & mask) ^ ((full >> 64) & mask)

    def word(chunk):
        return int.from_bytes(chunk, "little")

    allowed = set(b"abcdefghijklmnopqrstuvwxyz0123456789_-.~+=,;!@#$%^&()[]{}")
    letters = b"abcdefghijklmnopqrstuvwxyz0123456789"
    head = b"./" + b"p" * 14  # one 16-byte chunk
    counter = 0
    while True:  # the chunk whose output becomes `s0` two chunks on
        counter += 1
        first = bytes(letters[(counter >> (5 * i)) % len(letters)] for i in range(16))
        s0, s1 = seed1, seed2
        for start in (0, 16):
            chunk = (head + first)[start : start + 16]
            s0, s1 = s1, mix(s0 ^ word(chunk[:8]), ptz ^ word(chunk[8:]))
        low = s1.to_bytes(8, "little")
        if all(c in allowed for c in low):
            break
    names = []
    for i in range(count):
        free = bytes(letters[(i // len(letters) ** k) % len(letters)] for k in range(8))
        names.append((head + first + b"b" * 16 + low + free + b"_" * 17).decode())
    return names


def shapes():
    """Every shape: name to {file name: bytes}. Sizes are the sources'."""
    table = {
        # submilli-tsc2 crates/conformance/src/adversarial.rs (from the
        # 2026-10-24 research note, section 5, at its sizes).
        "deep-parentheses": single(nest("x = ", "(", "1", ")", ";\n", 20_000)),
        "deep-arrays": single(nest("x = ", "[", "1", "]", ";\n", 20_000)),
        "deep-array-literal-8000": single(nest("x = ", "[", "", "]", ";\n", 8_000)),
        "deep-array-type": single(nest("type T = ", "Array<", "number", ">", ";\n", 5_000)),
        "deep-if": single(nest("", "if (a) {\n", "f();\n", "}\n", "", 5_000)),
        "deep-functions": single(nest("", "function f() {\n", "", "}\n", "", 5_000)),
        "plus-chain": single(chain("x = a", " + a", 50_000, ";\n")),
        "optional-chain-2000": single(chain("x = a", "?.a", 2_000, ";\n")),
        "logical-chain-20000": single(chain("x = a", " && a", 20_000, ";\n")),
        "optional-chain-8000": single(chain("x = a", "?.a", 8_000, ";\n")),
        "string-literal-union": single(string_literal_union(20_000)),
        "narrowing-chain": single(narrowing_chain(3_000)),
        "object-literal-keys": single(object_literal_keys(100_000)),
        "class-chain": single(class_chain(3_000)),
        "long-identifier": single(f"const {'a' * (1 << 20)} = 1;\n"),
        "long-string": single('const s = "' + "ab\\n" * ((2 << 20) // 4) + '";\n'),
        "long-comment": single(f"/* {'* / ' * ((2 << 20) // 8)} */\nconst x = 1;\n// {'/' * ((2 << 20) // 2)}\n"),
        "many-diagnostics": single(")" * 2_000),
        "lone-surrogate-escapes": single(LONE_SURROGATE_ESCAPES),
        "byte-order-marks": single(BYTE_ORDER_MARKS),
        "nul-bytes": single(NUL_BYTES),
        "invalid-utf8": single(INVALID_UTF8),
        "huge-numbers": single(huge_numbers()),
        "bigint-at-bound": single(f"const n = 0b{'1' * (1 << 16)}n;\n"),
        "bigint-past-bound": single(f"const n = 0b{'1' * ((1 << 16) + 1)}n;\n"),
        "malformed-regexes": single(MALFORMED_REGEXES),
        "unterminated-template": single(UNTERMINATED_TEMPLATE),
        "self-reference": single(SELF_REFERENCE),
        "excluded-syntax": single(EXCLUDED_SYNTAX),
        "excluded-syntax-script": single("with (a) {\n  b;\n}\n"),
        "documentation-capability-bindings": single(
            "/** @capability c {\n" + "a,\n" * 20_000 + "}\n */\nfunction f() {}\n"
        ),
        "import-cycle": {
            "a.ts": b'import { b } from "./b";\nexport const a = () => b();\n',
            "b.ts": b'import { c } from "./c";\nexport const b = () => c();\n',
            "c.ts": b'import { a } from "./a";\nexport const c = () => a();\n',
        },
        # The 2026-10-24 research note's scaling series (section 5): the
        # cubic nested array literal and optional chain at every size it
        # measured (8,000 above).
        "deep-array-literal-1000": single(nest("x = ", "[", "", "]", ";\n", 1_000)),
        "deep-array-literal-2000": single(nest("x = ", "[", "", "]", ";\n", 2_000)),
        "deep-array-literal-4000": single(nest("x = ", "[", "", "]", ";\n", 4_000)),
        "optional-chain-1000": single(chain("x = a", "?.a", 1_000, ";\n")),
        "optional-chain-4000": single(chain("x = a", "?.a", 4_000, ";\n")),
        # SAF-003's named shapes (docs/plan.md): 20,000 deep.
        "deep-arrows": single(nest("x = ", "() => ", "1", "", ";\n", 20_000)),
        "deep-type-literals": single(nest("type T = ", "{ a: ", "number", " }", ";\n", 20_000)),
        "deep-conditional-types": single(nest("type T<X> = ", "X extends 0 ? ", "1", " : 0", ";\n", 20_000)),
        "utf16-lone-surrogate": single(UTF16_LONE_SURROGATE),
        # SAF-003's other bounds (D-070): the regular-expression nesting the
        # checker's grammar check scans, a JSDoc type the parser reads at once
        # (a `@see` tag), and the binary operator the parser nests on.
        "deep-regex-groups": single("const r = /" + "(" * 100_000 + "a" + ")" * 100_000 + "/;\n"),
        "deep-jsdoc-types": single(nest("/** @see x\n * @type {", "{a: ", "number", "}", "} */\nlet x;\n", 20_000)),
        "exponent-chain": single(chain("x = a", " ** a", 20_000, ";\n")),
        # Words that the module-reference walk visits after a parse that met
        # the nesting limit (SAF-003 review): the walk is skipped there.
        "import-words-after-limit": single("x = import(" + "(" * 5_000 + "a;\n" + "import;\n" * 200_000),
        # Chains the parser builds in loops, which the binder's depth bound
        # and its work allowance stop (SAF-005, D-072).
        "member-chain-200000": single(chain("x = a", ".a", 200_000, ";\n")),
        "or-condition-chain-200000": single(chain("if (a", " || a", 200_000, ") {}\n")),
        # The binder's other scans that its work allowance stops (D-072).
        "switch-cases-50000": single(
            "switch (a) {\n" + numbered(50_000, lambda i: f"case {i}: y = {i}; break;\n") + "}\n"
        ),
        "redeclarations-200000": single("var x;\n" * 200_000),
        "conflicting-declarations-3000": single("var x;\n" * 3_000 + "let x;\n" * 3_000),
        "pattern-parameters-100000": single(
            "function f(" + ", ".join(f"[a{i}]" for i in range(100_000)) + ") {}\n"
        ),
        "type-query-names": single(numbered(125, lambda i: f"let y{i}: typeof a" + ".a" * 4_000 + ";\n")),
        "deep-pattern-elements": single(
            "var " + "[" * 1_900 + ", ".join(f"a{i}" for i in range(300_000)) + "]" * 1_900 + " = x;\n"
        ),
        "strict-words-in-deep-blocks": single("export {};" + "{" * 3_000 + "implements;\n" * 300_000 + "}" * 3_000),
        "nested-namespace-bodies": single(
            "namespace a {" * 2_000 + numbered(200_000, lambda i: f"type T{i} = 1;\n") + "}" * 2_000
        ),
        "deep-destructuring-defaults": single("[" * 1_500 + ", ".join(["x = 1"] * 200_000) + "]" * 1_500 + " = y;\n"),
        "private-names-in-a-chain": single("x = x" + " + ({#a: 0})" * 100_000 + ";\n"),
        "entity-name-element-arguments": single("x = y" + ("[a" + ".a" * 120 + "]") * 8_000 + ";\n"),
        "conflicts-with-long-names": single(
            ("var " + "a" * 2_000 + ";\n") * 1_000 + ("let " + "a" * 2_000 + ";\n") * 1_000
        ),
        "default-export-conflicts": single(
            "export default function f() {}\n" * 100 + "export default class {}\n" * 11_000
        ),
        "default-export-trivia": single(
            "export default function f() {}\n" * 10_000 + (" " * 1_000_000 + "export default class {}\n") * 2
        ),
        "deferred-expandos": single("function f() {}\n" + "f.a = 1;\n" * 500_000),
        "namespace-stack-copies": single(
            "namespace a.a {" + "namespace a {" * 2_046 + "module b {}\n" * 400_000 + "}" * 2_047
        ),
        "export-specifiers-in-a-namespace": single(
            "namespace N {\nexport { "
            + ", ".join(f"T as X{i}" for i in range(20_000))
            + " };\ntype T = 1;\nvar "
            + ", ".join(f"a{i}" for i in range(20_000))
            + ";\n}\n"
        ),
        "call-chain-200000": single(chain("x = a", "()", 200_000, ";\n")),
        "array-type-chain-200000": single(chain("let x: A", "[]", 200_000, ";\n")),
        # SAF-006's bounds (D-075): a package.json `imports` target that names
        # itself (I-014, which overflowed the stack) and a chain of them past
        # the module resolution depth; a long chain of files that import
        # each other, which the loader walks with a work stack; many
        # diagnostics on one long line, whose columns walk the line (I-022).
        "package-imports-cycle": {
            "a.ts": b'import { v } from "#a";\n',
            "package.json": b'{"name": "p", "imports": {"#a": "#a"}}\n',
        },
        "package-imports-chain-400": {
            "a.ts": b'import { v } from "#a0";\n',
            "package.json": (
                '{"name": "p", "imports": {'
                + ", ".join(f'"#a{i}": "#a{i + 1}"' for i in range(400))
                + "}}\n"
            ).encode(),
        },
        "package-imports-fan-out-40": {
            "a.ts": b'import { v } from "#a0";\nexport {};\n',
            "package.json": (
                '{"name": "p", "imports": {'
                + ", ".join(f'"#a{i}": ["#a{i + 1}", "#a{i + 1}"]' for i in range(40))
                + ', "#a40": "./missing.js"}}\n'
            ).encode(),
        },
        "package-imports-pattern-fan-out": {
            "a.ts": b'import { v } from "#a";\nexport {};\n',
            "package.json": (
                '{"name": "p", "imports": {"#a*": ["#a*x", "#a*x"], "#a'
                + "x" * 17
                + '*": "./missing.js", '
                + ", ".join(f'"#b{i:06}/*": "./x.js"' for i in range(5_000))
                + "}}\n"
            ).encode(),
        },
        # D-076: each resolution that the fan-out starts is as costly as any:
        # one that walks 300 directories up, and one that reaches a package
        # with 2,000 `typesVersions` patterns.
        "package-imports-fan-out-deep-directory": {
            "d/" * 300 + "a.ts": b'import { v } from "#a0";\nexport {};\n',
            "d/" * 300 + "package.json": (
                '{"name": "p", "imports": {'
                + ", ".join(f'"#a{i}": ["#a{i + 1}", "#a{i + 1}"]' for i in range(40))
                + ', "#a40": "./missing.js"}}\n'
            ).encode(),
        },
        "package-imports-fan-out-types-versions": {
            "a.ts": b'import { v } from "#a0";\nexport {};\n',
            "package.json": (
                '{"name": "p", "imports": {'
                + ", ".join(f'"#a{i}": ["#a{i + 1}", "#a{i + 1}"]' for i in range(40))
                + ', "#a40": "pkg/sub"}}\n'
            ).encode(),
            "node_modules/pkg/package.json": json.dumps(
                {"name": "pkg", "typesVersions": {"*": {f"k{i:06}/*": [f"./x{i}/*"] for i in range(2_000)}}}
            ).encode(),
        },
        # D-076: a pattern target puts the subpath at each star; names that
        # doubled at each step and a target of 20,000 stars.
        "package-imports-doubling-names": {
            "a.ts": b'import { v } from "#k0/xxxxxxxxxx";\nexport {};\n',
            "package.json": (
                '{"name": "p", "imports": {'
                + ", ".join(f'"#k{i}/*": "#k{i + 1}/**"' for i in range(31))
                + ', "#k31/*": "./missing/*.js"}}\n'
            ).encode(),
        },
        "package-imports-many-stars": {
            "a.ts": ('import { v } from "#a/' + "x" * 20_000 + '";\nexport {};\n').encode(),
            "package.json": ('{"name": "p", "imports": {"#a/*": "./' + "*" * 20_000 + '.js"}}\n').encode(),
        },
        # D-076 (review round 5): an array of 30,000 `exports` targets, each
        # making and probing a 30,000-byte name, through 32 `imports` targets;
        # and 8,000 diagnostics below 512,000 blank lines, each walking back to
        # a comment directive.
        "package-exports-array-of-targets": {
            "a.ts": ('import { v } from "#x/' + "y" * 30_000 + '";\nexport {};\n').encode(),
            "package.json": ('{"imports": {"#x/*": [' + ", ".join(['"p/*"'] * 32) + "]}}\n").encode(),
            "node_modules/p/package.json": (
                '{"name": "p", "exports": {"./*": [' + ", ".join(['"./*"'] * 30_000) + "]}}\n"
            ).encode(),
        },
        # Each typesVersions substitution loads the package's directory,
        # which tries every substitution again (review round 6).
        "package-types-versions-fan-out": {
            "a.ts": ('import "pkg/' + "n" * 100 + '";\nexport {};\n').encode(),
            "node_modules/pkg/package.json": json.dumps(
                {"name": "pkg", "version": "1.0.0", "typesVersions": {"*": {"*": ["*"] * 20_000}}}
            ).encode(),
        },
        # Empty substitutions of an exact key: empty names that each load the
        # package's directory, which tries them all again (review round 8).
        "package-types-versions-empty-substitutions": {
            "a.ts": b'import "pkg/index";\nexport {};\n',
            "node_modules/pkg/package.json": json.dumps(
                {"name": "pkg", "version": "1.0.0", "typesVersions": {"*": {"index": [""] * 4_000}}}
            ).encode(),
        },
        # Each load of the package's directory builds and scans its whole
        # typesVersions table again: 5,000 substitutions beside 160,000
        # other keys (review round 9).
        "package-types-versions-large-table": {
            "a.ts": b'import "pkg/x/foo";\nexport {};\n',
            "node_modules/pkg/package.json": json.dumps(
                {
                    "name": "pkg",
                    "version": "1.0.0",
                    "typesVersions": {"*": {"x/*": [""] * 5_000, **{f"k{k}/*": [] for k in range(160_000)}}},
                }
            ).encode(),
        },
        # One resolution walks the node_modules of 100 ancestors; in each a
        # failing `exports` target and a `typesVersions` fan-out of @types
        # (review round 7).
        "package-names-across-ancestors": {
            **{
                "d/" * level + name: content
                for level in range(101)
                for name, content in [
                    ("node_modules/pkg/package.json", b'{"name": "pkg", "exports": {"./*": "./missing/*"}}'),
                    (
                        "node_modules/@types/pkg/package.json",
                        json.dumps(
                            {"name": "@types/pkg", "version": "1.0.0", "typesVersions": {"*": {"*": ["*"] * 95}}}
                        ).encode(),
                    ),
                ]
            },
            "a.ts": ('import "./' + "d/" * 100 + 'b";\nexport {};\n').encode(),
            "d/" * 100 + "b.ts": ('import "pkg/' + "n" * 100 + '";\nexport {};\n').encode(),
        },
        # SAF-016: a package.json value nested just below the JSON decoder's
        # 10,000 levels, arrays and objects, which the unmarshalers of the
        # loader read recursively (D-079).
        "package-json-deep-nesting": {
            "a.ts": b'import { v } from "#a";\nimport { w } from "#b";\nexport {};\n',
            "package.json": (
                '{"name": "p", "imports": {"#a": '
                + "[" * 9_998
                + '"./a.ts"'
                + "]" * 9_998
                + ', "#b": '
                + '{"x": ' * 9_997
                + '"./a.ts"'
                + "}" * 9_997
                + "}}\n"
            ).encode(),
        },
        # Each casing of a file's name copies and explains every reason the
        # file is included (review round 6; a file system that ignores
        # casing loads one file through 4,000 names).
        "file-name-casings-4000": {
            "a.ts": (
                "".join(
                    'import "./'
                    + "".join(c.upper() if (i >> bit) & 1 else c for bit, c in enumerate("abcdefghijklmnopqrst"))
                    + '";\n'
                    for i in range(4_000)
                )
                + "export {};\n"
            ).encode(),
            "abcdefghijklmnopqrst.ts": b"export {};\n",
        },
        # SAF-017: 24,000 imports of module names of one Fx hash (D-080);
        # 107 G instructions at the base, where the per-file resolution
        # map and the resolver's cache hashed module names with Fx.
        "fx-colliding-import-specifiers": single(
            "".join(f'import "{name}";\n' for name in fx_colliding_specifiers(24_000)) + "export {};\n"
        ),
        "diagnostics-below-blank-lines": single(
            "export {};\n" + "\n" * 512_000 + "y;" * 8_000 + "\n// @ts-expect-error\nlet z: number = 1;\n"
        ),
        "file-import-chain-5000": {
            f"f{i}.ts": (f'import "./f{i + 1}";\nexport const v{i} = 1;\n' if i < 4_999 else "export {};\n").encode()
            for i in range(5_000)
        },
        "diagnostics-on-a-long-line": single("export {};" + "y;" * 300_000),
        # What no bound but the program's work or memory ends (HRD-002): a few
        # lines each, or types written out at each use.
        "class-dispatch": single(class_dispatch(300, 300)),
        "object-rests": single(object_rests(700, 600)),
        "compared-unions": single(compared_unions(1_000, 1_000)),
        "interface-diamonds": single(interface_diamonds(60)),
        "member-chain-condition": single("declare const a: any;\nif (" + "a" + ".b" * 1_500 + ") {}\n"),
        "nested-object-literals": single(nest("const v = ", "{ a: ", "1", " }", ";\n", 450)),
        "nested-arrows": single(nest("const v = ", "() => (", "1", ")", ";\n", 450)),
        "nested-loop-comparisons": single(
            "function f(c: boolean, a: string | number, b: number | boolean): void {\n"
            + "while (c) { if (a === b) " * 40
            + "c = a === b;"
            + " }" * 40
            + "\n}\n"
        ),
        "aliases-that-spread-each-other": single(
            "type A<T> = [...C<[T]>[number][]] | (Nope extends [] ? {} : { [K in keyof T]: B<T> }) | [...A<T>[number][]];\n"
            "type B<T> = readonly [...C<T>[number][]] | { [K in T]: A<[]> } | [...C<T & 1>[number][]];\n"
            "type C<T> = [...A<{q:T}>[number][]] | (Nope extends T ? B<[T]> : {z: 1});\n"
        ),
        "default-of-itself-through-a-call": single(
            "function id<T>(x: T): T { return x; }\nfunction f() { let b; [{ x: b } = {}] = id(b); }\n"
        ),
        "class-default-of-itself": single(
            "interface I { <T extends D = D>(): void }\n"
            "class D<T = 1> { set g(v: { [k in keyof typeof v] }) {} }\n"
            "const o = { a() { return (p: D) => 1; } };\n"
        ),
        "conditional-over-its-own-keys": single(
            "type Self<T> = T extends object ? { [K in keyof Self<T>]: 1 } : never;\n"
        ),
        "conditional-of-a-growing-argument": single(
            'type Box<T> = { b: T };\ntype F<T> = T extends string ? "q" : F<T & Box<T>>;\n'
            'export const f = <T>(s: { a: number }, k: F<T>) => ({ ...s, [k]: "x" });\n'
        ),
        # Texts and entries that the meter counted nothing for (HRD-002's review):
        # an enum's constants, each twice the last; a literal that each of 24
        # speculations reads again; the names that each module's star gives the
        # next; a name as long as the file, misspelled; and an enum that asks
        # for each constant twice.
        "enum-text-doubled": single(
            'enum E { A0 = "abcdefgh", ' + "".join(f"A{i} = `${{A{i - 1}}}${{A{i - 1}}}`, " for i in range(1, 40)) + "}\n"
        ),
        "literal-read-by-each-speculation": single(
            "type V = " + "(1 extends (infer U extends " * 24 + '"' + "a" * 100_000 + '"' + " ? 1 : 2) ? 1 : 2)" * 24 + ";\n"
        ),
        "star-export-chain": {
            f"m{i}.ts": ((f'export * from "./m{i - 1}";\n' if i else "") + f"export const c{i} = {i};\n").encode()
            for i in range(2_400)
        },
        "misspelled-long-name": single("const " + "a" * 80_000 + "b = 1;\n" + "a" * 80_000 + "c;\n"),
        "constants-asked-for-twice": single(
            "const c0 = 1;\n" + "".join(f"const c{i} = c{i - 1} + c{i - 1};\n" for i in range(1, 60)) + "enum E { A = c59 }\n"
        ),
        # Each pair of a key's and a value's candidates is a map that satisfies the
        # interface, which the test holds (I-4019).
        "maps-of-object-candidates": single(
            "interface Store { readonly size: number; has(k: never): boolean; get(k: never): unknown; forEach(f: (v: "
            + " | ".join(f"{{ a{i}: number }}" for i in range(600)) + ") => void): void }\n"
            "function f(s: Store): void { s; }\n"
        ),
        "variables-assigned-in-turn": single(
            "export function g(x: string | undefined, y: string | undefined) {\n"
            'if (x === undefined) { const t = x ? (x ?? "q") : "r"; }\nconst f = () => {\n' + "x = y; y = x;\n" * 12_000 + "};\nreturn f; }\n"
        ),
        # Proves the run checked its input: it must end `ok` with TS2322.
        CANARY: single('const x: number = "s";\n'),
    }
    return dict(sorted(table.items()))


def write_shape(directory, files):
    directory.mkdir(parents=True, exist_ok=True)
    paths = []
    for name, content in files.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        paths.append(path)
    return paths


class RUsageInfoV4(ctypes.Structure):
    """macOS `rusage_info_v4` (<sys/resource.h>), read with proc_pid_rusage."""

    _fields_ = [("ri_uuid", ctypes.c_uint8 * 16)] + [
        (name, ctypes.c_uint64)
        for name in (
            "ri_user_time ri_system_time ri_pkg_idle_wkups ri_interrupt_wkups ri_pageins ri_wired_size "
            "ri_resident_size ri_phys_footprint ri_proc_start_abstime ri_proc_exit_abstime "
            "ri_child_user_time ri_child_system_time ri_child_pkg_idle_wkups ri_child_interrupt_wkups "
            "ri_child_pageins ri_child_elapsed_abstime ri_diskio_bytesread ri_diskio_byteswritten "
            "ri_cpu_time_qos_default ri_cpu_time_qos_maintenance ri_cpu_time_qos_background "
            "ri_cpu_time_qos_utility ri_cpu_time_qos_legacy ri_cpu_time_qos_user_initiated "
            "ri_cpu_time_qos_user_interactive ri_billed_system_time ri_serviced_system_time "
            "ri_logical_writes ri_lifetime_max_phys_footprint ri_instructions ri_cycles ri_billed_energy "
            "ri_serviced_energy ri_interval_max_phys_footprint ri_runnable_time"
        ).split()
    ]


LIBPROC = ctypes.CDLL("/usr/lib/libproc.dylib") if sys.platform == "darwin" else None


def process_info(pid):
    """macOS: the child's resource info, also once it has exited and is not
    yet reaped (`ri_proc_exit_abstime` set); None elsewhere or on failure."""
    if LIBPROC is None:
        return None
    info = RUsageInfoV4()
    return info if LIBPROC.proc_pid_rusage(pid, 4, ctypes.byref(info)) == 0 else None


def resident_bytes(pid):
    """The child's resident set size now, or 0 when it cannot be read."""
    process = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True)
    text = process.stdout.strip()
    return int(text) * 1024 if text.isdigit() else 0


def max_rss_bytes(usage):
    # ru_maxrss is bytes on macOS and KiB on Linux.
    return usage.ru_maxrss if sys.platform == "darwin" else usage.ru_maxrss * 1024


def run_shape(binary, directory, name, files):
    paths = write_shape(directory / name, files)
    stderr_path = directory / f"{name}.stderr"
    stdout_path = directory / f"{name}.stdout"
    started = time.monotonic()
    peak = 0
    killed = None
    with open(stderr_path, "wb") as stderr, open(stdout_path, "wb") as stdout:
        # The shell sets the CPU limit and becomes the CLI (`exec`), so the
        # pid is the CLI's; a preexec_fn is not safe beside the pool's threads.
        # Soft before hard (macOS refuses a hard limit below the soft one);
        # a failure exits 125, which no outcome takes for `ok`.
        limits = f"ulimit -S -t {CPU_SECONDS} && ulimit -H -t {CPU_SECONDS + 5} || exit 125; exec \"$@\""
        child = subprocess.Popen(
            # A shape's `.json` files are read through resolution, not roots.
            ["/bin/sh", "-c", limits, "sh", str(binary), "check",
             *[str(p.relative_to(directory / name)) for p in paths if not p.name.endswith(".json")]],
            cwd=directory / name,
            stdout=stdout,
            stderr=stderr,
        )
        instructions, reaped = None, False
        while True:
            # On macOS read the counters before reaping: the exited child
            # still answers, with its final instruction count.
            info = process_info(child.pid)
            if info is not None:
                instructions = info.ri_instructions
                if info.ri_proc_exit_abstime:
                    break
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            if pid:
                reaped = True
                break
            peak = max(peak, resident_bytes(child.pid))
            if killed is None and peak > MEMORY_BYTES:
                killed = "memory"
                child.kill()
            elif killed is None and time.monotonic() - started > WALL_SECONDS:
                killed = "hang"
                child.kill()
            time.sleep(POLL_SECONDS)
    if not reaped:
        _pid, status, usage = os.wait4(child.pid, 0)
    child.returncode = 0  # reaped by wait4
    seconds = usage.ru_utime + usage.ru_stime
    peak = max(peak, max_rss_bytes(usage))
    text = stderr_path.read_text(errors="replace")
    output = stdout_path.read_text(errors="replace")
    if LIBPROC is not None and instructions is None:
        return {"shape": name, "outcome": "unmeasured", "evidence": "proc_pid_rusage failed", "cpu": seconds,
                "rss": peak, "codes": set(), "instructions": 0, "digest": digest(files)}
    outcome, evidence = classify(status, killed, seconds, peak, text, output, instructions)
    # The CLI's text renderer (`error[TS2322]: …`, DIA-001); the pin's form
    # (`error TS2322: …`, `--pin`) is read too.
    codes = set(re.findall(r"error(?:\[TS| TS)([0-9]+)\]?:", output))
    return {"shape": name, "outcome": outcome, "evidence": evidence, "cpu": seconds, "rss": peak, "codes": codes,
            "instructions": instructions or 0, "digest": digest(files)}


def digest(files):
    """A shape's input, pinned: a listed shape keeps it."""
    hasher = hashlib.sha256()
    for name in sorted(files):
        hasher.update(name.encode() + b"\0" + files[name] + b"\0")
    return hasher.hexdigest()[:16]


def first_line(text, needle):
    for line in text.splitlines():
        if needle in line:
            return line.strip()[:160]
    return ""


def too_slow(seconds, instructions):
    """Above the slow line: instructions on macOS (the same on a performance
    or an efficiency core), CPU seconds elsewhere."""
    if instructions is not None:
        return instructions > SLOW_INSTRUCTIONS
    return seconds > SLOW_SECONDS


def classify(status, killed, seconds, peak, stderr, stdout="", instructions=None):
    if killed == "memory" or peak > MEMORY_BYTES:
        return "memory", f"resident memory above {MEMORY_BYTES >> 20} MiB"
    if killed == "hang":
        return "hang", f"killed by the {WALL_SECONDS} s wall guard"
    if os.WIFSIGNALED(status):
        number = os.WTERMSIG(status)
        if "has overflowed its stack" in stderr:
            return "stack-overflow", first_line(stderr, "has overflowed its stack")
        # Only the soft CPU limit raises SIGXCPU: the usage Linux reports for
        # the child may be just under the limit it stopped at (D-1016).
        if number == signal.SIGXCPU or (number == signal.SIGKILL and seconds >= CPU_SECONDS):
            return "slow", "above the slow line"
        return f"signal-{number}", first_line(stderr, "") or f"signal {number}"
    # A caught panic is a failure whatever the exit status (AGENTS.md).
    if "panicked at" in stderr:
        return "panic", first_line(stderr, "panicked at")
    code = os.WEXITSTATUS(status)
    if code == 3:
        return "internal", first_line(stderr, "submilli-tsc:")
    if code not in (0, 1):
        return f"exit-{code}", first_line(stderr, "")
    # A missing root file (TS6053) or an option error (TS5xxx) means the
    # CLI checked nothing, which must not pass for `ok`.
    unread = re.search(r"^.*error(?:\[TS| TS)(?:6053|5[0-9]{3})\]?:.*$", stdout, re.M)
    if unread:
        return "unread", unread.group(0).strip()[:160]
    if too_slow(seconds, instructions):
        return "slow", "above the slow line"
    return "ok", ""


def run_all(binary, names):
    table = shapes()
    unknown = [n for n in names if n not in table]
    if unknown:
        raise SystemExit(f"unknown shape(s): {', '.join(unknown)}")
    selected = {n: table[n] for n in (names or table)}
    with tempfile.TemporaryDirectory(prefix="crash-corpus-") as scratch:
        with concurrent.futures.ThreadPoolExecutor(max_workers=JOBS) as pool:
            futures = [pool.submit(run_shape, binary, Path(scratch), n, f) for n, f in selected.items()]
            results = [f.result() for f in futures]
        results = [
            settled(result, lambda name, attempt: run_shape(
                binary, Path(scratch) / f"alone-{attempt}", name, selected[name]))
            for result in results
        ]
    return sorted(results, key=lambda r: r["shape"])


def settled(result, run_alone):
    """`result`, or what the shape gives alone where it was `slow` and ended by
    itself: what runs beside a shape only adds to its CPU seconds (D-2119, as
    D-870 has it of the timing tests). One that is slow each time is slow."""
    for attempt in range(ALONE_RUNS):
        if result["outcome"] != "slow" or result["cpu"] >= CPU_SECONDS * 0.9:
            break
        print(f"{result['shape']}: slow at {result['cpu']:.2f} s of CPU, run again alone")
        result = run_alone(result["shape"], attempt)
    return result


def read_known(text):
    known = {}
    for number, line in enumerate(text.splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        cells = line.split("\t")
        if len(cells) != 4:
            raise ValueError(f"{KNOWN}:{number}: expected shape, outcome, digest, evidence: {line!r}")
        known[cells[0]] = (cells[1], cells[3], cells[2])
    return known


def write_known(results):
    lines = [
        "# Shapes of the crash corpus (scripts/crash-corpus.py) that do not end",
        "# normally today, with their outcome and the first line of evidence. The",
        "# list may only shrink: a fixed shape leaves it in the change that fixes it.",
        "# The digest pins the shape's input (scripts/crash-corpus.py digest).",
        "# shape\toutcome\tdigest\tevidence",
    ]
    for result in results:
        if result["outcome"] != "ok":
            evidence = result["evidence"].replace(chr(9), " ")
            lines.append(f"{result['shape']}\t{result['outcome']}\t{result['digest']}\t{evidence}")
    return "\n".join(lines) + "\n"


def git(*args):
    process = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    if process.returncode != 0:
        raise SystemExit(f"cannot read HEAD: git {' '.join(args)}: {process.stderr.strip()[:300]}")
    return process.stdout


def committed_known():
    """HEAD's list, or None when HEAD has none. Any git failure stops the run."""
    if not git("ls-tree", "--name-only", "HEAD", "--", KNOWN).strip():
        return None
    return git("show", f"HEAD:{KNOWN}")


def binary_path():
    """The release CLI in cargo's target directory (CARGO_TARGET_DIR and the
    configuration included)."""
    process = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    return Path(json.loads(process.stdout)["target_directory"]) / "release" / "submilli-tsc"


def worse(results, committed):
    """Shapes the list cannot take: a crash HEAD does not list, or a listed
    resource outcome that became a crash."""
    found = []
    for result in results:
        shape, outcome = result["shape"], result["outcome"]
        if outcome == "ok" or committed is None:
            continue
        if shape not in committed:
            found.append(f"{shape}: {outcome}, not listed at HEAD")
        elif committed[shape][0] in RESOURCE and outcome not in RESOURCE:
            found.append(f"{shape}: {outcome}, worse than {committed[shape][0]} at HEAD")
    return found


def canary_problems(results, complete=True):
    """The canary ended `ok` with TS2322; a complete run must have run it."""
    for result in results:
        if result["shape"] == CANARY:
            if result["outcome"] != "ok" or "2322" not in result["codes"]:
                return [f"{CANARY}: {result['outcome']} without TS2322: the CLI checked nothing"]
            return []
    return [f"{CANARY}: not run; a complete run proves with it that the CLI checked its input"] if complete else []


def compare(results, known, committed, complete=True):
    """Problems of a run against the list and HEAD's list; `complete` when
    the run had every shape."""
    problems = []
    measured = {r["shape"]: r for r in results}
    for shape, (outcome, _evidence, pinned) in (committed or {}).items():
        if shape in measured and measured[shape]["digest"] != pinned:
            problems.append(f"{shape}: its input changed since HEAD listed it ({outcome}); a listed shape keeps its input")
        elif complete and shape not in measured:
            problems.append(f"{shape}: listed at HEAD but no longer a shape; it leaves the list only by ending ok")
    for shape, result in measured.items():
        outcome = result["outcome"]
        if outcome == "ok":
            if shape in known:
                problems.append(f"{shape}: now ends normally; remove it from {KNOWN} (it only shrinks)")
        elif shape not in known:
            problems.append(f"{shape}: {outcome} ({result['evidence']}), not in {KNOWN}: a new crash")
        elif known[shape][0] != outcome:
            problems.append(f"{shape}: {outcome}, {KNOWN} says {known[shape][0]} (run update)")
    for line in worse(results, committed):
        if "worse than" in line:
            problems.append(f"{line}; the list only shrinks")
    for shape in known:
        if shape not in measured:
            problems.append(f"{shape}: in {KNOWN} but not a shape of the corpus")
        elif committed is not None and shape not in committed:
            problems.append(f"{shape}: added to {KNOWN} after HEAD; the list only shrinks")
    return problems


def print_results(results):
    for r in results:
        print(f"{r['shape']:36} {r['outcome']:15} cpu {r['cpu']:7.2f} s  rss {r['rss'] >> 20:5} MiB  {r['evidence']}")


# Self-test: a stand-in for the CLI that does what its input file says, run
# under small limits, and the comparison on made-up outcomes.
FAKE_CLI = """#!/usr/bin/env python3
import os, signal, sys, time
action = open(sys.argv[2]).read().strip()
if action == "ok":
    sys.exit(1)
if action == "panic":
    sys.stderr.write("thread 'submilli-tsc' panicked at src/x.rs:1:1:\\nboom\\n")
    sys.exit(3)
if action == "internal":
    sys.stderr.write("submilli-tsc: cannot load the program\\n")
    sys.exit(3)
if action == "overflow":
    sys.stderr.write("thread 'submilli-tsc' has overflowed its stack\\nfatal runtime error: stack overflow\\n")
    sys.stderr.flush()
    os.kill(os.getpid(), signal.SIGABRT)
if action == "spin":
    while True:
        pass
if action == "busy":
    end = time.process_time() + 0.6
    while time.process_time() < end:
        pass
    sys.exit(0)
if action == "memory":
    block = bytearray(160 << 20)
    for i in range(0, len(block), 4096):
        block[i] = 1
    time.sleep(1)
    sys.exit(0)
if action == "sleep":
    time.sleep(60)
if action == "usage":
    sys.exit(2)
if action == "caught":
    sys.stderr.write("thread 'submilli-tsc' panicked at src/x.rs:1:1:\\ncaught\\n")
    sys.exit(1)
if action == "missing":
    print("error[TS6053]: File 'input.ts' not found.")
    sys.exit(1)
if action == "missing-pin":
    print("input.ts: error TS6053: File 'input.ts' not found.")
    sys.exit(1)
"""


def selftest():
    global SLOW_SECONDS, SLOW_INSTRUCTIONS, CPU_SECONDS, WALL_SECONDS, MEMORY_BYTES
    SLOW_SECONDS, SLOW_INSTRUCTIONS, CPU_SECONDS, WALL_SECONDS, MEMORY_BYTES = 0.3, 500_000_000, 2, 10, 64 << 20
    failures = []

    def expect(name, got, want):
        if got == want:
            print(f"selftest: {name}: ok")
        else:
            failures.append(name)
            print(f"selftest: {name}: FAILED: got {got!r}, expected {want!r}")

    expected = {
        "ok": "ok",
        "panic": "panic",
        "internal": "internal",
        "overflow": "stack-overflow",
        "spin": "slow",
        "busy": "slow",
        "memory": "memory",
        "sleep": "hang",
        "usage": "exit-2",
        "missing": "unread",
        "missing-pin": "unread",
        "caught": "panic",
    }
    with tempfile.TemporaryDirectory(prefix="crash-corpus-selftest-") as scratch:
        fake = Path(scratch) / "fake-cli"
        fake.write_text(FAKE_CLI)
        fake.chmod(0o755)
        with concurrent.futures.ThreadPoolExecutor(max_workers=len(expected)) as pool:
            futures = {
                action: pool.submit(run_shape, fake, Path(scratch), action, {"input.ts": action.encode()})
                for action in expected
            }
            for action, outcome in expected.items():
                result = futures[action].result()
                expect(f"a child that does {action!r} is {outcome}", result["outcome"], outcome)
        panic = futures["panic"].result()["evidence"]
        expect("a panic's evidence is its message line", panic, "thread 'submilli-tsc' panicked at src/x.rs:1:1:")

    expect(
        "instructions decide, not seconds, where they are counted",
        classify(0, None, 9.0, 0, "", "", instructions=SLOW_INSTRUCTIONS // 2)[0],
        "ok",
    )
    under = CPU_SECONDS - 0.01
    expect("the CPU limit's signal is slow, its usage just under the limit", classify(signal.SIGXCPU, None, under, 0, "", "")[0], "slow")
    expect("a kill under the CPU limit is no slow", classify(signal.SIGKILL, None, under, 0, "", "")[0], "signal-9")
    expect("instructions above the line are slow", classify(0, None, 0.1, 0, "", "", instructions=SLOW_INSTRUCTIONS + 1)[0], "slow")
    expect("seconds decide where instructions are not counted", classify(0, None, SLOW_SECONDS + 1, 0, "", "")[0], "slow")
    def outcome(shape, value, codes=(), pinned="d"):
        return {"shape": shape, "outcome": value, "evidence": "", "cpu": 0.0, "rss": 0, "codes": set(codes),
                "instructions": 0, "digest": pinned}

    def alone(first, *then):
        """The outcome that settles `first`, and the runs alone it took."""
        runs = [{**outcome("a", value), "cpu": seconds} for value, seconds in then]
        value = settled({**outcome("a", first[0]), "cpu": first[1]}, lambda _name, _attempt: runs.pop(0))["outcome"]
        return value, len(then) - len(runs)

    expect("a shape slow beside others is run alone", alone(("slow", 1.0), ("ok", 0.1)), ("ok", 1))
    expect("the second run alone counts too", alone(("slow", 1.0), ("slow", 0.9), ("ok", 0.1)), ("ok", 2))
    expect("a shape slow alone is slow", alone(("slow", 1.0), ("slow", 0.9), ("slow", 0.9)), ("slow", 2))
    expect("a crash alone is a crash", alone(("slow", 1.0), ("panic", 0.1)), ("panic", 1))
    expect("a shape at the CPU limit is not run again", alone(("slow", CPU_SECONDS), ("ok", 0.1)), ("slow", 0))
    expect("a crash is not run again", alone(("panic", 1.0), ("ok", 0.1)), ("panic", 0))

    known = {"a": ("slow", "", "d"), "b": ("panic", "", "d")}
    expect("matching outcomes pass", compare([outcome("a", "slow"), outcome("b", "panic"), outcome("c", "ok")], known, known), [])
    expect(
        "a new crash fails",
        compare([outcome("a", "slow"), outcome("b", "panic"), outcome("c", "memory")], known, known),
        ["c: memory (), not in lints/known-crashes.tsv: a new crash"],
    )
    expect(
        "a fixed shape must leave the list",
        compare([outcome("a", "ok"), outcome("b", "panic")], known, known),
        ["a: now ends normally; remove it from lints/known-crashes.tsv (it only shrinks)"],
    )
    expect(
        "a changed outcome must be written",
        compare([outcome("a", "slow"), outcome("b", "stack-overflow")], known, known),
        ["b: stack-overflow, lints/known-crashes.tsv says panic (run update)"],
    )
    expect(
        "the list cannot grow after HEAD",
        compare([outcome("a", "slow"), outcome("b", "panic")], known, {"a": ("slow", "", "d")}),
        ["b: added to lints/known-crashes.tsv after HEAD; the list only shrinks"],
    )
    expect(
        "a resource outcome that becomes a crash is worse",
        compare([outcome("a", "panic"), outcome("b", "panic")], {"a": ("panic", "", "d"), "b": ("panic", "", "d")}, known),
        ["a: panic, worse than slow at HEAD; the list only shrinks"],
    )
    expect("update cannot take a worse outcome", worse([outcome("a", "stack-overflow"), outcome("b", "slow")], known), ["a: stack-overflow, worse than slow at HEAD"])
    expect("update cannot take a new crash", worse([outcome("c", "slow")], known), ["c: slow, not listed at HEAD"])
    expect("the canary must report TS2322", canary_problems([outcome(CANARY, "ok", ["6053"])]), [f"{CANARY}: ok without TS2322: the CLI checked nothing"])
    expect("a canary with TS2322 passes", canary_problems([outcome(CANARY, "ok", ["2322"])]), [])
    expect("a complete run needs the canary", canary_problems([outcome("a", "ok")]), [f"{CANARY}: not run; a complete run proves with it that the CLI checked its input"])
    expect("a partial run may skip the canary", canary_problems([outcome("a", "ok")], complete=False), [])
    expect(
        "a listed shape keeps its input",
        compare([outcome("a", "slow", pinned="e"), outcome("b", "panic")], known, known),
        ["a: its input changed since HEAD listed it (slow); a listed shape keeps its input"],
    )
    expect(
        "a listed shape cannot leave the corpus",
        compare([outcome("b", "panic")], {"b": ("panic", "", "d")}, known),
        ["a: listed at HEAD but no longer a shape; it leaves the list only by ending ok"],
    )
    expect("a partial run does not miss shapes", compare([outcome("b", "panic")], {"b": ("panic", "", "d")}, known, complete=False), [])
    expect(
        "a listed shape must exist",
        compare([outcome("a", "slow")], known, known),
        [
            "b: listed at HEAD but no longer a shape; it leaves the list only by ending ok",
            "b: in lints/known-crashes.tsv but not a shape of the corpus",
        ],
    )
    if failures:
        print(f"crash-corpus selftest: {len(failures)} failed")
        return 1
    print("crash-corpus selftest: all passed")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["check", "run", "update", "write", "selftest"])
    parser.add_argument("directory", nargs="?")
    parser.add_argument("--shape", action="append", default=[])
    parser.add_argument("--binary", help="the CLI (default: the release build in cargo's target directory)")
    parser.add_argument("--cpu-seconds", type=int, help="run only: another CPU limit, to measure")
    parser.add_argument("--memory-mib", type=int, help="run only: another memory limit, to measure")
    parser.add_argument("--jobs", type=int, help="run only: another number of parallel children")
    args = parser.parse_args()
    global CPU_SECONDS, MEMORY_BYTES, WALL_SECONDS, JOBS, SLOW_SECONDS
    if args.command != "run" and (args.cpu_seconds or args.memory_mib or args.jobs):
        parser.error("the limits are fixed for check and update")
    if args.cpu_seconds:
        CPU_SECONDS, WALL_SECONDS = args.cpu_seconds, max(WALL_SECONDS, 6 * args.cpu_seconds)
        SLOW_SECONDS = float(args.cpu_seconds)
    if args.memory_mib:
        MEMORY_BYTES = args.memory_mib << 20
    if args.jobs:
        JOBS = args.jobs
    if args.command == "selftest":
        return selftest()
    if args.command == "write":
        if not args.directory:
            parser.error("write needs a directory")
        table = shapes()
        for name in args.shape or table:
            write_shape(Path(args.directory) / name, table[name])
        return 0
    binary = Path(args.binary) if args.binary else binary_path()
    if not binary.exists():
        print(f"{binary} does not exist: cargo build --release --locked -p submilli-tsc --bin submilli-tsc")
        return 1
    results = run_all(binary, args.shape)
    print_results(results)
    if args.command == "run":
        return 0
    path = ROOT / KNOWN
    committed_text = committed_known()
    try:
        known = read_known(path.read_text()) if path.exists() else {}
        committed = read_known(committed_text) if committed_text is not None else None
    except ValueError as error:
        print(error)
        return 1
    if args.command == "update":
        if args.shape:
            print("update runs every shape; drop --shape")
            return 1
        grown = worse(results, committed) + [p for p in compare(results, {}, committed) if "listed at HEAD" in p or "input changed" in p]
        if grown:
            print(f"not written: {'; '.join(grown)}; the list only shrinks")
            return 1
        path.write_text(write_known(results))
        known = read_known(path.read_text())
    if args.shape:
        known = {k: v for k, v in known.items() if k in args.shape}
    problems = compare(results, known, committed, complete=not args.shape) + canary_problems(results, complete=not args.shape)
    for problem in problems:
        print(problem)
    print(f"crash-corpus: {len(results)} shapes, {sum(r['outcome'] != 'ok' for r in results)} known crashes, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
