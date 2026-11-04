#!/usr/bin/env python3
"""ARC-007 stage 1: move every file of `crates/submilli-tsc` to its crate
(`git mv`, so `git diff -M` shows renames). Run once from the repository
root on the base tree. The crate roots, preludes and manifests are written by
hand afterwards; item moves between files are listed in the work item."""
import os, subprocess, sys
from pathlib import Path

# The tree whose files are listed: the base (the working tree, when run).
ROOT = Path(os.environ.get('MOVE_ROOT', '.'))

OLD = 'crates/submilli-tsc'
S = OLD + '/src/'
UTIL_FRONT = ['bundled', 'bundled.rs', 'core_bfs.rs', 'core_binarysearch.rs', 'core_nodemodules.rs',
              'json.rs', 'json_ext.rs', 'json_indexmap.rs', 'nativepath.rs', 'osutil.rs', 'semver.rs',
              'stringutil_compare.rs', 'syscall.rs', 'tspath', 'tspath.rs', 'vfs', 'vfs.rs']
MOVES = []
def mv(src, dst):
    MOVES.append((src, dst))

core = 'crates/submilli-tsc-core/'
for p in ['astdata', 'diag.rs', 'diagnostics', 'gostd', 'jsnum.rs', 'panic_value.rs', 'gostring.rs',
          'flags_macros.rs', 'options.rs']:
    mv(S + p, core + 'src/' + p)
mv(S + 'util_prelude.rs', core + 'src/prelude.rs')
mv(S + 'util_root.rs', core + 'src/lib.rs')
mv(S + 'frontend/util_prelude.rs', core + 'src/frontend/prelude.rs')
for p in UTIL_FRONT:
    if (ROOT / (S + 'frontend/' + p)).exists():
        mv(S + 'frontend/' + p, core + 'src/frontend/' + p)
mv(OLD + '/libs', core + 'libs')
mv(OLD + '/scripts/copy-libs.sh', core + 'scripts/copy-libs.sh')
mv(OLD + '/scripts/gen-unicode', core + 'scripts/gen-unicode')
mv(OLD + '/parts/util/Cargo.toml', core + 'Cargo.toml')

syn = 'crates/submilli-tsc-syntax/'
for p in ['ast', 'printer', 'scanner_util.rs', 'scanner_util', 'core.rs', 'core']:
    mv(S + p, syn + 'src/' + p)
for p in ['parser', 'scanner', 'ast_factory.rs', 'core_ext.rs', 'core_textchange.rs']:
    mv(S + 'frontend/' + p, syn + 'src/frontend/' + p)
mv(S + 'flags.rs', syn + 'src/flags.rs')
mv(S + 'prelude.rs', syn + 'src/prelude.rs')
mv(S + 'frontend/prelude.rs', syn + 'src/frontend/prelude.rs')
mv(S + 'frontend/mod.rs', syn + 'src/frontend/mod.rs')
mv(OLD + '/scripts/gen-js-case-tables.py', syn + 'scripts/gen-js-case-tables.py')
mv(S + 'compiler_root.rs', syn + 'src/lib.rs')
mv(OLD + '/parts/compiler/Cargo.toml', syn + 'Cargo.toml')

binder = 'crates/submilli-tsc-binder/'
mv(S + 'binder', binder + 'src/binder')

prog = 'crates/submilli-tsc-program/'
for p in ['compiler', 'module', 'packagejson.rs']:
    mv(S + 'frontend/' + p, prog + 'src/frontend/' + p)
for p in ['program.rs', 'program', 'modulespecifiers']:
    mv(S + p, prog + 'src/' + p)

chk = 'crates/submilli-tsc-checker/'
for p in ['checker', 'pseudochecker', 'evaluator.rs']:
    mv(S + p, chk + 'src/' + p)

# The facade keeps crates/submilli-tsc: src/lib.rs, src/bin, the CLI test and
# the diagnostic writer of the CLI, which stays at src/frontend/diagnosticwriter.rs.

harness = 'crates/submilli-tsc-conformance/'
mv(S + 'baseline', harness + 'src/baseline')
mv(OLD + '/tests/go_baselines', harness + 'tests/baselines')
mv(harness + 'tests/baselines/compiler_runner/go_regex.rs', harness + 'tests/baselines/compiler_runner/patterns.rs')
for p in ['soak.rs', 'multi_program.rs', 'multi_program', 'program_drop.rs', 'fixtures']:
    mv(OLD + '/tests/' + p, harness + 'tests/' + p)

if __name__ == '__main__':
    if '--list' in sys.argv:
        for a, b in MOVES: print(f'{a}\t{b}')
        sys.exit(0)
    for a, b in MOVES:
        Path(b).parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(['git', 'mv', a, b], check=True)
