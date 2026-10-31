#!/usr/bin/env python3
"""ARC-010 codemod. The context is the first argument after the receiver, so a call
gets it right after `(`. rustc's own suggestion is never applied."""
import sys, time
sys.path.insert(0, '/tmp/arc010/tools')
from lib3 import *
HOLD = set('Checker Binder Parser Printer NodeFactory PseudoChecker EmitContext NameResolver NameGenerator NodeVisitor TypeWriterWalker FileLoader'.split())
TARGET = os.environ.get('CARGO_TARGET_DIR', '/tmp/arc010/work-target')
ARGS = sys.argv[1].split(' ') if len(sys.argv) > 1 else ['-p', 'goport_core', '--lib']
MAX = int(sys.argv[2]) if len(sys.argv) > 2 else 400
stats = collections.Counter(); residual = []
TOK = re.compile(r'(?<![.\w$])__cx\b')
def check():
    t = time.time()
    p = subprocess.run(['cargo', 'check', '--locked', *ARGS, '--message-format=json'], cwd=ROOT, env={**os.environ, 'CARGO_TARGET_DIR': TARGET}, capture_output=True, text=True)
    if p.returncode != 0 and not p.stdout.strip(): sys.exit('cargo did not run: ' + p.stderr[-800:])
    out = []
    for l in p.stdout.splitlines():
        try: m = json.loads(l)
        except Exception: continue
        if m.get('reason') == 'compiler-message' and m['message']['level'] == 'error': out.append(m['message'])
    return out, time.time() - t
def strip_str(l):
    l = re.sub(r'"(\\.|[^"\\])*"', lambda m: '"' + ' ' * (len(m.group(0)) - 2) + '"', l)
    return l
def resolve_local():
    while True:
        fs = scan(); by = by_file(fs); sig = {}; bodies = {}; tr_add = set()
        decl_traits = {f['tr'] for f in fs if f['decl']}
        for rel, fl in by.items():
            if not (rel.startswith('src/') or rel.startswith('tests/')): continue
            p = full(rel); text = open(p, encoding='utf8').read()
            if '__cx' not in text: continue
            lines = text.split('\n'); dirty = False
            for li in range(len(lines) - 1, -1, -1):
                l = lines[li]
                if '__cx' not in l or l.lstrip().startswith('//'): continue
                for m in reversed(list(TOK.finditer(l))):
                    after = l[m.end():m.end() + 2]
                    if after.startswith(':') and not after.startswith('::'): continue
                    if l[:m.start()].rstrip().endswith('let'): continue
                    f = inner(by, rel, li + 1)
                    if f is None: stats['nofn'] += 1; continue
                    if '__cx' in f['params']: continue
                    body = lines[f['start'] - 1:f['end']]
                    if any('let __cx =' in x for x in body): continue
                    if f['self'] and (f['imp'].split('<')[0].strip() in HOLD):
                        l = l[:m.start()] + 'self.__cx' + l[m.end():]; stats['held'] += 1; dirty = True
                    elif f['tr']:
                        if f['tr'] in decl_traits:
                            tr_add.add((f['tr'], f['name']))
                        else:
                            residual.append(('std-trait', rel, li + 1, f['tr'], f['imp'], f['name']))
                            l = l[:m.start()] + 'crate::ast::Ast::registry()' + l[m.end():]; dirty = True
                    elif f['testfn'] or f['name'] == 'main':
                        bodies[(rel, f['start'])] = f
                    else:
                        sig[(rel, f['start'], f['name'])] = f
                lines[li] = l
            if dirty: open(p, 'w', encoding='utf8').write('\n'.join(lines))
        files = {}
        def F(rel): return files.setdefault(rel, File(rel))
        for f in sig.values(): add_param(F(f['file']), f); stats['sig'] += 1
        for f in bodies.values():
            line, col = f['body']; F(f['file']).insert(line, col + 1, ' let __cx = ' + ty_of(f['file']).lstrip('&') + '::registry();'); stats['testroot'] += 1
        for tr, name in tr_add:
            for f in fs:
                if f['tr'] == tr and f['name'] == name and '__cx' not in f['params']:
                    k = (f['file'], f['start'], f['name'])
                    if k in sig: continue
                    add_param(F(f['file']), f); stats['trait-sig'] += 1
        for fl in files.values(): fl.save()
        if not sig and not bodies and not tr_add: return
def paren_after(b, i):
    d = 0
    while i < len(b):
        c = b[i:i + 1]
        if c == b'<': d += 1
        elif c == b'>': d -= 1
        elif c == b'(' and d == 0: return i
        elif c in (b';', b'{') and d == 0: return None
        i += 1
def path(fn): return os.path.normpath(os.path.join(ROOT, fn))
def rel_of(fn):
    return os.path.relpath(path(fn), PKG)
def fix_borrow(errs):
    """E0502 and friends: copy the reference at the top of the function."""
    by = by_file(scan()); todo = collections.defaultdict(dict); n = 0
    for e in errs:
        c = (e.get('code') or {}).get('code')
        sp = [x for x in e['spans'] if x['is_primary']]
        if not sp: continue
        s = sp[0]; rel = rel_of(s['file_name'])
        if c in ('E0502', 'E0503', 'E0505', 'E0506', 'E0500', 'E0501', 'E0499', 'E0716', 'E0381') and '__cx' in json.dumps(e['spans']):
            f = inner(by, rel, s['line_start'])
            if f: todo[rel][f['start']] = f
    for rel, fl in todo.items():
        L = open(full(rel), encoding='utf8').read().split('\n')
        for st, f in sorted(fl.items(), reverse=True):
            a, b = f['start'] - 1, f['end']
            for i in range(a, b): L[i] = L[i].replace('self.__cx', '__cx')
            line, col = f['body']
            L[line - 1] = L[line - 1][:col + 1] + ' let __cx = self.__cx;' + L[line - 1][col + 1:]; n += 1
        open(full(rel), 'w', encoding='utf8').write('\n'.join(L))
    stats['copies'] += n
    return n
