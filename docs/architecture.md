# Architecture

What the compiler is made of, who owns each piece of state, and how code
reaches it. ARC-001 wrote this document and fixed the ownership model (D-050);
CLN-003 finishes it. Where the code still differs from the model, the
"Ownership today" section says so and names the issue that closes the gap.

## Pipeline

One compilation runs on one thread (D-005):

```text
ProgramInput ──> load ─────> bind ──────> check ──────> diagnostics
                 parse       symbols      types         (typed AST, INT-004)
                 resolve     flow graph   relations
```

| Phase | Code | Output |
|---|---|---|
| Load | `frontend/compiler` (Go `compiler.NewProgram`), `frontend/parser`, `frontend/scanner`, `frontend/module` | Parsed files, resolved modules, file order, program tables |
| Bind | `binder/` | Symbols, the flow graph, binder fields of nodes |
| Check | `checker/` (with the NodeBuilder, `printer/` and `pseudochecker/` for type display) | Types, diagnostics |

`docs/runtime-contract.md` is the boundary above this: inputs arrive in
memory, and what leaves a compilation is owned data with no reference into it.

## Ownership model

**One value owns a compilation, and code reaches it by being passed a
reference to it.** There is no process state, no thread-local and no leak
(`AGENTS.md`). D-050 records the choice and its measurements.

### Owners

```text
Program                         one compilation; dropped at the end of it
├── Ast                         everything a node read needs
│   ├── files                   per-file node columns, node data and caches, by file id
│   ├── file_by_path            the lookup that a factory SourceFile reads
│   ├── synthetic               nodes that the factories make
│   └── names                   the interner
├── symbols                     the binder's SymbolArena, with the symbol id counters; a checker's copy borrows its chunks
├── options                     CompilerOptions
└── tables                      file metadata, resolved modules, include diagnostics

CheckerPool<'a>                 borrows the Program; Go's pool of one checker, made at its first use
└── Checker<'a>
    ├── program: &'a Program
    ├── ast: &'a Ast
    └── its own state           types, symbols, links, relations, synthetic flow nodes
```

`Program` (`frontend::compiler::Program`) is the merge of `core::GoProgram`,
`NewProgram` and `program::VersionTables`. `Ast` is new. A `Checker` is a value
the caller holds next to its `Program`, in a `CheckerPool` that keeps Go's order
(a program with syntactic errors never binds):

```rust
let program = Program::load(options)?;       // parses, resolves, publishes
let mut pool = CheckerPool::new(&program);
let diagnostics = get_semantic_diagnostics(&mut pool, file);  // binds, makes the checker
let output = render(&program, &diagnostics);
drop(pool);
drop(program);                               // frees what the checker made
```

`Program` and `Checker` are two values, not one: a `Program` that held its
`Checker` would borrow itself, which safe Rust cannot express. For the same
reason nothing stored in `Program` borrows its `Ast`. While a program loads,
`Ast` is a local that the loader borrows; `Program` takes it by move when the
load returns, and a `Program` reads `self.ast`. A `Program` is not `Send`: the
whole of a compilation stays on its thread.

`Program` is in `frontend::compiler` and names `crate::program` and
`crate::modulespecifiers::host`, the two modules that read it, so the three go in
one crate at the split, or the shared types move (ARC-007).

The Go `Program` methods that read a node are free functions in `program.rs`,
with the program first (`get_resolved_module(program, file, name, mode)`), where
the frontend's methods of the same Go names read a `ParsedSourceFile`.

The file lookup by path is in `Ast`, not in `Program`, because a node read needs
it: `source_file_info` of a factory SourceFile reads the parsed file with its
path (`published_source_file`), and `is_external_module`, `source_file_imports`
and the JSDoc tag reads go through it. A printer that needs a symbol takes
`symbols: &SymbolArena`, the rule for `ast` functions below, not `&Program`
(`is_unique_local_name`). So `&Program` is read by the checker, the loader, module
specifier generation and the baseline writer, and everything else reads `Ast`.

### How code reaches the owner

- **Handles stay ids.** `Node`, `SymbolId`, `TypeId`, `FlowNodeId`, `Name` are
  `Copy` ids that mean nothing alone; `docs/clean-code.md` forbids references
  into parser arenas in semantic data. Semantic tables, links and diagnostics
  keep holding ids, with no lifetime.
- **Every read takes the owner.** The context is the first parameter after the
  receiver: `node.kind(ast)`, `is_class_like(ast, node)`,
  `node.for_each_child(ast, |child| ..)`.
