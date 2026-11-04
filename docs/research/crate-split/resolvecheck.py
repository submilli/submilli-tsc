#!/usr/bin/env python3
"""ARC-007: does every name still resolve to the same item?

Reads the rust-analyzer SCIP index of the base and of the candidate
(`rust-analyzer scip . --output <file>` in each tree). Each reference occurrence
names the item it resolves to by its definition path. Lines of each base file
are aligned with the lines of the candidate files it went to (equal text after
stripping indentation), and on every aligned line the items its names resolve
to are compared, after mapping each base definition to its candidate
definition: the same path with the package dropped, or, for an item that moved,
the one new candidate definition with the same last segments. Prints the lines
whose resolution differs and the counts; lines that do not align are the edited
lines, listed in `resolvecheck-unaligned.txt`.

    resolvecheck.py base.scip cand.scip
"""
import collections, difflib, re, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import os  # noqa: E402
os.environ.setdefault('MOVE_ROOT', sys.argv[3] if len(sys.argv) > 3 else '/tmp/arc007/base')
from move_files import MOVES  # noqa: E402


def varint(b, i):
    r = s = 0
    while True:
        c = b[i]; i += 1
        r |= (c & 0x7f) << s; s += 7
        if c < 0x80:
            return r, i


def fields(b, i, end):
    while i < end:
        k, i = varint(b, i)
        f, w = k >> 3, k & 7
        if w == 0:
            v, i = varint(b, i); yield f, v, None
        elif w == 2:
            n, i = varint(b, i); yield f, i, i + n; i += n
        elif w == 1:
            i += 8
        elif w == 5:
            i += 4
        else:
            raise ValueError(w)


def packed(b, s, e):
    out = []
    while s < e:
        v, s = varint(b, s); out.append(v)
    return out


PKG = re.compile(r'^rust-analyzer cargo (\S+) \S+ ')


def load(path):
    """{file: [(line, col, symbol, is_def)]}, with the symbol `pkg|descriptor`."""
    data = Path(path).read_bytes()
    docs = {}
    for f, s, e in fields(data, 0, len(data)):
        if f != 2:
            continue
        rel = None; occs = []
        for f2, s2, e2 in fields(data, s, e):
            if f2 == 1:
                rel = data[s2:e2].decode()
            elif f2 == 2:
                rng = None; sym = None; roles = 0
                for f3, s3, e3 in fields(data, s2, e2):
                    if f3 == 1:
                        rng = packed(data, s3, e3) if e3 is not None else [s3]
                    elif f3 == 2:
                        sym = data[s3:e3].decode()
                    elif f3 == 3:
                        roles = s3
                if sym and not sym.startswith('local') and rng:
                    m = PKG.match(sym)
                    if m:
                        sym = m.group(1) + '|' + sym[m.end():]
                    occs.append((rng[0], rng[1], sym, bool(roles & 1)))
        docs[rel] = occs
    return docs


def desc(sym):
    return sym.split('|', 1)[-1]


# The core crate renamed two modules of the util crate.
UTIL_MODULES = {'lib/core/': 'lib/panic_value/', 'lib/scanner_util/': 'lib/gostring/'}


def base_desc(sym):
    pkg, _, d = sym.partition('|')
    if pkg == 'submilli-tsc-util':
        for a, b in UTIL_MODULES.items():
            if d.startswith(a):
                d = b + d[len(a):]
    return d


FILE_INFO = ('PragmaArgument', 'Pragma', 'CheckJsDirective', 'FileReference', 'CommentDirective',
             'SourceFileMetaData', 'SourceFileInfo', 'LateSourceFileInfo')
