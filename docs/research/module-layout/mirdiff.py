#!/usr/bin/env python3
"""Compare two MIR dumps function by function, modulo the move table.

usage: mirdiff.py base.mir cand.mir [--renames file]
Blocks are hashed after normalizing spans, allocation numbers and, in the
base, every path that the move table says has moved. Equal multisets mean
every function kept its body, and every call its callee.
"""
import hashlib, re, sys, collections, os
tools = os.path.dirname(os.path.abspath(__file__))
base_path, cand_path = sys.argv[1], sys.argv[2]
sys.path.insert(0, tools)
from apply_layout_map import RENAMES_MOD

moves = {}
for line in open(os.path.join(tools, "moves.tsv")):
    rel, kind, name, target = line.rstrip("\n").split("\t")
    old = rel[:-3].replace("/", "::")
    moves.setdefault(old, {})[name.split("<")[0]] = target.replace("/", "::")
for line in open(os.path.join(tools, "unit_moves.tsv")) if os.path.exists(os.path.join(tools, "unit_moves.tsv")) else []:
    pass

olds = sorted(moves, key=len, reverse=True)
OLD_RX = re.compile(r"(?<![A-Za-z0-9_:])(" + "|".join(map(re.escape, olds)) + r")::(<impl>::)?([A-Za-z_0-9]+)")
MOD_RX = re.compile(r"(?<![A-Za-z0-9_:])(" + "|".join(map(re.escape, sorted(RENAMES_MOD, key=len, reverse=True))) + r")::")
IMPL = re.compile(r"<impl at [^>]*>")
CLOSURE = re.compile(r"\{(closure|coroutine-closure|coroutine)@[^}]*\}")
ART = re.compile(r"╾[─╼╾]*alloc(\d+)[^╼]*╼")
ALLOC = re.compile(r"\balloc(\d+)\b")
TRAIL = re.compile(r"[ \t]+$")

extra_subs = []
extra = os.path.join(tools, "extra_renames.tsv")
if os.path.exists(extra):
    for l in open(extra):
        a, b = l.rstrip("\n").split("\t")
        extra_subs.append((re.compile(r"\b" + re.escape(a) + r"\b"), b))


P_RX = re.compile(r"_p[0-9]+::")
extra_rx = re.compile("|".join(r"\b" + rx.pattern[2:] for rx, _ in extra_subs)) if extra_subs else None


def old_sub(m):
    old, impl, name = m.group(1), m.group(2) or "", m.group(3)
    t = moves[old].get(name)
    if t is None:
        # a method or a child of an impl keeps the module of its impl unit
        t = moves[old].get("<methods>") or old
    return f"{t}::{impl}{name}"


IMPL_TYPE = re.compile(r"<impl ([A-Za-z_][A-Za-z_0-9:]*)(<[^<>]*>)?>::")
DEFID = re.compile(r"DefId\(\d+:\d+ ~ ")
IMPL_PATH = re.compile(r"(?<![A-Za-z0-9_:])(?:[a-z_][a-z_0-9]*::)+<impl\b")
ANON_CONST = re.compile(r"(?<![A-Za-z0-9_:])(?:[a-z_][a-z_0-9]*::)+_(?=(?:::|:| |$))")


def norm(line, is_base):
    if "<impl at" in line:
        line = IMPL.sub("<impl>", line)
    if "<impl" in line:
        line = IMPL_PATH.sub("<impl", line)
        line = IMPL_TYPE.sub(lambda m: m.group(1) + ("::" + m.group(2) if m.group(2) else "") + "::", line)
    if "DefId(" in line:
        line = DEFID.sub("DefId(", line)
    if "::_" in line:
        line = ANON_CONST.sub("_", line)
    if "@" in line:
        line = CLOSURE.sub(lambda m: "{" + m.group(1) + "}", line)
    if is_base and "::" in line:
        if "checker::" in line:
            line = MOD_RX.sub(lambda m: RENAMES_MOD[m.group(1)] + "::", line)
        if P_RX.search(line):
            line = OLD_RX.sub(old_sub, line)
        if extra_rx is not None and extra_rx.search(line):
            for rx, b in extra_subs:
                line = rx.sub(b, line)
    return line