- **`&'a Ast` is one word and `Copy`.** A holder keeps it in a field, so a read
  in a `&mut self` method does not borrow `self`:
  `self.check_type(node.parent(self.ast))`. The holders are `Checker`, `Binder`,
  `Parser`, `Printer`, both `NodeFactory`s, `EmitContext`, `PseudoChecker`,
  `NameResolver`, `NameGenerator`, `NodeVisitor`, `TypeWriterWalker` and
  `FileLoader`, the set the trial needed, without its `NewProgram`, which became
  the owner. The printer's `NodeFactory` reads the field of the `ast::NodeFactory`
  it holds (`base`) through `Deref`. Each is generic over the lifetime of the
  `Ast`; a borrow of a checker in a visitor state is a second lifetime
  (`ExistingNodeTreeState<'a, 'c>`), because `Checker<'c>` is invariant.
  `EmitContext<'a>` is covariant: `new_emit_context` makes it and its factory
  together (`Rc::new_cyclic`), so `&'s EmitContext<'a>` is `&'s EmitContext<'s>`.
- **Free functions and helpers take `ast: &Ast`.** That is how Go's implicit
  global becomes visible, and it is the whole cost of the model: 1,680
  signatures and about 14,300 call sites
  (`docs/research/2026-10-30-ownership-trial.md`).
- **Interior mutability stays narrow.** `Ast` is shared by `&` in every phase. A
  cell that holds only values becomes a field with the same `RefCell`, and
  `OnceCell` and `Cell` replace `OnceLock` and atomics. This moves state without
  moving an algorithm. Making the phases `&mut` is a later cleanup (SAF-004 and
  after), not a requirement of the model.
- **A cell that keeps a `&'static` into its own owner changes shape**, because
  that would be a self-reference; see "Storage inside `Ast`". This keeps the key,
  the value and the order of computing, so it is a representation change, and the
  issue that makes it records it.
- **A closure that must outlive a borrow copies the reference first**
  (`let ast = self.ast;`). The trial needed this at 14 sites. A stored closure
  (`Rc<dyn Fn ..>`) that captures the context gets `+ 'a` on its `dyn` type; one
  that takes the checker reads `c.ast` instead, so it needs no lifetime.
- **A list handle read at each use carries the owner** (`NodeSlice<'a>`), so
  `for child in node.statements(ast)` stays a plain loop; an iterator's `next`
  has no parameter to take it from. The variants that read a store or an arena
  hold it, so `NodeSlice::NIL` and `from_nodes` need none. A stored list stays a
  `NodeList` id.
- **Traits that cannot take a parameter** (`Display`, `Hash`, `Ord`, `Iterator`)
  do not read the owner. `Name` loses `Deref<Target = str>`, `Display` and its
  text `Ord`: code asks `ast.names.text(name)`. Own traits (`ChildVisit`,
  `EndLike`, `Discriminator`, `ModuleSpecifierGenerationHost`) take the
  parameter.

### Storage inside `Ast`

| State | Shape | Why |
|---|---|---|
| Published files | `OnceCell<Box<[FileBlock]>>`, set once at the publish of the program, by file id | A program publishes all its files at once, so no growable table is needed under `&`; a read is the pointer, the length and a bounds check, the shape the trial measured. The 4 MiB `FILE_BLOCKS` table goes. ARC-003 measures it |
| Files being parsed | A table of `RefCell<FileStore>` in the build state, and a file index in a `Cell` for `ACTIVE` | `ACTIVE`, `DETACHED`, `SPARE_CELL` and `SPARE_BUILD_CELLS` hold `&'static RefCell<FileStore>`, a reference into their own owner |
| Node columns | `Box<[T]>`; `Cell` for what the bind writes | The columns are `&'static` and atomic today |
| Node data | `OwnedAst` | It has no leak and holds the whole floor (D-050) |
| Interner | Text by id in append-only chunks of `OnceCell<Box<str>>`, as `TEXTS` is today; hash to id in a `RefCell` map | `Shard.ids` and `CACHE` hold `&'static str`. Chunks give `text(&self) -> &str` with no guard |
| `LAZY_JSDOC`, `JOINED_TEXT` | A per-slot `OnceCell` column of the file | Per-node entries added at check time that hand out a borrow, which a `RefCell` map cannot do |
| `SUBTREE_FACTS` and other `Copy` caches | A `Cell` column of the file | No borrow leaves the read |
| Line maps, name tables, position and declaration maps | A `OnceCell` per file | Computed once per file |

### What the model rules out, and what it does not

- A read after the compilation ends through a holder: `Checker<'a>` cannot
  outlive `Program`, so "file version N is released" stops being a runtime panic.
