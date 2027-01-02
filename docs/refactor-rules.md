# Refactor rules: from a Go port to Submilli's compiler

This repository starts from a complete, byte-exact port of the TypeScript 7
checker. Its algorithms are the pin's and they stay the pin's. These rules say
what a change may alter, and how the Go-shaped code becomes Rust. They operate
within `AGENTS.md` ("Refactor boundary").

## Permitted kinds of change

Every item of a work item's change map names one of these kinds.

### 1. Deletion

Removes a subsystem or feature listed in `docs/divergences.md` §1 or a
construct that `submilli` mode rejects and `pin` mode no longer needs.

- Before deleting, list the inbound references (`rg` the item's names and
  module paths) and say what each caller does without it. A caller in
  retained code is cut at the narrowest point, and the cut is in the change
  map.
- Keep retained work the deleted feature shared: a cache, a state transition,
  parsing a construct in order to reject it. Deleting a branch must not change
  what retained branches compute.
- Tests and oracles of the deleted feature go with it. Every corpus
  configuration whose result changes is excluded in
  `conformance/exclusions.tsv` with the feature, the owner issue and evidence
  (a `.tsx` unit, an `allowJs` directive, a TS4xxx code in the baseline).
- A deletion that would change a retained configuration is not a deletion;
  stop and re-plan.

### 2. Fallibility

Turns a panic path into a state the types rule out, or into `Err` propagated
to the program boundary.

- Prefer making the bad state unrepresentable: an enum instead of a kind
  integer plus a panicking accessor, a non-optional field instead of a `NIL`
  that is "never nil here", a typed id that only its arena issues.
- Otherwise return `Err(InternalError)` with the function, the invariant and
  the ids involved, and propagate with `?`. The program boundary turns it into
  one internal diagnostic and a non-executable result.
- An invariant Go asserts is not dropped. `go_assert!(cond)` becomes a check
  that returns `Err`, not nothing.
- Input that TypeScript rejects with a diagnostic keeps that diagnostic; only
  what Go would crash on becomes an internal error or a limit.

### 3. Ownership and execution safety

- All compilation state is owned by the program (or the checker) and dropped
  with it: no process globals, no thread-locals, no `Box::leak`, no leaked
  arenas, no `&'static` handle into compilation data. ARC-001 chooses how code
  reaches the owner and records it in `docs/architecture.md`.
- One compilation runs on one thread (D-005). The host gives it a stack of the
  documented size.
- Every recursion is bounded: the pin's limit where it has one (instantiation
  depth 100 and count 5M, flow 2,000 frames, relation depth 100), otherwise a
  depth budget at the shared entry of the recursion, chosen from measured frame
  sizes at the documented stack size. Explicit work stacks the port already
  has (binary expressions in binder and checker) stay.
- Work that grows with input is charged to the `Budget`. Exhaustion is
  `CompilerFailure::Limit` with a span and a message, never a hang or a crash.
  One meter counts the checker's reads and what it makes, the rules', the
  hints' and the lowering's work, and what the lowering copies (a type, a name
  or a declaration written out at each use, `checker/work.rs`, D-2112): a new
  recursion, or a loop over a list that a source makes long, asks it
  (`Checker::out_of_work`) and counts what no read counts (`Checker::spend`,
  `charge_bytes`).

### 4. Idiomatic representation

Changes how the code says something, not what it computes. Keep each
function's responsibilities, decision order, state transitions, nil-versus-empty
distinctions, caches and their keys, limits and recovery. Mechanical helper
extraction is fine when those contracts stay intact.

| Go-shaped construct here | Rust here |
|---|---|
| `Node::NIL`, `TypeId::NIL`, `SymbolId::NIL`, `is_nil()` | `Option<Id>` where Go can be nil; a plain id where it cannot. Arena slot 0 is not a dummy |
| `as_x()` accessor that panics or emulates a nil dereference on the wrong kind | `match` on an enum, or an accessor returning `Option` |
| `go_panic`, `go_assert!`, `debug::fail`, `assert_never`, `unported!` | an unrepresentable state, or `Err(InternalError)` (kind 2) |
| `go_nil_dereference[_at]` | `let Some(x) = ... else { return Err(InternalError::...) }`, or a type without the `None` |
| `go_recover`, `catch_unwind` around work | `Result` propagation or an explicit cancellation value |
| `prog()`, `&'static GoProgram`, `&'static CompilerOptions`, `FILE_BLOCKS` | the owned program, reached as `docs/architecture.md` says |
| `thread_local!` arenas, `static` atomics and mutexes holding program state | fields of the owning program or checker |
| `GoThread`, wait groups, `errgroup`, Go `context`, timers | nothing (single-threaded); cancellation, if needed, is a budget |
| `gostd::slices`, `strconv`, `errors`, `GoError` | std slice and iterator methods, `str::parse`, typed error enums |
| `Rc<RefCell<..>>` shared state, 1,500 `borrow_mut()` | owned state passed `&mut`; a cache that needs interior mutability is one small type whose methods cannot panic |
| stored closures `Rc<dyn Fn(&mut Checker, ..)>` | an enum of the operations, or a function pointer, when the set is closed |
| `Checker` with 340 public fields | sub-structs that own cohesive state; helpers take the narrow context they need |
| files split by Go line range (`checker_p01..p35`) | semantic modules (ARC-006) |
| `go_*` functions, `Go*` types, `goport` names | names by role; the Go name survives only in the provenance reference |
| `for i := 0; i < len(xs); i++` with `xs[i]` | iterators, `enumerate`, `zip`, `windows`; `get` where an index is the algorithm |
| Go `int` positions (`i32`) | byte offsets as today, with checked arithmetic and conversions |
| `process::exit` in library code | an error returned to the caller |
| `GOPORT_*` environment switches | none; behavior is not configured through the environment |

