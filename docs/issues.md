# Known defects

Defects found outside the current issue's scope. Each entry: ID, minimal
repro, observed behavior, the pin's behavior, owning issue. The issue that
fixes an entry removes it in the same change. IDs are never reused.

## I-005 — Nested array literals take superlinear time

- Repro: a file `let x = ` followed by n `[` and n `]` and `;`, checked with
  `submilli-tsc check a.ts` or the fork point's `tsgo --strict --noEmit
  --pretty false a.ts` (found by the DEL-004 review, 2026-10-29; the base
  `785fea00` and the candidate take the same time).
- Observed: n = 2,000 about 0.7 to 1 s, n = 4,000 about 8 s, n = 200,000 did
  not end in 7 minutes. Whether the time is in the parser or the checker is
  not known yet.
- Pin behavior: not measured; the input nests 2n levels, which the product
  must bound with a limit or a budget, not a hang.
- Since SAF-003 (D-070) the parser enters two levels per `[` and stops past its
  4,096: n = 2,048 and more end in `STC0002` at once (the crash corpus shapes at 4,000
  and 8,000). Below it the time is the checker's: the crash corpus measured 1.1 s CPU
  at n = 1,000 and 5.2 s at n = 2,000, whose parse takes milliseconds.
- Owner: SAF-012 (its work budget for the nested array literal), charging a work
  limit of the program's `Budget` (SAF-002, D-069) with a maximum measured there.

## I-006 — The flow walk is quadratic on a long run of declarations

- Repro: a file of n times `declare const zI: number;` and
  `export const yI = zI;` (I = 0 .. n-1), checked with `submilli-tsc check`
  (found by the DEL-005 performance review, 2026-10-29). Candidate after
  DEL-005, user CPU: n = 8,000 0.24 s, 16,000 0.72 s, 32,000 2.7 s, 64,000
  about 12 s (an 8.5 MB file); the base `e18c88ab` took 0.07 to 0.44 s,
  because `flow_skip` (deleted by DEL-005, D-042) skipped walks that could
  only return the declared type.
- Observed: each reference walks back through every earlier assignment
  node of the container (`get_type_at_flow_node`,
  `get_type_at_flow_assignment`); only shared nodes are cached.
- Pin behavior: the same algorithm (flow.go:117 getTypeAtFlowNode, :220
  getTypeAtFlowAssignment, called from checkIdentifier for each
  reference), so quadratic too; read from the source, Go not run.
- Owner: SAF-011 (long narrowing chains bounded), with SAF-002's work
  budget charged at the flow walk; the product must end such input within
  its budget, not take minutes.

## I-009 — A host query can hand `resolve_signature` a decorator

- Repro: call `Checker::get_resolved_signature_exported`,
  `get_resolved_signature_for_signature_help` or
  `get_candidate_signatures_for_string_literal_completions` with a `Decorator`
  node (found by the DEL-009 review, 2026-10-30). These entry points take any
  node and have no caller in this repository, so no source input reaches this
  today.
- Observed: `resolve_signature` panics at its default, "Unhandled case in
  resolveSignature": its decorator arm went with R-12 (D-047).
- Pin behavior: Go resolves the decorator as a call.
- Owner: SAF-012, which makes call resolution free of panics; INT-004 if a
  recording point calls one of these first. `submilli` mode rejects decorators
  before a host sees the program (PRF-001).

## I-010 — Deep nesting overflows the compile stack

- Repro: `type T = {a:{a:...string}}` nested n levels in one file, checked with
  `submilli-tsc check` (found by the ARC-010 review, 2026-10-31). At the base of
  ARC-010, n = 453,046 passes and 453,593 aborts: "thread 'submilli-tsc' has
  overflowed its stack" on the 1 GiB `COMPILE_STACK_BYTES`. After ARC-010, n = 435,546
  passes and 436,093 aborts, because the frames grew. At n = 445,000 (1.8 MB) the base accepts the
  file and ARC-010 aborts.
- Observed: unbounded recursion through `check_source_element`,
  `check_type_literal`, `check_property_signature`, `check_variable_like`; the other
  shapes of the depth table in `docs/work-items/ARC-010.md` overflow the same way,
  in their own recursions, at about 435,000 to 2,400,000 levels.
- Pin behavior: Go grows its stack and has no such limit at this depth; not run.
- After ARC-003 the limits moved up:
  type literals pass 718,797 levels, where ARC-002 passed 440,320, and call chains
  826,253 against 815,104, because the JSDoc reads left the recursive frame
  (`check_source_element_js_doc`; `docs/work-items/ARC-003.md`). Nested namespaces
  overflow at 1,200,000 levels, where the base overflowed at 1,002,500, in
  `get_module_instance_state_cached`.
- Since SAF-003 (D-070) the parser's nesting bound keeps nested source at 4,096
  parser levels (a type literal enters two), far below these depths. A tree is still
  deeper than that where the parser builds it in a loop (`a.b.c...`, `a + a + ...`,
  `T[][]...`), so the checker's recursions over such chains keep this issue open.
- Since SAF-005 (D-072) the binder's walk counts its levels against `MAX_BIND_DEPTH`
  (4,096), measured at most 1,055 B a level in release and 2,048 B unoptimized, and
  its walks along chains are loops: the binder no longer recurses past the bound,
  and once it latches the limit the checker does not run.
- Owner: SAF-013 (the checker's own bound), choosing its limits from frame sizes
  measured at the documented stack.

## I-012 — Deep object literals and long member chains take minutes

- Repro: a file of a 20,000-deep object literal `{a:{a:...}}`, or a 300,000-member chain
  `a.b.b...`, checked with `submilli-tsc check` (found by the ARC-002 review,
  2026-10-31; the base and ARC-002 behave alike).
- Observed: the literal did not end in 280 s on either binary; the chain took 149 s on
  the base and 110 s on ARC-002. Deep array types `let x: number[][]...` grow faster than
  their depth on both: 0.2 s at 5,000 levels, 1.6 s (base) and 1.1 s (ARC-002) at 20,000,
  9.2 s and 5.7 s at 50,000, and ARC-002 did not end in 10 minutes at 2,000,000.
- Pin behavior: not measured; the product must end such input within its budget.
- Since SAF-003 (D-070) the 20,000-deep object literal ends in the parser's nesting
  limit (`STC0002`). Member chains and array types are parsed in loops, not nested.
- Since SAF-005 (D-072) a chain of more than about 4,090 links ends in the binder's
  depth limit (`STC0002`) before the checker runs, and the binder's own scans of a
  chain (each link tested over the rest) are charged to `MAX_BIND_WORK`.
- Owner: SAF-012 (expressions), charging a work limit of the program's `Budget`
  (SAF-002, D-069) with a maximum measured there.

## I-013 — A spelling suggestion is quadratic in the length of a name

- Repro: `const long_<n x's> = 1;` then the same name plus `y` on the next line, checked
  with `submilli-tsc check` (found by the ARC-011 review, 2026-11-02). A file with a 600 KB
  name and a 1.2 MB string key takes minutes.
- Observed, on the base and on ARC-011 alike: at n = 2,000, 4,000 and 8,000 the run costs
  1.21, 1.44 and 2.34 G instructions over 1.14 G with no misspelling: four times more per
  doubling. Long names with no misspelling and long strings stay flat to 80,000.
- Pin behavior: not measured; the product must end such input within its budget.
- Owner: SAF-008, which bounds name resolution, charging a work limit of the
  program's `Budget` (SAF-002, D-069) at the suggestion with a maximum measured on the
  corpus.

## I-015 — A long reversed chain of `extends` takes gigabytes

- Repro: `class C0 extends C1 {}`, `class C1 extends C2 {}` and on, 4,000 lines, checked
  with `submilli-tsc check` (found by the ARC-005 review, 2026-11-02).
- Observed, on the base and on ARC-005 alike: 3.7 GB resident and 59 G instructions.
- Pin behavior: not measured; the product must end such input within its budget.
- Owner: SAF-013 (classes), charging a work or depth limit of the program's
  `Budget` (SAF-002, D-069) where the chain is resolved, with a maximum measured there.

## I-016 — Maps keyed by source text hash without a key

- Repro: the 160 `FxHashMap`, `FxHashSet` and `FxIndexMap` sites of the production
  crates whose key is a `String`, `&str`, `Box<str>`, `Rc<str>` or a path (found by
  SAF-002, 2026-11-04; listed by `rg 'Fx(Hash|Index)(Map|Set)<\s*(String|&.*str|Box<str>|Rc<str>|Cow<|Path)'`
  outside tests): for example `FileCaches::name_tables`, the program lookups by path, the
  package.json and module resolution caches. A source can choose texts of one Fx hash,
  which share one probe chain.
- Observed: not measured. The interner's maps and the symbol table hash, which every
  lookup by name goes through since D-058, are keyed (D-069), so these are the lookups
  by text that remain.
- Pin behavior: Go's maps hash with a per-process random seed (`runtime.memhash`), so
  the pin is not exposed to chosen collisions.
- Owner: the area issue that makes each module free of panics and bounded (SAF-003 to
  SAF-006 for the front end and the program, SAF-017 for the core crate's path, file
  system and JSON layer and the program crate, SAF-007 to SAF-014 for the checker)
  converts its source-keyed maps to `KeyedHashMap` or `KeyedHashSet`
  (`submilli_tsc_core::hashing`) with the program's keys, measuring hot ones. SAF-003
  converted the scanner's number caches and the regular-expression group maps
  (D-070); the parser has no other text-keyed map. SAF-004 (D-071): the tree's
  identifier set (`FileCaches::identifier_sets`, which the printer's unique-name
  check reads) is keyed; the name table and the declaration map stay unkeyed, as no
  production code reads them (I-019). SAF-006 (D-075) moved the maps of the program
  crate (73, `ProgramFiles::by_path` and the module resolution and package.json
  caches among them) to SAF-016, which keys them with the core crate's JSON and path
  layer that builds most of their texts. D-078 split SAF-016: SAF-017 keys the maps of that layer and
  of the program crate, right after SAF-016 frees the layer of panics. SAF-017 (D-080) keyed
  them: the core crate's `frontend`, the program crate, the facade and the checker's
  `program` have no unkeyed source-keyed map left (the pattern finds none outside
  tests); 6,000 root files of one Fx path hash cost 19.9 G instructions at the base.
  What remains: the checker's 29 (SAF-007 to SAF-013, by area), the printer's 6
  (SAF-014), the syntax tree's 8 (the name table and the declaration map with their
  caches, which no production code reads: I-019, CLN-004), and `CompilerOptions::paths`, a std
  `RandomState` map of the core crate's `options` (SAF-019).

## I-017 — Parser lookahead and recovery reread the text quadratically

- Repro: `type T = { ` followed by n times `public ` and `% };`, or `x = [` followed by
  n times `a < b, ` and `];`, checked with `submilli-tsc check` (found by SAF-003,
  2026-11-04; submilli-tsc2 measured the same shapes, its D-048).
- Observed, user CPU: the modifier run takes 0.6 s at n = 5,000, 2.4 s at 10,000 and
  9.3 s at 20,000 on the base `8db4aeb3` (list recovery asks every enclosing context
  whether the token starts an element, and the member lookahead skips the whole run of
  modifiers each time); the comparisons take 1.3 s at n = 1,000 and 4.0 s at 2,000
  after SAF-003 (each bare `<` is tried as type arguments that hold the rest of the
  list), and end in the nesting limit from about 2,048 on.
- Pin behavior: the same algorithms (parser.go `parseList` recovery,
  `parseTypeArgumentsInExpression`); read, not run.