def fix_static(errs):
    """A parameter that must outlive the call: it builds a holder or a stored closure."""
    by = by_file(scan()); todo = collections.defaultdict(dict); n = 0
    for e in errs:
        c = (e.get('code') or {}).get('code')
        txt = json.dumps(e['spans']) + e['message']
        if not ('__cx' in txt and (c in ('E0521', 'E0621', 'E0597', 'E0515', 'E0700') or c is None)): continue
        sp = [x for x in e['spans'] if x['is_primary']]
        if not sp: continue
        s = sp[0]; rel = rel_of(s['file_name']); f = inner(by, rel, s['line_start'])
        if f: todo[rel][f['start']] = f
    for rel, fl in todo.items():
        L = open(full(rel), encoding='utf8').read().split('\n')
        for st, f in fl.items():
            for i in range(f['start'] - 1, f['end']):
                if '__cx: &crate::ast::Ast' in L[i] or '__cx: &ts_goport::ast::Ast' in L[i]:
                    L[i] = L[i].replace('__cx: &crate::ast::Ast', "__cx: &'static crate::ast::Ast").replace('__cx: &ts_goport::ast::Ast', "__cx: &'static ts_goport::ast::Ast"); n += 1; break
        open(full(rel), 'w', encoding='utf8').write('\n'.join(L))
    stats['static'] += n
    return n
it = 0
while it < MAX:
    it += 1
    resolve_local()
    errs, dt = check()
    codes = collections.Counter((e.get('code') or {}).get('code') for e in errs)
    print(f'iter {it}: {dt:.0f}s errors {sum(codes.values())} {codes.most_common(7)} stats {dict(stats)} residual {len(residual)}', flush=True)
    json.dump(errs, open('/tmp/arc010/last-errs.json', 'w'))
    edits = collections.defaultdict(set); manual = 0
    for e in errs:
        code = (e.get('code') or {}).get('code')
        sp = [s for s in e['spans'] if s['is_primary']]
        if not sp: continue
        s = sp[0]
        if code in ('E0061', 'E0057'):
            ch = json.dumps(e['children'])
            if '__cx' not in ch and 'Ast' not in ch: continue
            mm = re.search(r'takes (\d+) arguments? but (\d+) arguments? (was|were) supplied', e['message'])
            if mm and int(mm.group(2)) >= int(mm.group(1)):
                residual.append(('extra-arg', s['file_name'], s['line_start'])); manual += 1; continue
            if s.get('expansion') and 'macro_rules' not in s['file_name']:
                pass
            b = open(path(s['file_name']), 'rb').read()
            start = s['byte_end'] if b[s['byte_end']:s['byte_end'] + 1] != b')' else s['byte_start']
            i = paren_after(b, start)
            if b[s['byte_start']:s['byte_start'] + 1] == b'(': i = s['byte_start']
            if i is None:
                residual.append(('no-paren', s['file_name'], s['line_start'])); manual += 1; continue
            j = i + 1
            while b[j:j + 1].isspace(): j += 1
            ins = b'__cx' if b[j:j + 1] == b')' else b'__cx, '
            edits[s['file_name']].add((i + 1, i + 1, ins)); stats['arg'] += 1
        elif code == 'E0063' and '__cx' in e['message']:
            b = open(path(s['file_name']), 'rb').read()
            i = b.index(b'{', s['byte_start'])
            edits[s['file_name']].add((i + 1, i + 1, b' __cx: __cx,'))
        elif code in ('E0593',):
            for x in e['spans']:
                if x['is_primary'] and x.get('text'):
                    tx = x['text'][0]['text'][x['text'][0]['highlight_start'] - 1:x['text'][0]['highlight_end'] - 1]
                    amp = tx.startswith('&')
                    if amp: tx = tx[1:]
                    if re.fullmatch(r'[A-Za-z_:0-9]+', tx):
                        last = tx.split('::')[-1]
                        if '::' in tx and tx.split('::')[-2] in ('Node', 'NodeList', 'ModifierList', 'NodeSlice'):
                            rep = f'|__n| __n.{last}(__cx)'
                        else:
                            rep = f'|__n| {tx}(__cx, __n)'
                        if amp: rep = '&' + rep
                        edits[x['file_name']].add((x['byte_start'], x['byte_end'], rep.encode())); stats['wrap'] += 1
    if not edits:
        if not errs: print('fixed point', flush=True); break
        if fix_borrow(errs): continue
        if fix_static(errs): continue
        print('stuck', len(errs), flush=True); break
    for fn, es in edits.items():
        b = open(path(fn), 'rb').read()
        for st, en, r in sorted(es, reverse=True):
            b = b[:st] + r + b[en:]
        open(path(fn), 'wb').write(b)
json.dump({'stats': stats, 'residual': residual}, open('/tmp/arc010/state.json', 'w'), indent=0)
