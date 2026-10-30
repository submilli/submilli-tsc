#!/usr/bin/env python3
"""Second codemod: the context is always the first argument after the receiver, so a call
site gets it right after `(`. rustc's own suggestion is NOT used: it reorders same-typed args."""
import json, os, re, subprocess, sys, collections, time
ROOT = sys.argv[1]; TARGET = sys.argv[2]; PKG = sys.argv[3] if len(sys.argv) > 3 else 'goport_core'
SRC = f'{ROOT}/crates/ts_goport/src'
CG = '/tmp/arc001/cg-target/release/cg'
HOLD = set(os.environ.get('HOLDERS', 'Checker Binder Parser Printer NodeFactory PseudoChecker EmitContext NameResolver NameGenerator NodeVisitor TypeWriterWalker NewProgram FileLoader').split())
TY = 'crate::core::ProbeCx'; VAL = 'crate::core::ProbeCx::default()'
stats = collections.Counter(); residual = []
def check():
    t = time.time()
    p = subprocess.run(['cargo', 'check', '--locked', '-p', PKG, '--message-format=json'], cwd=ROOT, env={**os.environ, 'CARGO_TARGET_DIR': TARGET}, capture_output=True, text=True)
    if p.returncode != 0 and not p.stdout.strip():
        sys.exit('cargo did not run: ' + p.stderr[-400:])
    out = []
    for l in p.stdout.splitlines():
        try: m = json.loads(l)
        except Exception: continue
        if m.get('reason') == 'compiler-message' and m['message']['level'] == 'error': out.append(m['message'])
    return out, time.time() - t
def fns():
    o = subprocess.run([CG, SRC], capture_output=True, text=True).stdout
    by = collections.defaultdict(list)
    for l in o.splitlines():
        f = json.loads(l); by[f['file']].append(f)
    return by
def path(fn): return os.path.normpath(os.path.join(ROOT, fn))
def inner(by, file, line):
    best = None
    for f in by.get(file, []):
        if f['start'] <= line <= f['end'] and (best is None or f['end'] - f['start'] < best['end'] - best['start']): best = f
    return best
def imp_ty(f):
    i = f['imp']
    return i, i.split(' for ')[-1].split('<')[0].strip(), ' for ' in i
def sig_insert(text_lines, f):
    start = f['start'] - 1
    src = ''.join(text_lines[start:])
    m = re.search(r'\bfn\s+%s\b' % re.escape(f['name']), src)
    if not m: return None
    i = m.end(); d = 0
    while i < len(src):
        c = src[i]
        if c == '<': d += 1
        elif c == '>' and src[i-1] != '-': d -= 1
        elif c == '(' and d == 0: break
        i += 1
    j = i + 1
    while src[j].isspace(): j += 1
    rest = src[j:]
    if f['self']:
        k = re.match(r'(&\s*(\'[a-z_]+\s+)?(mut\s+)?|mut\s+)?self\b(\s*:\s*[^,)]*)?', rest)
        if not k: return None
        e = j + k.end()
        new = src[:e] + ', __cx: ' + TY + src[e:]
    elif rest.startswith(')'):
        new = src[:j] + '__cx: ' + TY + src[j:]
    else:
        new = src[:j] + '__cx: ' + TY + ', ' + src[j:]
    text_lines[start:] = [new]
    return True
TOK = re.compile(r'(?<![.\w])__cx\b')
def resolve_local():
    while True:
        by = fns(); sigs = {}
        for file, fl in by.items():
            p = f'{SRC}/{file}'
            text = open(p, encoding='utf8').read()
            if '__cx' not in text: continue
            lines = text.split('\n'); dirty = False
            for li in range(len(lines) - 1, -1, -1):
                l = lines[li]
                if '__cx' not in l or l.lstrip().startswith('//'): continue
                for m in reversed(list(TOK.finditer(l))):
                    if l[m.end():m.end()+1] == ':' or l[:m.start()].rstrip().endswith('let'): continue
                    f = inner(by, file, li + 1)
                    if f is None:
                        l = l[:m.start()] + VAL + l[m.end():]; residual.append(('macro/const', file, li + 1)); dirty = True; continue
                    if '__cx' in f['params']: continue
                    if any('let __cx = self.__cx' in x for x in lines[f['start']-1:f['end']]): continue
                    imp, ty, is_tr = imp_ty(f)
                    if f['self'] and ty in HOLD and not is_tr:
                        l = l[:m.start()] + 'self.__cx' + l[m.end():]; stats['held'] += 1; dirty = True
                    elif is_tr or f['trait']:
                        l = l[:m.start()] + VAL + l[m.end():]; residual.append(('trait ' + imp, file, f['name'])); dirty = True
                    else:
                        sigs[(file, f['start'], f['name'])] = f
                lines[li] = l
            if dirty: open(p, 'w', encoding='utf8').write('\n'.join(lines))
        byf = collections.defaultdict(list)
        for (file, start, name), f in sigs.items(): byf[file].append(f)
        for file, fl in byf.items():
            p = f'{SRC}/{file}'
            ls = open(p, encoding='utf8').readlines()
            for f in sorted(fl, key=lambda f: -f['start']):
                if sig_insert(ls, f): stats['sig'] += 1
                else: residual.append(('sig-fail', file, f['name']))
                ls = ''.join(ls).splitlines(keepends=True)
            open(p, 'w', encoding='utf8').write(''.join(ls))
        if not sigs: return
