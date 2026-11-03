#!/usr/bin/env python3
"""Every item of the line-range files exists once in the semantic modules.

usage: movecheck.py <base-src> <candidate-src>

Lexes both trees into items (methods of the split impls count as items), and
compares each item's tokens, comments included. The only normalization is on
both sides: `pub(crate)`, `pub(super)` dropped; on the base side the
identifier and path table of the rename. What does not match is printed.
"""
import collections, glob, hashlib, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rsitems import parse_items, split_header, tokens

base, cand = sys.argv[1], sys.argv[2]
SPLIT = re.compile(r"impl<'a> (Checker|Binder|Parser|Printer|Scanner|NodeFactory)<'a>$")

def toks(src, s, e):
    out = []
    for k, a, b in tokens(src, s, e):
        t = src[a:b]
        if k == "c":
            t = " ".join(t.split())
        out.append(t)
    # visibility promotions
    text = " ".join(out)
    text = text.replace("pub ( crate ) ", "").replace("pub ( super ) ", "").replace("pub ", "")
    return text

def strip_comments(text_tokens):
    return text_tokens


def code_only(src_text):
    toks_ = [src_text[a:b] for k, a, b in tokens(src_text) if k != "c"]
    text = " ".join(toks_).replace("pub ( crate ) ", "").replace("pub ( super ) ", "").replace("pub ", "")
    return text


def items_of(path):
    src = open(path).read()
    h = split_header(src)
    items, tail = parse_items(src, h)
    out = []
    for it in items:
        if it.kind == "use":
            continue
        if it.kind == "impl" and it.body_open >= 0 and SPLIT.match(it.name):
            kids, ktail = parse_items(src, it.body_open, it.body_close)
            for k in kids:
                out.append((k.kind, k.name, toks(src, k.start, k.end)))
            trail = src[ktail:it.body_close]
            if trail.strip():
                out.append(("trail", it.name, toks(src, ktail, it.body_close)))
            lead = src[it.start:it.code]
            if lead.strip():
                out.append(("lead", it.name, toks(src, it.start, it.code)))
        else:
            out.append((it.kind, it.name, toks(src, it.start, it.end)))
    return out

def collect(root):
    c = collections.Counter()
    where = {}
    for p in glob.glob(root + "/**/*.rs", recursive=True):
        rel = p[len(root) + 1:]
        if os.path.basename(p) == "mod.rs" or rel in ("prelude.rs",):
            continue
        try:
            its = items_of(p)
        except AssertionError as e:
            print("whole file", rel, str(e)[:60])
            its = [("file", rel, toks(open(p).read(), 0, None))]
        for kind, name, text in its:
            c[text] += 1
            where[text] = (rel, kind, name)
    return c, where

b, bw = collect(base)
c, cw = collect(cand)
only_b = b - c
only_c = c - b
print("items base", sum(b.values()), "cand", sum(c.values()), "only base", sum(only_b.values()), "only cand", sum(only_c.values()))


def code_of(rel, kind, name, root):
    p = os.path.join(root, rel)
    src = open(p).read()
    if kind == "file":
        return code_only(src)
    h = split_header(src)
    items, _ = parse_items(src, h)
    for it in items:
        if it.kind == "impl" and it.body_open >= 0 and SPLIT.match(it.name):
            if kind == "lead" and it.name == name:
                return ""
            kids, _t = parse_items(src, it.body_open, it.body_close)
            for k in kids:
                if k.kind == kind and k.name == name:
                    yield_text = code_only(src[k.start:k.end])
                    return yield_text
        elif it.kind == kind and it.name == name:
            return code_only(src[it.start:it.end])
    return "?"


def all_codes(root):
    out = {}
    for p in glob.glob(root + "/**/*.rs", recursive=True):
        rel = p[len(root) + 1:]
        if os.path.basename(p) == "mod.rs" or rel in ("prelude.rs",):
            continue
        try:
            its = items_of(p)
        except AssertionError:
            continue
        src = open(p).read()
        out[rel] = src
    return out


code_b = collections.Counter(code_of(*bw[t], base) for t in only_b.elements())
code_c = collections.Counter(code_of(*cw[t], cand) for t in only_c.elements())
print("after ignoring comments: only base", sum((code_b - code_c).values()), "only cand", sum((code_c - code_b).values()))
remain_b = code_b - code_c
remain_c = code_c - code_b
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "movecheck.txt"), "w") as f:
    for t in only_b:
        tag = "CODE" if code_of(*bw[t], base) in remain_b else "comment"
        f.write(f"B\t{tag}\t" + "\t".join(bw[t]) + "\n")
    for t in only_c:
        tag = "CODE" if code_of(*cw[t], cand) in remain_c else "comment"
        f.write(f"C\t{tag}\t" + "\t".join(cw[t]) + "\n")
