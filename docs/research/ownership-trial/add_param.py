#!/usr/bin/env python3
"""Probe: add a dummy context parameter to every method of `impl <Ty> {` blocks,
so rustc lists each call site as E0061. Scratch tool, never runs in the repo."""
import re, sys
root, ty, files = sys.argv[1], sys.argv[2], sys.argv[3:]
hdr = re.compile(r'^impl %s \{\s*$' % ty)
fn = re.compile(r'^(\s*(?:pub(?:\([a-z]+\))? )?(?:const )?fn [a-z_0-9]+(?:<[^>]*>)?\(\s*(?:&(?:mut )?)?self)(\s*[,)])')
SKIP = {'is_nil', 'is_some', 'get', 'file_index', 'node_id', 'new', 'new_slow', 'new_store_slow'}
for f in files:
    p = f'{root}/{f}'
    out, depth, inside, n = [], 0, False, 0
    for line in open(p, encoding='utf8'):
        if not inside and hdr.match(line):
            inside, depth = True, 0
        if inside:
            m = fn.match(line)
            if m and depth == 1:
                name = re.search(r'fn ([a-z_0-9]+)', line).group(1)
                if name not in SKIP:
                    line = m.group(1) + ', __cx: crate::core::ProbeCx' + m.group(2) + line[m.end():]
                    n += 1
            code = re.sub(r'//.*', '', line)
            code = re.sub(r"'(\\.|[^\\'])'", "' '", code)
            code = re.sub(r'"(\\.|[^"\\])*"', '""', code)
            depth += code.count('{') - code.count('}')
            if depth == 0:
                inside = False
        out.append(line)
    open(p, 'w', encoding='utf8').writelines(out)
    print(f, n)
