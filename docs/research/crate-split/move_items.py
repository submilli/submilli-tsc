#!/usr/bin/env python3
"""ARC-007 stage 2: item moves between files, by line range of the base files
(as `move_files.py` placed them). Run once, right after stage 1. Each range is
a whole item with its comments; the work item lists what moved and why."""
from pathlib import Path

def lines(p):
    return Path(p).read_text().split('\n')

PROG = 'crates/submilli-tsc-program/src/program.rs'
PUB = 'crates/submilli-tsc-program/src/program/publish.rs'
prog = lines(PROG)
pub = lines(PUB)
def take(ls, a, b):  # 1-based inclusive
    return ls[a - 1:b]

# The parse-side fields of Go `ast.SourceFile` (program.rs 33-80, 121-171),
# the lazy JSDoc parse (publish.rs 83-126) and the file info of parsed
# stores (publish.rs 128-171, 350-420) go to the syntax crate: they read
# only the `Ast` and the parser.
file_info = (take(prog, 33, 80) + [''] + take(prog, 121, 171) + [''] + take(pub, 83, 126) + ['']
             + take(pub, 128, 171) + [''] + take(pub, 350, 420))
# The checker pool and the diagnostics pipeline (program.rs 708-end, with
# its tests) go to the checker crate.
pool = take(prog, 708, len(prog))

keep_prog = take(prog, 1, 32) + take(prog, 81, 120) + take(prog, 172, 707)
keep_pub = take(pub, 1, 82) + take(pub, 172, 349) + take(pub, 421, len(pub))
Path(PROG).write_text('\n'.join(keep_prog).rstrip('\n') + '\n')
Path(PUB).write_text('\n'.join(keep_pub))
Path('crates/submilli-tsc-syntax/src/ast/file_info.rs').write_text('\n'.join(file_info) + '\n')
Path('crates/submilli-tsc-checker/src/program.rs').write_text('\n'.join(pool))