RULES = [
    (r'^test/go_baselines/', 'test/baselines/'),
    (r'/go_regex/', '/patterns/'),
    (r'^lib/program/(' + '|'.join(FILE_INFO) + r')#', r'lib/ast/file_info/\1#'),
    (r'^lib/program/(?:publish/)?(resolve_lazy_js_doc|cached_lazy_js_doc|loaded_files_of_unpublished_stores|'
     r'program_file_info|other_store_info|loaded_files_of_built_stores|publish_built_stores)\(\)', r'lib/ast/file_info/\1()'),
    (r'^lib/program/publish/tests/write_project\(\)', 'lib/frontend/compiler/test_config/write_project()'),
    (r'^lib/program/publish/tests/', 'lib/program/publish_tests/'),
    (r'^lib/ast/store/tests/', 'lib/program/store_tests/'),
    (r'^lib/core/names/tests/', 'lib/program/names_tests/'),
    (r'^lib/binder/state/tests/', 'lib/program/binder_tests/'),
    (r'^lib/modulespecifiers/util/regex_cache_tests/cached\(\)', 'lib/modulespecifiers/util/cached_pattern_count()'),
    (r'^lib/modulespecifiers/util/regex_cache_tests/', 'lib/program/modulespecifiers_tests/'),
    (r'^lib/binder/state/impl#\[FlowNode\]', 'lib/ast/misc/impl#[FlowNode]'),
    (r'^lib/modulespecifiers/types/impl#\[`Checker<\'a>`\]\[CheckerShape\]', "lib/checker/state/impl#[`Checker<'a>`][CheckerShape]"),
    (r'^lib/program/impl#\[(' + '|'.join(FILE_INFO) + r')\]', r'lib/ast/file_info/impl#[\1]'),
    (r'/DEFAULT_GO_REPO\.', '/DEFAULT_PIN_DIR.'),
    (r'/GO_REPO_ENV\.', '/PIN_DIR_ENV.'),
    # ARC-007 made these inherent methods the methods of two traits.
    (r"^(lib/checker/display/node_copy/impl#\[`NodeVisitor<'a, ExistingNodeTreeState<'a, 'c>>`\])"
     r'(existing_node_tree_visit|hook_visit_nodes?)\(\)', r'\1[ExistingNodeTreeVisitorHooks]\2()'),
    (r"^(lib/checker/display/node_copy/impl#\[`NodeVisitor<'a, ExistingNodeTreeState<'a, 'c>>`\])"
     r'(\w+)\(\)', r'\1[ExistingNodeTreeVisitorMethods]\2()'),
]


def tail(d, n=2):
    parts = re.split(r'(?<=[/#.])', d)
    return ''.join(parts[-n:])


