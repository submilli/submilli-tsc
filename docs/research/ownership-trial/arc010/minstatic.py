#!/usr/bin/env python3
"""Fixed point over all targets: every parameter `ast: &'static Ast` becomes `ast: &Ast`; a
function rustc rejects gets its 'static back. After the ARC-010 review's probe."""
import json, os, re, subprocess, glob, collections
R = '/tmp/arc010/min'; PKG = R + '/crates/ts_goport'
ENV = dict(os.environ, CARGO_TARGET_DIR='/tmp/arc010/min-target')
PARAM = re.compile(r"(?<![\w.])ast: &'static Ast\b")
FILES = glob.glob(PKG + '/src/**/*.rs', recursive=True) + glob.glob(PKG + '/tests/**/*.rs', recursive=True)
def relax():
    n = 0
    for p in FILES:
        s = open(p, encoding='utf8').read(); out = []
        for line in s.split('\n'):
            if 'pub(crate) ast:' not in line:
                line, k = PARAM.subn('ast: &Ast', line); n += k
            out.append(line)
        new = '\n'.join(out)
        if new != s: open(p, 'w', encoding='utf8').write(new)
    return n
PL = re.compile(r"(?<![\w.])ast: &Ast\b")
def restore_at(path, line):
    L = open(path, encoding='utf8').read().split('\n')
    i = min(line - 1, len(L) - 1)
    while i >= 0:
        if PL.search(L[i]):
            L[i] = PL.sub("ast: &'static Ast", L[i], count=1)
            open(path, 'w', encoding='utf8').write('\n'.join(L)); return True
        i -= 1
    return False
CMDS = [['cargo','check','-p','goport_core','--lib','--tests','-p','ts_goport','--all-targets','--message-format=json'],
        ['cargo','check','-p','ts_goport','--test','go_baselines','--message-format=json']]
def check():
    errs = []
    for c in CMDS:
        p = subprocess.run(c, cwd=R, env=ENV, capture_output=True, text=True)
        for l in p.stdout.splitlines():
            try: m = json.loads(l)
            except Exception: continue
            if m.get('reason') != 'compiler-message' or m['message']['level'] != 'error': continue
            d = m['message']; sp = [s for s in d['spans'] if s['is_primary']]
            s = sp[0] if sp else None
            while s and s.get('expansion'): s = s['expansion']['span']
            errs.append(((d.get('code') or {}).get('code'), d['message'], s))
    return errs
print('relaxed', relax(), flush=True)
it = 0
while it < 60:
    it += 1
    errs = [e for e in check() if e[2]]
    print('iter', it, 'errors', len(errs), collections.Counter(e[0] for e in errs).most_common(6), flush=True)
    if not errs: print('fixed point', flush=True); break
    done = set(); n = 0
    for code, msg, s in errs:
        q = os.path.normpath(os.path.join(R, s['file_name']))
        k = (q, s['line_start'])
        if k in done: continue
        done.add(k)
        if restore_at(q, s['line_start']): n += 1
    print('  restored', n, flush=True)
    if n == 0:
        for e in errs[:8]: print(e[0], e[1][:130], e[2]['file_name'], e[2]['line_start'])
        break
