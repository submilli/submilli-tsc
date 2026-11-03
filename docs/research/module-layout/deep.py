#!/usr/bin/env python3
"""Deepest input of each shape that a binary survives. A signal counts as a
failure; a timeout counts as a pass, so only a real overflow lowers the limit."""
import os, subprocess, sys, tempfile
binary = sys.argv[1]
label = sys.argv[2]
SHAPES = {
    "parens": lambda n: "x = " + "(" * n + "1" + ")" * n + ";\n",
    "arrays": lambda n: "x = " + "[" * n + "]" * n + ";\n",
    "objects": lambda n: "x = " + "{a:" * n + "1" + "}" * n + ";\n",
    "calls": lambda n: "x = " + "f(" * n + ")" * n + ";\n",
    "arrows": lambda n: "x = " + "a=>" * n + "1;\n",
    "ternary": lambda n: "x = " + "a?b:" * n + "c;\n",
    "unary": lambda n: "x = " + "!" * n + "1;\n",
    "members": lambda n: "x = a" + ".b" * n + ";\n",
    "type_parens": lambda n: "type T = " + "(" * n + "string" + ")" * n + ";\n",
    "type_literals": lambda n: "type T = " + "{a:" * n + "string" + "}" * n + ";\n",
    "array_types": lambda n: "type T = string" + "[]" * n + ";\n",
    "conditional_types": lambda n: "type T = " + "string extends string ? " * n + "1" + " : 2" * n + ";\n",
    "namespaces": lambda n: "namespace a{" * n + "}" * n + "\n",
    "blocks": lambda n: "{" * n + "}" * n + "\n",
    "regex_groups": lambda n: "x = /" + "(" * n + ")" * n + "/;\n",
    "if_else": lambda n: "if(a){}else " * n + "{}\n",
}
tmp = tempfile.mkdtemp(prefix="deep", dir="/tmp/arc006/deep")
env = dict(os.environ)

def survives(shape, n, limit=20):
    f = os.path.join(tmp, f"{shape}-{os.getpid()}.ts")
    with open(f, "w") as out:
        out.write(SHAPES[shape](n))
    try:
        p = subprocess.run([binary, "check", f], capture_output=True, timeout=limit, env=env)
    except subprocess.TimeoutExpired:
        return True
    finally:
        os.remove(f)
    return p.returncode >= 0 and b"overflow" not in p.stderr

CAP = 6_000_000
for shape in (sys.argv[3:] or SHAPES):
    lo, hi = 16, 64
    while hi <= CAP and survives(shape, hi):
        lo, hi = hi, hi * 4
    if hi > CAP:
        print(f"{label}\t{shape}\t{lo}+", flush=True)
        continue
    while hi - lo > max(16, lo // 200):
        mid = (lo + hi) // 2
        if survives(shape, mid):
            lo = mid
        else:
            hi = mid
    print(f"{label}\t{shape}\t{lo}", flush=True)
