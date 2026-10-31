import json, os, re, subprocess, collections, sys
ROOT = os.environ.get('WORK', '/tmp/arc010/work')
PKG = ROOT + '/crates/ts_goport'
CG = '/tmp/arc010/cg-target/release/cg'
def full(rel): return f'{PKG}/{rel}'
def ty_of(rel):
    return '&ts_goport::ast::Ast' if (rel.startswith('tests/') or rel.startswith('src/bin/')) else '&crate::ast::Ast'
def scan():
    o = subprocess.run([CG, PKG], capture_output=True, text=True)
    if o.stderr.strip(): print('SCAN', o.stderr[:500], flush=True)
    return [json.loads(l) for l in o.stdout.splitlines()]
def by_file(fs):
    by = collections.defaultdict(list)
    for f in fs: by[f['file']].append(f)
    return by
def inner(by, file, line):
    best = None
    for f in by.get(file, []):
        if f['start'] <= line <= f['end'] and (best is None or f['end'] - f['start'] < best['end'] - best['start']): best = f
    return best
class File:
    """Edits at (line, col) positions, applied from the end."""
    def __init__(self, rel):
        self.rel = rel; self.lines = open(full(rel), encoding='utf8').read().split('\n'); self.edits = set()
    def insert(self, line, col, text): self.edits.add((line, col, text))
    def save(self):
        for line, col, text in sorted(self.edits, reverse=True):
            l = self.lines[line - 1]; self.lines[line - 1] = l[:col] + text + l[col:]
        open(full(self.rel), 'w', encoding='utf8').write('\n'.join(self.lines))
def add_param(fl, f):
    """Insert the parameter by the positions of the scanner."""
    t = ty_of(f['file'])
    if f['self']:
        line, col = f['recv']; fl.insert(line, col, f', __cx: {t}')
    else:
        line, col = f['open']; col += 1
        fl.insert(line, col, f'__cx: {t}' + (', ' if f['n'] else ''))
