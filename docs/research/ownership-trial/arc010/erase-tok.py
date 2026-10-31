#!/usr/bin/env python3
"""Token-level erase check for ARC-010, by its reviewer: `erase-tok.py <base> <tree> <out>`.

Unlike erase3.py: a real lexer (strings, raw strings, chars, lifetimes, nested block
comments), braces, semicolons and commas are kept, literals are compared verbatim,
comments are compared separately, and deleted files are reported.

The only erasures are structural:
  - parameter `ast|_ast: & ['l] Ast`
  - argument `ast` or `self.ast` directly between ( or , and , or )
  - `let ast = self.ast;`, `let ast = [path::]Ast::registry();`
  - field `pub(crate) ast: &'static Ast,` and init `ast: self.ast,` / `ast,`
The rustfmt shapes are undone on both sides: `=> { single expr }` and `|..| { single expr }`
lose the braces, a trailing comma before a closer goes.
"""
import os, sys, re, subprocess, collections

TOK = re.compile(r'''
  (?P<ws>\s+)
 |(?P<lc>//[^\n]*)
 |(?P<bc>/\*)
 |(?P<rs>b?r(?P<h>\#*)")
 |(?P<cs>c?b?")
 |(?P<lt>'[A-Za-z_][A-Za-z0-9_]*(?!'))
 |(?P<ch>b?'(?:\\.[^']*|[^\\'])')
 |(?P<id>r\#[A-Za-z_]\w*|[A-Za-z_]\w*)
 |(?P<num>[0-9][0-9a-zA-Z_]*(?:\.[0-9][0-9a-zA-Z_]*)?)
 |(?P<p>::|=>|->|\.\.=|\.\.\.|\.\.|&&|\|\||==|!=|<=|>=|\+=|-=|\*=|/=|%=|\^=|&=|\|=|<<=|>>=|<<|.)
''', re.X | re.S)

def lex(s):
    i = 0; n = len(s); toks = []; comments = []
    while i < n:
        m = TOK.match(s, i)
        k = m.lastgroup
        if k == 'h': k = 'rs'
        if m.group('rs') is not None:
            h = m.group('h'); end = s.index('"' + h, m.end())
            end += 1 + len(h); toks.append(s[i:end]); i = end; continue
        if m.group('cs') is not None:
            j = m.end()
            while s[j] != '"':
                j += 2 if s[j] == '\\' else 1
            toks.append(s[i:j+1]); i = j + 1; continue
        if m.group('bc') is not None:
            d = 1; j = m.end()
            while d:
                if s.startswith('/*', j): d += 1; j += 2
                elif s.startswith('*/', j): d -= 1; j += 2
                else: j += 1
            comments.append(s[i:j]); i = j; continue
        if m.group('lc') is not None:
            comments.append(m.group('lc').rstrip()); i = m.end(); continue
        if m.group('ws') is not None:
            i = m.end(); continue
        toks.append(m.group()); i = m.end()
    return toks, comments

def erase_ctx(t):
    out = []; i = 0; n = len(t)
    def prev(): return out[-1] if out else ''
    while i < n:
        x = t[i]
        # let ast = self.ast;
        if t[i:i+7] == ['let', 'ast', '=', 'self', '.', 'ast', ';']:
            i += 7; continue
        if t[i:i+3] == ['let', 'ast', '=']:
            j = i + 3
            while t[j] in ('ts_goport', 'crate', '::', 'ast'): j += 1
            if t[j:j+6] == ['Ast', '::', 'registry', '(', ')', ';']:
                i = j + 6; continue
        # field
        if t[i:i+10] == ['pub', '(', 'crate', ')', 'ast', ':', '&', "'static", 'Ast', ',']:
            i += 10; continue
        # parameter: ast: &Ast, ast: &'a Ast
        if x in ('ast', '_ast') and t[i+1:i+3] == [':', '&'] and prev() not in ('.', '$'):
            j = i + 3
            if t[j].startswith("'"): j += 1
            if t[j] == 'Ast':
                j += 1
                if t[j] == ',': j += 1
                i = j; continue
        # struct init
        if t[i:i+5] == ['ast', ':', 'self', '.', 'ast'] and t[i+5] == ',':
            i += 6; continue
        # argument self.ast / ast
        if t[i:i+3] == ['self', '.', 'ast'] and prev() in ('(', ',') and t[i+3] in (',', ')'):
            i += 4 if t[i+3] == ',' else 3; continue
        if x == 'ast' and prev() in ('(', ',') and t[i+1] in (',', ')') and (len(out) < 2 or out[-2] != '$'):
            i += 2 if t[i+1] == ',' else 1; continue
        out.append(x); i += 1
    return out