- Two compilations seeing each other: nothing is shared, so tests run on
  parallel threads.
- Go-emulated ids depending on what ran before: the id counters are per
  program, so a second compilation in a process computes what a first one does.

**A new failure mode.** Handles have no lifetime and file ids start at 0 in each
`Ast`, so a `Node` read with another `Ast` gives wrong data and no error; until
ARC-003 file ids are unique in the process, so such a read still works, and test
roots that parse with no program hold an `Ast` of their own. A flow id of another
checker is the same (`Checker::synthetic_flow`). The rule is that no id leaves the
scope of its `Program`: a `Diagnostic` holds a `Node`, so it is rendered or
projected before the drop, and the contract's types hold none. The corpus harness
is the one place that breaks it today: when the two programs of a configuration
disagree on a count, `compile_files_with_host` renders diagnostics of the first
through the second's `Ast`. ARC-003 makes it render them with their own program.

## Rejected models

| Model | Reach | Why not |
|---|---|---|
| Thread-local session | `n.kind()` reads a scoped thread-local | No call site changes, but `AGENTS.md` and `docs/refactor-rules.md` forbid thread-locals, and the end state has none in compiler code. It also keeps the failure mode: a read outside the scope is a runtime panic |
| Reference handles, `Node<'a>` (rustc's `&'hir`) | `n.kind()` with the arena in the handle | 438 of 1,309 named types and 5,313 of 10,832 function signatures would carry the lifetime, and `Symbol`, `Type` and `Diagnostic` with them; `docs/clean-code.md` forbids references into arenas in semantic data; `Cell` fields make `Node<'a>` invariant, so a print scope cannot free its nodes early |
| Interning `Name` by `Rc<str>` | `Name` keeps `Deref` | 16 bytes against 4 in packed columns, a refcount write per clone, and text comparison when two names come from different interners; the interner's surface is only about 500 sites |

## Ownership today

D-001 to D-049 kept the Go port's state where it was. This is what remains,
after DEL-011, the ARC-001 prototype, ARC-009, which deleted the sharing between
program versions, and ARC-002, which made `Program` the owner of a compilation
(D-054). Every thread-local and mutable static is
in `docs/work-items/ARC-001-inventory.md` with its owner and issue.

| State | Today | Owner | Issue |
|---|---|---|---|
| AST context | `Ast` is owned by `Program` and holds the file lookup and the program's synthetic owner; its node reads still go through a handle on `FILE_BLOCKS` and `HIGH_BLOCKS`. A holder keeps `&'a Ast`. A test that parses with no program makes its own with `Ast::new` | `Program` | ARC-003 |
| Node records | `FILE_BLOCKS`, `HIGH_BLOCKS` statics; per-file columns leaked as `&'static`; `BUILD`, `ACTIVE` and `DETACHED` thread-locals while parsing | `Ast::files` | ARC-003 |
| Node data | `AST_ARENA` (leaked bump chunks) for a static parse, `OwnedAst` (owned boxes) for a freeable parse | `OwnedAst` only, inside `Ast::files` | ARC-003 |
| File liveness | `FileVersion`, pins, hot slots, pooled blocks, node shells, `PerFileMap`, `FileRef` guards | Deleted: a `Program` owns all its files and nothing outlives it | ARC-003 |
| Synthetic nodes | `ARENA` thread-local, owners, print scopes | `Ast::synthetic`; a print scope becomes a guard that holds `&Ast` (SAF-014 finishes it) | ARC-004 |
| Interner | `core::intern` statics, thread-local caches, `lib_names` preload, `LazyLock<Name>` constants | `Ast::names`; well-known names are constants of a fixed seed list | ARC-011 |
| Per-file caches | `ECMA_LINE_MAPS`, `NAME_TABLES`, `POSITION_MAPS`, `DECLARATION_MAPS`, `IDENTIFIER_SETS`, `SUBTREE_FACTS`, `JOINED_TEXT`, `LAZY_JSDOC` | `Ast::files`, as "Storage inside `Ast`" says | ARC-004 |
| Node ids | `NODE_IDS`; the counter is `Ast`'s | `Ast` | ARC-004 |
| Symbol ids | `SYMBOL_IDS` (by the binder arena of a program, D-052), `OWN_SYMBOL_IDS`, `NEXT_KEY`; the counters are per program (`SymbolIdCounters`, D-054), shared by a binder arena and its checker copies | `SymbolArena` | ARC-004 |
| Module specifier cache | `REGEX_PATTERN_CACHE` | `Checker` | ARC-004 |
| File system | `OS_OVERRIDE`, `OS_VFS`, `OVERRIDE_FS`, `WRAPPED_OS_FS` | The host passed to `Program::load` | ARC-005 |
| Go runtime emulation | `GO_RECOVER_DEPTH`, `UNPORTED_NAMES`, `gostd::local` | Deleted with R-17 and R-18 | SAF-002, ARC-008 |
| Immutable tables | Unicode tables, keyword maps, the diagnostic catalog, regular expression aliases | Stay: constants, no program data | ARC-005 lists them |

`GoFile` and the binder's per-file data move with the node records. Node ids
keep their shape: file id in the high half, slot + 1 in the low half.

Reads in `ast/store.rs` keep their structure: one lookup (`file_block`, then
`ast.file_block`) and the same columns.

## Migration

`docs/plan.md` holds the rows; this is the reasoning. Deletions came first so
that later issues thread less code (ARC-009, D-052). The node context is threaded next, while the
store is still global, as a mechanical change whose only runtime effect is one
more argument: `Ast` starts as a `&'static` handle on the registry. Threading it
before `Program` matters, because the AST predicates reach `Program` only through
the file lookup: with the lookup in `Ast`, ARC-002 does not thread `&Program`
through them and ARC-010 again (172 signatures in 60 files become 131 in 39). Only
then does state move, one owner at a time.

| Order | Issue | What | Size | Kind |
|---|---|---|---|---|
| 1 | ARC-010 | Thread `&Ast`, at first a `&'static` handle on the registry, as in the trial | Measured on the change: 1,831 library signatures (102 of them `&'static Ast`), 12 holder fields; 156 files. The figures of the trial were 1,680, 14 and 14,300 | Mechanical, `perf` |
| 2 | ARC-002 | `Program` owns options and tables; `prog()` goes; `'a` reaches the holders | Measured on the change: 162 files, 4,061 lines added and 5,143 removed (`docs/work-items/ARC-002.md`); the 13 holders and 221 impl headers; 15 cells | Ownership |
| 3 | ARC-003 | The node store moves into `Ast`; the leaked AST arena, file liveness and the second node tier go | `ast/store.rs`, `ast/file_version.rs`; 37 cells | Ownership, `perf` |
| 4 | ARC-004 | Synthetic nodes, per-file caches, ids | `ast/synthetic.rs`; 31 cells | Ownership, `perf` |
| 5 | ARC-011 | The interner and lib names | About 500 `Name` sites; 18 cells | Ownership, `perf` |
| 6 | ARC-005 | Remaining leaks and statics; the soak test | The inventory's remainder: 35 cells, 29 of them immutable tables to list | Ownership, `perf` |

ARC-008 and SAF-002 own the last Go emulation cells, so the end state "no
`thread_local!` in compiler code" is checked at SAF-002; each earlier row accepts
on its own cells.

A line of ARC-010 is one context added to an existing line, so the erase check
below lets a reviewer read the short list that is not mechanical. The measured
cost of each step is in D-050 and, for ARC-010, in its work item. For ARC-003 the owned
tier measured +15.5% corpus CPU and +3.3% project instructions with the pins it
deletes still in place; that is a measurement, not a bound, because the cause of
the gap is not traced, and ARC-003 traces it.

## Method for mechanical migrations

The trial established how to thread a parameter through this code base safely.
`docs/research/2026-10-30-ownership-trial.md` has the details and the tools.

1. **Let rustc find the sites, not grep.** Add the parameter and collect `E0061`
   from `--message-format=json`: exact sites, with macro expansions resolved.
   Grep miscounted because `.kind()` and `.name()` are also methods of other
   types.
2. **Never apply rustc's "provide the argument" suggestion.** When two arguments
   have the same type it reorders them (`update_node(updated, node, ..)` became
   `update_node(node, updated, ..)`), which compiles. The context is always the
   first argument after the receiver, so insert it right after `(`.
3. **A fixed point is an empty error list.** A closure argument gives `E0282`, not
   `E0061`, so "no edit left" with errors means the count is not final.
4. **Prove it with an erase check.** Delete the context from the result and
   compare with the base, ignoring whitespace. What remains is exactly the list
   of non-mechanical edits for the reviewer. The check must lex the source and
   keep braces, `;`, literals and comments (`docs/research/ownership-trial/arc010/erase-tok.py`):
   the ARC-010 review planted five edits that a regular expression normalizer did
   not see. On the trial it was 171 diff lines of
   struct fields and closure wrappers, and no moved argument.
5. **Keep the floor byte for byte.** Compare `results.tsv` with the base entry
   by entry, messages included.

## Port conventions

This section replaces the rules of the upstream `PORTING.md` that still describe
the code. ARC-006 to ARC-008, SAF and CLN change them; each change updates this
section.

### Names

- Go names become `snake_case` with the same words (`getTypeOfSymbol` to
  `get_type_of_symbol`), and Rust keywords get a trailing underscore (`type_`).
  An exported and an unexported Go name that collide: the exported one ends in
  `_exported`.
- Go flag constants become associated constants of generated flag types
  (`TypeFlagsAny` to `TypeFlags::ANY`). `a&b != 0` is `a.intersects(b)`.
- `ast.KindFoo` is `SyntaxKind::Foo`; `JSDoc...` is spelled `JsDoc...`.
- Diagnostics keep Go's names: `diag::Type_0_is_not_assignable_to_type_1`.
- Go `checker` functions that touch checker data are `impl Checker` methods;
  the rest are free functions. `ast` and `binder` functions that take a symbol
  take `symbols: &SymbolArena` first.

### Types

| Go | Rust |
|---|---|
| `*ast.Node` and its aliases | `Node` (`Copy`; `Node::NIL` is nil) |
| `*ast.NodeList`, `*ast.ModifierList` | `NodeList`, `ModifierList` (`Copy` handles) |
| `*ast.Symbol`, `ast.SymbolTable`, `*ast.FlowNode` | `SymbolId`, `SymbolTable`, `FlowNodeId` |
| `*Type`, `*Signature`, `*IndexInfo`, `*TypePredicate`, `*TypeMapper`, `*InferenceContext` | `TypeId`, `SignatureId`, `IndexInfoId`, `TypePredicateId`, `MapperId`, `InferenceContextId` |
| `*InferenceInfo` | `usize` into `inference_contexts[ctx].inferences`, with the context id |
| `*diagnostics.Message` | `&'static Message` |
| `int` | `i32` (`int64` is `i64`; a value that can pass 2^31 stays `i64`, such as `Parser::identifier_count`) |
| `func(*ast.Node) bool` parameter | `impl FnMut(Node) -> bool`, or `fn(&Ast, Node) -> bool` for a Go function value |
| `func(*Type) bool` parameter | `&mut dyn FnMut(&mut Checker, TypeId) -> bool` |
| `map[K]V` | `FxHashMap<K, V>`; `IndexMap` where Go's iteration order reaches output |

A handle is nil when zero: `x == nil` is `x.is_nil()`. `Option<Handle>` arrives
with SAF-004 and SAF-007. Copy what you need out of an arena entry before calling
another `&mut self` method; clone a `Vec` you iterate while calling one.

### Checker data

`Checker` holds its arenas: `symbols` (from the program's binder symbols),
`types`, `signatures`, `index_infos`, `type_predicates`, `mappers`,
`inference_contexts`. Each has a dummy entry at index 0, so a handle of 0 stays
nil (SAF-007 removes the dummies). A new entry is pushed and its id is its index,
so Go's `TypeId` order holds; type ids decide union order, so creation order is
an invariant. Symbol ids are given on first request, in Go's order, and they reach
output: a late-bound name holds one (`__@k@<id>`), the node builder counts its
length, and `compare_symbols` compares such names as text. Keep every call that
gives an id, in order. `ChunkedArena` keeps entries in chunks so growth copies
nothing.
Link stores are paged per file (`LinkStore`, `SparseLinkStore`). The port keeps
every mapper and inference context of a run, so `TypeMapper` and
`InferenceContext` stay small; compile-time asserts hold their sizes.

### AST reads

- Every read takes the context first (`node.kind(ast)`), and the node read
  macros (`by_data!`, `with_data!`, `list_of!`, ...) take it as their first
  argument.
- `Node` methods read a store node's record (kind, flags, parent, loc) without a
  borrow, and a synthetic node's slot in the synthetic arena.
- `fields.rs` has one accessor per Go field, for every kind that has the field; a
  wrong kind panics like Go's `AsX()` (SAF-004 removes it). A Go method of the
  same name wins, in `node.rs`, and answers nil on a kind without it.
- Node data is read in a scope: `by_data!`, `with_data!`, `with_ast_data`, and
  `list_of!` for a list. Nothing returns a reference into synthetic or owned node
  data.
- Each store slot has a 24-byte `NodeRecord`, a `SyntaxKind` in the kind column and
  a 16-byte `NodeKids`. The registry has one lookup, `file_block` in
  `ast/store.rs`; keep the fast path free of calls. The freeing rules of a file
  version are in `ast/file_version.rs` until ARC-003 deletes it: a stale header
  read there gives wrong data and no panic in a release build.