def main():
    base = load(sys.argv[1]); cand = load(sys.argv[2])
    base_defs = {base_desc(s) for occ in base.values() for _, _, s, isdef in occ if isdef}
    cand_defs = {desc(s) for occ in cand.values() for _, _, s, isdef in occ if isdef}
    new_defs = collections.defaultdict(list)
    for d in cand_defs - base_defs:
        new_defs[tail(d)].append(d)
    mapping = {}
    unmapped = []
    for d in base_defs - cand_defs:
        r = d
        for a, b in RULES:
            r = re.sub(a, b, r)
        if r in cand_defs:
            mapping[d] = r
            continue
        c = new_defs.get(tail(d, 3), [])
        if len(c) == 1:
            mapping[d] = c[0]
        else:
            unmapped.append((d, c))

    cand_all = {desc(s) for occ in cand.values() for _, _, s, _ in occ}

    def norm_base(sym):
        d = base_desc(sym)
        if d in mapping:
            return mapping[d]
        if d in cand_all:
            return d
        for a, b in RULES:
            d = re.sub(a, b, d)
        return d

    # Base file -> candidate files.
    root = Path('.')
    moves = {}
    for a, b in MOVES:
        moves[a] = b
    def cand_path(p):
        # Moves chain: a directory moves, then a file in its new place.
        for _ in range(3):
            for a, b in sorted(moves.items(), key=lambda x: -len(x[0])):
                if p == a or p.startswith(a + '/'):
                    p = b + p[len(a):]
                    break
        return p
    EXTRA = {
        'crates/submilli-tsc/src/program.rs': ['crates/submilli-tsc-syntax/src/ast/file_info.rs',
                                               'crates/submilli-tsc-checker/src/program.rs'],
        'crates/submilli-tsc/src/program/publish.rs': ['crates/submilli-tsc-syntax/src/ast/file_info.rs',
                                                       'crates/submilli-tsc-checker/src/program/publish_tests.rs',
                                                       'crates/submilli-tsc-program/src/frontend/compiler/test_config.rs'],
        'crates/submilli-tsc/src/flags.rs': ['crates/submilli-tsc-core/src/flags.rs', 'crates/submilli-tsc-binder/src/flags.rs',
                                             'crates/submilli-tsc-checker/src/flags.rs'],
        'crates/submilli-tsc/src/binder/state.rs': ['crates/submilli-tsc-syntax/src/ast/misc.rs',
                                                    'crates/submilli-tsc-program/src/program/binder_tests.rs'],
        'crates/submilli-tsc/src/ast/store.rs': ['crates/submilli-tsc-program/src/program/store_tests.rs'],
        'crates/submilli-tsc/src/core/names.rs': ['crates/submilli-tsc-checker/src/program/names_tests.rs'],
        'crates/submilli-tsc/src/modulespecifiers/types.rs': ['crates/submilli-tsc-checker/src/checker/state.rs'],
        'crates/submilli-tsc/src/modulespecifiers/util.rs': ['crates/submilli-tsc-checker/src/program/modulespecifiers_tests.rs'],
        'crates/submilli-tsc/src/checker/utilities/syntax.rs': ['crates/submilli-tsc-syntax/src/frontend/parser/utilities.rs'],
    }
    BASE_ROOT = Path(sys.argv[3]) if len(sys.argv) > 3 else Path('/tmp/arc007/base')
    differ = []; aligned = unaligned_lines = 0
    unal = open(HERE / 'resolvecheck-unaligned.txt', 'w')
    for bfile, bocc in sorted(base.items()):
        if not bfile.startswith('crates/submilli-tsc/'):
            continue
        targets = [cand_path(bfile)] + EXTRA.get(bfile, [])
        blines = (BASE_ROOT / bfile).read_text().split('\n')
        # Align with each target in turn, the base lines that are still
        # unaligned against the next target: moved items keep their order
        # within a target, not across targets.
        bkey = [l.strip() for l in blines]
        line_map = {}
        ctag = []
        for t in targets:
            if not Path(t).exists():
                continue
            ls = Path(t).read_text().split('\n')
            ctag += [(t, k) for k in range(len(ls))]
            rest = [k for k in range(len(blines)) if k not in line_map]
            sm = difflib.SequenceMatcher(None, [bkey[k] for k in rest], [l.strip() for l in ls], autojunk=False)
            for a, b, n in sm.get_matching_blocks():
                for k in range(n):
                    line_map[rest[a + k]] = (t, b + k)
        for k in range(len(blines)):
            if k not in line_map and bkey[k]:
                unal.write(f'{bfile}:{k + 1}: {blines[k].strip()}\n')
                unaligned_lines += 1
        by_line = collections.defaultdict(list)
        for line, col, sym, isdef in bocc:
            by_line[line].append(norm_base(sym))
        cand_by = collections.defaultdict(list)
        for t in set(x for x, _ in ctag):
            for line, col, sym, isdef in cand.get(t, []):
                cand_by[(t, line)].append(desc(sym))
        for bl, syms in by_line.items():
            if bl not in line_map:
                continue
            aligned += 1
            cs = cand_by.get(line_map[bl], [])
            if sorted(syms) != sorted(cs):
                differ.append((bfile, bl + 1, line_map[bl], sorted(set(syms) - set(cs)), sorted(set(cs) - set(syms))))
    print(f'aligned lines with names: {aligned}; differing: {len(differ)}; unaligned base lines: {unaligned_lines}')
    print(f'base definitions that moved: {len(mapping)}; with no single candidate: {len(unmapped)}')
    for d, c in sorted(unmapped):
        print('  unmapped', d, c[:3])
    for f, l, (t, cl), a, b in differ:
        print(f'{f}:{l} -> {t}:{cl + 1}\n   base {a}\n   cand {b}')


if __name__ == '__main__':
    main()