### 5. Product boundary

New code for the API, the global scope from `PackageDeclaration`s, module
resolution, typed-AST recording and lowering, and diagnostic hints
(Submilli's rules are the engine's, which runs them on the tree, D-225). New code meets the production lint end state from its first
line. It reads checker facts; it does not change how the checker computes
them, except through a named recording point (INT-004), which is an
intervention in the pin's code (§6, `docs/interventions.md`).

The contract (the `FrontEnd` trait, `PackageDeclaration`, `TypedAst` and the
types they carry) is upstream's crate `submilli-front-end` at the pin, a git
dependency of the product crates (`docs/contract-divergences.md`, D-224):

- Its types are used as they are; this repository keeps no copy of them,
  and a shape this compiler needs that the crate lacks is a `Proposed` row,
  then a change to upstream's crate and a re-pin.
- `TscFrontEnd` keeps the trait's promises (deterministic output, its own
  stack, complete diagnostics, `Err` where it builds no tree).
- **No inference in the lowering.** Every type, symbol, signature and narrowing the lowering writes comes from
  the recorded facts or a checker query. A fact TypeScript does not compute (a
  runtime test, a node only the tree has) is derived through the checker's own
  functions with TypeScript's criterion, in one named place. A type, relation
  or inference that the lowering computes by its own algorithm is a major
  finding.
- What lowering produces has upstream's shape and meaning, upstream's back
  end accepts it, and the program runs correctly. It is tested on its own,
  not against what upstream's own front end would produce (D-167).
- Ported upstream code (the engine's helpers a front end shares, such as
  how a test's surface becomes its modules) keeps its algorithm and wording,
  as the checker keeps the pin's.
- Anything else is a divergence: write a `Proposed` row and do not depend on
  it until the operator approves it. Prefer the design that needs none.

### 6. Profile

- A gate is an AST pass in `submilli` mode that reports a §2 row or a disabled
  §3 flag. It does not change parsing; constructs are parsed in order to be
  rejected.
- **The layer (D-231).** A Submilli rule, every `strict` row and every
  profile row by default, runs in a layer between the checker and the
  lowering, in `submilli` mode only. It reads the syntax, the recorded facts
  and checker queries, and only adds diagnostics. Narrowing rules are part
  of it: they compare the pin's narrowed type at a read with the rule's,
  and the flow walk stays exact. The checker stays the pin's.
- **Interventions (D-231).** The checker, binder, syntax and program code may
  change only where the layer cannot do the job: a `model` or `relax` row
  that changes a type the pin computes, a rule the layer truly cannot
  express (a hook that turns a relation from true to false is one), or a
  recording point the lowering reads (§5). Each such change is surgical:
  - the smallest change, at one site;
  - active in `submilli` mode only, with `pin` mode byte-identical;
  - marked at the site with `SUBMILLI INTERVENTION (<decision or O-row>):
    <what changes and why>; Go: <file.go:function>`;
  - listed as one row per marker in `docs/interventions.md`, which the
    `interventions` stage of `scripts/check.sh` holds to the markers.

  A hook named `hook_<row-id>` is such an intervention, and the hook table
  of `docs/divergences.md` gives its row. A change to the ported code
  without its marker and row is a major finding.
- `model` and `relax` rows change typing on purpose. Each has a decision and
  tests in both modes showing the difference is confined to `submilli` mode.

## Provenance

- Keep the `// Go: file.go:LINE function` markers until CLN-001 (D-014). A
  moved function keeps its marker. A function you rewrite under kind 2 to 4
  keeps the marker of its source.
- New code (kind 5 and 6) has no Go marker; its module comment says what it
  owns.

## Diagnostics

- Ported checks keep the pin's code, span and message text byte for byte;
  that is how `pin` baselines compare (D-013).
- Submilli diagnostics use `STC` codes from the catalog in
  `docs/diagnostics.md`, numbered in order and never reused.
- Hints (candidates, signatures, declarations, rewrites) are structured fields
  captured at the diagnosing site from facts the checker already has. The
  renderer never calls back into the checker.

## Tests

- A behavior change comes with a test that fails without it.
- A deletion removes the tests of what it deletes and nothing else.
- A refactor needs no new test when the floor and existing tests cover the
  code; say which do in the work item. Code the floor does not reach (internal
  error paths, budgets, the API) gets focused tests.
