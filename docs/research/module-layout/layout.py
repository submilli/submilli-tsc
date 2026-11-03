#!/usr/bin/env python3
"""Move items of the Go line-range files into the semantic modules of a spec.

usage: layout.py <src-root> <spec_sources> [--dry]

Prints the size of each target. Writes the targets and deletes the sources
unless --dry. The move table goes to moves.tsv next to the spec.
"""
import os, re, sys, collections
sys.path.insert(0, os.path.dirname(__file__))
from rsitems import parse_items, split_header, tokens

root = sys.argv[1]
spec = sys.argv[2]
dry = "--dry" in sys.argv


class Unit:
    __slots__ = ("src", "kind", "name", "text", "impl", "trivia", "seq", "target")


def units_of(path, seq):
    src = open(path).read()
    h = split_header(src)
    items, tail = parse_items(src, h)
    out = []
    tail_text = src[tail:]
    for it in items:
        if it.kind == "impl" and it.body_open >= 0 and is_splittable(it.name):
            kids, ktail = parse_items(src, it.body_open, it.body_close)
            trail = src[ktail:it.body_close]
            header_text = src[it.code : it.body_open]
            lead = src[it.start : it.code]
            assert kids, (path, it.name)
            for i, k in enumerate(kids):
                u = Unit()
                u.src = path
                u.kind = k.kind
                u.name = k.name
                u.text = k.text
                if i == len(kids) - 1 and trail.strip():
                    u.text += trail.rstrip()
                u.impl = header_text
                u.trivia = lead if i == 0 else ""
                u.seq = next(seq)
                u.target = None
                out.append(u)
            continue
        u = Unit()
        u.src = path
        u.kind = it.kind
        u.name = it.name
        u.text = it.text
        u.impl = None
        u.trivia = ""
        u.seq = next(seq)
        u.target = None
        out.append(u)
    assert not tail_text.strip(), (path, tail_text[:100])
    return src[:h], out


def is_splittable(name):
    return re.match(r"impl<'a> (Checker|Binder|Parser|Printer|Scanner|NodeFactory)<'a>$", name) is not None


def read_spec():
    cur = None
    out = collections.OrderedDict()
    for line in open(spec):
        line = line.split("#")[0].strip() if line.startswith("#") else line.strip()
        if not line:
            continue
        p = line.split()
        if p[0] == "source":
            cur = p[1]
            out[cur] = []
        else:
            out[cur].append(p)
    return out


def assign(units, rules, path):
    i = 0
    target = None
    run = []
    singles = {}
    for r in rules:
        if r[0] == "=":
            singles[r[1]] = r[2]
        else:
            run.append(r)
    cursor = 0
    k = 0
    for r in run:
        if r[0] == "^":
            target = r[1]
            continue
        name, tgt = r[1], r[2]
        # An exact name, else a prefix (the outline cut long names).
        exact = any(u.name == name for u in units[cursor:])
        j = cursor
        while j < len(units) and not (units[j].name == name if exact else units[j].name.startswith(name)):
            if units[j].kind != "use":
                units[j].target = target
            j += 1
        if j == len(units):
            sys.exit(f"{path}: breakpoint {name} not found after {units[cursor].name}")
        cursor = j
        target = tgt
    assert target
    for j in range(cursor, len(units)):
        if units[j].kind != "use":
            units[j].target = target
    for u in units:
        for n, t in singles.items():
            if u.name == n or (u.kind == "impl" and n in u.name):
                u.target = t
    for u in units:
        if u.kind != "use" and u.target is None:
            sys.exit(f"{path}: no target for {u.kind} {u.name}; first breakpoint comes too late")


def emit(units):
    """Text of a target from its units in order."""
    out = []
    open_impl = None
    for u in units:
        if u.impl is not None:
            if open_impl is not None and (open_impl != u.impl or u.trivia.strip()):
                out.append("}\n")
                open_impl = None
            if open_impl is None:
                out.append((u.trivia if u.trivia.strip() else "\n\n") + u.impl)
                open_impl = u.impl
            out.append(u.text)
        else:
            if open_impl is not None:
                out.append("\n}\n")
                open_impl = None
            out.append(u.text)
    if open_impl is not None:
        out.append("\n}\n")
    return "".join(out)


def main():
    seq = iter(range(10**9))
    rules = read_spec()
    targets = collections.OrderedDict()
    uses = collections.defaultdict(list)
    headers = {}
    moves = []
    for rel, rs in rules.items():
        path = os.path.join(root, rel)
        h, units = units_of(path, seq)
        headers[rel] = h
        assign(units, rs, rel)
        file_uses = [u.text.strip() for u in units if u.kind == "use"]
        contributed = set()
        for u in units:
            if u.kind == "use":
                continue
            targets.setdefault(u.target, []).append(u)
            contributed.add(u.target)
            moves.append((rel, u.kind, u.name, u.target))
            if u.kind == "macro":
                m = re.search(r"go_(?:enum|flags)!\s*[({]\s*([A-Za-z_0-9]+)", u.text)
                if m:
                    moves.append((rel, "macrotype", m.group(1), u.target))
        for t in contributed:
            for x in file_uses:
                if x not in uses[t]:
                    uses[t].append(x)
    # one name per `use`, so a name that two sources import comes once, and no
    # import of a name that the target itself defines.
    for t in list(uses):
        defined = {u.name for u in targets[t] if u.kind != "macro"}
        split = []
        for x in uses[t]:
            m = re.fullmatch(r"(pub(?:\([a-z]+\))? )?use ([A-Za-z_0-9:]+)::\{([^{}]*)\};", " ".join(x.split()))
            parts = [x]
            if m:
                vis = m.group(1) or ""
                parts = [f"{vis}use {m.group(2)}::{n.strip()};" for n in m.group(3).split(",") if n.strip()]
            for y in parts:
                leaf = re.search(r"::([A-Za-z_0-9]+);$", y)
                if leaf and leaf.group(1) in defined and "crate::" in y:
                    continue
                if y not in split:
                    split.append(y)
        uses[t] = split
    width = 0
    for t, us in sorted(targets.items()):
        n = sum(u.text.count("\n") for u in us)
        print(f"{n:6d} {t} ({len(us)} items)")
        width += n
    print("total", width)
    # name collisions inside one target
    for t, us in targets.items():
        seen = collections.Counter()
        for u in us:
            if u.impl is None and u.kind in ("fn", "struct", "enum", "const", "static", "type", "trait", "mod", "union") and u.name != "_":
                ns = "v" if u.kind in ("fn", "const", "static") else "t"
                seen[(ns, u.name)] += 1
        for k, c in seen.items():
            if c > 1:
                print("COLLISION", t, k, c)
    with open(os.path.join(os.path.dirname(spec), "moves.tsv"), "w") as f:
        for m in moves:
            f.write("\t".join(m) + "\n")
    import pickle
    if dry:
        return
    for t, us in targets.items():
        out = os.path.join(root, t + ".rs")
        os.makedirs(os.path.dirname(out), exist_ok=True)
        body = emit(us).lstrip("\n")
        head = f"//! @MODULEDOC {t}\n\n" + "\n".join(uses[t]) + "\n\n"
        open(out, "w").write(head + body)
    for rel in rules:
        os.remove(os.path.join(root, rel))


main()