- Owner: HRD-002 (work budgets), with a bound on the bytes the parser's scans read
  (submilli-tsc2's `MAX_PARSER_REREAD_FACTOR`) measured on the corpus.

## I-019 — Callerless tree queries recurse over the whole tree

- Repro: `rg 'subtree_facts|contains_object_rest_or_spread|source_file_get_name_table|source_file_get_declaration_map' crates`
  (found by SAF-004, 2026-11-05): only the tree's own code and tests call them.
  (`source_file_has_identifier` has a caller, the printer's
  `EmitContext::is_file_level_unique_name`, and stays.)
- Observed: `Node::subtree_facts` (Go's subtree facts, which only emit read; DEL-003
  deleted emit) computes a node's facts from its children recursively, so its depth
  follows the text (`a.b.c...` chains); a deep chain would overflow the stack. The name
  table and declaration map (language-service queries; DEL-001 deleted the service)
  are work stacks since SAF-004, but keep unkeyed text maps (I-016).
- Pin behavior: the same recursion (`ast.go` `SubtreeFacts`); not reached by the checker.
- Owner: CLN-004, which deletes the tree queries with no production caller; a caller
  that appears first makes the subtree facts walk a loop.

## I-021 — A limit located at a node points at its leading trivia

- Repro: `declare const a: any;\nlet x = a.a.a...;` with more than 4,096 links,
  checked with `submilli-tsc check` (found by the SAF-005 review, 2026-11-06): the
  `STC0002` of `Bound::BindDepth` is at line 2, column 8, the space after `=`, not
  at the chain. `Bound::SyntaxVisitDepth` (SAF-004) is located the same way.
- Observed: `ast::node_span` gives the node's `loc`, whose start includes the
  leading trivia (Go's `node.Pos()`), where a diagnostic span starts at the token
  (`get_error_range_for_node`, the pin's `scanner.GetErrorRangeForNode`).
- Pin behavior: no such limit; the pin's diagnostics on a node skip its trivia.
- Owner: DIA-001 (structured diagnostics: the primary span of a limit), locating a
  limit at the node's first token.

## I-022 — Many diagnostics on one long line are quadratic to render

- Repro: one line `var x;` followed by `let x;` repeated 100,000 times (600 KB), or
  `export {};` followed by `y;` repeated 300,000 times, checked with
  `submilli-tsc check` (found by the SAF-005 review, 2026-11-06): 186 G and 554 G
  instructions, where the bind alone takes 0.03 s.
- Observed: `get_ecma_line_and_utf16_character_of_position`
  (`scanner_util.rs`) walks from the start of the line for each rendered
  diagnostic, so n diagnostics on a line of length L cost n × L.
- Pin behavior: the same walk (Go `GetECMALineAndCharacterOfPosition` counts
  UTF-16 units from the line start); read from the source, Go not run.
- SAF-006 (D-075) charges the walk to `Counter::LineWalk` (2^30 bytes a
  program), so the second repro ends in one `STC0002`. What remains is the cost
  of a diagnostic once made: one million strict-mode diagnostics (8 MB of
  `static;`) take 36 G instructions and 1.03 GB in the CLI to collect, sort and
  render (about 26,000 instructions each), where the bind takes 0.1 s; so about
  11 MB of such input passes the crash corpus's slow line. Base not measured.
- Owner: HRD-002 (budgets and adversarial closure), with a budget for the
  diagnostics a program collects (count and bytes).

## I-023 — Module resolution scans every pattern key for each specifier

- Repro: a package.json whose `imports` holds K keys `"#k000000/*"` ... and a file
  with N distinct `import "#zz/<i>"` (found by the SAF-006 review, round 4,
  2026-11-06; generator `gen_many.py K N`): K = N = 2,000 8.4 G instructions,
  4,000 29.7 G, 8,000 114 G (about 1.5 MB of input at 40,000 would take minutes).
- Observed: each resolution of a specifier that is not an exact key collects,
  sorts and scans every pattern key (`load_module_from_exports_or_imports`); each
  resolution is linear in the package.json, the program quadratic. The base gives
  28.7 G at 4,000.
- Also (SAF-006 review, round 8): one resolution may cost up to
  `Bound::ResolutionNameBytes` (1 MiB, 256 a name beside its length), which
  `typesVersions` substitutions that each try all again reach with a small
  package.json; just under it (`{"*": {"*": [""] * 40}}`) each distinct
  `import "pkg/x<i>"` costs about 60 M instructions, so 1,000 imports take
  61 G (2.4 s). Before the round 8 charge the base took 222 G for 100 imports
  of `[""] * 250`. The program-wide cost is the number of specifiers times this
  ceiling, which HRD-002's budget has to price.
- Pin behavior: the same algorithm (Go `loadModuleFromExportsOrImports` sorts
  the expanding keys per call); read, not run.
- Owner: HRD-002 (budgets and adversarial closure), with a program-wide work
  budget for module resolution measured on real projects (SAF-006 dropped a
  per-program counter that a large monorepo could reach, D-076).


## I-024 — A comma chain is quadratic in the checker

- Repro: a file `export const a = (1` followed by n times `,1` and `);`,
  checked with `submilli-tsc check` (found by the INT-001 review, round 3,
  2026-11-08; the base and the candidate share the checker).
- Observed: n = 30,000 takes 4.9 s on the command line; through the API
  n = 10,000 takes 0.6 s and n = 100,000 54.6 s. `sample` shows
  `Checker::is_side_effect_free`, called once per comma operator, walking the
  whole left operand.
- Pin behavior: the same algorithm (`checkBinaryLikeExpression` reports an
  unused left operand of a comma after `isSideEffectFree` of it), so the pin
  is quadratic too; the product must bound it with a work budget, not change
  the algorithm.
- Owner: HRD-002 (budgets and adversarial closure), with a work budget
  charged by the side-effect walk.

## I-025 — A chain of `export *` modules is cubic in the checker

- Repro: a program whose `lib.ts` imports `x` from `./m1` into a binding
  of another type, each `mI.ts` holding `export * from "./m{I+1}";`, and
  the last `export const x = 1;` (found by the INT-001 review, round 4,
  2026-11-08), checked with `submilli-tsc check lib.ts` or through the API.
- Observed: 1,000 modules 0.30 s and 154 MB, 2,000 1.23 s and 418 MB,
  4,000 5.76 s and 1.44 GB (the command line on disk: 5.98 s, 1.437 GB),
  8,000 34.5 s and 5.5 GB. `getExportsOfModuleWorker`'s `visit`
  (`checker.go:16556-16620`, ported at
  `crates/submilli-tsc-checker/src/checker/symbols/exports.rs:553`)
  re-walks the chain for each module, searches `visitedSymbols` linearly,
  clones the symbol table per level, and recurses one native frame per
  module with no budget.
- Pin behavior: the same algorithm, so the same growth; its result is
  TS2322 at `lib.ts(2,14)`. The product must bound the walk with a budget
  (time, memory and depth), not change it.
- Owner: HRD-002 (budgets and adversarial closure).

## I-026 — Caller declarations drop on the caller's thread when the compile thread cannot start

- Repro: `infer_package_checked` with a declaration whose type nests
  100,000 arrays deep, called from a 512 KiB thread, while the system
  refuses the compile thread's 1 GiB stack or a new thread (found by the
  INT-001 review, rounds 3 and 4, 2026-11-08; not reproducible on demand
  on macOS).
- Observed (by reading): `Builder::spawn_scoped` returns the error and std
  drops the work closure, which owns the declarations, on the caller's
  thread; `Type`'s drop recurses once per level, so the caller's stack can
  overflow instead of the documented `CompilerFailure::Internal`. When the
  thread starts, they drop on it (`tests/api.rs`,
  `declarations_the_caller_gives_away_drop_on_the_compile_thread`).
- Pin behavior: none (the API is upstream's; upstream drops them on the
  caller's thread always and requires a big stack). D-102.
- Owner: HRD-002 (budgets and adversarial closure): an iterative
  dismantling of caller-supplied contract values, or a bound on their
  depth at the API.

## I-027 — The binder's step limit has no location

- Repro: `let a = x` followed by `.y` 100,000 times, through the API or
  `submilli-tsc check` (found by the INT-001 review, round 4,
  2026-11-08; the base has it).
- Observed: `Limit { stage: Infer, span: None, message: "declaring names
  takes more than the compiler limit of 1073741824 steps" }`, which renders
  at `<compiler>` with no excerpt: the boundary's binder budget reports no
  location.
- Pin behavior: none (the limit is the port's, SAF-002); `docs/diagnostics.md`
  STC0002 asks for the span where the budget ran out.
- Owner: DIA-001 (structured diagnostics: the primary span of a limit),
  with I-021.

## I-028 — The pin's messages suggest a `lib` option Submilli has not

- Repro: `"a".anchor("x")` or `new WeakMap()` through the API (found by
  INT-002, 2026-11-08).
- Observed: "Property 'anchor' does not exist on type '"a"'. Do you need to
  change your target library? Try changing the 'lib' compiler option to
  'es2015' or later." (TS2550), and TS2583 for `WeakMap`, `Promise`,
  `Symbol`, ...; TS2584 for `document` names the `dom` library.
- Pin behavior: the same text (the pin suggests the library that declares
  the name); Submilli has no `lib` option, and its global scope is the
  runtime's declarations (D-025).
- Owner: DIA-002 (name hints): name the runtime's replacement where one
  exists (upstream's `OMITTED_GLOBALS`: `Date` → `Temporal`) and drop the
  `lib` advice, as structured help; the message text stays the pin's
  (CD-002).
- Also (the INT-002 review, round 4): the pin's spelling suggestions name
  checker-only names, which STC0027 then rejects: `const x = Symbl;` gets
  "Did you mean 'Symbol'?" (TS2552), `let f: Functon;` 'Function',
  `globalThi` 'globalThis', `Pik` 'Pick'. DIA-002's candidates leave out
  `global_scope::CHECKER_ONLY` and reserved names; the message text stays
  the pin's (CD-002).
- Also (the INT-002 review, round 11): `const p = process.env;` (and
  `require`, `Buffer`) says "Do you need to install type definitions for
  node? Try `npm i --save-dev @types/node` and then add 'node' to the types
  field in your tsconfig." (TS2580 and its siblings): DIA-002 drops that
  advice the same way.
- Also (the INT-002 review, round 12): a message names the renderer's own
  types, `__submilli_hidden_1_Token` (a class of a type-only package or a
  hidden type) and `__submilli_unresolved_0_K` (a placeholder, D-104);
  DIA-002's help names the declaration instead.

## I-030 — On-demand global types of rejected constructs are not found, unlocated

- Repro: through the API, `async function f(): Promise<number> { return 1; }`,
  `using x = r;`, a generator function, or a decorator (found by the
  INT-002 review, round 1, 2026-11-08).
- Observed: besides any error the construct gets, "Cannot find global type
  'Promise'" (TS2318) and the like at `FileId::COMPILER`, with no excerpt:
  the global scope from the runtime's declarations has no `Promise`,
  `PromiseLike`, `Disposable`, `IterableIterator`, `TypedPropertyDescriptor`
  or decorator context types (D-105 declares those of constructs
  `submilli` mode keeps).
- Pin behavior: with `lib.esnext` these types exist, so no TS2318.
- Owner: PRF-001 (the syntax gate and feature flags): the gate rejects each
  construct at its location first; a flag that enables one (`async`,
  `using`, `generators`) declares the types it needs.
- Also (the INT-002 review, round 11): an accepted construct triggers it
  as well, when error elaboration looks for `Promise`: `const f: (a:
  number) => number = (x) => "s";` and `[1, 2].flatMap((x) => x)` report
  the unlocated TS2318 first and then their own error (upstream: "expected
  `number`, got `string`"). A valid program gets none. Declaring the types
  is not the fix before PRF-001's gate: the TS2318 is what rejects `async`
  and generators today. Owner: DIA-002 (locate or drop the diagnostic with
  the gate in place), with PRF-001.

## I-034 — Upstream note: inference does not register `runtime_types`

- Repro: a dependency whose function returns a type found only in another
  package's `runtime_types` (not exported by any package given), then
  `f().x` (found by the INT-002 review, round 5, 2026-11-08).
- Observed: accepted; the global scope declares such a type as a hidden
  global (D-108), as the declaration describes it.
- Upstream: inference registers `runtime_types` only for a test owner
  (`typechecker/infer/imports.rs:205-215`, `populate_type_registry`); a
  member access on such a type fails `Internal` ("invalid diagnostic
  metadata: interface definition is absent", "incomplete runtime class
  metadata"), a defect of upstream's, not a language rule.
- Owner: upstream (a note for the runtime team); INT-009's integration
  proof records it if upstream's suites reach it. Here the declaration's
  type stands.

## I-035 — `instanceof Map` narrows to `Map<any, any>`

- Repro: through the API, `function f(v: unknown) { if (v instanceof Map)
  { v.get(1).foo.bar; } }` (found by the INT-002 review, round 5,
  2026-11-08; the base accepted it through `lib.es2015.collection`'s
  `prototype: Map<any, any>`).
- Observed: accepted; TypeScript narrows by the constructor's instance
  type with its type parameters erased to `any`.
- Pin behavior: the same.
- Upstream: rejects ("interface `Map` expects 2 type arguments").
- Owner: PRF-002 (row `any-ban`: no `any` reaches user code), or an
  `instanceof` row of PRF-005's narrowing restrictions.

## I-036 — Reading a setter-only accessor is accepted

- Repro: through the API, a class with `set w(v: number)` and no getter
  (a dependency's or the program's own), then `const n = c.w;` (found by
  the INT-002 review, round 6, 2026-11-08; the base accepts it too).
- Observed: accepted; the pin types the read as the setter's parameter.
- Pin behavior: the same.
- Upstream: "property `w` is write-only (no getter)".
- Owner: the operator: row `setter-only-read` (`Proposed`, D-174), as
  TypeScript is unsound there; TypeScript's behavior until approved, then
  PRF-008.
- Also (the fixture differential, D-122; kept by INT-015, D-171, as
  TypeScript is unsound there: the read gives `undefined`): a class or accessor with only a
  setter is rejected where a readable property is needed, upstream:
  `const b: Bag = new WriteOnly()` ("expected `Bag`, got `WriteOnly`"),
  `class C implements Bag { set note(v: string) {} }` and an inherited
  setter ("member `note` is write-only (no getter)"):
  `classes/issue_987_setter_only.ts` and four
  `property_regressions/expect_error_*write_only*.ts`. The pin relates the
  setter's parameter type. Same row.

## I-041 — `import.meta` and a namespace used as a value are accepted

- Repro: through the API, `const m = import.meta;`, `const t = Temporal;`,
  `const d = Temporal.Now;` (found by the INT-002 review, round 9,
  2026-11-08; the base accepted them through `lib.es5` and
  `lib.esnext.temporal`).
- Observed: accepted.
- Pin behavior: the same.
- Runtime: a program has no module object (`import.meta`; the contract's
  typed AST has no node for it), and "Namespaces have no runtime
  representation" (spec §2.12), so a namespace is no value.
- A namespace used as a value, imported or the prelude's, is
  TypeScript's (STC0030 and row `namespace-function-value` reverted or
  dropped by PRF-011, D-174): the spec is no reason to reject it, and
  neither is the back end (D-190). The contract's typed AST has no value
  of a namespace and no node for `import.meta`: where TypeScript's
  meaning needs a shape the contract lacks, the extension is proposed (a
  `Proposed` row of `docs/contract-divergences.md`) and the construct is
  `not-lowered` until it is approved and built.
- Owner: INT-006 (values read as values, and `import.meta`): propose the
  extensions. Since INT-014 a namespace read as a value is STC0025, "the
  reference to `<x>`" (row `not-lowered`; its members lower: `Math.PI`,
  `Math.floor(…)`).

## I-042 — A chain of type aliases checks in quadratic time

- Repro: a chain `type A0 = A1; type A1 = A2; ...` of N aliases, from
  declarations or written as source: 10,000 take 0.16 s, 40,000 2.1 s,
  60,000 4.7 s (found by the INT-002 review, round 9, 2026-11-08; the
  renderer's own part is linear, 264 ms at 60,000).
- Observed: quadratic time in the checker's alias resolution.
- Pin behavior: the same algorithm (ported); not measured on tsgo.
- Owner: the next `perf` issue that touches the checker's type resolution;
  a budget bounds it meanwhile (the 16 MiB render budget, about 300,000
  aliases).

## I-038 — STC0027 comes with the pin's error at the same reference

- Repro: through the API, `const s = Symbol("x");` or `Symbol.for("x")`
  (found by the INT-002 review, round 7, 2026-11-08).
- Observed: STC0027 "`Symbol` is not available in Submilli" and the pin's
  TS2349 "This expression is not callable." (or TS2339 for `for`): two
  diagnostics of one cause.
- Pin behavior: TS2349 or TS2339 only; STC0027 is the profile's, which
  only adds (D-115).
- Owner: DIA-001 (structured diagnostics): relate the pin's diagnostic to
  the STC0027 at its reference as a consequence, one root
  shown first.

## I-032 — Spread and array destructuring of built-in iterables are accepted

- Repro: through the API, `const s = new Set([1]); const a = [...s];`,
  `const [x] = s;`, `f(...s)`, `[..."abc"]` (found by the INT-002 review,
  round 3, 2026-11-08; the base accepted them through `lib.es2015.iterable`).
- Observed: accepted; D-105's `[Symbol.iterator]` on `Set`, `Map`,
  `String` and `Uint8Array`, given for `for-of`, makes them iterable to the
  pin's spread and destructuring too.
- Pin behavior: accepted.
- Upstream (corrected by the INT-002 review, round 6): an array spread of
  a non-array iterable is accepted, its elements collected before codegen
  (infer/expr.rs, `materialize_spread_source`: `[...set]`, `[...map]`,
  `[..."abc"]`, `[...it]` of an `Iterable<T>`, `[...map.values()]` all
  check); array destructuring of one is rejected ("no field `0` on type
  `Iterable<string>`"), and so is `const [a] = it` of an `Iterable<string>`,
  which the pin accepts here because the global `Iterable` it iterates by
  is the prelude's (row `iterable-arity`).
- Also: `[...map.values()]` (an `Iterator`) is rejected here ("must have a
  '[Symbol.iterator]()' method"), where upstream accepts it: row
  `named-iterator-protocol` (PRF-009) covers spreads as well as `for-of`.
- Owner: PRF-009 (with `named-iterator-protocol`, O-95) for the spread of
  an `Iterator`. Array destructuring of a non-array iterable stays
  TypeScript's: upstream's rejection is its front end's, no reason to
  reject (D-173, D-174); if the back end cannot run it, the lowering that
  reaches it (INT-006) records the upstream defect (a `runtime` row with
  its issue and ledger entry, D-190) and refuses nothing.

## I-043 — `Object.assign`, `values` and `entries` keep the prelude's loose types

- Repro: through the API, `const m = Object.assign({}, { x: 1 }); const n:
  number = m.x;`, `for (const [k, v] of Object.entries({ a: 1 })) { total
  += v; }`, `const vs: number[] = Object.values({ a: 1 });` (found by the
  INT-002 review, round 10, 2026-11-08).
- Observed: TS2339 on `m.x` (`m` is `{}`), `v` is `unknown`, `unknown[]`
  is not assignable to `number[]`.
- Upstream accepts them: the merged object has the sources' members and the
  values are the object's value types (`object_assign_result`,
  `enumerated_values` in `object_statics.rs`; fixtures
  `object_assign_group_by.ts`, `object_enumeration/typed_values.ts`,
  test262 `Object/assign/{Override,Source-String,Target-Object}.ts`), with
  a run-time check of the values the lowering records (INT-004). The
  base's `lib.es2015` and `lib.es2017` typed all three, so this is a loss
  of acceptance for the API's users (D-120).
- Why kept: TypeScript's typing (`T & U`, an implicit index signature)
  accepts what upstream rejects and the runtime cannot run (an array
  target, a primitive source, an optional field's `undefined`).
- Owner: upstream (I-070): the prelude's declarations, which are the
  global scope (O-112), not a checker rule of upstream's (D-173).

## I-044 — A type and a value of one encoded key declare one local twice

- Repro: a package declaring an interface and a function under a key that
  is no declarable name (`any`, `this`, `string`, `typeof`, `"a b"`), then
  the rendered library checked with `skipDefaultLibCheck` off (found by
  the INT-002 review, round 10, 2026-11-08).
- Observed: "Duplicate identifier" twice in the package's file and twice
  in the internal file: the type's import `__submilli_name_<hex> =
  __submilli_hidden.<name>`, the function of that local, and two `export
  { ... as "any" }`. The pin binds both meanings of the merged alias and
  function, so a script importing the key gets the type and the value
  (`a_type_and_a_value_of_one_encoded_key_are_both_imported`); the library
  files are not checked, so no diagnostic reaches a user.
- Why: one local carries both meanings so that one export specifier
  exports both (two specifiers of one name are a duplicate export).
- Owner: none needed unless the library is ever checked (the command line
  checks with `skipDefaultLibCheck` too since INT-011, D-129); the renderer
  would export a namespace-merged local, or a reserved local per meaning
  with a re-export TypeScript accepts. The rendered-declaration check
  (`the_rendered_declarations_are_typescript_but_where_upstreams_rules_differ`)
  does not cover the pair.

## I-048 — A reference to a package that is not supplied is not `Internal`

- Repro: package `@t/a` exports a class `Animal`; `@t/b` exports `class Dog
  extends Animal`; check `import { Dog } from "@t/b"; const d = new
  Dog("x");` with `@t/b`'s declaration and not `@t/a`'s (found by the
  INT-002 review, round 12, 2026-11-08). The same for a dependency function
  returning or taking a class of the missing package, a generic class, a
  class-typed field, an interface.
- Observed: `Ok`, with no diagnostic, or with "Property 'speak' does not
  exist on type 'Dog'" / "... on type '__submilli_unresolved_0_K'" (a
  placeholder, D-104); a missing enum is "not assignable to type 'number'".
- Upstream: `Err(Internal)`, "incomplete runtime class metadata"
  (`infer/classes.rs`, `record_runtime_class_fields`) or "interface
  definition is absent" (`infer/format_definition.rs`), raised by the
  runtime-metadata recording and the format definitions, which upstream
  runs inside the same entry point (`infer_with_transitive_checked`) after
  the check; a missing enum is accepted. The type checking itself does not
  raise them.
- Why recorded, not a contract row: the result kind differs only until the
  stage that raises it exists here (INT-005 and INT-006 record and lower
  class and interface metadata); it is that stage's behavior, mirrored when
  it is built, like every result upstream's later stages give. D-104's
  "keeps upstream's kind of result" is corrected. If the operator reads the
  contract's "Behavior" definition as covering it now, a `Proposed` row
  with the alternative (the renderer returns `Internal` for such a
  reference) is the next step. The operator ruled (2026-11-08, in
  conversation) that it is no divergence and that the current result stays,
  with no code change.
- Owner: INT-006 (class and interface metadata) and INT-005 (the enum),
  both rows' acceptance now say so.
- INT-005 (2026-11-12, D-200): a value of an enum that no supplied
  package declares is one STC0025 error at its use, naming the checker's
  placeholder (`__submilli_unresolved_0_Level`); the compile fails with
  nothing published, and what does not name the type compiles
  (`crates/submilli-tsc/tests/lowering_runtime_tests.rs`,
  `an_enum_of_a_package_that_is_not_supplied_is_an_error_at_its_use`). A
  class whose parent no supplied package declares is upstream's internal
  failure where a value of it has its runtime test recorded
  (`a_class_whose_parent_no_package_declares_is_an_internal_failure`);
  INT-006 owns the rest of the class and interface metadata.

## I-056 — An encoded module path is printed in messages

- Repro: through `infer_package_checked`, modules `lib`, `a` and `A`, and
  `lib` = `import * as m from "./A"; const q: number = m;` (found by the
  INT-003 review, round 3, 2026-11-09).
- Observed: `Type 'typeof import("/__submilli_modules/2")' is not
  assignable to type 'number'.`: a module whose name the program cannot
  read as written (here, one that folds into an earlier one's) has the
  program path `/__submilli_modules/<n>.ts` (D-135), which the pin's type
  printer writes where it names the module.
- Pin behavior: the pin prints the file's specifier; upstream names the
  module by its `ModulePath`.
- Also (INT-013 review, round 9, 2026-11-10): a test module's type that
  no package places is its hidden declaration, whose reserved name the type
  printer writes (`Type '__submilli_hidden_0_Point' is not assignable …`).
- Also (INT-013 review, round 1, 2026-11-09): a package test's module is
  the module file the global scope renders it as (D-150), which a type's
  display names: `Type 'typeof import("submilli:///declarations/test.000.geo")'
  is not assignable to type 'number'.` (TS2305 names the specifier,
  `'"../src/geo"'`).
- Also (INT-014 review, round 1, 2026-11-11): TS1192 for a test's default
  import of an owner's module of no default export (D-179) names the
  rendered file too: `Module '"submilli:///declarations/test.002.util-strings"'
  has no default export.`
- Owner: DIA-002 (member and name hints): a message naming a module's
  program path names its `ModulePath` instead.

## I-062 — Many calls in one body take quadratic time

- Repro: `import { v4 } from "submilli:uuid";` followed by n lines of
  `v4();`, through `infer_with_transitive_checked`, release (found by the
  INT-013 review, round 1, 2026-11-09): n = 10,000 0.27 s, n = 40,000
  4.1 s; the base `54cd208d0` 0.25 s and 3.6 s. No namespace import, so
  INT-013's passes return at once. The same inside a function body
  (round 5): 15,000 calls 2.1 s, 60,000 calls 31 s, with or without a
  namespace import.
- Observed: superlinear in n; the cause is not measured (possibly the flow
  walk's, I-006).
- Pin behavior: not measured.
- Owner: SAF-011 (with I-006): find the walk and charge it to the budget.

## I-063 — An import's attributes give an unlocated library error

- Repro: through the API, `import { g } from "@acme/calc" with { type:
  "json" };` (or `import { log } from "submilli:http" with { type: "json"
  };`; found by the INT-013 review, round 3, 2026-11-09; the base too).
- Observed: "Cannot find global type 'ImportAttributes'." at
  `Span::at(FileId::COMPILER)`, nothing at the source: the global scope
  declares no `ImportAttributes`, which the pin's `checkImportAttributes`
  looks up.
- Pin behavior: with `lib.es5`, the attributes are checked against the
  global type.
- Owner: PRF-001: declare the `ImportAttributes` type the pin looks up,
  so the attributes are checked as TypeScript checks them; refusing them
  needs an operator decision (D-173, D-190).

## I-067 — `instanceof` of a function that is no class is accepted

- Repro: through the API, `function f(): number { return 1; }` and `const
  e: unknown = 1; e instanceof f` (found by the INT-013 review, round 8,
  2026-11-10).
- Observed: accepted, as the pin accepts a right operand of a function
  type.
- Pin behavior: the same.
- Runtime: the contract's `InstanceOf` carries a class (`Type::ClassRef`,
  a `ref.test` of its struct), so a function that is no class cannot be
  tested; the spec's `instanceof` names classes (§1.8, §2.2). A runtime
  gap, not a front-end difference.
- Owner: INT-006 (the lowering of `instanceof`): TypeScript's meaning
  needs a shape the contract lacks, so INT-006 proposes the `TypedAst`
  extension (a `Proposed` row of `docs/contract-divergences.md`), and the
  construct is `not-lowered` until it is approved and built; no checker
  rule (D-173, D-190).

## I-066 — TS2614's hint names a default import, which binds a namespace

- Repro: a dependency with a value keyed `default` (its module exports it,
  I-039), then `import { nope } from "@acme/calc";` (found by the INT-013
  review, round 6, 2026-11-09).
- Observed: TS2614 "Module '"@acme/calc"' has no exported member 'nope'.
  Did you mean to use 'import nope from "@acme/calc"' instead?"; in
  `submilli` mode that default import binds the namespace (D-144).
- Pin behavior: the same text, which is right in `pin` mode.
- Owner: DIA-002 (member and name hints): drop or rewrite the suggestion
  in `submilli` mode, with I-056.

## I-057 — Content-mapper residue of the pin's resolver has no owner

- Repro: `rg extra_extensions crates/submilli-tsc-program/src` and the
  `package.json` `typescript.contentMapper` fields (found by the INT-003
  review, round 3, 2026-11-09).
- Observed: D-034 left the resolver's and file matcher's
  `extra_extensions` and the `contentMapper` fields to INT-003, "the issue
  that deletes" Node resolution; INT-003 keeps it for `pin` mode (D-134),
  so they stay, always empty (the facade's resolver passes the program's
  empty list through).
- Pin behavior: content mappers are deleted (DEL-001), so the fields carry
  nothing.
- Owner: CLN-004 (callerless code), which deletes them with their tests.

## I-059 — TS2307 and TS6137 do not say why or point at the fix

- Repro: through the command line, `import { b } from "./B"` beside `b.ts`,
  or `import { r } from "./l/r"` where `l` is a symbolic link; through the
  API, `import { g } from "@types/x"` of a package named `@types/x` (found
  by the INT-003 review, round 4, 2026-11-09).
- Observed: the pin's TS2307 "Cannot find module './B'…" with no word of
  the case or the link (D-139); TS6137 "Consider importing 'x' instead of
  '@types/x'", which names a package the compile need not have (row
  `types-scope`).
- Pin behavior: the same messages (TS6137's suggestion is TypeScript's for
  `@types` packages).
- Owner: DIA-002 (name hints): the hint says the file exists in another
  case or behind a link, and for `@types/…` that the scope is TypeScript's.

## I-055 — A re-export from a package is dropped upstream

- Repro: a package module `export { origin } from "@acme/geometry";`
  through `infer_package_checked` (found by the INT-003 review, round 1,
  2026-11-09).
- Observed: the pin re-exports `origin` (the module's export).
- Upstream (`typechecker/infer/exports.rs` at `88625380`,
  `resolve_package_export_statements`): a non-relative `export … from`
  source is skipped, with no export entry and no diagnostic, so the
  package's declaration lacks `origin`.
- Owner: INT-007 (`PackageDeclaration` export), which decides it with the
  produced exports (a contract content difference if this compiler
  exported it; of a type-only package it is STC0028 since INT-003, D-136).

## I-050 — Triple-slash directives are resolved as files

- Repro: `/// <reference types="node" />` and `/// <reference path="./x.d.ts" />`
  at the top of a script (found by the INT-002 review, round 12,
  2026-11-08; the base's `pin` mode does the same).
- Observed: TS2688 "Cannot find type definition file for 'node'", TS6053
  "File './x.d.ts' not found".
- Pin behavior: the same; upstream ignores them as comments.
- Also `/// <reference lib="es2015.core" />` (found by INT-011, 2026-11-09,
  through the command line and the API alike): a known name names a file of
  the library directory, which the runtime's declarations do not have, and
  the pin loads nothing and reports nothing; an unknown name is TS2727 with
  the pin's lib-name suggestion.
- Through the command line a `/// <reference path>` loads its file, a
  declaration file included, as the pin does (INT-003's refusal of a
  declaration file was reverted by PRF-011, D-174).
- Unbounded through symbolic links (found by the INT-003 review, round 4,
  2026-11-09; the base does the same): `ln -s . l; ln -s . m` and `a.ts` =
  `/// <reference path="./l/a.ts" />` and `/// <reference path="./m/a.ts" />`,
  then `submilli-tsc check a.ts`: the pin's loader reads `{l,m}^k/a.ts` for
  every k up to the system's link limit (3.9 GB after 30 s). Imports no
  longer follow a link (D-139); reference paths are the pin's loader's, so
  the gate's decision of directives settles it: until then a reference path
  is the one way a Submilli program makes the command line read files
  without bound.
- Owner: PRF-001 (the syntax gate): a directive is a comment in `submilli`
  mode, or an error naming the gate; decided with the gate's row.

## I-052 — The command line does not run the lowering

- Repro: `submilli-tsc check a.ts` of a script the API's `typecheck_checked`
  rejects only in the lowering (today any script with a statement, STC0025;
  after INT-006, a construct the typed AST cannot express); found by INT-011
  (D-129), 2026-11-09.
- Observed: the command line reports the check's diagnostics only, where
  the API's `typecheck_checked` (upstream's `submilli check`) also reports
  the lowering's errors.
- Pin behavior: not applicable (the lowering is the product's).
- Owner: INT-006 (full lowering): once the lowering expresses what the check
  accepts, the command line runs it and prints its errors, so that `check`
  rejects what the runtime cannot compile.

## I-054 — `--json` spans count each U+FDD0 twice

- Repro: `a.ts` = `const s = "\u{FDD0}\u{FDD0}"; const n: number = "x";` as
  UTF-8 text, then `submilli-tsc check --json a.ts` (found by the INT-011
  review, round 1, 2026-11-09; the base gives the same TS2322 offsets).
- Observed: `span.start` and `span.end` are the program's offsets in the
  port form (`byte_text::UNIT_MARKER`), where each U+FDD0 counts 6 bytes,
  not 3; STC0027 inherits it since INT-011. The API's spans are the
  caller's byte offsets (`sources::Source::byte_offset`).
- Pin behavior: Go's offsets are the file's bytes, with no port form.
- Owner: DIA-001 (structured diagnostics: "primary span (byte range, ...)"),
  whose renderers give byte offsets of the caller's text.

## I-069 — Upstream note: `%` is not JavaScript's remainder

- Repro: a script of `function rem(a: number, b: number): number { return
  a % b; }` and `main` returning a sum of checks of `1 / rem(-1, 1) < 0`,
  `rem(5, 1e400) === 5` and `rem(1e17, 3) === 1` (found by the INT-004
  review, round 8, 2026-11-10, with the lowering of `%` enabled, through
  upstream's back end at `88625380`).
- Observed: `0`; JavaScript gives `111`.
- Upstream: codegen lowers `BinOp::Rem` on numbers to `a - trunc(a / b) *
  b` (`crates/interpreter/src/codegen/function_emitter/expr.rs:4106-4129`),
  which loses the sign of a zero result, is `NaN` for an infinite divisor,
  `0` where the quotient rounds to an integer (`1 % 0.1`; found by the
  INT-015 review, round 1) and inexact for large quotients; an exact remainder (fmod) needs a host
  call or a longer sequence.
- Pin behavior: TypeScript types `%` as `number`; JavaScript computes the
  exact remainder.
- Owner: upstream (a note for the runtime team; SUB-2201, done after the
  pin, gives JavaScript's remainder). An upstream defect (D-173, D-190):
  since INT-015 `%` and `%=` lower, and row `remainder-operator` (§12, a
  `runtime` row) states the difference (D-172). Since INT-014 (D-191) the
  parity scripts `103_remainder_edges.ts` and
  `104_remainder_assignment_edges.ts` state JavaScript's results at the
  edge values and are in the ledger of upstream defects (`result 1`
  each); `41_remainder.ts` and `42_remainder_assignment.ts` keep the
  operands the back end computes as JavaScript does. The re-pin that
  brings SUB-2201 removes the two entries and the row.

## I-070 — The prelude lacks TypeScript's typing of array, set and object members

- Repro: through the API, `const ys: number[] = xs.filter((x): x is number
  => typeof x === "number")` for `xs: (number | string)[]`, `Array.from(new
  Set([1]))[0]` read as a `number`, `Array.isArray(v)` of `v: readonly
  number[] | string`, `s.intersection(new Set([1]))` of `s:
  ReadonlySet<number | string>` as a `Set<number>`, `Object.assign({}, {
  x: 1 }).x`, `[[1]].flat()` (found by PRF-011,
  2026-11-10, when it reverted the internal file's overloads, D-174).
- Observed: each typed as the prelude declares it (O-112): `filter`,
  `find` and `every` take no predicate overload, `Array.from` without a
  mapper is `unknown[]`, `isArray` narrows by `value is unknown[]`,
  `intersection` returns `Set<T>`, `Object.assign` returns its target's
  type; the prelude's `flat` returns `T[]`, unsound for a nested array, so
  the internal file declares TypeScript's own `flat` in its place (D-174).
- Pin behavior: with TypeScript's library, each is typed by the overloads
  and generics TypeScript's `lib.*.d.ts` declares.
- Owner: upstream (rule 3, D-173): the runtime's prelude declares
  TypeScript's signatures (the predicate overloads, `from<T>(iterable):
  T[]`, `flat<A, D extends number>` by `FlatArray`, `assign<T, U>(t: T, u: U): T & U` where the
  run time computes it), so the global scope types them as TypeScript does;
  a `PackageDeclaration` that cannot express one (a conditional type) is a
  contract row to propose. INT-009 lists it with the integration.

## I-071 — A pin-resolver test overflows the stack in a debug build

- Repro: `cargo test -p submilli-tsc --lib
  the_pins_resolver_ends_on_the_crash_corpus_package_shapes` (a debug
  build; found by PRF-011, 2026-11-10, and the same at `40d98b63c` in an
  export with its own target directory).
- Observed: "thread has overflowed its stack", the test binary aborts.
- The gates run the tests in release (`scripts/check.sh`), where it
  passes: the pin's `package.json` reader on 9,998 nested arrays takes more
  stack per frame in a debug build than the compile stack's size was
  measured for.
- Owner: HRD-002 (budgets and adversarial closure): measure the bound in a
  debug build too, or document that the stack bounds hold for release
  builds only.

## I-072 — STC0033 on a declaration file names a module that does not exist

- Repro: `g.d.ts` holding `import { Temporal } from "temporal";\nexport {
  Temporal };\n`, then `submilli-tsc check g.d.ts` (found by the PRF-011
  review, round 3, 2026-11-11; at `40d98b63c` the command line refused a
  declaration file before the check).
- Observed: `g.d.ts(2,10): error STC0033: module `…/g.d` does not export
  `Temporal``: `command_line::file_module` strips only `.ts`.
- Pin behavior: no STC0033 (the pin has no such rule); the export is the
  pin's.
- Owner: DIA-002 (hints and names in messages): name the file, or strip
  `.d.ts`, where the command line names a file's module.

## I-073 — Upstream note: a function's `toString` gives no source text

- Program: `function twice(n: number): number { return n * 2; }` and a
  `main` that reads `twice.toString()` and `String(twice)` (found by
  INT-014, 2026-11-11, through upstream's back end at `88625380`).
  TypeScript accepts both: every value has the members of the global
  `Object` interface, which the prelude declares.
- JavaScript: the function's source text, for both
  (`Function.prototype.toString`).
- The back end: `[object Function]`, for both. Upstream's own front end
  has no such call to compile: it rejects a method of `Object` on a value
  whose interface declares none.
- Proposed fix (a runtime change): keep each function's source text in
  the compiled module and return it; or decide that a compiled program
  holds no source text and document the difference.
- Upstream issue: SUB-2241.
- Records: row `function-to-string` (`docs/divergences.md` §12, D-178);
  parity script `tests/lowering/89_function_to_string.ts`, in the ledger
  (`result 1`, where the script states `0`).

## I-074 — Upstream note: `Object.hasOwn` finds no own property of a host value or a function

- Program: `function f(n: number): number { return n; }` and a `main`
  that reads `Object.hasOwn(console, "log")`, `Object.hasOwn(Number,
  "MAX_VALUE")`, `Object.hasOwn(f, "name")` and `Object.hasOwn("abc",
  "length")` (found by the INT-014 review, round 1, 2026-11-11, through
  upstream's back end at `88625380`; upstream's own front end compiles the
  script to the same output).
- JavaScript: `true` for each: `log` is an own property of `console`,
  `MAX_VALUE` of `Number`, and `name` of every function (ECMA-262).
- The back end: `false false false true`.
- Proposed fix (a runtime change): `Object.hasOwn` answers for the members
  a host value, a constructor binding and a function have as own
  properties in JavaScript.
- Upstream issue: SUB-2242.
- Records: row `has-own-host-values` (§12, D-180); parity script
  `tests/lowering/90_has_own_host_values.ts`, in the ledger (`result 2`).

## I-075 — Upstream note: `toPrecision` and `toExponential` round ties to even, and read `NaN` digits as omitted

- Program: a `main` that reads `(1.25).toPrecision(2)`,
  `(2.5).toPrecision(1)`, `(1.25).toExponential(1)`,
  `(2.5).toExponential(0)`; and one that reads `(1.5).toExponential(NaN)`,
  `(1.5).toFixed(NaN)` and `(1.5).toPrecision(NaN)` (found by the INT-014
  review, round 2, 2026-11-11, through upstream's back end at `88625380`).
- JavaScript: `1.3`, `3`, `1.3e+0`, `3e+0` (a tie takes the larger
  value); `2e+0` and `2` (`NaN` digits are 0), and a `RangeError` for
  `toPrecision(NaN)`.
- The back end: `1.2`, `2`, `1.2e+0`, `2e+0`; `1.5e+0` for
  `toExponential(NaN)` and `1.5` for `toPrecision(NaN)` (`NaN` is the
  declarations' default for the omitted digits, which a script can write),
  and `toFixed(NaN)` throws `RangeError: toFixed digits must be between 0
  and 100`. Upstream: `crates/interpreter/src/runtime/number.rs`
  (`to_precision_js`, `to_exponential_js`) formats with Rust's `{:.*e}`,
  which rounds a tie to even.
- Proposed fix (a runtime change): round ties away from zero, as upstream's
  `fixed_ties_away_from_zero` does for `toFixed`; tell an omitted argument
  from a written `NaN`, which is 0 digits.
- Upstream issues: SUB-1741 (item 1: the ties; it existed) and SUB-2243
  (the `NaN` digits).
- Records: rows `number-format-ties` and `nan-digits` (§12, D-181);
  parity scripts `tests/lowering/91_number_format_ties.ts` (`result 1`)
  and `92_nan_digits.ts` (the run throws `RangeError: toFixed digits must
  be between 0 and 100` before it prints), in the ledger.

## I-076 — Upstream note: `lastIndexOf` reads a `NaN` position as 0

- Program: a `main` that reads `"abc".lastIndexOf("c", NaN)` and
  `"abc".lastIndexOf("", NaN)` (found by the INT-014 review, round 2,
  2026-11-11, through upstream's back end at `88625380`).
- JavaScript: `2` and `3`: a `NaN` position is the end of the string.
- The back end: `-1` and `0`. Upstream: `runtime/prelude/string/mod.rs`
  `last_index_of` truncates the position to an integer, `NaN` to 0.
- Proposed fix (a runtime change): read a `NaN` position as the end.
- Upstream issue: SUB-2244.
- Records: row `last-index-of-nan` (§12, D-181); parity script
  `tests/lowering/93_last_index_of_nan.ts`, in the ledger (`result 1`).

## I-077 — Upstream note: a property of a static-dispatch interface is read without evaluating its receiver

- Program: `let calls = 0; function nums(): NumberConstructor { calls =
  calls + 1; return Number; }` and a `main` that runs `const m =
  nums().MAX_SAFE_INTEGER;` and returns `calls` (found by the INT-014
  review, round 3, 2026-11-11, through upstream's back end at `88625380`).
  Our tree: `InterfacePropertyAccess` of `NumberConstructor`'s property,
  with the call as its receiver.
- JavaScript: `1`: the receiver is evaluated, once. A receiver that throws
  throws.
- The back end: `0`. A receiver that throws (`fail().NaN`) does not, and
  a generic call's effects are lost the same way (`show(Number).EPSILON`).
  Upstream: `emit_interface_property`
  (`crates/interpreter/src/codegen/function_emitter/expr.rs:913`) emits a
  `GlobalGet` of the constant for an interface of `Dispatch::Static` and
  no receiver; the method path (`emit_method_call`) emits the receiver and
  drops it. The same codegen rejects an `OptionalChain`'s
  `InterfaceProperty` part for a static or a vtable interface ("interface
  property getter recorded during the dependency-import pass"); the
  lowering produces no such part (`x?.p` of a constant through a bound is
  the read `x.p`, which it equals).
- Proposed fix (a runtime change): emit the receiver and drop its value,
  as the method path does.
- Upstream issue: SUB-2245.
- Records: row `static-property-receiver` (§12; the refusal D-183 added
  is removed, D-191); parity script
  `tests/lowering/94_static_property_receiver.ts`, in the ledger (`result
  2`).

## I-078 — Upstream note: a global of a static-dispatch interface type is read before its declaration without `ReferenceError`

- Program: `function early(): Console { return out; } early().log("x");
  const out = console; function main(): number { return 0; }` (found by
  the INT-014 review, round 3, 2026-11-11, through upstream's back end at
  `88625380`). TypeScript accepts it (row `nested-function-tdz`, O-119).
- JavaScript: throws `ReferenceError: Cannot access 'out' before
  initialization`.
- The back end: prints `x`, result `0`. The same for `let numbers =
  Number` (a method call and a property read on the early value) and
  `const strings = String` (a call of it). A global of type `number`,
  `string`, `boolean`, a function type, `unknown` or the vtable interface
  `Stat` throws. Upstream: `emit_global_ref`
  (`codegen/function_emitter/expr.rs:731`) gives a value of a
  static-dispatch interface by its type (`emit_static_value`) and returns
  before `init_guard::emit_check`.
- Proposed fix (a runtime change): run the init guard before giving the
  static value.
- Upstream issue: SUB-2246.
- Records: row `static-binding-tdz` (§12, D-183); parity script
  `tests/lowering/80_static_binding_early_read.ts`, in the ledger
  (`result 0`, where the script states a `ReferenceError`).

## I-079 — Upstream note: `JSON.parse` throws for a number outside the double range

- Program: a `main` that prints `String(JSON.parse("1e400"))` and
  `String(JSON.parse("-1e400"))` (found by the INT-014 review, round 3,
  2026-11-11, through upstream's back end at `88625380`).
- JavaScript: `Infinity` and `-Infinity`: the number is read as a double,
  which overflows; `"[1e999]"` is an array that holds `Infinity`.
- The back end: the run fails with `RangeError: JSON.parse: number out of
  range at line 1 column 5`. Upstream:
  `crates/interpreter/src/runtime/json_text.rs` rejects a number that does
  not fit a finite double.
- Proposed fix (a runtime change): read such a number as an infinity.
- Upstream issue: SUB-2247.
- Records: row `json-parse-range` (§12, D-183); parity script
  `tests/lowering/81_json_parse_range.ts`, in the ledger (the run throws
  `RangeError: JSON.parse: number out of range`).

## I-080 — Quadratic time for calls of an imported package's function, outside the lowering

- Repro: `import * as kit from "@acme/kit";` followed by `kit.one();` N
  times, where the caller's package `@acme/kit` declares `one(): number`
  (found by the INT-014 review, round 3, 2026-11-11; the package of
  `crates/submilli-tsc/tests/lowering_global_scope.rs`).
- Observed: 0.93 s for the whole compile at N = 20,000 and 14.4 s at N =
  80,000, of which the lowering is 11 ms and 56 ms; the base `6b22aebf`
  gives the same (0.92 s, 13.9 s), so the cause is before INT-014. `c();`
  80,000 times, of a script's own function, takes 0.13 s.
- Pin behavior: not compared; the cause is not found (the check of a
  member call on a namespace import, or the resolution of the import, is
  the place to look).
- Owner: HRD-002 (work on source input that grows faster than the input;
  HRD-005's doubling-ratio tests keep it fixed). Not INT-014's lowering.
- Also (INT-014 review, round 10): no caller's package and no import is
  needed. `console.log("x");` 80,000 times takes 16.9 s (0.25 s of it in
  the lowering), and `kit.tool.m{i}(1);` 200,000 times 172 s, while
  `Math.floor(1.5);`, `"abc".slice();` and `Math.PI;` 80,000 times take
  0.12 to 0.25 s: the slow cases have a variable as the receiver of the
  call, the fast ones a namespace or a literal.

## I-081 — A caller's declarations that give two symbols one mangled name are not rejected

- Repro: a caller's package `@acme/kit` with `f(n: number): number` and
  `g(): number`, both with the mangled name `@acme/kit#f`, and the script
  `const x = kit.f(1); const y = kit.g();` (found by the INT-014 review,
  round 4, 2026-11-11).
- Observed at the round's candidate: `CompilerFailure::Internal`, "the
  typed AST is invalid: a call's arguments do not match its parameters":
  the validator kept one arity per mangled name. Since D-185 it keeps what
  each declaration of a name takes, so the tree is returned; it names
  `@acme/kit#f` for both calls, which no back end can tell apart.
- Pin behavior: none; a `PackageDeclaration` is the caller's input, and
  the contract assumes a mangled name names one declaration.
- Owner: INT-007 (`PackageDeclaration` export, which decides what a valid
  declaration is and where an invalid one is reported): reject, when the
  global scope is built, declarations that give one mangled name to two
  symbols, with a failure that names them. Until then such declarations
  compile to a tree the runtime rejects or misreads.
- Also (INT-014 review, round 8, 2026-11-11): a caller's function whose
  mangled name is one of the script's own (`g()` declared with the
  mangled name `main#f`, beside the script's `function f(a: number):
  number`). The validator checks a call of that name as the script's
  function: with another arity it is `CompilerFailure::Internal` ("a
  call's arguments do not match its parameters", or "a plain call of a
  generic function" for a generic `f`), and with the same arity the tree
  is returned and calls the script's function. The same owner and fix: a
  caller's declaration may not take a name of the package being compiled.

## I-082 — Upstream note: a generic `main` compiles to a module that does not load

- Program: `function main<T>(): number { console.log("in main"); return
  0; }` (found by the INT-014 review, round 4, 2026-11-11, through
  upstream's back end at `88625380`); also with a bound, and with a
  top-level call `main<string>()`.
- JavaScript: prints `in main`, result `0`. TypeScript accepts the
  program.
- The back end: codegen returns bytes, and `Module::new` fails with `type
  mismatch: expected (ref $type) but nothing on stack`. Upstream's own
  front end accepts the program and its tree fails the same way. Upstream:
  the entry shim `__main_output` calls `main` with no argument
  (`crates/interpreter/src/codegen/mod.rs:1561`), while a generic function
  takes its type arguments' descriptors; the rule `main_required`
  (`typechecker/rules/main_required.rs`) checks presence, parameters and
  duplicates, not type parameters.
- Proposed fix (a runtime change): the shim passes a descriptor for each
  type parameter of `main`, its bound or `unknown`.
- Upstream issue: SUB-2248.
- Records: row `generic-main` (§12; the refusal D-185 added is removed,
  D-191); parity script `tests/lowering/95_generic_main.ts`, in the ledger
  (the module does not load).

## I-083 — Upstream note: `Math.round` is not JavaScript's where `x + 0.5` rounds

- Program: a `main` that reads `Math.round(0.49999999999999994)`,
  `Math.round(4503599627370497)`, `Math.round(-4503599627370497)` and
  `Math.round(9007199254740991)` (found by the INT-014 review, round 4,
  2026-11-11, through upstream's back end at `88625380`).
- JavaScript: `0`, and each integer unchanged.
- The back end: `1`, `4503599627370498`, `-4503599627370496`,
  `9007199254740992`: `floor(x + 0.5)` rounds the sum before the floor.
- Proposed fix (a runtime change): round without the intermediate sum
  (`r = floor(x)`; `r + 1` when `x - r >= 0.5`).
- Upstream issue: SUB-2249.
- Records: row `math` (§12, D-185); parity script
  `tests/lowering/97_math_round_edges.ts`, in the ledger (`result 1`).

## I-084 — Upstream note: `Number(text)` reads two signs, and `parseInt` of a long integer is not the nearest double

- Program: a `main` that reads `Number("++1")`, `Number("--1")`,
  `Number("+-1")`, `Number("-+1")` and
  `parseInt("123456789012345678901234567890")` (found by the INT-014
  review, round 4, 2026-11-11, through upstream's back end at `88625380`).
- JavaScript: `NaN` four times, and `1.2345678901234568e+29` (the nearest
  double to the digits).
- The back end: `1 1 -1 -1`, and `1.2345678901234566e+29`. In radix 36
  the same text is `1.4362876794323633e+45` (JavaScript
  `1.436287679432363e+45`), and `parseInt("9007199254740993", 36)` is
  `1.989698611603181e+24` (JavaScript `1.9896986116031812e+24`; found by
  the round-9 sweep).
- Proposed fix (a runtime change): `Number` accepts at most one sign;
  `parseInt` parses the digit string as a whole.
- Upstream issue: SUB-2250.
- Records: rows `number-two-signs` and `parse-int-precision` (§12,
  D-185); parity scripts `tests/lowering/98_number_two_signs.ts` and
  `99_parse_int_precision.ts`, in the ledger (`result 1` each).

## I-085 — Upstream note: `console.log` substitutes no format specifier and prints values as `String` does

- Program: `function inc(n: number): number { return n + 1; }` and a
  `main` that runs `console.log("%s is %d", "x", 5)`, `console.log(-0)`,
  `console.log(JSON.parse("{\"a\":1}"))`,
  `console.log(JSON.parse("[1,\"s\",null]"))` and `console.log(inc)`
  (found by the INT-014 review, round 4, 2026-11-11, through upstream's
  back end at `88625380`).
- JavaScript (node 24): `x is 5`, `-0`, `{ a: 1 }`, `[ 1, 's', null ]`,
  `[Function: inc]`. The console's format belongs to the host, not to
  ECMAScript; node's is the one a model expects.
- The back end: `%s is %d x 5`, `0`, `[object Object]`, `1,s,`, `[object
  Function]`.
- Proposed fix (a runtime change): substitute the format specifiers and
  print objects, arrays and functions inspected; or document the console's
  format as the runtime's.
- Upstream issues: SUB-2251; SUB-1888 (`-0`, it existed).
- Records: row `console-format` (§12, D-185); parity script
  `tests/lowering/87_console_format.ts`, in the ledger (the console text
  above).

## I-086 — Upstream note: a `JSON.stringify` call typed `string` stops the program on `undefined`

- Program: `function main(): number { const u: unknown = main;
  console.log("before"); const s = JSON.stringify(u);
  console.log("after"); return s.length; }`, the call typed `string`, as
  TypeScript types it; and `JSON.stringify` of a function, of a
  constructor and of a value of a type parameter bounded by a function
  type (found by the INT-014 review, round 3, 2026-11-11, through
  upstream's back end at `88625380`).
- JavaScript: the call gives `undefined` and the run goes on (the read of
  `s.length` then throws a `TypeError`); `console.log(JSON.stringify(f))`
  prints `undefined`.
- The back end: the run ends at the call in `cast failure`. Upstream:
  `emit_stringify` (`crates/interpreter/src/codegen/function_emitter/json.rs`)
  computes `string | undefined` where the argument's type may give
  `undefined` and coerces it to the node's type; upstream's own front end
  at the pin types the call `string | undefined` there, which TypeScript
  does not.
- Proposed fix (a runtime change): carry `undefined` out of a call typed
  `string`, as JavaScript does. Upstream decided otherwise after the pin
  (SUB-2190, done): the call is typed `string` and throws a named error
  where the result would be `undefined`, and returns `undefined` where the
  expected type includes it. That is still not JavaScript's result where
  the type is `string`. The operator decided (2026-11-12, D-198, O-126)
  that this is the target: the call stays `string` and throws a named
  error. SUB-2262 asks for that error in every case below; at the re-pin
  that brings it, the scripts are restated to expect it and the ledger's
  entries go.
- Upstream issues: SUB-2190 (it existed), SUB-2262 (every case, O-126).
- Records: row `json-stringify-undefined` (§12, D-183, D-185; the
  refusal D-183 added, row `json-stringify-no-text`, is removed, D-191);
  parity scripts `tests/lowering/83_json_stringify_undefined.ts`,
  `85_json_stringify_void.ts` and `96_json_stringify_no_text.ts`, in the
  ledger (the run throws `cast failure`).

## I-087 — Upstream note: a value of a static-dispatch interface type that is not the built-in is used as the built-in

- Program: `function never(v: unknown): boolean { return false; } const
  B: BooleanConstructor = never; function main(): boolean { return B(1);
  }` (found by the INT-014 review, round 5, 2026-11-11, through upstream's
  back end at `88625380`). TypeScript accepts it: the rendered prelude
  declares `BooleanConstructor` as `{ (value?: unknown): boolean }`, and
  its types are structural. Our tree: a call of the interface's `@call`
  on the read of `B`.
- JavaScript: `false`: the call reaches `never`. `String(B)` is the
  function's text.
- The back end: `true`: the call reaches the built-in `Boolean`. The same
  through a parameter, a result, an assignment (`let B = Boolean; B =
  never`), an explicit type argument (`id<BooleanConstructor>(never)(1)`),
  a bound (`T extends BooleanConstructor`), a bound's own type argument
  (`up<U, T extends U>(never, Boolean)`) and a function type. With
  `String(B)`, codegen fails: "a static binding read as a value has a
  recorded tag". Upstream: a value of a `Dispatch::Static` interface type
  is not carried: a call drops its receiver and a read emits the static
  value by its type (`emit_static_value`,
  `codegen/function_emitter/expr.rs`). Upstream's own front end rejects
  the assignment (``expected `BooleanConstructor`, got `(arg0: unknown)
  => boolean` ``).
- Proposed fix (a runtime change): carry the value in a place of such a
  type, and call or read what the place holds.
- Upstream issue: SUB-2252 (the opposite direction, a constructor where a
  function is expected, is SUB-1827).
- Records: row `static-interface-value` (§12; the refusal D-187 added,
  `lowering/flows.rs`, is removed, D-191); parity scripts
  `tests/lowering/100_static_interface_value.ts` (`result 1`) and
  `101_static_interface_value_read.ts` (codegen's failure), in the ledger.

## I-088 — Upstream note: codegen returns a module its engine does not load, past Wasm's implementation limits

- Program: a caller's package with a host function `f(p0: number, …,
  p1000: number)` (1,001 parameters, no `runtime_functions` entry) and a
  script that calls it; or a function with a rest parameter `xs: { f0:
  number, …, f29999: number }[]` and a script `const n = wide.packs();`;
  or an interface with a member of that object type and a script that
  reads a value of it (found by the INT-014 review, round 6, 2026-11-11,
  through upstream's back end at `88625380`).
- JavaScript: each program runs; TypeScript accepts them.
- The back end: `codegen_with_type_info` returns `Ok`, and
  `wasmtime::Module::new` fails with `function params size is out of
  bounds` (1,001 parameters; 1,000 load) or `function body size count
  exceeds limit of 7654321` (30,000 fields; 20,000 load, an 8.3 MB
  module). Upstream's own front end gives the same module. Upstream:
  codegen checks the bodies of a program's own functions
  (`MAX_FUNCTION_BODY_BYTES`, `codegen/mod.rs`) but not the function it
  generates for a tree's shapes, and no parameter count of a host import.
- Proposed fix (a runtime change): split the generated code to stay
  within the engine's limits, or report a `CompilerFailure::Limit` that
  names the declaration.
- Upstream issue: SUB-2253.
- Records: row `module-limits` (§12, D-189); parity `tests/limits.rs`
  (`a_host_function_past_the_engines_parameters_is_the_back_ends`): the
  host function loads at 1,000 parameters and is in the ledger at 1,001
  (`limits/module-limits/a host function's parameters`, the load's
  failure). The object-type cases have no parity test: the declarations
  are megabytes, and the module's load takes seconds (measured once, in
  round 6). HRD-002 (budgets and adversarial closure) decides whether
  this compiler adds a budget of its own on a declaration's object types.

## I-089 — Upstream note: a callable of more than 255 parameters is rejected by codegen

- Program: `function f(p0: number, …, p255: number): number { return
  p255; }` read as a value (`const g = f; g(0, …, 255)`), or a function
  type of 256 parameters (`function h(g: (p0: number, …, p255: number) =>
  number): number`); or a caller's package with a callable of 256
  parameters (an interface's method, a member's function type, a rest
  parameter's element, a function type in a callee's parameter types) and
  a script that uses the declaration: `const n = wide.wide.level;`,
  `const n = wide.g();` (found by the INT-014 review, rounds 5 and 6,
  2026-11-11, through upstream's back end at `88625380`).
- JavaScript: each program runs; TypeScript bounds no callable's
  parameters.
- The back end: codegen fails with `CompilerFailure::Limit`, "closure
  signature has 256 parameter slots; the maximum is 255" (help: "group
  arguments into an object or a rest parameter"), for the function value,
  for the function type, and for every use of such a declaration, also one
  that calls nothing wide (a property of the interface, a call that leaves
  the wide parameter out). A script's function of 256 parameters called
  by its name runs, and a call of a compiled package's function of 256
  parameters compiles and loads. Upstream's own front end checks the same
  reach before codegen (`typechecker/infer/closure_arity.rs`).
- Proposed fix (a runtime change): pass the parameters past the closure
  ABI's slots another way, or report the limit once, where the
  declaration is compiled.
- Upstream issue: SUB-2254.
- Records: row `closure-arity` (§12; the refusals D-187 and D-189 added
  are removed, D-191, and so is INT-004's of a script's own function and
  function type, D-192); parity scripts
  `tests/lowering/105_wide_function.ts` (runs),
  `106_wide_function_value.ts` and `107_wide_function_type.ts` (in the
  ledger, codegen's failure), and `tests/limits.rs`
  (`a_callers_callables_compile_at_the_closure_abis_bound_and_past_it_are_the_back_ends`),
  nine uses in the ledger (`limits/closure-arity/…`, codegen's failure).

## I-090 — Upstream note: `JSON.stringify` writes a parsed object's keys sorted

- Program: a `main` that prints
  `JSON.stringify(JSON.parse("{\"b\":1,\"a\":[1,2]}"))` (found by the
  INT-014 review, round 8, 2026-11-11, through upstream's back end at
  `88625380`: script 82 had stated the back end's order since round 3).
- JavaScript: `{"b":1,"a":[1,2]}`: an object's keys in the order it got
  them, integer-like keys first.
- The back end: `{"a":[1,2],"b":1}`: keys sorted by name (the canonical
  field layout of a structural object type, `codegen/field_names.rs`).
- Proposed fix (a runtime change): keep the order of a value's keys, as
  SUB-2168 asks for object literals and class instances.
- Upstream issue: SUB-2168 (it existed; `Object.keys`, `values`,
  `entries`, spread, `for…in` and `JSON.stringify` of object literals and
  class instances; it does not name a parsed object, which shows the same
  order) and SUB-2125 (integer-like keys of a record).
- Records: row `sorted-keys` (§12); parity script
  `tests/lowering/108_json_key_order.ts`, in the ledger (the run prints
  the sorted text); `127_iterator_result_key_order.ts` (INT-005): an
  iterator's result, which the runtime makes, prints `done` before
  `value` where JavaScript has `value` first.

## I-091 — Specifiers of a long module name cost its length each in the checker

- Repro: `import { default as d0, …, default as d1999 } from "<@acme/ +
  1,000,000 × n>"`, the package declared by the caller; and the same with
  2,000 named specifiers (found by the INT-014 review, round 8,
  2026-11-11).
- Observed at the base `6b22aebfb`: 3.1 s and 8.0 GB peak resident for
  the `default` specifiers (each unresolved one quotes the whole name in
  its TS2305), 0.92 s for the named ones; 20,000 named specifiers take
  9.0 s. The work is specifiers × the name's length, before the lowering.
  (INT-014's hook added a copy of the specifier per `default` alias,
  10.3 s for the first case; removed in round 8, D-192.)
- Pin behavior: the same messages; the cost was not compared.
- Owner: HRD-002 (work on source input that grows faster than the input),
  beside I-080.

## I-092 — A script reaches 2.6 GB before the copy budget stops it

- Repro: `1 + 1 + … + 1;` (1,000 additions a statement) 1,900 times, a
  script of 7.6 MB with no declaration of a caller (measured by the
  INT-014 review, round 8, 2026-11-11, `/usr/bin/time -l`).
- Observed: `CompilerFailure::Limit` ("lowering copies more than the
  compiler limit of 4194304 type parts") at 2.6 GB peak resident: a node
  of the typed tree is 512 bytes and counts one part, for its type, so
  the budget admits about four million nodes. The base `6b22aebfb` gives
  the same (INT-004's budget, D-160, sized on types, not on nodes).
  INT-014 charges the nodes a script does not write eight parts each
  (D-192), so a short script no longer reaches this through a caller's
  declarations.
- Pin behavior: none; a budget of this compiler.
- Owner: HRD-002 (budgets and adversarial closure): bound the tree's
  nodes by the source size the API admits, or charge a written node what
  it costs.
- Since D-204 (2026-11-12, INT-005): the copy budget is removed, so the
  script is no `Limit` and lowers with what it holds; HRD-002 bounds the
  lowering's work and memory by one mechanism.

## I-093 — Upstream note: `toExponential` of `-0` keeps the sign, and `toPrecision` checks its range before a non-finite value

- Program: a `main` that reads `(-0).toExponential()`,
  `(-0).toExponential(2)`, `(1 / 0).toPrecision(200)`, `(-1 /
  0).toPrecision(0)` and `(0 / 0).toPrecision(101)` (found by the INT-014
  review, round 9, 2026-11-11, through upstream's back end at `88625380`).
- JavaScript: `0e+0`, `0.00e+0`, `Infinity`, `-Infinity`, `NaN`.
- The back end: `-0e+0`, `-0.00e+0`, and a `RangeError: toPrecision
  precision must be between 1 and 100` for each of the three. Upstream:
  `crates/interpreter/src/runtime/number.rs:127-160`: `to_exponential_js`
  formats `-0.0` with `{x:e}`; `to_precision_js` checks the range before
  `!x.is_finite()`. `(-0).toFixed(2)` and `(-0).toPrecision(2)` are right.
- Proposed fix (a runtime change): no sign for `-0`; the value's name
  before the range check.
- Upstream issue: SUB-2255.
- Records: row `number-format-edges` (§12, D-193); parity script
  `tests/lowering/109_number_format_edges.ts`, in the ledger (checks 1
  and 2 fail, then the run throws the `RangeError`).

## I-094 — Upstream note: `Number#toString(radix)` cuts a fraction at 32 digits

- Program: a `main` that reads `(0.1).toString(2)`, `(0.1).toString(36)`
  and `(1e21).toString(36)` (found by the INT-014 review, round 9,
  2026-11-11, through upstream's back end at `88625380`).
- JavaScript (node 24): `0.0001100110011001100110011001100110011001100110011001101`
  (55 fraction digits), `0.3lllllllllm`, `5v1j4f4ds7c000`: the digits
  that tell the double from its neighbors. ECMA-262 leaves the algorithm
  for a radix other than 10 to the implementation, as a generalization of
  radix 10's.
- The back end: `0.00011001100110011001100110011001` (every fraction is
  cut at 32 digits; `(5e-324).toString(2)` is 34 characters of zeros),
  `0.3llllllllllqsn8td1p464unmi` and `5v1j4f4ds79m9s` (digits past a
  double's precision).
- Proposed fix (a runtime change): the shortest digits that identify the
  double in the radix, as V8 writes them; or document the text as the
  runtime's.
- Upstream issue: SUB-2256.
- Records: row `number-radix-digits` (§12, D-193); parity script
  `tests/lowering/110_number_to_string_radix.ts`, in the ledger (checks
  4 to 6 fail).

## I-095 — Upstream note: `"".repeat(Infinity)` returns the empty string

- Program: `function main(): number { const s = "".repeat(Infinity);
  return s.length; }` (found by INT-014's sweep of the library, round 9,
  2026-11-11, through upstream's back end at `88625380`).
- JavaScript: throws `RangeError` (the count is checked before the
  string).
- The back end: `0`. A string that is not empty throws, and so does a
  negative count.
- Proposed fix (a runtime change): check the count first.
- Upstream issue: SUB-2257.
- Records: row `repeat-infinity` (§12, D-193); parity script
  `tests/lowering/111_repeat_infinity.ts`, in the ledger (`result 0`).

## I-096 — Upstream note: `localeCompare` compares code units

- Program: a `main` that reads `"a".localeCompare("B")`,
  `"a".localeCompare("A")`, `"ä".localeCompare("z")` and
  `"résumé".localeCompare("resume")` (found by the INT-014 review, round
  9, 2026-11-11, through upstream's back end at `88625380`).
- JavaScript (node 24, ICU's root collation): `-1 -1 -1 1`. The
  collation is the host's, not ECMA-262's; the sign is what a program
  reads.
- The back end: `31 32 106 132`: the difference of the first code units
  that differ, so a capital sorts before a lower-case letter and an
  accented letter after `z`. Of the sweep's 364 pairs, 93 have another
  sign than node's.
- Proposed fix (a runtime change): the root collation, or document the
  code-unit order as the runtime's.
- Upstream issue: SUB-2258.
- Records: row `locale-compare` (§12, D-193; row `string-api` names the
  code-unit order); parity script `tests/lowering/112_locale_compare.ts`,
  in the ledger (checks 4 to 6 fail).

## I-097 — A generic interface's members are instantiated for each instantiation the lowering meets

- Repro: an interface `G<T>` of 10,000 number properties (a caller's, or
  the script's own) and 1,000 lines `function fi(x: G<i>): void {}` (a
  37 KB script) (found by the INT-014 review, round 9, 2026-11-11).
- Observed: 221 ms in the lowering (2.9 ms with 10 members), and the base
  `6b22aebfb` the same (215 ms): `lower_function_type` asks
  `get_properties_of_type` of each `G<i>` (INT-004's text), which
  resolves every member of each instantiation, uncharged. 20,000 members
  × 5,000 uses take 7 s and 16 GB resident from a 193 KB script. Since
  INT-014's round 9 an instantiation of an interface of the global scope
  is refused before its members are asked (D-193); a script's own
  generic interface still pays, and so does an instantiation of a generic
  alias of an object type, a caller's or the script's (`type Big<T> = {
  a0: T; …; a9999: T }` and 1,000 lines `function fi(x: kit.Big<i>): void
  {}`: 0.31 s and 1,158 MB resident for the whole compile, the same at
  the base; about 116 bytes and 30 ns per use and member; found by the
  round-10 review): such a type has neither the interface's nor a
  reference's object flags, so it reaches `lower_function_type`.
- Pin behavior: the check does not resolve the members.
- Owner: HRD-002 (work that grows faster than the input), or INT-005 when
  it lowers interface types: decide what a type is before asking its
  properties.
- INT-005's part (2026-11-12, D-200): a reference to an interface or a
  class of the global scope lowers from its name and its type arguments,
  and nothing is asked of its members (1,000 instantiations of a caller's
  interface of 10,000 members, each named in a signature, lower with no
  member read:
  `a_reference_to_an_interface_costs_its_arguments_not_its_members`); a
  value of an instance has the interface's runtime test, whose members
  are read once per instance (charged to the copy budget until D-204
  removed it: the same 1,000 instances as values now lower with every
  test, HRD-002's to bound). What remains for HRD-002: a script's own generic interface (INT-016 lowers
  its references the same way) and an instantiation of a generic alias of
  an object type, whose fields are the type and are copied at each
  instantiation.

## I-098 — Top-level `const x = k.big.m;` statements are quadratic outside the lowering

- Repro: `import * as k from "@acme/adv";` and N statements `const xi =
  k.big.m;`, of a caller's interface value `big` (found by the INT-014
  review, round 9, 2026-11-11).
- Observed: 3.8 s at N = 10,000, 11.4 s at 20,000, 43.8 s at 40,000, of
  which the lowering takes 29, 37 and 81 ms; the base `6b22aebfb` has the
  same shape. It does not depend on the interface's member count. The
  same reads as expression statements (`k.big.m;`) and `const ai = 1;`
  are linear (95 ms and 80 ms at 40,000).
- Pin behavior: not compared; the cause is not found (a different shape
  from I-080, whose repro is expression statements).
- Owner: HRD-002, beside I-080.

## I-099 — Upstream note: a static or host value in a place of a caller's vtable interface fails at run time

- Program: a caller's package that declares `interface Logger {
  log(...rest: unknown[]): void }`, `interface HasMax { MAX_VALUE: number
  }`, `interface Parser { parseFloat(s: string): number }` and `interface
  Closer { close(): void }`, and the scripts `const l: kit.Logger =
  console; l.log("x", 1);`, `const h: kit.HasMax = Number; return
  h.MAX_VALUE;`, `parse(Number)` for `function parse(p: kit.Parser)`, and
  `const c: kit.Closer = writer("o.txt"); c.close();` (found by the
  INT-014 review, round 10, 2026-11-11, through upstream's back end at
  `88625380`; the reconcile had loaded such modules without running them
  and recorded no defect). TypeScript's types are structural, so each
  value is one of the interface. Our trees are the plain lowering: a
  `MethodCall` of the caller's interface on the read of the binding, a
  `FieldAccess` for its property.
- JavaScript: prints `x 1`; `1.7976931348623157e+308`; `2.5`; the writer
  is closed.
- The back end: `TypeError: Member is not callable` for `console` at
  `Logger` (also through a bound and a parameter), and `cast failure` for
  the three others. A member of an interface dispatched through a vtable
  is read from an object of the interface's shape (`ref.cast
  $ObjectShape`), which a value of static dispatch (`console`, a
  constructor) or of direct dispatch (a file writer) is not. A script's
  function or a constructor at a caller's callable interface, and a host
  object of a vtable interface (`Stat`) at a caller's property interface,
  run as JavaScript does. The `InterfaceNarrowingTest` of such a caller's
  interface names no carrier but the object's shape, as upstream's own
  would.
- Proposed fix (a runtime change): dispatch a member read or call through
  a vtable interface by the receiver's own carrier when it is no object
  of the shape, as SUB-1832 proposes for a built-in's getters; or carry
  such a value in an object of the shape at the place it enters.
- An array and a byte array are the same case (INT-005, round 5): `const
  parts = "a,b".split(","); const s: types.Sized = parts; return
  s.length;` (JavaScript: `2`), `const s: types.Sized = Uint8Array.of(1,
  2, 3); return s.length;` (`3`), the array passed to a parameter of
  `types.Sized`, and `const n: types.Named = parts; String(n.at(1))`
  (`b`) each trap with `cast failure`: SUB-1832's defect, the cases
  `callers/a property of an interface an array carries` and the three
  beside it in the ledger.
- Upstream issues (they existed; none filed): SUB-2114 (an interface
  that holds a constructor: `cast failure` on a member, `TypeError:
  Member is not callable` on a rest-parameter member), SUB-664 (a
  host-backed value with no shape payload at a structural interface),
  SUB-1832 (a built-in's property through an interface view).
- Records: row `interface-carriers` (§12, D-194); parity `tests/callers.rs`
  (`a_value_in_a_place_of_a_callers_interface_runs_as_javascript`): eight
  run tests over a package of interfaces only, each stating JavaScript's
  result, five of them in the ledger (`callers/…`: the failures above),
  three passing (a function and a constructor at a callable interface, a
  host object at a property interface).
- A primitive is the same case (INT-005, 2026-11-12, D-200): `const s:
  types.Sized = "abc"; return s.length;` for a caller's `interface Sized {
  length: number }`, `n.at(1)` for `interface Named { at(index: number):
  string | undefined }` on a string, and `f.toFixed(2)` for `interface
  Fixed { toFixed(digits?: number): string }` on a number. JavaScript:
  `3`, `y`, `1.50`. The back end: `cast failure` at the member, for each.
  The value itself is carried: the interface's runtime test names the
  string or the number among its carriers (decided by TypeScript's
  assignability), and `id<types.Sized>("abc")` runs. Upstream issue:
  SUB-1832 (existing: a property read through an interface view of a
  built-in; a method call is the same read). Records: the row's second
  part; parity `tests/callers.rs`
  (`the_types_of_a_callers_package_run_as_javascript`), three cases in
  the ledger (`callers/a property of an interface a string carries` and
  the two methods).
- An interface of the prelude that a built-in carries is the same case
  (the INT-005 review, round 1): a string is an `Iterable<string>` of the
  runtime's library (its strings have the method `iterator`, which no
  JavaScript engine has), and `id(it).iterator()` for `const it:
  Iterable<string> = "abc"` stops with `cast failure`, under upstream's
  own front end too. Records: parity script
  `tests/lowering/133_iterable_of_a_string.ts`, in the ledger; SUB-1832.
- A script's own interface is the same case (INT-016, 2026-11-13, D-214):
  `interface Lengthy { readonly length: number }` and `function len(x:
  Lengthy): number { return x.length; }`, called with `"abc"`, with
  `"a,b".split(",")`, and `x.toUpperCase()` through `interface Upper {
  toUpperCase(): string }` on `"ab"`. JavaScript: `3`, `2`, `AB`. The back
  end: `cast failure` at the first member read. Records: parity script
  `tests/lowering/150_interface_carriers.ts`, in the ledger; SUB-1832;
  row `interface-carriers`.

## I-100 — The package's own name is copied at every use of a script's function or global

- Repro: a script compiled with a package name of 100,000 bytes
  (`infer_with_transitive_checked(source, <name>, …)`) and 2,000
  statements `g;`, `h();` or `id(1);` of its own functions (measured by
  the INT-014 review, round 10, 2026-11-11).
- Observed: 253 to 257 MB peak resident, against 23 to 27 MB with a
  10-byte name, at the base `6f77cf508` and at the candidate alike: each
  `GlobalRef`, `FunctionRef`, `Call` and `GenericCall` holds a copy of
  the mangled name (`mangle::package_symbol(self.package, …)`, INT-004's
  text; INT-014's `GenericCall` follows it), and the copy budget does not
  count it. The API accepts the long name.
- Pin behavior: none; a budget of this compiler.
- Owner: HRD-002, beside I-092: bound the package name the API admits,
  with the lowering's copies of names (since D-204 no copy is charged,
  the declarations' names included).

## I-101 — Upstream note: `Object.is` compares two objects by their structure

- Program: `function main(): string { const a: unknown =
  JSON.parse("{\"a\":1}"); const b: unknown = JSON.parse("{\"a\":1}");
  console.log(Object.is(a, b), Object.is(JSON.parse("[1,2]"),
  JSON.parse("[1,2]")), Object.is(a, a));
  console.log(Object.is(JSON.parse("{}"), JSON.parse("{}")),
  Object.is(JSON.parse("{\"a\":1}"), JSON.parse("{\"a\":2}"))); return
  "done"; }` (found by the INT-014 review, round 11, 2026-11-11, through
  upstream's back end at `88625380`, by probing beyond what the issue
  tests: minor, D-195).
- JavaScript (node 24): `false false true` and `false false`. `Object.is`
  is SameValue: two objects are the same value only when they are one
  object.
- The back end: `true true true` and `true false`. `Object.is` of `NaN`,
  `-0`, strings, functions, `console` and `Number` agrees with
  JavaScript. The tree is the plain lowering, a `GenericMethodCall` of
  `ObjectConstructor#is`.
- Proposed fix (a runtime change): compare two reference values by
  identity in `Object.is`, as SUB-451 (done) specified (`ref.eq`). Row
  `structural-equality` (the runtime spec's §1.6) names `Object.is`
  beside `===`; no operator row approves it, so it is a defect here.
  `===` on objects is not lowered yet (INT-006 judges it then).
- Upstream issue: SUB-2259 (filed 2026-11-11; none existed).
- Records: row `object-is-identity` (§12, D-196); parity script
  `tests/lowering/114_object_is_identity.ts`, in the ledger (checks 2 to
  4 fail).

## I-102 — Upstream note: `Object.hasOwn(null, key)` throws an `Error`, not a `TypeError`

- Program: `function main(): string { return
  String(Object.hasOwn(JSON.parse("null"), "a")); }` (found by the
  INT-014 review, round 11, 2026-11-11, through upstream's back end at
  `88625380`, by probing beyond what the issue tests: minor, D-195).
- JavaScript: throws `TypeError: Cannot convert undefined or null to
  object`.
- The back end: throws `Error: Object.hasOwn called on null or
  undefined`. `Object.hasOwn` on parsed arrays, strings, numbers and
  nested objects agrees with JavaScript.
- Proposed fix (a runtime change): throw a `TypeError`.
- Upstream issue: SUB-2260 (filed 2026-11-11; none existed; SUB-2242 is
  the host values' case).
- Records: row `has-own-null` (§12, D-196); parity script
  `tests/lowering/115_has_own_of_null.ts`, in the ledger (the failure's
  text).

## I-103 — A merged generic interface's method costs its declarations at each instantiation, in the check

- Repro: `interface I<T> { m(): T; }` written K times, `function g<T>():
  I<T> { return g<T>(); }` and N statements `g<i>().m();` (found by the
  INT-014 review, round 11, 2026-11-11; release build).
- Observed: 24.9 s at K = N = 10,000; 177 s and 13.2 GB peak resident at
  K = N = 20,000, from an 849 KB script. The lowering's share was 2.0 s
  before INT-014's round-11 fix (the member's declarations walked for
  each instantiated symbol, D-196) and is a few milliseconds after it;
  the rest is the check. The property form (`a: T;`, `g<i>().a;`) takes
  4.4 s for the whole compile at 20,000 × 150,000.
- Pin behavior: not compared. The reviewer reads it as the pin's own
  algorithm (a merged method has an overload per declaration, and each
  is instantiated for each instantiation of the interface), and did not
  confirm it in the Go source.
- Owner: HRD-002 (work that grows faster than the input), beside I-097:
  confirm the pin's behavior, and bound the instantiations a script
  causes.

## I-104 — Upstream note: `String` of an object whose own `toString` is no function gives `[object Object]`, not a `TypeError`

- Program: `function main(): string { return
  String(JSON.parse("{\"toString\":1}")); }` (found by the INT-014
  review, round 11, 2026-11-11, through upstream's back end at
  `88625380`, by probing beyond what the issue tests: minor, D-195;
  recorded in round 12, D-197, after round 12 showed that row
  `to-string-shape`, O-17, covers a declared member only).
- JavaScript (node 24.14): throws `TypeError: Cannot convert object to
  primitive value`: `ToPrimitive` skips a `toString` it cannot call, and
  `valueOf` gives the object, no primitive. The same inside an array.
- The back end: returns `[object Object]`.
- Proposed fix (a runtime change): string conversion of an object whose
  own `toString` (and `valueOf`) is no function throws a `TypeError`, as
  `OrdinaryToPrimitive` does.
- Upstream issue: SUB-1741 (existing; its item 4 is a record's
  `toString` entry that is no function, the same conversion; not filed
  again).
- Records: row `to-string-not-callable` (§12, D-197); parity script
  `tests/lowering/116_to_string_not_callable.ts`, in the ledger (the
  run's result).

## I-105 — Upstream note: a built-in value in a place of an object type traps

- Program: `function size(of: { length: number }): number { return 3; }
  function main(): number { return size("abc"); }`; the same with the
  parameter typed `Pick<String, "length">`, an array at
  `Pick<string[], "length">`, and a `Map` at `Readonly<Map<string,
  string>>` (found by INT-005, 2026-11-12, through upstream's back end at
  `88625380`, when the lowering reached the types of the §2 row
  `mapped-built-in`). Our tree is the plain lowering: the parameter's type
  is the object type the annotation resolves to, and the argument is the
  string.
- JavaScript: `3`: TypeScript's types are structural, and a string has a
  `length`.
- The back end: `cast failure`, with no member read. A value moves into
  an object-typed slot by a cast to the object's representation
  (`emit_coerce_to_wasm_slot`, `codegen/function_emitter/cast.rs`), which
  a string, an array or a host value fails. `Partial<Console>` holding
  `console` runs while no member is read. Upstream's own front end
  rejects these programs, so its codegen never sees them.
- Proposed fix (a runtime change): move a built-in or host value into an
  object-typed slot without assuming an object's payload, and read its
  members by the value's own carrier, as SUB-1832 proposes for an
  interface view.
- Upstream issue: SUB-2263 (filed 2026-11-12); SUB-1832 (existing) for
  the member reads.
- Records: row `built-in-object-slot` (§12, D-200); parity script
  `tests/lowering/129_built_in_in_an_object_type.ts`, in the ledger (the
  run's failure); `130_mapped_built_in_types.ts` runs the same types
  without such a value.
- The object type of a refinement is one more such place (the INT-005
  review, round 2): `function withLength<T>(x: T & { length: number }):
  number { return 2; }` called with an array stops with `cast failure`;
  JavaScript: `2`. Records: parity script
  `tests/lowering/135_built_in_in_a_refinement.ts`, in the ledger;
  SUB-2263.
- And the result of a utility type over a type parameter inferred from
  a primitive (the INT-005 review, round 4): `function par<T>(x:
  Partial<T>): Partial<T> { return x; }` with `String(par(5))` stops
  with `cast failure` (JavaScript: `5`); the same for `Readonly<T>` and
  `Required<T>` with a string, a number or a boolean. TypeScript infers
  `T` as the object type of the primitive's members, and the call casts
  the result to it. `par<number>(5)` runs. Records: parity script
  `tests/lowering/140_utility_of_a_primitive.ts`, in the ledger;
  SUB-2263.
- And a type parameter's bound view of an object type (the INT-005
  review, round 10): `function f<T extends Pick<String, "length">>(x: T):
  number { return x.length; }` with `f("abc")` stopped with `cast
  failure` at the view's cast (JavaScript: `3`). Since round 10 that
  member read is refused before the view (the member of an object type
  is the object's own, INT-006), so no test of this issue reaches the
  site; SUB-2263's fix covers it.

## I-106 — Upstream note: a `main` that returns a union of number literals does not load

- Program: `function main(): 1 | 2 { return 2; }`; the same with `0 | 1 |
  2` and `1.5 | 2.5` (found by INT-005, 2026-11-12, probing `main` with
  each type the issue lowers, through upstream's back end at `88625380`).
  Our tree is the plain lowering, and equal to the tree upstream's own
  front end builds: the function's result type is the union, the returned
  expression the literal.
- JavaScript: `2`.
- The back end: codegen accepts the tree, and the engine does not load
  the module: `type mismatch: expected (ref null $type), found f64`. The
  entry point fails only when every member of the union is a number
  literal: `main(): 2`, `main(): 1 | "a"`, `1 | undefined`, `1 | null`
  and `1 | true` run, and `function f(): 1 | 2` called from a `main():
  number` runs. The function returns the number unboxed, and the entry
  shim that encodes `main`'s result expects a reference.
- A generic function is the second place (the INT-005 review, round 3):
  `function pick<T>(x: T): 1 | 2 { return 2; }` with `String(pick(0))`
  does not load (`type mismatch: expected ref but found f64`);
  JavaScript: `2`. The call casts the result from the erased slot, as
  upstream's `return_erases_to_object_slot` asks for every union, and
  the back end keeps a union whose members all lower alike in their one
  representation. Upstream's own front end fails the same way.
- Proposed fix (a runtime change): make the entry shim agree with the
  function on the representation of a union of number literals.
- Upstream issue: SUB-2264 (filed 2026-11-12, extended to the generic
  function).
- Records: row `main-number-literal-union` (§12, D-200); parity scripts
  `tests/lowering/131_main_number_literal_union.ts` and
  `137_generic_number_literal_union.ts`, in the ledger (the module does
  not load).

## I-107 — Upstream note: a method called on a value typed `Number`, `String` or `Boolean` does not load

- Program: `function main(): string { const n: Number = 5; return
  n.toFixed(1); }`; the same with `const s: String = "abc";
  s.toUpperCase()`, `const b: Boolean = true; String(b.valueOf())`, a
  parameter (`function show(n: Number): string { return n.toString(); }`
  called with `5`) and a bounded type parameter (`function num<T extends
  Number>(x: T): string { return x.toFixed(1); }`) (found by the INT-005
  review, round 1, 2026-11-12, through upstream's back end at `88625380`;
  INT-005 lowers the types `Number`, `String` and `Boolean`, which the
  base refused). Our tree is the plain lowering: the value's type is the
  reference to the prelude's interface, the call the interface's method.
- JavaScript: `5.0`, `ABC`, `true`, `5`, `5.0`: a primitive is a value of
  its wrapper's interface, and the method is the primitive's.
- The back end: codegen accepts the tree, and the engine does not load
  the module: `type mismatch: expected f64, found (ref $type)` for
  `Number`, `expected (ref $type), found (ref $type)` for `String`,
  `expected i32, found (ref $type)` for `Boolean`. A property read
  (`s.length`) and a conversion (`String(n)`) run. Upstream's own front
  end builds the same tree for the local and the bounded type parameter
  and fails the same way; for the parameter its tree holds the callee as
  a value (`FunctionRef`), which widens the function's parameters, and
  the module runs; with `const f: (n: Number) => string = show;` added,
  our tree runs too.
- Proposed fix (a runtime change): unbox the receiver to the primitive's
  representation before a method of `Number`, `String` or `Boolean` is
  called on a value typed by the interface, or dispatch the method by the
  interface.
- Upstream issue: SUB-2266 (filed 2026-11-12).
- Records: row `wrapper-interface-method` (§12, D-200); parity script
  `tests/lowering/132_wrapper_interface_method.ts`, in the ledger (the
  module does not load).
- And a method called on a union of a primitive and its wrapper (the
  INT-005 review, round 12): `function f(x: string | String): string {
  return x.toString(); }` with `f("a")` (JavaScript: `a`) does not load,
  `type mismatch: expected (ref $type), found (ref null $type)`; the
  tree is `String#toString` on the union receiver, and `x.length` of it
  runs. Records: a comment on SUB-2266; parity script
  `tests/lowering/144_wrapper_union_method.ts`, in the ledger.

## I-108 — A question the lowering asks of the checker past its instantiation depth is "no lowering"

- Repro: `function f(x: Partial<Partial<…<{ a: number }>…>>): void {}`
  with `Partial` nested 50 times (found by the INT-005 review, round 1,
  2026-11-12).
- TypeScript at the pin: accepted: the check never asks for the members
  of the parameter's type, so it never instantiates past its depth of
  100 (`instantiateType`, TS2589 where it does).
- Here: STC0025 "the type `Partial<Partial<…`" at the annotation. The
  lowering asks for the type's members after the check; the checker
  reaches its instantiation depth, gives the error type and reports
  TS2589 into diagnostics that were already collected, so the cause is
  not shown. 49 levels lower. A relation asked the same way reads the
  error type as `any`.
- Not a soundness matter: the compile fails, with a message that names
  the type and not the cause.
- Owner: PRF-004, which builds the operator's O-121 (row
  `relation-depth`: a type nested more than 100 levels is rejected with
  its own diagnostic), and with it the rule for what the lowering does
  when the checker's own depth is reached by a question (report the
  checker's diagnostic at the construct). Until then the refusal is the
  planned `not-lowered` of the type.

## I-109 — Upstream note: `main`'s string result is written as JSON where its declared type is not `string`

- Program: ``function main(): `id-${number}` { return "id-1"; }`` (found
  by the INT-005 review, round 2, 2026-11-12, probing `main` beyond the
  issue's scripts, through upstream's back end at `88625380`; minor under
  D-195). Our tree is the plain lowering and equal to the one upstream's
  own front end builds.
- JavaScript: the string `id-1`.
- The back end: the result is `"id-1"`, with its quotes: the entry shim
  writes `main`'s result by its declared type, and one that is not
  `string` itself (a template literal type, an interface a string
  satisfies) as JSON. `string`, `string | undefined` and
  `Uppercase<string>` are written as the string.
- Proposed fix (a runtime change): write a result whose value is a string
  as the string, whatever string type `main` declares.
- Upstream issue: SUB-2269 (filed 2026-11-12).
- Records: row `main-result-format` (§12, D-200); parity script
  `tests/lowering/136_main_template_literal_result.ts`, in the ledger
  (the result with its quotes).
- A script's own string enum is the same case (INT-016, 2026-11-13):
  `enum Dir { Up = "U", Down = "D" } function main(): Dir { return
  Dir.Down; }` gives `"D"`, where JavaScript's result is `D`. Parity
  script `tests/lowering/152_main_string_enum.ts`, in the ledger; a
  number enum's `main` writes its number (script 151 runs), but a
  member whose value is `NaN` or `Infinity` (`enum E { A = 0 / 0 }`) is
  written `null`, where JavaScript's result is `NaN` (`Infinity`), and
  `main(): number` of `0 / 0` gives `NaN` (the INT-016 review, round 1;
  parity script `tests/lowering/156_main_enum_nan.ts`, in the ledger).
  SUB-2269 commented with both enum cases (2026-11-13).

## I-110 — A host value is a carrier of its own interface only

- What: the values other than objects that an interface's runtime test
  admits are found among upstream's families (a number, a boolean, a
  string, a bigint, a byte array, arrays, sets and maps; D-200). A host
  value of another interface (a `RegExp`, an `Error`, a `Temporal`
  value, a file-system or HTTP object) is assignable in TypeScript to an
  interface whose members it has (`interface Printable { toString():
  string }`, an empty interface), and is a carrier of its own interface
  only (`direct_interface_carriers`, upstream's rule by name).
- Effect today: none at run time: no construct lowered so far makes the
  back end test a value against an interface's carriers (D-200, row
  `interface-carriers`). Where INT-006 lowers a cast from `unknown` or a
  narrowing to such an interface, a host value would be rejected where
  TypeScript's type admits it.
- The contract's `InterfaceCarrier` names each host representation
  (`RegExp`, `TemporalInstant`, `FsStat`, …), so the fix is to ask the
  relation about each host interface of the scope as it is asked about
  the families, within the same charges.
- Owner: INT-006 (with the run test of the carriers its acceptance
  requires). Found by the INT-005 review, round 2.

## I-111 — A refinement in a generic declaration's type is read as its original

- What: a value that a declaration types by a refinement (`Type::Refined`:
  a value TypeScript reads as `unknown` that the back end keeps as a
  `number`) is lowered with the type it is kept as (D-200, round 2), so
  the module's slots agree. Where the declaration's type also names a
  type parameter (a generic function's result, a member of a generic
  interface), and for a member of any interface, the read keeps the
  checker's type, the refinement's original.
- Expected effect, not observed: a module that does not load, as the
  round-2 review showed for a constant and a function's result ("type
  mismatch: expected (ref null $type), found f64"). No declaration of the
  runtime's packages holds a refinement, and upstream's front end exports
  none; a hand-written `PackageDeclaration` can.
- Owner: INT-007, which builds and imports packages' declarations
  (re-owned by INT-016, D-214: a script cannot write a refinement, so its
  own declarations hold none; only a package's declaration can). Pick it
  up there, or earlier if a package's declaration holds such a type.

## I-112 — Upstream note: `JSON.stringify` of a `Map` and of a `Uint8Array`

- Programs: `import { decodeQuery } from "submilli:url"; function main():
  string { return JSON.stringify(decodeQuery("a=1&b=2")); }` and
  `function main(): string { return JSON.stringify(Uint8Array.of(1, 2,
  3)); }` (found by the INT-005 review, round 3, 2026-11-12, probing
  values of the types the issue lowers; minor under D-195). Our trees are
  the plain lowering, and upstream's own front end gives the same output.
- JavaScript: `{}` (a `Map` has no enumerable property of its own) and
  `{"0":1,"1":2,"2":3}`.
- The back end: `{"a":"1","b":"2"}` and `"AQID"` (the bytes as base64).
  Both look deliberate.
- Proposed fix: the operator's to decide. Either JavaScript's text, or
  the current text as a stated difference of the language (an O-row),
  which would end this note and the ledger entries.
- Upstream issue: SUB-2271 (filed 2026-11-12).
- Records: row `json-stringify-collections` (§12, D-200); parity scripts
  `tests/lowering/138_json_stringify_map.ts` and
  `139_json_stringify_bytes.ts`, in the ledger (the back end's text).

## I-113 — A call with explicit type arguments of a refused generic function was a second error (fixed in INT-005)

- Repro: `function f<T>(a: T, s: symbol | undefined): T { return a; }
  const x = f<string>("a", undefined);` (found by the INT-005 review,
  round 3; the code is INT-004's).
- Was: two errors, "the type `symbol | undefined`" at the annotation and
  "a `CallExpression`" at the call: the call's check of its type
  arguments ran before the callee was read, whose refused declaration is
  the root.
- Now: one error, the declaration's (D-159): the callee is read first.
  `tests/lowering.rs`
  (`a_call_of_a_refused_function_is_no_second_error`).
- The same for a refused function passed to a generic call (round 4):
  `function bad(s: symbol): string { … } function id<T>(x: T): T { … }
  const g = id(bad);` gave "the type `symbol`" and "the type `(s:
  symbol) => string`" (the type argument inferred from it, lowered
  before the arguments). The arguments are lowered first now; the same
  test holds it.

## I-114 — The placeholder of an unsupplied type shows in the pin's own messages

- Repro: a caller's package `@acme/kit` with `absentIn(x: Thing[]):
  number`, where `Thing` is an interface of `@t/a`, which is not
  supplied; `import * as kit from "@acme/kit"; const a =
  kit.absentIn("a".split(","));` (found by the INT-005 review, round 3;
  the base's behavior).
- Result: TS2345 "Argument of type 'string[]' is not assignable to
  parameter of type '__submilli_unresolved_4_Thing[]'.": the pin prints
  the checker's name of the type, which is the placeholder the global
  scope declares for it. The reader has neither the type's name and
  package nor the fix.
- The lowering's own error for such a type names the type and its
  package and says the host must supply the declaration (INT-005).
- Owner: DIA-003 (call and assignment hints), which rewrites what these
  messages show of a type; the placeholder's meaning is kept by the
  global scope (`GlobalScope::unsupplied`) for it.

## I-115 — Upstream note: the run-time check of an interface whose members fan out is refused at 32,768 steps

- Program: a caller's package of twelve interfaces, `interface F0 { l:
  F1; r: F1 }` … `interface F11 { l: number; r: number }`, and the
  script `import * as types from "@acme/types"; function f(c: types.F0 |
  undefined): string { return String(c); } function main(): string {
  return f(undefined); }` (found by the INT-005 review, round 4,
  2026-11-12, through upstream's back end at `88625380`; INT-005 lowers
  references to a caller's interfaces, which the base refused). Our tree
  is the plain lowering.
- JavaScript: `undefined` (the string).
- The back end: codegen refuses the program, `CompilerFailure::Limit`:
  "the runtime check of `F1` exceeds the compiler limit of 32768 steps"
  (`MAX_INLINE_VALIDATOR_STEPS`): the check of an interface is built
  inline, member by member, so its size is the product of the members
  along a path. Ten levels compile and run; a plain chain `interface Ci
  { next: Ci+1 }` runs at 100 and is refused at 150. The script tests no
  value against the interface. Upstream's own front end fails the same
  way with the interfaces declared in the script.
- Proposed fix (a runtime change): share the check of a named interface
  as a function, or emit a check only where a value is tested.
- Upstream issue: SUB-2272 (filed 2026-11-12); SUB-926 is related (the
  node limit of recursive validators).
- Records: row `validator-steps` (§12, D-200); parity `tests/limits.rs`
  (`a_callers_types_past_the_back_ends_limits_are_the_back_ends`), the
  case `limits/validator-steps/a fan of interfaces` in the ledger
  (codegen's failure). The chain of 63 classes that does not load ("sub
  type hierarchy too deep") is SUB-2253's, row `module-limits`, I-088,
  the case `limits/module-limits/a chain of classes`.

## I-116 — A reference that names a type parameter has its interface's generic form

- What: `Sink<T>` in `function f<T extends string>(h: Sink<T>)` and in
  `function g<T extends number>(h: Sink<T>)` is one reference in the
  tree (`InterfaceRef Sink [TypeVar "T"]`), and one key of the runtime
  tests. What satisfies it depends on the parameter's bound (TypeScript
  lets a string into the first and a byte array into the second), which
  the key does not hold. Its test is therefore the interface's generic
  form: the members as the declaration writes them and the carriers the
  interface's name gives, none asked of the relation (D-200, round 4).
  Before, the first function lowered decided the test for both.
- Effect today: none at run time (no construct lowered so far tests a
  value against an interface's carriers). Where INT-006 lowers a cast or
  a narrowing to such a type inside a generic function, a string would
  be refused where the bound admits it.
- A fix needs the bound in the key (the contract's `Type::GenericParam`
  holds a constraint) or a test per function; both are choices about the
  contract's form of a type parameter in a type, with the run test that
  shows what the back end does with each.
- Owner: INT-006 (with the run test of the carriers its acceptance
  requires). Found by the INT-005 review, round 4.

## I-117 — Upstream note: a member call or an operator on a value typed by a bare alias reference does not load

- Program: a caller's package with `type Id = string`, `type Num =
  number`, `type Strs = string[]`, constants `aka`, `num` and `strs` and
  functions `mkId()` and `mkNum()` that the declaration types by a
  reference to the alias (`Type::AliasRef`, where upstream's own
  declarations write the alias out), and the scripts `const u =
  kit.aka.toUpperCase();`, `kit.mkId().toUpperCase()`,
  `kit.strs.join(",")`, `kit.num.toFixed(1)`, `const y = kit.num + 1;`,
  `kit.mkNum() * 2`, `-kit.num`, `kit.num < 3` and `kit.mkNum() <
  kit.num`, and (round 6) `let x: number = 7; x %= kit.num;` (found by
  the INT-005 review, round 5, 2026-11-12, through
  upstream's back end at `88625380`). TypeScript reads each value as the
  alias's type, and accepts every script. Our tree is the plain lowering:
  the read has the declaration's own type, the reference, which is what
  the back end keeps the value as (typed as the alias's type, the read
  alone did not load: D-200, round 4), and the method or the operator is
  TypeScript's on the alias's type.
- JavaScript: the method's or the operator's result on the string, the
  number or the array.
- The back end: codegen accepts the tree, and the engine does not load
  the module: `type mismatch: expected (ref $type), found (ref null
  $type)` for a method of the string or the array, `expected f64, found
  (ref null $type)` for a method of the number and for the arithmetic,
  the negation, the comparisons and the remainder assignment. The
  receiver or the operand is
  emitted as the reference the value is kept as. A property read
  (`kit.aka.length`), an equality (`kit.num === 1`, `kit.aka === "x"`),
  a condition (`if (kit.flag)`, `while (kit.flag)` of a `type Flag =
  boolean`) and, for a number and a string, the same uses through a local (`const a = kit.aka;
  a.toUpperCase()`, `const x = kit.num; x + 1`) load. Upstream's own
  front end gives the same failure for the function results
  (`kit.mkId().toUpperCase()`, `kit.mkNum() + 1`). A boolean so kept
  fails earlier, in codegen, at its plainest uses (round 7): `const f =
  kit.flag;`, `const f: boolean = kit.flag;`, a local of it, `b =
  kit.flag`, `h(kit.flag)` of a `boolean` parameter and `return
  kit.flag` give `internal compiler failure during Codegen: value
  representation does not fit the recorded slot` (codegen's
  `emit_coerce_to_wasm_slot` converts a reference to an `f64` or a
  reference, and to an `i32` only from `unknown`); and `kit.dir + 1` of a
  `type Dir = 1 | 2` fails to load as the arithmetic does.
- Proposed fix (a runtime change): where codegen emits a receiver or an
  operand whose type is a reference to an alias, convert the kept
  reference to the representation of the alias's body wherever the value
  reaches a slot or an operation of that representation (an `i32` for a
  boolean too).
- Upstream issue: SUB-2273 (filed 2026-11-12; the `%=` case and the
  boolean's codegen failure added as comments, rounds 6 and 7).
- Records: row `alias-reference-value` (§12, D-203); parity
  `tests/callers.rs` (`a_declaration_by_an_alias_reference_compiles_and_loads`):
  thirty-five uses, each compiled and loaded, nineteen of them in the
  ledger (`callers/a method of a string kept as an alias reference` and
  the eighteen beside it: the load's or codegen's failure; round 8 added
  `kit.aka < "x"`, a string comparison emitted as a numeric one, and
  `kit.numAlias + 1` of an alias of an alias reference), sixteen
  passing (nine of them, round 7: operators on a number enum and on a
  union alias of number literals, and calls of a value of an alias of a
  function type, by its label and kept as the reference). Before round 5 the lowering
  refused the operators (its operand check read the kept form), and
  until round 6 a remainder assignment and an `if` or `while` condition
  too, and until round 7 an operand typed by an alias's label or an
  enum: the refusal is removed for every operand check (D-190;
  `tests/lowering_global_scope.rs`
  `an_operator_on_a_value_kept_as_an_alias_reference_is_typescripts` and
  the two tests after it).

## I-118 — Upstream note: codegen fails on a member called through a bound that is an interface of another type parameter

- Program: `function step<T, I extends Iterator<T>>(it: I): number {
  it.next(); return 1; }` and `function main(): number { return
  step("x,y".split(",").keys()); }` (found by the INT-005 review, round
  5, 2026-11-12, through upstream's back end at `88625380`). TypeScript
  infers the type arguments `unknown` and `Iterator<number>`. Our tree
  is the plain lowering, the `GenericCall` with those type arguments
  and the member read through the bound; upstream's own front end
  builds the same tree.
- JavaScript: `1`.
- The back end: codegen fails internally, `type descriptor allocated`
  (`CompilerFailure::Internal`, stage `Codegen`): it builds no
  descriptor for the bound at the inferred argument (`Iterator<unknown>`),
  which no type argument of the call names. With the type arguments
  written (`step<number, Iterator<number>>(…)`) the program runs, and so
  does `step<T>(it: Iterator<T>)`; returning `it.next()`, `String(it.next())`
  and a second generic function between fail likewise.
- Proposed fix (a runtime change): allocate the descriptor of a bound at
  the type arguments a call infers.
- Upstream issue: SUB-2270 (existing: the same failure for a type
  argument of a polymorphic-recursive interface; this program was added
  to it on 2026-11-12).
- Records: row `generic-bound-descriptor` (§12, D-203); parity
  `tests/lowering/141_bound_of_another_type_parameter.ts`, which states
  JavaScript's result and is in the ledger of upstream defects (codegen's
  failure).

## I-119 — Every pair of candidates is a question for the maps that satisfy an interface

- What: the maps that satisfy an instance of a caller's interface are
  found among the pairs of the types the instance's members hold, as
  upstream's `map_interface_carriers` finds them, each pair a question of
  the checker's relation about a `Map` it has not met (about 2.5 KB and
  3 µs each: the checker resolves the `Map`'s members). A store with
  `get`, `set`, `has`, `delete` and `size` at a record with a union of
  twenty literals asks 1,521 questions (3.7 MB of the checker's types).
- Round 5 of INT-005 pruned the pairs with a question about `any` for
  each candidate (D-203); the pruning served only the copy budget, and
  D-204 removed both, so every pair is asked about, as upstream does.
- Effect: work and memory that grow with the square of the candidates;
  no `Limit` and no change of what a program means. Measured by the
  INT-005 review, round 12: a caller's `ML { get(k: string): "s0" | … |
  "sN" }` as an expression's type takes 0.15 s and 233 MB at N = 300,
  1.8 s and 2.3 GB at N = 1,000 (about 2.3 KB a pair).
- Owner: HRD-002 (D-204: the questions the runtime tests ask the checker
  are among what it bounds), with these numbers as its baseline; a
  pruning that keeps TypeScript's answer (the `any` argument, which holds
  where the `Map`'s members that the interface names hold its type
  parameters bare) is one way, with HRD-005. Found by the INT-005 review,
  round 5.

## I-120 — A reference of the wrong kind in a caller's declaration renders as the type of that name

- Repro: a caller's package with `type Num = number` and an alias whose
  body is `Type::InterfaceRef` of `Num` (a reference of the wrong kind:
  `Num` is an alias, not an interface), and a script that uses a value
  of that alias (found by the INT-005 review, round 7, 2026-11-12).
- Observed: the renderer's `resolved` (`global_scope/render.rs`, the
  base's since INT-002) matches a reference by its mangled name and its
  arity only, so the reference renders as `Num`, and the program lowers
  and loads with `number`. A reference of the wrong arity, and one to a
  name no package declares, are the unsupplied type's error (I-048);
  the lowering's `Library::kept` refuses the same wrong kind inside a
  refined declaration as "a value that its declaration keeps as a type
  no value has". The two paths disagree.
- Pin behavior: none; a malformed `PackageDeclaration` (upstream's own
  front end would not write one).
- Effect: none on a well-formed declaration; a host that writes one gets
  the named type where it may expect an error.
- Owner: INT-007 (`PackageDeclaration` checks, `check_type_limits`):
  reject or render a reference of the wrong kind as the unsupplied
  type's placeholder, as the arity is.

## I-121 — A caller's recursive alias over a utility type is refused or ends at the type depth

- Repro: a caller's `type Q<T> = Partial<{ v: T; q: Q<T> }>` (a utility
  type of the prelude over an object that names the alias), and
  `function f(x: kit.Q<number>): void { x; }`; and the same with `q:
  Q<T[]>` (found by the INT-005 review, round 7, 2026-11-12;
  `tests/lowering_types.rs`
  `a_callers_recursive_alias_over_a_utility_type_waits_for_int_016`).
- Observed: STC0025 "the type `Partial<{ q: Partial<...>; v: number;
  }>`" for the first; for the second the compile fails with `Limit`
  ("type nesting exceeds the compiler limit of 512 levels"). TypeScript
  accepts both. The checker keeps the utility's alias on each
  instantiation (`instantiateMappedType`), not the caller's, so the
  lowering's back-edge rule (`named.rs`, `alias_back_edge`), which writes
  an `AliasRef` where an alias is met inside its own body, never meets
  `Q`; the same body without the utility lowers with its back-edge.
  Reachable since round 6 (before, the renderer wrote such an alias as a
  circular placeholder).
- Pin behavior: accepted; the type is `{ v?: number; q?: … }`.
- INT-016 (2026-11-13, D-214): at the same type arguments the
  application is met inside itself and refers to the alias synthesized
  for it (`main#Partial%u1`), for a caller's alias as for a script's
  (`tests/lowering_types.rs`
  `a_callers_recursive_alias_over_a_utility_type_is_a_synthesized_alias`).
  At growing type arguments (`q: Q<T[]>`) no application recurs: each
  level is a new instantiation of the utility, the checker keeps the
  utility's alias and not `Q`'s (for a script's alias too), and the walk
  ends at the 512-level type depth (`Limit`). Upstream's own front end
  refuses both forms (SUB-2154).
- The same rest holds for an alias of a generic function's block with
  type parameters of its own (`type G<U> = { v: T; u: U; n: G<U[]> |
  null }` in `make<T>`): the checker keeps no argument for the lifted `T`,
  so such an alias is never written by a reference to itself, and its
  application at growing arguments ends at the type depth (INT-016 review,
  round 2; `tests/lowering_declarations.rs`
  `a_lifted_generic_alias_at_growing_arguments_ends_at_the_type_depth`).
- Owner of the rest: HRD-002, with the lowering's other bounds. A fix
  recovers the alias from the checker's instantiations of `Q` (its
  symbol's alias instantiation cache), so that `Q<T[]>` inside `Q<T>` is
  the back-edge `AliasRef Q [T[]]`, as for an alias the checker keeps.

## I-122 — A call of a package's constant of a function type through its member is refused

- Repro: a caller's package with `const fnc: (arg0: number) => number`,
  and `import * as kit from "@acme/kit"; const n = kit.fnc(1);` (found
  by the INT-005 review, round 8, 2026-11-12).
- Observed: STC0025 "a call of a value of type `(arg0: number) => number`"
  (`calls.rs`, `lower_value_call`, the base's since INT-014: its comment
  names a value of a type parameter called through its bound, and the
  path takes any value of the global scope that is no function
  declaration). `const g = kit.fnc; g(1)` lowers and loads.
- Pin behavior: accepted.
- Owner: INT-006 (a call of a value read from a member: `CallClosure` of
  the `GlobalRef`); a planned refusal until then (row `not-lowered`).

## I-123 — Upstream note: a method call on a union of one interface's instances fails in codegen

- Program: `function g(x: Iterator<number> | Iterator<string>): string {
  return JSON.stringify(x.next()); } function main(): string { const
  parts = "a,b".split(","); return g(parts.values()); }` (found by the
  INT-005 review, round 9, 2026-11-12, through upstream's back end at
  `88625380`); and a caller's vtable interface `Box<T> { name(): string;
  get(): T; held: T }` with `b.name()` and `b.get()` on a `Box<number> |
  Box<string>`.
- JavaScript: `{"value":"a","done":false}`; the methods' results.
- The back end: our tree is the interface's `MethodCall` (or
  `GenericMethodCall`) on the union receiver with the union's result
  cast, which the validator, capture and desugar accept; codegen fails,
  "internal compiler failure during Codegen: method dispatch was not
  registered for `submilli:prelude#Iterator.next`"
  (`codegen/function_emitter/expr.rs`, about line 6340: a vtable
  dispatch is taken only when the receiver's type lowers to the
  interface's reference). With `x: Iterator<string>` the program runs;
  the field read `b.held` of the union compiles.
- Proposed fix (a runtime change): dispatch a method on a receiver
  whose type is a union of instances of the call's interface as on an
  instance of it.
- Upstream issue: SUB-2274 (filed 2026-11-12).
- Records: row `union-receiver-dispatch` (§12, D-209); parity
  `tests/lowering/142_union_of_interface_instances.ts` in the ledger
  (codegen's failure).

## I-124 — Upstream note: `toString` of an array iterator is `[object Object]`

- Program: `function s(x: Iterator<string>): string { return x.toString();
  } function main(): string { return s("a,b".split(",").values()); }`
  (found by the INT-005 review, round 11, 2026-11-12, through upstream's
  back end at `88625380`; also through `Iterator<string> |
  Iterator<number>` and `Iterator<string> | object`).
- JavaScript: `[object Array Iterator]` (`Object.prototype.toString`
  reads the array iterator's `Symbol.toStringTag`).
- The back end: `[object Object]`. Our tree is the prelude's
  `Object#toString` by vtable.
- Proposed fix (a runtime change): give the built-in iterators (of an
  array, a `Map`, a `Set`, a string) their JavaScript tags in
  `Object#toString`.
- Upstream issue: SUB-2275 (filed 2026-11-12).
- Records: row `iterator-to-string` (§12); parity
  `tests/lowering/143_iterator_to_string.ts` in the ledger (the run's
  result). A difference of the runtime library found by probing beyond
  what the issue tests (D-195): minor, recorded, no sweep of the
  library.


## I-125 — A member named `@call` is refused: the contract names a call signature so

- Program: `interface I { "@call"(): number }`, `interface I { (): string;
  "@call"(): number }` or `interface I { "@call": number }` in a script
  (found by the INT-016 review, round 2, 2026-11-13).
- TypeScript: a member of that name, beside a call signature or not.
- Here: STC0025 "the member `@call` of the interface `I` (the name the
  contract gives a call signature)". The contract writes an interface's
  call signature as the method `@call` (`TypeKind::Interface.methods`,
  upstream's sentinel), so the member and a call signature would be one
  key, and a call through the interface would reach the member. Upstream's
  own front end has the same collision and tracks it as SUB-1524.
- Owner: INT-009, once a re-pin brings SUB-1524's change of the
  sentinel (INT-017's pin `b13b1727` does not, D-221); a planned refusal
  until then (row `not-lowered`).

## I-126 — Settling synthesized aliases is quadratic in their number

- Program: a script of `n` aliases `type Ti = { a: Partial<Ti> | null;
  b: number }` (found by the INT-016 review, round 5, 2026-11-13; a
  D-204 observation: the work ends).
- Here: each alias synthesized for a utility applied inside its own
  argument's definition (SUB-2154, D-214) is completed, and every
  completion runs `settle_synthesized` (`lowering/declarations.rs`) over
  all the complete ones: it rebuilds the index and rewrites every
  synthesized body, so the lowering's work grows with `n²`. Measured
  (release, this Mac): 0.39 s at 1,000, 1.4 s at 2,000, 5.4 s at 4,000,
  22 s at 8,000 (637 KB of source); without `Partial`, 0.13 s at 4,000.
  Remeasured 2026-11-13 after round 5's fixes: 0.35 s, 1.3 s, 5.2 s at
  1,000, 2,000, 4,000.
- Proposed fix: settle once, after the last completion, or only the
  aliases that the completed one names and that name it (its component).
- The same review measured the reached set of `functions_run_before_enums`
  cloned per enum (1.42 GB resident at one statement naming 8,000
  functions followed by 8,000 enums). Round 5's restating of the walk
  (`functions_run_early`, each function kept with the first statement
  that names it) removed it: 101 MB resident and 0.22 s at 8,000 × 8,000.
- Owner: HRD-002 (D-204: the lowering's work and memory that grow faster
  than the source but end).

## I-127 — An enum of a block is a `let`: a read that runs before its declaration throws

- Program: `switch (k) { case 1: enum E { A = 1 } break; case 2: r = E.A; }`
  with `k` of 2, in a function (found by INT-016's audit before review
  round 6, 2026-11-13); and, once closures lower, a closure in a block
  that reads the block's enum and is called before the enum's
  declaration.
- TypeScript: the checker accepts both (the read is after the
  declaration in the source, or in a deferred function). Its emit writes
  an enum that is not at the top level as `let E;` before the function
  that fills it (`addVarForEnumOrModuleDeclaration`), so a `switch` that
  jumps to `case 2` reads `E` in its temporal dead zone: `ReferenceError`.
- Here: no program reaches it today: a `switch`, a label and a closure
  are refused (`not-lowered`, INT-006). An enum declared in a `case`
  clause is built with its values (`build_enum` accepts a `case` clause
  as a block), so once INT-006 lowers `switch` the read would be the
  member's value.
- Fix: when INT-006 lowers `switch` (and closures), refuse or check a
  read of a block's enum that may run before the enum's declaration (a
  read in another clause of the `switch`; a closure's read, as O-119
  does for a captured `let`), as the top level's early reads are
  (`statement_reading_early`).
- The same review found the late-enum walk's other gap (round 6): a
  function's parameter defaults run when it is called, and
  `functions_run_early` walks only a reached function's body, so once a
  default that calls another function lowers (`function h(x: number =
  g()): number`, `const v = h();` before `enum E`, `g` reading `E.A`),
  `g`'s read would be the member's value where TypeScript reads
  `undefined`. Today a default that is not a literal is refused (a
  `Parameter`, INT-006). Fix: walk a reached function's parameters'
  initializers with its body.
- Owner: INT-006 (picked up when it lowers `switch`, closures or
  defaults).

## I-128 — Upstream note: codegen fails on a property read through a script's generic interface at a type parameter

- Program: `interface N<T> { v: T; w: number }`, `function f<U>(n:
  N<U>): number { return n.w; }`, `function main(): number { return 0;
  }` (found by the INT-016 review, round 6, 2026-11-13, through
  upstream's back end at `88625380`). The same for `n.v` returned as
  `U`, and for an F-bound `function f<T extends N<T>>(n: T): T { return
  n.v; }`; a read at a concrete argument (`N<string>`, `N<U[]>`), a
  method call through `N<U>` and a call through a call signature run.
- JavaScript (and tsc's emit): `main` gives `0`.
- The back end: codegen fails internally, "validator environment
  descriptor is not registered" (`CompilerFailure::Internal`, stage
  `Codegen`, `crates/interpreter/src/codegen/cast_check.rs` at the pin):
  it looks up the descriptor of `Type::Unknown` in
  `type_descriptor_functions`, which no part of such a program
  registered. Our tree is the plain `FieldAccess` on `InterfaceRef
  main#N [TypeVar U]` with the member's type, the shape that runs at a
  concrete argument; the installed upstream `submilli run` gives the
  same failure for the program, so the fault is the back end's (D-190).
- Proposed fix (a runtime change): register the `unknown` descriptor
  whenever a validator environment is stored (or look it up through the
  function that allocates descriptors on demand).
- Upstream issue: to file in the Submilli team's `interpreter` project
  (the session that found it had no Linear access; D-219). Search first
  for an issue of the same failure.
- Records: row `generic-interface-at-parameter` (§12); the tree-level
  test `a_property_read_through_a_generic_interface_at_a_type_parameter_lowers`
  (`tests/lowering_declarations.rs`). Once the issue is filed: the parity
  script `tests/lowering/162_generic_interface_read.ts` stating `0` (the
  program above, with `n.v` beside `n.w`) and its ledger entry (`codegen`,
  "validator environment descriptor is not registered"), with
  `SCRIPTS_AT_LEAST` raised to 162.
