#!/usr/bin/env python3
"""Delete top-level `use` lines of the moved files that neither the library nor
the test build uses."""
import json, os, re, subprocess, sys, collections
SRC = "crates/submilli-tsc/src/"
moved = set()
tools = os.path.dirname(os.path.abspath(__file__))
for line in open(os.path.join(tools, "moves.tsv")):
    moved.add(line.split("\t")[3].strip() + ".rs")
env = dict(os.environ, RUSTFLAGS="--force-warn unused_imports", CARGO_TARGET_DIR="/tmp/arc006/unused-target")

def run(args):
    p = subprocess.run(["cargo", "check", *args, "--message-format=json"], capture_output=True, text=True, env=env)
    seen = collections.defaultdict(set)
    errs = 0
    for line in p.stdout.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if m.get("reason") != "compiler-message":
            continue
        msg = m["message"]
        if msg["level"] == "error":
            errs += 1
            print(msg["rendered"][:300])
        if msg.get("code") and msg["code"]["code"] == "unused_imports":
            for s in msg["spans"]:
                if s["is_primary"]:
                    f = s["file_name"].split("/../../src/")[-1]
                    for t in s["text"]:
                        seen[f].add((s["line_start"], s["line_end"]))
    return seen, errs

a, e1 = run(["-p", "submilli-tsc-compiler", "--lib"])
b, e2 = run(["-p", "submilli-tsc-compiler", "--lib", "--tests"])
if e1 or e2:
    print("errors", e1, e2)
    sys.exit(1)
n = 0
for f in sorted(set(a) & set(b) & moved):
    both = a[f] & b[f]
    path = SRC + f
    lines = open(path).read().split("\n")
    drop = set()
    for (s, e) in both:
        if s == e and re.match(r"(pub(\([a-z]+\))? )?use [^{}]*;$", lines[s - 1]):
            drop.add(s - 1)
    if drop:
        open(path, "w").write("\n".join(l for i, l in enumerate(lines) if i not in drop))
        n += len(drop)
print("pruned", n)