OPEN = {'(': ')', '[': ']', '{': '}'}
def matcher(t):
    st = []; m = {}
    for i, x in enumerate(t):
        if x in OPEN: st.append(i)
        elif x in (')', ']', '}'):
            if st:
                j = st.pop(); m[j] = i; m[i] = j
    return m

def unbrace(t):
    """`=> { expr }` and `|a| { expr }` become the bare expression, to a fixed point."""
    m = matcher(t)
    drop = set(); add_comma = set()
    for i, x in enumerate(t):
        if x != '{' or i == 0 or i not in m: continue
        p = t[i-1]
        if p not in ('=>', '|', '||'): continue
        if p in ('|', '||'):
            # a closing | of a closure: the matching | is earlier; accept only ones that
            # begin in an expression position, which is all a brace after | can be
            pass
        e = m[i]
        # a single expression: no ; and no let at the block's own depth, no return-only block
        d = 0; single = True
        k = i + 1
        while k < e:
            y = t[k]
            if y in OPEN: k = m.get(k, k)
            elif y == ';': single = False; break
            k += 1
        if not single or e == i + 1: continue
        drop.add(i); drop.add(e)
        if p == '=>' and t[e+1:e+2] != [',']: add_comma.add(e)
    out = []
    for i, x in enumerate(t):
        if i in drop:
            if i in add_comma: out.append(',')
            continue
        out.append(x)
    return out

def trail(t):
    out = []
    for x in t:
        if x in (')', ']', '}') and out and out[-1] == ',':
            out.pop()
        out.append(x)
    return out

def closure(t):
    """`|n| f(n)` and `|n| n.f()` to `f`, `NODE::f`, as both sides need after erasure."""
    out = []; i = 0; n = len(t)
    while i < n:
        if t[i] == '|' and i + 2 < n and t[i+2] == '|' and re.fullmatch(r'\w+', t[i+1]):
            v = t[i+1]; j = i + 3; path = []
            while re.fullmatch(r'\w+|::', t[j]): path.append(t[j]); j += 1
            if path and t[j:j+3] == ['(', v, ')']:
                out.extend(path); i = j + 3; continue
            if t[j:j+1] == [] : pass
            if t[i+3:i+5] == [v, '.'] and re.fullmatch(r'\w+', t[i+5]) and t[i+6:i+8] == ['(', ')']:
                out.extend(['NODE', '::', t[i+5]]); i += 8; continue
        out.append(t[i]); i += 1
    return out

def norm(toks):
    t = erase_ctx(toks)
    t = closure(t)
    for _ in range(4):
        u = trail(unbrace(trail(t)))
        if u == t: break
        t = u
    t = closure(t)
    return trail(t)

def main():
    B, P, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out + '/a', exist_ok=True); os.makedirs(out + '/b', exist_ok=True)
    rels = set()
    for root in (B, P):
        for r, _, fs in os.walk(root):
            for x in fs:
                if x.endswith('.rs'):
                    rels.add(os.path.relpath(os.path.join(r, x), root))
    cm = collections.Counter(); changed = 0
    comment_diffs = []
    for rel in sorted(rels):
        pa, pb = os.path.join(B, rel), os.path.join(P, rel)
        if not os.path.exists(pa) or not os.path.exists(pb):
            print('ONLY ONE SIDE', rel); continue
        a = open(pa, encoding='utf8').read(); b = open(pb, encoding='utf8').read()
        if a == b: continue
        changed += 1
        ta, ca = lex(a); tb, cb = lex(b)
        na, nb = norm(ta), norm(tb)
        flat = rel.replace('/', '__')
        open(f'{out}/a/{flat}', 'w').write('\n'.join(na) + '\n')
        open(f'{out}/b/{flat}', 'w').write('\n'.join(nb) + '\n')
        if ca != cb:
            comment_diffs.append((rel, ca, cb))
    print('changed files', changed)
    with open(out + '/comments.txt', 'w') as f:
        for rel, ca, cb in comment_diffs:
            f.write(f'== {rel}\n')
            ra = collections.Counter(ca); rb = collections.Counter(cb)
            for c in (ra - rb).elements(): f.write(f'- {c}\n')
            for c in (rb - ra).elements(): f.write(f'+ {c}\n')
            if ra == rb: f.write('(same multiset, order differs)\n')
    print('files with comment changes', len(comment_diffs))

main()
