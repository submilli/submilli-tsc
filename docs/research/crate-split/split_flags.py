#!/usr/bin/env python3
"""ARC-007: split the one `flags.rs` into the `flags.rs` of each crate. Each
`go_flags!`/`go_enum!` block, with the comment lines right above it, goes to
the lowest crate whose code reads the type (the rust-analyzer index of the
base, `edges.tsv`); a type that nothing reads goes with its neighbors in the
checker. Blocks keep their order. Run once on the syntax crate's copy."""
import re
from pathlib import Path

CORE = {'ModuleDetectionKind', 'ModuleKind', 'NewLineKind', 'LanguageVariant', 'ScriptKind'}
SYNTAX = {'SubtreeFacts', 'NodeFlags', 'TokenFlags', 'ModifierFlags', 'FunctionFlags',
          'CommentDirectiveKind', 'TypePrecedence', 'OperatorPrecedence', 'OuterExpressionKinds',
          'SymbolFlags', 'ParseFlags', 'CheckFlags', 'FlowFlags', 'FindAncestorResult',
          'ModuleInstanceState', 'JSDeclarationKind', 'SemanticMeaning', 'AccessKind',
          'OperatorPrecedenceFlags'}
BINDER = {'ContainerFlags'}

src = Path('crates/submilli-tsc-syntax/src/flags.rs')
text = src.read_text()
lines = text.split('\n')
first = next(i for i, l in enumerate(lines) if l.startswith('go_'))
# Start of the first block: include its comment lines.
def block_start(i):
    while i > 0 and lines[i - 1].startswith('//'):
        i -= 1
    return i
blocks = []
i = first
while i < len(lines):
    if lines[i].startswith('go_'):
        s = block_start(i)
        name = re.match(r'go_(?:flags|enum)!\((\w+)', lines[i]).group(1)
        j = i
        while lines[j] != '});':
            j += 1
        blocks.append((name, '\n'.join(lines[s:j + 1])))
        i = j + 1
    else:
        i += 1
head_end = block_start(first)
crates = {'core': [], 'syntax': [], 'binder': [], 'checker': []}
for name, body in blocks:
    c = 'core' if name in CORE else 'syntax' if name in SYNTAX else 'binder' if name in BINDER else 'checker'
    crates[c].append((name, body))
# Every line outside the blocks is the header (checked by the caller).
rest = '\n'.join(l for l in lines[:head_end])
print(rest)
print('---', {k: len(v) for k, v in crates.items()})
HEADERS = {
    'core': ('//! The Go enum types of compiler options and of a file\'s kind and format,\n'
             '//! as `go_enum!` types. `options.rs` adds their Go methods.\n'
             '//!\n'
             '//! The crates above extend this module with their own flag types\n'
             '//! (`flags.rs` of the syntax, binder and checker crates).\n',
             'use crate::flags_macros::go_enum;'),
    'syntax': ('//! The flag and enum types of the AST, the scanner, the parser and the\n'
               '//! symbol and flow data that the binder fills, as `go_flags!` and `go_enum!`\n'
               '//! types. Their readers own what each flag means. It re-exports the core\n'
               '//! crate\'s `flags`, so `crate::flags::` names both.\n',
               'pub use submilli_tsc_core::flags::*;\nuse submilli_tsc_core::{go_enum, go_flags};'),
    'binder': ('//! The flag types of the binder, as `go_flags!` types. It re-exports the\n'
               '//! syntax crate\'s `flags`, so `crate::flags::` names both.\n',
               'pub use submilli_tsc_syntax::flags::*;\nuse submilli_tsc_core::go_flags;'),
    'checker': ('//! The flag and enum types of the checker, as `go_flags!` and `go_enum!`\n'
                '//! types. Their readers own what each flag means. It re-exports the binder\n'
                '//! crate\'s `flags`, so `crate::flags::` names all of them.\n',
                'pub use submilli_tsc_binder::flags::*;\nuse submilli_tsc_core::{go_enum, go_flags};'),
}
PROVENANCE = '\n'.join(l for l in lines[:head_end] if l.startswith('// '))
OUT = {'core': 'crates/submilli-tsc-core/src/flags.rs', 'syntax': 'crates/submilli-tsc-syntax/src/flags.rs',
       'binder': 'crates/submilli-tsc-binder/src/flags.rs', 'checker': 'crates/submilli-tsc-checker/src/flags.rs'}
for c, bs in crates.items():
    doc, uses = HEADERS[c]
    out = doc + '\n' + PROVENANCE + '\n\n' + uses + '\n\n' + '\n\n'.join(b for _, b in bs) + '\n'
    Path(OUT[c]).write_text(out)
