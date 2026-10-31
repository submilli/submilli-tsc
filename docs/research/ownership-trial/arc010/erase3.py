#!/usr/bin/env python3
"""Erase check of ARC-010: delete the context and every helper form of it from base and
candidate, compare ignoring whitespace. What remains is the list of non-mechanical edits.

A short list to read, not a proof. It drops braces, commas, `;` and comments, and it strips
`//` inside strings, so it cannot see a statement moved into a block, an added `;`, a change
in a string after `//`, a changed comment or a deleted file. `erase-tok.py` lexes the source
and keeps all of them: run that one for the proof."""
import re, os, sys, difflib
B = sys.argv[1]; P = sys.argv[2]; SHOW = int(sys.argv[3]) if len(sys.argv) > 3 else 8
PAT = [
 (r"pub\(crate\) ast: &'static Ast,\s*", ''),
 (r"let ast = self\.ast;\s*", ''),
 (r"let ast = (?:ts_goport::ast::)?Ast::registry\(\);\s*", ''),
 (r"\b_?ast: &(?:'\w+ )?Ast,\s*", ''), (r",\s*_?ast: &(?:'\w+ )?Ast\b", ''), (r"\b_?ast: &(?:'\w+ )?Ast\b", ''),
 (r"\bast: self\.ast,\s*", ''), (r"\bself\.ast,\s*", ''), (r",\s*self\.ast\b(?=\s*[,)])", ''), (r"\(self\.ast\)", '()'),
 (r"(?<![.\w:$])ast,\s*", ''), (r",\s*(?<![.\w:$])ast\b(?=\s*[,)])", ''), (r"\(ast\)", '()'),
 (r"\b(?:self\.)?base\b(?=[^\w(]*NodeFactory)", 'ast'),
 # wrapped callbacks
 (r"\|(\w+)\| ([A-Za-z_:0-9]+)\(\1\)", r'\2'),
 (r"\|(\w+)\| \1\.([a-z_0-9]+)\(\)", r'NODE::\2'),
]
def norm(s):
    s = re.sub(r'//[^\n]*', '', s)
    for a, b in PAT: s = re.sub(a, b, s)
    # rustfmt's reflow: whitespace, the braces it puts around a wrapped body, commas
    s = re.sub(r'\s+', ' ', s)
    s = re.sub(r'\|(\w+)\| ?([A-Za-z_:0-9]+)\( ?\1,? ?\)', r'\2', s)
    s = re.sub(r'\|(\w+)\| ?\1 ?\.([a-z_0-9]+)\(\)', r'NODE::\2', s)
    s = re.sub(r'\|\| ?([A-Za-z_:0-9]+)\(\)', r'\1', s)
    s = re.sub(r'[{},;]', ' ', s)
    s = re.sub(r' *([().]) *', r'\1', s)
    s = re.sub(r'\s+', ' ', s)
    s = re.sub(r'\|(\w+)\| ?([A-Za-z_:0-9]+)\(\1\)', r'\2', s)
    s = re.sub(r'\|(\w+)\| ?\1\.([a-z_0-9]+)\(\)', r'NODE::\2', s)
    return s
total = 0
for r, _, fs in os.walk(P):
    for x in sorted(fs):
        if not x.endswith('.rs'): continue
        p = os.path.join(r, x); rel = os.path.relpath(p, P); q = os.path.join(B, rel)
        a = open(q, encoding='utf8').read() if os.path.exists(q) else ''; b = open(p, encoding='utf8').read()
        na, nb = norm(a), norm(b)
        if na == nb: continue
        A = re.split(r'(?=\b(?:fn|let|pub|impl|macro_rules!|match|if|return)\b)', na); C = re.split(r'(?=\b(?:fn|let|pub|impl|macro_rules!|match|if|return)\b)', nb)
        d = [l for l in difflib.unified_diff(A, C, lineterm='', n=0) if l[:2] not in ('--', '++', '@@')]
        total += len(d)
        print('==', rel, len(d))
        for l in d[:SHOW]: print('  ', l)
print('total', total)