def paren_after(b, i):
    # first `(` at turbofish depth 0 after the callee span
    d = 0
    while i < len(b):
        c = b[i:i+1]
        if c == b'<': d += 1
        elif c == b'>': d -= 1
        elif c == b'(' and d == 0: return i
        elif c in (b';', b'{') and d == 0: return None
        i += 1
it = 0
while True:
    it += 1
    resolve_local()
    errs, dt = check()
    codes = collections.Counter((e.get('code') or {}).get('code') for e in errs)
    print(f'iter {it}: {dt:.0f}s errors {sum(codes.values())} {codes.most_common(7)} stats {dict(stats)} residual {len(residual)}', flush=True)
    edits = collections.defaultdict(set)
    for e in errs:
        code = (e.get('code') or {}).get('code')
        sp = [s for s in e['spans'] if s['is_primary']]
        if not sp: continue
        s = sp[0]
        if code == 'E0061' and any('ProbeCx' in (ch.get('rendered') or '') or any('ProbeCx' in (x.get('suggested_replacement') or '') for x in ch['spans']) for ch in e['children']):
            if s.get('expansion'):
                residual.append(('macro-call', s['file_name'].split('/src/')[-1], s['line_start']))
            b = open(path(s['file_name']), 'rb').read()
            # the callee span: for a method it is the name; for a fn the path; `(` follows
            i = paren_after(b, s['byte_end'] if b[s['byte_end']:s['byte_end']+1] != b')' else s['byte_start'])
            if i is None or b[s['byte_start']:s['byte_start']+1] == b'(':
                i = s['byte_start'] if b[s['byte_start']:s['byte_start']+1] == b'(' else None
            if i is None: residual.append(('no-paren', s['file_name'].split('/src/')[-1], s['line_start'])); continue
            j = i + 1
            while b[j:j+1].isspace(): j += 1
            ins = b'__cx' if b[j:j+1] == b')' else b'__cx, '
            edits[s['file_name']].add((i + 1, i + 1, ins)); stats['arg'] += 1
        elif code == 'E0063' and '__cx' in e['message']:
            b = open(path(s['file_name']), 'rb').read()
            i = b.index(b'{', s['byte_start'])
            edits[s['file_name']].add((i + 1, i + 1, b'__cx: Default::default(), '))
        elif code == 'E0593':
            for x in e['spans']:
                if x['is_primary'] and x.get('text'):
                    t = x['text'][0]['text'][x['text'][0]['highlight_start']-1:x['text'][0]['highlight_end']-1]
                    if re.fullmatch(r'[A-Za-z_:0-9]+', t):
                        edits[x['file_name']].add((x['byte_start'], x['byte_end'], ('|__n| %s(__cx, __n)' % t).encode()))
    if not edits:
        # No edit left is not the end: E0282 at a closure argument hides the
        # E0061 behind it, so errors here mean the count is not final.
        if errs:
            json.dump(errs, open('/tmp/arc001/cxmod-final.json', 'w'))
            sys.exit(f'stuck with {len(errs)} errors; see cxmod-final.json')
        print('fixed point', flush=True); break
    for fn, es in edits.items():
        b = open(path(fn), 'rb').read()
        for st, en, r in sorted(es, reverse=True):
            b = b[:st] + r + b[en:]
        open(path(fn), 'wb').write(b)
json.dump({'stats': stats, 'residual': residual}, open('/tmp/arc001/cxmod-state.json', 'w'))
json.dump(errs, open('/tmp/arc001/cxmod-final.json', 'w'))