ALLOC_HEAD = re.compile(r"alloc\d+ \(")
ART2 = re.compile(r"╾[─]*(?:alloc|a)\d+[^╼]*╼")


def finish(cur, lines, allocs):
    return cur, lines + sorted(set(allocs))


def blocks(path, is_base):
    cur = None
    cur_lines = []
    allocs = []
    in_alloc = None
    for raw in open(path, encoding="utf-8", errors="replace"):
        line = raw.rstrip("\n")
        if line.startswith("// "):
            continue
        if ALLOC_HEAD.match(line):
            if in_alloc is not None:
                allocs.append("\n".join(in_alloc))
            in_alloc = [ALLOC.sub("alloc", norm(line, is_base))]
            continue
        if line[:1] not in (" ", "}", "", "\t") and in_alloc is None or line.startswith(("fn ", "const ", "static ", "promoted[")) or (in_alloc is not None and line[:1] not in (" ", "}", "", "\t")):
            if cur is not None:
                if in_alloc is not None:
                    allocs.append("\n".join(in_alloc))
                    in_alloc = None
                yield finish(cur, cur_lines, allocs)
            cur = ALLOC.sub("alloc", norm(line, is_base))
            cur_lines = [cur]
            allocs = []
            continue
        if in_alloc is not None:
            if "╾" in line:
                line = ART2.sub("<ptr>", line)
            in_alloc.append(line)
            continue
        l = norm(line, is_base)
        if "alloc" in l:
            l = ALLOC.sub("alloc", l)
        cur_lines.append(l)
    if cur is not None:
        if in_alloc is not None:
            allocs.append("\n".join(in_alloc))
        yield finish(cur, cur_lines, allocs)


def key_of(header):
    return re.split(r"\(_|\(\) ->|: ", header, 1)[0]


def digest(path, is_base, keep=None):
    out = collections.Counter()
    texts = collections.defaultdict(list)
    texts = dict()
    for header, lines in blocks(path, is_base):
        text = "\n".join(lines)
        h = hashlib.blake2b(text.encode(), digest_size=16).digest()
        out[h] += 1
        if keep is None:
            texts.setdefault(h, []).append(key_of(header))
        elif h in keep:
            keep[h].append(text)
    return out, texts


def digest_keep(path, is_base, keep):
    digest(path, is_base, keep)
    return keep


def main():
    from concurrent.futures import ProcessPoolExecutor
    with ProcessPoolExecutor(2) as ex:
        fb = ex.submit(digest, base_path, True)
        fc = ex.submit(digest, cand_path, False)
        b, bt = fb.result()
        c, ct = fc.result()
    only_b = b - c
    only_c = c - b
    print(f"blocks base {sum(b.values())} cand {sum(c.values())} only-base {sum(only_b.values())} only-cand {sum(only_c.values())}")
    names_b = collections.Counter(n for h in only_b for n in bt[h][:only_b[h]])
    names_c = collections.Counter(n for h in only_c for n in ct[h][:only_c[h]])
    common = set(names_b) & set(names_c)
    print("differing with same header key", len(common))
    out = open(os.path.join(tools, "mirdiff.txt"), "w")
    for n in sorted(names_b):
        out.write("B " + n + "\n")
    for n in sorted(names_c):
        out.write("C " + n + "\n")
    keep_b = {h: [] for h in only_b}
    keep_c = {h: [] for h in only_c}
    with ProcessPoolExecutor(2) as ex:
        fb = ex.submit(digest_keep, base_path, True, keep_b)
        fc = ex.submit(digest_keep, cand_path, False, keep_c)
        keep_b = fb.result()
        keep_c = fc.result()
    import difflib
    det = open(os.path.join(tools, "mirdiff-detail.txt"), "w")
    for h, ts in keep_b.items():
        for t in ts[:1]:
            k = key_of(t.split("\n")[0])
            match = None
            for h2, ts2 in keep_c.items():
                for t2 in ts2[:1]:
                    if key_of(t2.split("\n")[0]) == k:
                        match = t2
            if match:
                d = list(difflib.unified_diff(t.split("\n"), match.split("\n"), lineterm="", n=0))
                det.write("=== " + k + "\n" + "\n".join(d[:12]) + "\n")
            else:
                det.write("=== NOPAIR " + k + "\n")


if __name__ == "__main__":
    main()
