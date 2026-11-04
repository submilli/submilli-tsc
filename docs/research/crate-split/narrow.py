#!/usr/bin/env python3
"""ARC-007: narrow the `pub(crate)` items that ARC-006 raised
(`docs/research/module-layout/promotions.tsv`). Each item gets the narrowest
visibility that compiles: private, then `pub(super)`, then `pub(in <path>)`
for each ancestor module of its file, then `pub(crate)`. A round sets every
open item one step narrower than its last good visibility, compiles the
crate's library and tests, and moves each item that an error names back one
step. Writes the result to `narrowed.tsv` next to this script.

    python3 docs/research/crate-split/narrow.py
"""
import os, re, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
CRATE_OF = [('binder/', 'submilli-tsc-binder'), ('checker/', 'submilli-tsc-checker'),
            ('ast/', 'submilli-tsc-syntax'), ('frontend/', 'submilli-tsc-syntax'),
            ('printer/', 'submilli-tsc-syntax')]

def crate_of(rel):
    return next(c for p, c in CRATE_OF if rel.startswith(p))

def ladder(rel):
    """Visibilities from narrowest to `pub(crate)` for an item of file `rel`."""
    parts = rel.removesuffix('.rs').split('/')
    if parts[-1] == 'mod':
        parts = parts[:-1]
    mods = parts[:-1]  # ancestors above the file's own module
    steps = ['', 'pub(super) ']
    for k in range(len(mods) - 1, 0, -1):
        steps.append('pub(in crate::' + '::'.join(mods[:k]) + ') ')
    steps.append('pub(crate) ')
    # pub(super) of a file directly under `crate::x` is `pub(in crate::x)`.
    out = []
    for s in steps:
        if s not in out:
            out.append(s)
    return out

VIS = r'(?:pub(?:\([^)]*\))? )?'
# The base tree (`git archive` of the review base), whose `pub(crate)` line
# names the definition: a name can have two (`Binder::node_flags` and the
# free `node_flags`).
BASE = Path(os.environ.get('BASE_SRC', '/tmp/arc007/base/crates/submilli-tsc/src'))


def def_pattern(name):
    return re.compile(r'^(\s*)' + VIS + r'((?:const |unsafe )?(?:fn|struct|const|static|enum|type) '
                      + re.escape(name) + r'\b.*)$')


def sig(lines, k, pat):
    """The definition at line `k` without its visibility and its whitespace, up
    to its body: rustfmt may wrap it differently once the visibility changes."""
    text = pat.match(lines[k]).group(2) + ''.join(lines[k + 1:k + 8])
    return re.sub(r'\s+', '', text.split('{')[0].split(';')[0].split('=')[0])


# ARC-006 renamed some items after it promoted them (`stage_b.py`).
RENAMES = dict(line.split('\t') for line in
               (ROOT / 'docs/research/module-layout/extra_renames.tsv').read_text().splitlines() if line)
items = []
for line in (ROOT / 'docs/research/module-layout/promotions.tsv').read_text().splitlines():
    rel, name, _ = line.split('\t')
    name = RENAMES.get(name, name)
    krate = crate_of(rel)
    pat = def_pattern(name)
    blines = (BASE / rel).read_text().split('\n')
    rests = [sig(blines, k, pat) for k, l in enumerate(blines)
             if pat.match(l) and l.strip().startswith('pub(crate) ')]
    if len(rests) != 1:
        sys.exit(f'{len(rests)} pub(crate) definitions of {name} in the base {rel}')
    items.append({'rel': rel, 'name': name, 'path': ROOT / 'crates' / krate / 'src' / rel,
                  'crate': krate, 'rest': rests[0], 'ladder': ladder(rel),
                  'good': len(ladder(rel)) - 1, 'try': 0})


def set_vis(item, vis):
    lines = item['path'].read_text().split('\n')
    pat = def_pattern(item['name'])
    hits = [k for k, l in enumerate(lines) if pat.match(l) and sig(lines, k, pat) == item['rest']]
    assert len(hits) == 1, (item['name'], hits)
    k = hits[0]
    m = pat.match(lines[k])
    lines[k] = m.group(1) + vis + m.group(2)
    item['path'].write_text('\n'.join(lines))


def errors(crate):
    r = subprocess.run(['cargo', 'check', '-p', crate, '--lib', '--tests', '--message-format=short'],
                       cwd=ROOT, capture_output=True, text=True)
    return r.stderr

ORDER = ['submilli-tsc-syntax', 'submilli-tsc-binder', 'submilli-tsc-checker']
for i in items:
    set_vis(i, 'pub(crate) ')
while True:
    pending = [i for i in items if i['try'] < i['good']]
    if not pending:
        break
    for i in pending:
        set_vis(i, i['ladder'][i['try']])
    failed = set()
    blocked = False
    for crate in ORDER:
        err = errors(crate)
        if not re.search(r'^error', err, re.M):
            continue
        named = {i['name'] for i in pending if re.search(r'\b' + re.escape(i['name']) + r'\b', err)}
        if not named:
            print(err[-3000:])
            sys.exit('a compile error that names no item')
        failed |= named
        # The crates above build on this one: test them in the next round.
        blocked = True
        break
    for i in pending:
        if i['name'] in failed:
            i['try'] += 1
        elif not blocked:
            i['good'] = i['try']
    for i in pending:
        set_vis(i, i['ladder'][i['good']])
    print('round:', sum(1 for i in items if i['try'] < i['good']), 'open')

with open(Path(__file__).with_name('narrowed.tsv'), 'w') as f:
    for i in items:
        f.write(f"{i['crate']}\t{i['rel']}\t{i['name']}\t{i['ladder'][i['good']].strip() or 'private'}\n")
