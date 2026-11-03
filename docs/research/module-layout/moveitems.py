#!/usr/bin/env python3
"""Round 1 fix: move the items that the exact-match spec places elsewhere, on the
final tree, keeping Go order in the target."""
import ast, os, re, sys
sys.path.insert(0, '/tmp/arc006/tools')
from rsitems import parse_items, split_header
SRC = 'crates/submilli-tsc/src/'
s = open('/tmp/arc006/tools/stage_b.py').read()
WORDS = ast.literal_eval(s[s.index('WORDS = {') + 8:s.index('WORD_RX =')].strip())
def nm(n):
    return WORDS.get(n, n)
old = [l.rstrip('\n').split('\t') for l in open('/tmp/arc006/tools/moves.old.tsv') if '\tmacrotype\t' not in l]
new = [l.rstrip('\n').split('\t') for l in open('/tmp/arc006/tools/moves.tsv') if '\tmacrotype\t' not in l]
assert len(old) == len(new)
changes = [(o, n) for o, n in zip(old, new) if o[3] != n[3]]
SPLIT = re.compile(r"impl<'a> (Checker|Binder|Parser|Printer|Scanner|NodeFactory)<'a>$")

def units(path):
    src = open(SRC + path).read()
    h = split_header(src)
    items, _ = parse_items(src, h)
    out = []
    for it in items:
        if it.kind == 'use':
            continue
        if it.kind == 'impl' and it.body_open >= 0 and SPLIT.match(it.name):
            kids, _t = parse_items(src, it.body_open, it.body_close)
            for k in kids:
                out.append(('m', k.kind, k.name, k.start, k.end))
        else:
            out.append(('t', it.kind, it.name, it.start, it.end))
    return src, out

for o, n in changes:
    rel, kind, name, _ = o
    frm, to = o[3] + '.rs', n[3] + '.rs'
    if name == 'tests' and to.endswith('facts.rs'):
        continue
    name2 = nm(name)
    src, us = units(frm)
    hit = [u for u in us if u[1] == kind and u[2] == name2]
    assert len(hit) == 1, (frm, kind, name2, len(hit))
    cont, _, _, a, b = hit[0]
    text = src[a:b]
    open(SRC + frm, 'w').write(src[:a] + src[b:])
    order = [m for m in new if m[3] == n[3]]
    i = next(k for k, m in enumerate(order) if m[0] == rel and m[1] == kind and m[2] == name)
    dst, ds = units(to)
    pos = None
    for m in reversed(order[:i]):
        hits = [u for u in ds if u[0] == cont and u[1] == m[1] and u[2] == nm(m[2])]
        if hits:
            pos = hits[-1][4]
            break
    if pos is None:
        first = next(u for u in ds if u[0] == cont)
        pos = first[3]
        text = text.lstrip('\n') + '\n\n'
    open(SRC + to, 'w').write(dst[:pos] + text + dst[pos:])
    print('moved', name2, frm, '->', to)
