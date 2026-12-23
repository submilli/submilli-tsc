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
- A form INT-021 makes lower (its round-3 rust review, 2026-11-18): n
  closures that each read a variable, `const cI = (): number => lateI;`
  with the `let`s before or after: 4,000 0.09 s, 8,000 0.27 s, 16,000
  0.9 s, 32,000 3.3 to 5.6 s (the closures without the reads: 0.24 s at
  32,000); the sample is `check_deferred_node`, `check_identifier`,
  `get_flow_type_of_reference`, `get_type_at_flow_assignment`. Another
  (its round-4 review): many blocks that each assign one outer `let`,
  quadratic under `submilli-tsc check` alike (not profiled). A third
  (round 5): n blocks of `{ function f(): number { return E.A; } enum E
  { A = i } f(); }`: 16,000 0.56 s, 64,000 7.4 s, 128,000 29.6 s under
  `submilli-tsc check`; the lowering adds under 1 s.
- A form of element access (INT-078's round-5 rust review, 2026-12-04):
  in a static method, `super[E.s] = 1;` then n times `const vI =
  super[E.s];` (an enum member's key): 2,000 1.8 s, 8,000 17.2 s at the
  base `9a892e247`, where the same program written `super["s"]` takes
  2.0 s; O-161's rule adds nothing since its walk shares the key's
  answers (16.95 s).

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
- PRF-026 (review round 3, performance): the flow walk's nested questions
  have no bound either. One loop over a cycle of n variables with `if` joins
  (`v{i} = v{i+1}; if (c) { i = i + 1; }`, `fd.py n j` of the review's
  generators) asks each variable's walk from the next one's, so the stack
  holds about n walks of the loop: at the base `1aab89a46` n = 830 passes
  (about 955 MB of the 1 GiB stack) and 840 overflows; with PRF-026 in
  `submilli` mode n = 800 passes and 810 overflows (release builds): a
  step's frame grew from 640 to 704 bytes with its note of the loop
  frames read (`get_type_at_flow_node_noted` inlined into its wrapper;
  750 passed before), the loop label's from 320 to 528. The pin's 2,000
  is a depth per walk, not of the walks nested in one another.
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
  and generators today. Owner: PRF-001 (locate or drop the diagnostic
  once the gate rejects the constructs first; moved from DIA-002, D-829).
- PRF-001 (D-859): the gate rejects each construct at its location first
  (STC0015, STC0016, STC0017, STC0005), and each unlocated TS2318 of a type
  a rejected construct needs gets a note naming that construct and a
  related location at the gate's error (`gate::relate_global_types`;
  `tests/gate.rs`, `an_unlocated_global_type_error_points_at_the_construct`).
  The pin's diagnostic stays (D-852's inclusion invariant). Left: the
  types a feature that is on needs (`async`, `using`, `generators`), which
  its extension declares with its runtime support (owner EXT-001), and
  the TS2318 that error elaboration gives beside an accepted construct's
  own error, which no construct of the gate's causes (owner DIA-005, whose
  check that every error has a location finds it).

- PRF-023 (2026-12-19, D-937): the strict check now elaborates its errors
  as the pin does (I-783), which met the probe too; in that elaboration
  the `async` hint's probe of `Promise` runs only where the global scope
  declares it (an I-030 intervention in `relations/elaboration.rs`), so a
  strict error adds no unlocated TS2318 the pin did not give. The pin's
  own elaboration keeps its probe and its TS2318 (D-852's inclusion
  invariant: the 26 corpus cases whose pin result has it keep it), which
  stays DIA-005's as above.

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
- Owner: upstream (a note for the runtime team). INT-009's integration
  proof ran upstream's suites through this compiler and none reaches it
  (no "interface definition is absent" or "incomplete runtime class
  metadata" in any run, `docs/integration-proof.md`): closed there. Here
  the declaration's type stands.

## I-035 — `instanceof Map` narrows to `Map<any, any>`

- Repro: through the API, `function f(v: unknown) { if (v instanceof Map)
  { v.get(1).foo.bar; } }` (found by the INT-002 review, round 5,
  2026-11-08; the base accepted it through `lib.es2015.collection`'s
  `prototype: Map<any, any>`).
- Observed: accepted; TypeScript narrows by the constructor's instance
  type with its type parameters erased to `any`.
- Pin behavior: the same.
- Upstream: rejects ("interface `Map` expects 2 type arguments").
- Owner: PRF-015 (D-871; was PRF-002) (row `any-ban`: no `any` reaches user code), or an
  `instanceof` row of PRF-005's narrowing restrictions.
- INT-064 (2026-11-25): the same for a script's generic class, `if (x
  instanceof Box) { return x.v; }` of an `x: unknown`: TypeScript narrows
  to `Box<any>`, which the lowering refuses as a type ("the type
  `Box<any>`"); same owner.
- **Closed by PRF-015 (2026-12-15, D-880):** row `any-ban` rejects the
  narrowed read in `submilli` mode (STC0065 "TypeScript narrows 'v' here to
  'Map<any, any>' …", at each such read, with the repair of a declared type
  that holds the instance's type arguments), and its error covers the
  lowering's refusals of the read's uses; so of a script's generic class
  (`Box<any>`) and of `this` (`this & Sub<any>`). Test:
  `a_read_instanceof_narrows_to_erased_type_arguments_is_rejected`
  (`crates/submilli-tsc/tests/any_rules.rs`).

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
- Owner: EXT-001 (D-433; INT-054 by D-350, INT-039 by D-280, INT-021 by
  D-227, INT-006 before) (a namespace read as a value, and `import.meta`):
  the extensions CD-018 (`NamespaceObject`) and CD-019 (`ImportMeta`) were
  rejected for now (D-411: the capability question of a namespace passed
  to a package of another permission set; D-358: Submilli has no module
  URL), and EXT-001 owns their refusals. A namespace read as a value is
  STC0025 "the namespace `<N>` read as a value" and `import.meta`
  "`import.meta`", each with the repair as a note (since INT-054, D-433;
  they were "the reference to `<x>`" and "a `MetaProperty`"); its members
  lower (`Math.PI`, `Math.floor(…)`), and since INT-054 so do members
  named through parentheses and after the operands of commas (`(g(),
  Math).floor(1.5)` is `g()` then `Math.floor(1.5)`, D-357). A write of a
  built-in namespace's member is row `builtin-namespace-write`'s STC0038
  (O-151, INT-054).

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
  `named-iterator-protocol` covers spreads as well as `for-of`.
- Done for the spread of an `Iterator` by PRF-012 (row
  `named-iterator-protocol`, O-95, D-797): `[...map.values()]` and a
  call's spread of one are accepted. Array destructuring of a non-array iterable stays
  TypeScript's: upstream's rejection is its front end's, no reason to
  reject (D-173, D-174); if the back end cannot run it, the lowering that
  reaches it (INT-057, D-227, D-359) records the upstream defect (a `runtime` row with
  its issue and ledger entry, D-190) and refuses nothing.
- Lowered since INT-057 (D-373): an array pattern of a string, a `Set`,
  a `Map` or another value TypeScript iterates takes its elements from
  the array `Array.from` collects (as an array spread does), which the
  back end runs as JavaScript (parity `526_destructuring_loop_heads.ts`);
  a default in such a pattern is refused (INT-059): JavaScript evaluates
  it between the iterator's steps.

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
- Owner: INT-024 (D-227; was INT-006) (class and interface metadata) and INT-005 (the enum),
  both rows' acceptance now say so. INT-024 lowers a script's class of the top
  level (D-414); a class whose parent is of the global scope is INT-063's
  (D-412).
- INT-005 (2026-11-12, D-200): a value of an enum that no supplied
  package declares is one STC0025 error at its use, naming the checker's
  placeholder (`__submilli_unresolved_0_Level`); the compile fails with
  nothing published, and what does not name the type compiles
  (`crates/submilli-tsc/tests/lowering_runtime_tests.rs`,
  `an_enum_of_a_package_that_is_not_supplied_is_an_error_at_its_use`). A
  class whose parent no supplied package declares is upstream's internal
  failure where a value of it has its runtime test recorded
  (`a_class_whose_parent_no_package_declares_is_an_internal_failure`);
  INT-063 and INT-064 own the rest of the class metadata (D-412).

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
- Fixed in PRF-001: the internal file declares `interface ImportAttributes
  { [key: string]: string; }` (lib.es5's declaration), which user code
  cannot name (STC0027, row `absent-globals`), so the attributes are
  checked as the pin checks them and the import has no unlocated error.
  Tests: `tests/global_scope.rs`
  (`checker_only_names_are_caught_however_they_are_reached`) and
  `tests/gate.rs` (`an_imports_attributes_give_no_unlocated_error`).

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
- Owner: EXT-001 (CD-027 (b), rejected for now by the operator, D-450; moved by INT-078; was INT-071, CD-027, D-443, INT-065, D-412, INT-024, D-227, and INT-006) (the lowering of `instanceof` of
  what is no class; INT-024 lowers `instanceof` of a class, D-414): TypeScript's meaning
  needs a shape the contract lacks, so INT-065 proposed the `TypedAst`
  extension (CD-027, `Proposed`), and the construct is `not-lowered` until
  it is approved and built; no checker rule (D-173, D-190).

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

## I-055 — A re-export from a package is dropped upstream

- Repro: a package module `export { origin } from "@acme/geometry";`
  through `infer_package_checked` (found by the INT-003 review, round 1,
  2026-11-09).
- Observed: the pin re-exports `origin` (the module's export).
- Upstream (`typechecker/infer/exports.rs` at `88625380`,
  `resolve_package_export_statements`): a non-relative `export … from`
  source is skipped, with no export entry and no diagnostic, so the
  package's declaration lacks `origin`.
- Owner: INT-134 (D-750; D-720, D-721). INT-007 decided it: a package's
  re-export of another package's names (`export { x } from "pkg"`,
  `export * from "pkg"`) is a planned refusal (STC0025 "a re-export of
  another package's names from a package"), not dropped as upstream drops
  it, since TypeScript exports the names; INT-134 gives it a form in the
  declaration (a contract row if one is needed). Of a type-only package it
  is STC0028 since INT-003 (D-136). Test:
  `crates/submilli-tsc/tests/lowering_packages.rs`
  (`re_exports_a_package_cannot_express_yet_are_planned_refusals`).
- **Types closed by INT-134 (2026-12-07, D-754):** a package's re-export
  of another package's interface, alias or enum (by name, renamed,
  through an import, by a star, `type` or not) is the package's own: its
  declaration holds the type as that package declares it, under that
  package's name, declared at the export. Another package's class,
  function or variable stays a planned refusal under CD-041 (`Proposed`,
  owner INT-136): an export entry naming it would name no symbol of the
  package's tree (the contract's `ExportEntry` maps a public name "onto
  the internal symbol it refers to"), upstream's back end assumes as
  much in three places (I-652's two causes, I-653), and a function
  re-exported under the package's own name would be another function to
  a consumer than the one its package declares (INT-134's behavior
  review, round 2). Tests: `tests/lowering_package_modules.rs`
  (`a_packages_re_export_of_another_packages_types_holds_them_as_it_declares_them`,
  `a_packages_re_export_of_another_packages_values_is_a_planned_refusal`,
  `a_packages_re_export_of_another_packages_class_is_a_planned_refusal`),
  `tests/lowering_packages.rs`
  (`an_export_of_another_packages_function_is_a_planned_refusal_each_its_own`);
  parity `packages/modules/reexported_types_across_packages`.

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
- Decided in PRF-001 (D-860): a directive stays TypeScript's (D-173: no
  operator row rejects or ignores it), and the API, whose files the caller
  gives, reads none; the command line's unbounded read through links is
  a budget of the loader's: owner HRD-002 (a bound on the files a compile
  reads).

## I-052 — The command line does not run the lowering

- Repro: `submilli-tsc check a.ts` of a script the API's `typecheck_checked`
  rejects only in the lowering (today any script with a statement, STC0025;
  after INT-006, a construct the typed AST cannot express); found by INT-011
  (D-129), 2026-11-09.
- Observed: the command line reports the check's diagnostics only, where
  the API's `typecheck_checked` (upstream's `submilli check`) also reports
  the lowering's errors.
- Pin behavior: not applicable (the lowering is the product's).
- Owner: INT-098 (D-552; INT-077 by D-446, INT-025 before) (the close of the full lowering, D-227; was INT-006): once the lowering expresses what the check
  accepts, the command line runs it and prints its errors, so that `check`
  rejects what the runtime cannot compile.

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
  mapper is `unknown[]` (or, at a contextual type, whatever element type
  the context gives: `const ns: number[] = Array.from(new
  Set<string>(["a"]))` has no error; since INT-049 lowers values that hold
  generic function types inside other types, `const ws: Q0[] =
  Array.from(s)` of `s: Set<P0>`, `P0 { f: <T>(key: string) => T |
  undefined }` at `Q0 { f: (key: string) => number | undefined }`, is
  never related, and runs with no type arguments: found by INT-049's
  review, round 12), `isArray` narrows by `value is unknown[]`,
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
  contract row to propose. INT-009 lists it with the integration: its
  adoption list (`docs/integration-proof.md`), where upstream's fixtures
  reach it (class `prelude-signatures`).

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
- Owner: INT-133 (D-750; D-715, from INT-007: a caller's malformed
  declarations): reject, when the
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
- **Closed by INT-133 (2026-12-07, D-752):** the check of a caller's
  declarations (`global_scope::well_formed`) runs before the global scope
  is built and fails the compile with "malformed package declaration:
  the value `f` of `@acme/kit` and the value `g` of `@acme/kit` are two
  declarations of one mangled name, `@acme/kit#f`", and for the second
  repro "the value `g` of `@acme/kit` is declared under `main#f`, a name
  of the package being compiled (`main`)". Entries of one mangled name
  that are one declaration (a type re-exported under another name, a
  namespace's type mirrored in `types`, a class copied into
  `runtime_types`, a module's export in two of a test's modules) pass.
  The compiled package's names are rejected wherever a declaration holds
  one: its types, a class's parent and interfaces, a parameter's default
  constant or enum, a runtime table's key, a namespace's prefix.
  Tests: `tests/malformed_declarations.rs`, `well_formed/tests.rs`.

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
- At `b13b1727` (INT-017's re-pin, D-221): `Number` reads one sign, as
  JavaScript does, and `parseInt` in radix 10 is the nearest double; in
  radix 36 both texts above are still one unit off.
- Proposed fix (a runtime change): `parseInt` parses the digit string as
  a whole in every radix.
- Upstream issue: SUB-2250.
- Records: row `parse-int-precision` (§12, D-185); parity script
  `tests/lowering/99_parse_int_precision.ts`, in the ledger (`result 2`:
  checks 2 and 3 fail). Row `number-two-signs` and script
  `98_number_two_signs.ts` hold JavaScript's result since the re-pin, with
  no ledger entry.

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
- At `b13b1727` (INT-017's re-pin): codegen checks a host import's
  parameters (`MAX_FUNCTION_PARAMS`, 1,000) and reports a
  `CompilerFailure::Limit` ("the host function `f` of package `@acme/wide`
  takes 1001 WebAssembly parameters, more than the 1000 a function may
  have"): a limit of the back end on a program TypeScript accepts, still
  the defect. The object-type and class-chain cases are not re-measured.
- Proposed fix (a runtime change): split the generated code to stay
  within the engine's limits, or report a `CompilerFailure::Limit` that
  names the declaration.
- Upstream issue: SUB-2253.
- Records: row `module-limits` (§12, D-189); parity `tests/limits.rs`
  (`a_host_function_past_the_engines_parameters_is_the_back_ends`): the
  host function loads at 1,000 parameters and is in the ledger at 1,001
  (`limits/module-limits/a host function's parameters`, codegen's `Limit`
  since `b13b1727`, the load's failure before). The object-type cases have no parity test: the declarations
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
  reach before codegen (`typechecker/infer/closure_arity.rs`), and since
  `aa40a204` its rule `callable_arity`, which the engine's pipeline runs
  on any front end's tree, rejects a script's function of 256 parameters
  called by its name too, with the same message (INT-018).
- Proposed fix (a runtime change): pass the parameters past the closure
  ABI's slots another way, or report the limit once, where the
  declaration is compiled.
- Upstream issue: SUB-2254.
- Records: row `closure-arity` (§12; the refusals D-187 and D-189 added
  are removed, D-191, and so is INT-004's of a script's own function and
  function type, D-192); parity scripts
  `tests/lowering/105_wide_function.ts` (in the ledger, the engine's
  rule), `106_wide_function_value.ts` and `107_wide_function_type.ts` (in
  the ledger, codegen's failure), and `tests/limits.rs`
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
  the sorted text). An iterator's result, which the runtime makes, kept
  `done` before `value` until `3f7ba121` (scripts
  `127_iterator_result_key_order.ts` and
  `142_union_of_interface_instances.ts`), which keeps JavaScript's order
  (INT-029's re-pin, D-240): both left the ledger. An object literal
  (INT-019): `215_object_literal_key_order.ts`, in the ledger (the run
  prints `{"a":2,"b":1}` for `{ b: 1, a: 2 }`), SUB-2168's own case.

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
  (`b`) each trapped with `cast failure`: SUB-1832's defect, the cases
  `callers/a property of an interface an array carries` and the three
  beside it in the ledger. Since `3f7ba121` (INT-029's re-pin, D-240)
  the property reads run as JavaScript (three of the four left the
  ledger), and since `00c48549` (INT-041's re-pin, D-289; SUB-1832's
  fix, 0aad43af) `n.at(1)`, a method called through the interface, does
  too: `callers/a method of an interface an array carries` left the
  ledger.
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
  host object at a property interface). Since `00c48549` (INT-041's
  re-pin, D-289) a constructor at a property or a method interface runs
  as JavaScript (SUB-2114's fix of 416ab10d; the two cases left the
  ledger); `console` at `Logger`, directly and through a bound and a
  parameter, still fails with `TypeError: Member is not callable`
  (SUB-2114), and the file writer at `Closer` now throws `TypeError:
  Cannot read property 'close' of this value by name` where it stopped
  with `cast failure` (SUB-664): three cases in the ledger. Since
  `4df3e80e` (INT-123's re-pin, D-702; SUB-2582, #504: `Console` is an
  interface of the vtable and `console` an object whose `log` is a
  closure) `console` at `Logger`, directly and through a bound and a
  parameter, runs as JavaScript: the two cases left the ledger, the
  writer at `Closer` (SUB-664) is the one left.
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
  (`the_types_of_a_callers_package_run_as_javascript`), the two methods
  in the ledger until INT-030 read a primitive's member by the value
  (D-248), and `callers/a property of an interface a string carries`
  runs as JavaScript since `3f7ba121`.
- An interface of the prelude that a built-in carries is the same case
  (the INT-005 review, round 1): a string is an `Iterable<string>` of the
  runtime's library (its strings have the method `iterator`, which no
  JavaScript engine has), and `id(it).iterator()` for `const it:
  Iterable<string> = "abc"` stops with `cast failure`, under upstream's
  own front end too. Records: parity script
  `tests/lowering/133_iterable_of_a_string.ts`; SUB-1832. Since INT-030
  (D-248) a member of an interface that a primitive is a value of is
  decided by the value (D-234), the string's through `String`, so the
  script runs as JavaScript and left the ledger; a method called on a
  built-in object through a vtable interface trapped until `00c48549`
  (SUB-1832, fixed there; INT-041's re-pin, `tests/callers.rs`).
- A script's own interface is the same case (INT-016, 2026-11-13, D-214):
  `interface Lengthy { readonly length: number }` and `function len(x:
  Lengthy): number { return x.length; }`, called with `"abc"`, with
  `"a,b".split(",")`, and `x.toUpperCase()` through `interface Upper {
  toUpperCase(): string }` on `"ab"`. JavaScript: `3`, `2`, `AB`. The back
  end: `cast failure` at the first member read. Records: parity script
  `tests/lowering/150_interface_carriers.ts`; SUB-1832; row
  `interface-carriers`. Since INT-030 the string's member is read and
  called through `String` (the dispatch by the value, D-248) and the
  array's property is read by name through the interface, which runs
  since `3f7ba121`: the script runs as JavaScript and left the ledger.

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

## I-108 — A question the lowering asks of the checker past its instantiation depth is "no lowering"

- **Fixed (PRF-004, D-907).** The checker keeps the error of its
  instantiation limit that a question after the check reached
  (`note_instantiation_limit`, a marked intervention), and the lowering,
  meeting the error type in a program with no error, reports that error
  (TS2589, or its circular forms) at the construct, naming row
  `relation-depth` (O-121), not "the type `Partial<…`" (test
  `a_type_the_lowering_instantiates_past_the_checkers_depth_reports_its_error`,
  `relation_hooks.rs`). 49 levels still lower. In a program with errors,
  the error type is read as before (the contract's `Error`).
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

## I-110 — A host value is a carrier of its own interface only

- **Fixed (INT-023, D-399).** An interface's test asks TypeScript's
  assignability about the instance of each host interface the program
  lowered a type of (`interfaces::host_carriers`), after a check of the
  members it requires, and adds the carriers the host's own interface
  names: a `RegExp` cast from `unknown` to `interface Printable {
  toString(): string }` runs as JavaScript (parity
  `544_casts_to_interfaces_carriers.ts`; test
  `a_host_value_satisfies_an_interface_of_its_members_at_run_time`). A
  match array (`RegExpMatchArray`, `RegExpExecArray`) is named where no
  array carrier admits it already (`interface Hit { index: number; input:
  string }`); the back end's codegen of that test fails (upstream note
  I-307, row `match-array-carrier`). (Round 1, D-400: the first candidate
  left match arrays out for the back end's sake, against D-190.)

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
  `interface-carriers`). Where INT-023 lowers a cast from `unknown` or a
  narrowing to such an interface, a host value would be rejected where
  TypeScript's type admits it.
- The contract's `InterfaceCarrier` names each host representation
  (`RegExp`, `TemporalInstant`, `FsStat`, …), so the fix is to ask the
  relation about each host interface of the scope as it is asked about
  the families, within the same charges.
- Owner: INT-023 (D-227; was INT-006) (with the run test of the carriers its acceptance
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
- Owner: INT-133 (D-750; D-721), beside I-081 and I-120 (a caller's malformed
  declarations). INT-007 builds packages' declarations and writes no
  refinement in one: a refinement is a view of an expression the lowering
  writes, never a declared type, so only a caller's hand-written
  declaration can hold one. Pick it up with INT-133's check of a caller's
  declarations.
- **Closed by INT-133 (2026-12-07, D-752), with no rejection:** the
  premise above was wrong. A package this compiler writes holds
  refinements (`T & { a: number }` lowers to a `Type::Refined` of the type
  parameter), which a consumer calls and reads through upstream's back end
  (parity `packages/modules/refinements_across_packages`); and a
  refinement of `unknown` kept as a number loads in every position this
  note named, a generic function's result, a plain and a generic
  interface's property and methods (parity `callers.rs`,
  `a_refinement_in_a_generic_declaration_or_an_interface_member_compiles_and_loads`).
  The expected effect does not occur, and a rejection would refuse this
  compiler's own packages.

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

- **Since INT-023 (D-399), refused at a cast.** A checked cast to a
  target that holds such a reference, whose interface a primitive or a
  collection may satisfy by its members' names (`u as Sink<T>` of
  `interface Sink<T> { readonly length: number; at(i: number): T |
  undefined }` in `function f<T extends string>`), would fail a string
  that satisfies the instance (JavaScript `3` for `"abc"`, the back end
  `TypeError: type mismatch: expected Sink<T>, got string`): it is
  refused, "a cast to `Sink<T>`" with this note's number in its help and
  the repairs in its note, until PRF-006,
  which owns what a checked cast tests, chooses the key (the bound in it,
  or a test per function). A proven cast tests nothing and lowers, and so
  does a cast to an interface no carrier family fits (`Box<T>` of `{ v:
  T; label: string }`). Since round 1 (D-400) a host value counts too
  (the generic form has no host carriers: `u as Src<T>` of `interface
  Src<T> { source: string; flags: string; tag?: T }` and a `RegExp`, by
  the members of the scope's host interfaces), and a reference inside
  another's type arguments (`u as Box<Sink<T>>`); since round 2 (D-401) a
  generic interface's declared members are walked as the target's own
  where its reference names a type parameter (`u as Outer<T>` of
  `interface Outer<T> { inner: Inner<T> }`, `u as PB<T>` of `{ p:
  Partial<T> }`), and a host interface's members include its bases' (a
  match array's `length`). Owner: PRF-006 (was INT-023). Test:
  `a_cast_to_an_instance_of_a_type_parameter_a_carrier_may_satisfy_is_refused`.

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
  value against an interface's carriers). Where INT-023 lowers a cast or
  a narrowing to such a type inside a generic function, a string would
  be refused where the bound admits it.
- A fix needs the bound in the key (the contract's `Type::GenericParam`
  holds a constraint) or a test per function; both are choices about the
  contract's form of a type parameter in a type, with the run test that
  shows what the back end does with each.
- Found by the INT-005 review, round 4.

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
- Owner: INT-133 (D-750; D-715, from INT-007: a caller's malformed
  declarations): reject or render a reference of the wrong kind as the unsupplied
  type's placeholder, as the arity is.
- **Closed by INT-133 (2026-12-07, D-752):** rejected before the global
  scope is built: "malformed package declaration: the type `Box` of
  `@acme/kit` names `@acme/kit#Num` as an interface, but the type `Num`
  of `@acme/kit` is an alias". Kinds match exactly (an interface, a
  class, an alias or an alias's label, a numeric or a string enum); a
  reference to a name no package declares, or of another number of type
  arguments, stays the unsupplied type (I-048). A class's parent must be
  a class, a default's constant a constant and an enum member's enum of
  its value's kind (`implements` may name an interface or a class, as
  TypeScript allows). Tests: `tests/malformed_declarations.rs`,
  `well_formed/tests.rs`.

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
  were refused (`not-lowered`, INT-021 and INT-055). An enum declared in a `case`
  clause is built with its values (`build_enum` accepts a `case` clause
  as a block), so once INT-055 lowers `switch` the read would be the
  member's value.
- Fix: when INT-055 lowers `switch` (and INT-021 closures), refuse or check a
  read of a block's enum that may run before the enum's declaration (a
  read in another clause of the `switch`; a closure's read, as O-119
  does for a captured `let`), as the top level's early reads are
  (`statement_reading_early`).
- Defaults: done by INT-037 (D-305). A function's parameters' defaults
  run where it is called, so the walk of the functions run before an enum
  (`functions_run_early`) takes a reached function's parameters with its
  body: `function h(x: number = g()): number`, `const v = h();` before
  `enum E`, `g` reading `E.A`, is refused at `E.A` as a body's read is.
  Test: `crates/submilli-tsc/tests/lowering_parameters.rs`
  (`a_defaults_call_of_a_function_that_reads_an_enum_early_is_refused`).
- Closures: done by INT-021 (D-281). A nested function of the enum's block
  that reads the enum is created after the enum's declaration, as after
  a local's, and a use of its name before then is `not-lowered` ("a use
  of `<f>` before `<E>`, which it needs, is declared", EXT-001 since
  INT-040, D-312: a nested function waits for no local any more, CD-014,
  but the contract has no variable of an enum); any
  other closure created before the declaration of an
  enum it reads, in a block or at the top level, is refused, "the enum
  member `<E.A>` read in a closure before the enum is declared", with a
  note of the repairs (EXT-001 owns the enum's own variable). A closure
  created after the declaration reads the member's value. Tests:
  `crates/submilli-tsc/tests/lowering_closures.rs`
  (`an_enum_read_by_a_closure_created_before_its_declaration`); parity
  `351_types_declared_in_closures.ts`.
- `switch`: done by INT-072 (D-453; refused by INT-055 before, D-367). A
  read of a member of an enum that a `case` clause declares, from outside
  the clause's statements (another clause, a label, a closure of another
  clause), makes the `switch` of its shared form: the enum's flag is set
  where its declaration runs, and the read tests it first, throwing
  `ReferenceError` as JavaScript's does (`guarded`); a `const enum`'s
  members are their values anywhere, and a read in the clause itself
  after the declaration lowers as its value. Tests:
  `crates/submilli-tsc/tests/lowering_switches.rs`
  (`a_use_of_a_clauses_name_outside_it_is_refused`); parity
  `518_switch_scopes.ts` (the reads in a clause, a `const enum`'s across
  clauses).
- Owner of the rest: EXT-001 (an enum's variable; D-227, D-280, D-359,
  D-367; was INT-006, then INT-022, then INT-055).

## I-130 — A lowered conditional type keeps no mark of distributivity

- Repro: `type IsS<X> = X extends string ? 1 : 2;` applied at `U[K]`
  inside a mapped type (found by the INT-017 review, round 1): the body
  of the label is written `U[K] extends string ? 1 : 2`, whose check type
  is no naked type parameter, so a reader of the contract's
  `Type::Conditional` alone would not distribute it over a union where
  TypeScript (its `root.isDistributive`, from the alias's own check type
  `X`) does.
- Observed: the `Alias` label names `IsS`, and no reachable case changes a
  result: the back end evaluates no conditional type (it lowers it as a
  type parameter), and the renderer writes the label.
- Pin behavior: `getConditionalType` distributes by the root's flag, not
  by the instantiated check type's form.
- Closed by INT-007 (D-721): a package's declaration keeps the alias's
  label with its arguments over its body (`Alias { name: "IsS", args:
  [U[K]], ty: Conditional … }`), and a consumer's checker reads the alias
  by its own declaration, whose naked check type `X` distributes: `M<{ a:
  string | number }>["a"]` is `1 | 2`, `M<{ a: string }>["a"]` is `1`, as
  TypeScript's. No contract row. Test:
  `crates/submilli-tsc/tests/lowering_packages.rs`
  (`a_conditional_alias_in_an_export_keeps_its_label_and_distributes_for_a_consumer`).

## I-131 — An interface's runtime test never names the function carriers

- Repro: `interface WithLen { (x: number): number; readonly length:
  number }`, `function double(x: number): number { return x * 2; }`,
  `const s: WithLen = double; s.length; s(4)` (found by the INT-017
  review, round 2, 2026-11-13, through upstream's back end at
  `b13b1727`).
- Observed: the run traps with `cast failure`; the base (at `88625380`)
  gives the same.
- JavaScript (and the pin's emit): the run reads `length` and calls the
  function.
- Cause: since `b13b1727` (c303ebed, SUB-2252) the contract has
  `InterfaceCarrier::{FunctionAny, Function(T)}`, by which the back end
  decides whether an interface's value may be a closure; the lowering's
  `interface_carriers` (`crates/submilli-tsc/src/lowering/interfaces.rs`)
  writes neither, so a function held at an interface with members beside
  its call signature fails the interface's test. Since `3f7ba121`
  (SUB-1524) the test carries the call signature as its `call`, which a
  shape satisfies only as a hybrid, and a closure only through the
  `Function(T)` carrier (upstream's `non_shape_interface_carriers`).
- Owner: INT-053 (D-350; INT-039 by D-280, INT-021 by D-227, INT-006 before) (the interfaces' runtime tests with every value that
  satisfies them), with a parity script that holds a function at such an
  interface.
- Done by INT-053 (D-355): the interface's runtime test holds the
  `Function` carrier of its call signature's function type where that is
  assignable to the instance (`interfaces::function_satisfies`, as
  upstream's `non_shape_interface_carriers`; a constructor of the global
  scope's interface, `StringConstructor`, for the built-in), so a closure
  read back from a `Record` of such an interface passes the test the back
  end runs there (review round 1: `type mismatch: expected NumFn, got
  function` before); parity
  `499_function_held_at_a_call_signature_interface.ts`; a property of
  such an interface's type is called through the interface's call
  signature (`dispatch::interface_signature_call`; `h.f(2)` of an `f:
  NumFn`, of one receiver or a union's). The operator rejects an
  interface with a call signature plus fields in `submilli` mode (O-84,
  row `function-expando`, PRF-013's rule).

## I-133 — Nested conditional types take the checker exponential time

- Repro: `function f<T>(x: (T extends [infer U0] ? (T extends [infer U1] ?
  … T … : never) : never)): void {}`: 15 levels check in 0.27 s, 20
  levels in 33.8 s (found by the INT-017 review, round 2). A caller's
  package can deliver such a type through the global scope since INT-017
  (the renderer writes conditional types), as source could before.
- Observed: the time is in `get_conditional_flow_type_of_type`,
  `get_implied_constraint` and `add_conditional_flow_constraint`, from
  `check_parameter`; the same at the base.
- Pin behavior: TypeScript's `getConditionalFlowTypeOfType` walks the
  same way, uncached, so the pin is presumably as slow (not measured).
- Owner: SAF-010 (instantiation and inference bounded, `perf`), with a
  work budget at the walk.

## I-134 — A right-nested conditional expression takes the checker cubic time

- Repro: `c ? x : (c ? x : (c ? x : …))` in a function: 250 levels check
  in 0.39 s, 500 in 2.9 s, 1,000 in 26.9 s (5 and 10 KB of source); found
  by the INT-006 review, round 1.
- Observed: the time is in `get_type_at_flow_node` and
  `get_type_at_flow_condition` under `check_source_file`; INT-006 changes
  none of that code, and the base is the same.
- Pin behavior: the pin's flow walk is the same code, so presumably as
  slow (not measured).
- Owner: SAF-011, with I-006 (the checker's work on source input); a
  budget on the flow walk's work, as the pin's limits allow.

## I-139 — A left-deep chain of one binary operator takes the checker quadratic time

- Repro: `function f(x: number): number { return x + x + … ; }` through
  the API, release build (found by the INT-006 review, round 3,
  2026-11-14; INT-006 changes none of the code involved, and the base
  `95885b22c` measures the same).
- Observed: 25,000 operands of `+` check in 1.8 s, 50,000 in 7.2 s (the
  base: 9.6 s), 100,000 in 39 s; 50,000 of `===` in 6.8 s, 100,000 in
  34 s; 100,000 of `|| 1` on `x: true` in 21 s. `sample` puts the time
  under `check_source_file`: for `+`, `NameResolver::resolve_name`,
  `get_control_flow_container` and `get_is_deferred_context` (each
  operand's walk up its parents); for `||`, the parent loop of
  `check_binary_like_expression_worker`.
- Pin behavior: the same code (the parent walks and the loop are the
  pin's), so presumably as slow; not measured.
- Owner: SAF-011, with I-006 and I-134 (the checker's work on source
  input), or HRD-002 as for I-024: a work budget, not a changed
  algorithm.

## I-140 — A condition that is a chain of `||` over a narrowable name checks in cubic time

- Repro: `if (x || x || … ) { }` with `x: number | null`, through the API,
  release build (found by the INT-006 review, round 6, 2026-11-14; the
  base's checker files measure the same: 500 operands in 0.93 s, 1,000 in
  9.6 s).
- Observed: 250 operands check in 0.12 s, 500 in 0.92 s, 1,000 (5 KB of
  source) in 8.1 s, 2,000 in 68 s of CPU, ending in TS2563. The same
  chain in a `return` checks in 0.04 s, which points at the always-truthy
  test of a condition (`checkTestingKnownTruthyCallableOrAwaitableOrEnumMemberType`,
  which walks the chain and checks each right operand again); not
  profiled. I-139 has the quadratic chain outside a condition.
- Pin behavior: the same code, so presumably as slow; not measured.
- Owner: SAF-011, with I-006, I-134 and I-139 (the checker's work on
  source input): a work budget, not a changed algorithm.

## I-141 — Nested calls of an overloaded function, assigned in a loop, check in exponential time

- Repro: `function o(a: string): string; function o(a: boolean): boolean;
  function o(a: number | string): number | string; function o(a: any): any
  { return a; }` and `function f(c: boolean) { let x: number | string = 0;
  while (c) { x = o(o(…o(x)…)); } return x; }` with the calls nested `n`
  deep, `submilli-tsc check`, release build (found by the INT-006 review,
  the interrupted round 9, 2026-11-14, as a growth of the typed facts'
  waiting records, which is fixed: D-230).
- Observed: the time triples with each level: 13 deep in 0.73 s, 14 in
  2.1 s, 15 (294 bytes of source) in 6.9 s; memory stays at 19 MB. A call
  checks its argument once for each overload it tries, and the flow walk
  checks the assignment's right side with no signature kept.
- Pin behavior: TypeScript's own work: tsc 6.0.3 takes 3.7 s at 13 deep
  and 38 s at 15.
- Owner: SAF-011, with I-006, I-134, I-139 and I-140 (the checker's work
  on source input): a work budget, not a changed algorithm.

## I-142 — A nested generic call assigned in a loop, in a branch no value reaches, reports TS2345 where tsc reports nothing

- Repro: `function pick<T>(v: T): T { return v; }` and `function f(): void {
  let z: string | number | null = 7; if (z === null) { let i = 0; while (i <
  2) { i = i + 1; z = pick(pick(z)); } } }`, `submilli-tsc check` (found by
  the INT-006 review, round 10, 2026-11-15: 3 of about 2,000 random
  scripts).
- Observed: `error TS2345: Argument of type 'T' is not assignable to
  parameter of type 'string | number | null'` at the inner call, at the
  review base `95885b22c` and at INT-006's candidate alike.
- Pin behavior: tsc 6.0.3 (`--strict --noEmit --target esnext`) reports no
  error. Whether the pin (7.1.0-beta) reports it is not known: the Go
  checkout is not run, and the corpus has no such case.
- Owner: SAF-012 (expressions and call resolution), to compare with the
  Go source of `inferTypeArguments` and the flow walk's check of an
  assignment's right side under an unfinished loop analysis; a defect of
  the port if the pin reports nothing.

## I-143 — A program whose only errors suppression directives hide is a clean tree

- Owner: PRF-002 (row `suppression-directives`, D11), which makes the
  directives suppress nothing; found by INT-026's review (round 2).
- Repro, through `TscFrontEnd` (base `041f8078e` and after INT-026 alike):
  `function main(): number { // @ts-ignore\n const s: number = "a"; return 0; }`
  and likewise two `let a` in one block, two parameters `a`, or two
  `type T`, each declaration under `// @ts-ignore`: no diagnostic, and a
  tree the engine would compile. (INT-083's rust review, round 6: `//
  @ts-ignore\n const bad: string = 1;` lowers, and upstream's back end
  rejects the module, `type mismatch: expected (ref $type)`.)
- The pin's result: the same (the directives hide TS2322, TS2451, TS2300);
  `submilli` mode's row turns them inert with STC0022, after which each
  program has its error. INT-026 refuses only what it cannot build (a
  second global or function of one name, a jump with no loop).
- Members since INT-057 (its rust review, round 1, 2026-11-23): a name
  declared twice through patterns under a directive (`for (const [a, a]
  of [[1, 2]])`, `function f({ a }: { a: number }, a: number)`) lowers
  and runs, giving 2, where JavaScript's early error is a `SyntaxError`
  (TS2300 hidden); the plain form `function f(a: number, a: number)` is
  rejected by the back end.
- Two more members, found by INT-021's review (round 1, 2026-11-17). A
  write of a function expression's own name under a directive lowers
  (`const f = function me(): number { // @ts-ignore\n me = f; return 1;
  };`: the pin's TS2630 is hidden; JavaScript throws `TypeError` in
  strict code, the tree assigns the closure's own binding). And the
  typed-facts audit (`test-support` only) fails on a call that matched
  no signature under a directive whose argument is a closure with a
  block body (the checker typed the body by the failure's candidate;
  the base has the same for an expression body). Both end with the
  directives (PRF-002). (Round 5 of that review: with an expression
  body the parameter's read is refused, "the narrowing of `<x>`", since
  it has no declared type recorded; the audit's failure is the block
  body's.) Since INT-046 (D-313) a parameter declared with a type has
  its declared type recorded in a context-sensitive closure, so with one
  the expression body reaches the audit's failure too, as the block body
  did at the base: `function g<T>(a: T, b: T, c: (t: T, i: number) =>
  T): T { return a; }` and, under `// @ts-ignore`, `g("", 3, (x: number,
  i) => x);` (likewise `(x, i: number) => i`): "the record of the
  expression at <the call> is of another check than its operand's at
  <the closure>", the call's record of the closure's type being of
  another check than the closure's own. A parameter declared with no
  type keeps the refusal where the program has another error (the
  test's `return nope;`); with none, `(x) => x` and `(x, i: number) =>
  x` reach the audit's failure too, at the base as now (INT-046's
  review, round 1).
- Also (INT-072's rust review, round 2): a `let` and a function of one
  name in the clauses of a `switch` of the shared form, each declaration
  under `@ts-ignore` (the pin's TS2300 hidden): both bindings stand in the
  `switch`'s block and upstream's back end does not load the module
  ("type mismatch"); the base's block form of the two (`{ let x = 1;
  function x() {…} }` under directives) fails the same way.
- Done by PRF-002 (D-873): in `submilli` mode no directive hides an error,
  so each program has its error (named by row `suppression-directives`)
  and the directive its STC0022 warning, and lowers as a program with
  errors (INT-026). Test: `crates/submilli-tsc/tests/directive_rules.rs`
  (`a_program_whose_only_errors_a_directive_hid_is_no_clean_tree`).

## I-144 — The lowering's search for functions run early re-checks member chains

- Owner: HRD-002 (the lowering's work bounds); found by INT-026's review
  (round 4). Bounded by the binder's work budget, so no hang.
- Where: `lowering/declarations.rs`, `functions_run_early` asks
  `get_symbol_at_location` of every identifier, each link of a member
  chain included; where the chain's left side has the error type or
  `any`, nothing is cached, and each ask checks the whole chain again.
- Repro, through `TscFrontEnd`: `let x = nope.a.a…` of 4,000 links takes
  830 ms (the checker-only CLI 30 ms); eight such chains 6.9 s; on the
  base, `(v as { a: any }).a.a…` of 2,000 links already takes 214 ms in a
  program the checker accepts. Quadratic in the chain's length.
- The pin's result: no such search (it is the lowering's, INT-016).
- Fix: ask only identifiers that can name a top-level function (not a
  member name), or memoize by node, keeping the pin's answers.

## I-146 — The soak stage's resident-memory bound fails now and then on a loaded machine

- **Fixed 2026-11-20 (D-318):** the bound is now measured from the
  warm-up's highest reading, not its last. Both failures (after INT-037
  and INT-044, the second reproduced on a rerun) had memory after the
  warm-up no higher than the warm-up's own peak (about 630 MB at
  configuration 550): the reading at configuration 600 sat below it,
  after the allocator gave pages back. With the fix two runs passed (a
  rise of 304 KiB and 1,840 KiB); the live-heap measure is unchanged.

- Owner: HRD-004 (determinism and isolation: its 10,000 sequential runs
  measure memory with a bound that holds under load); seen during
  INT-027's gate, which changes nothing the soak runs (`pin` mode).
- Observed: one `scripts/check.sh --conformance` run, its soak stage in
  33 s (other runs take 106 to 112 s, on a machine with a full disk and
  other sessions' builds): "resident memory rose 17040 KiB after the
  warm-up, past the bound of 16384 KiB". Two reruns of the stage at once
  passed (a rise of 96 KiB and of 1,328 KiB); every other gate run of the
  issue passed it.
- Seen again on 2026-11-20, in the loop's verification after INT-037's
  commit: the soak stage in 38 s, "resident memory rose 40752 KiB after
  the warm-up, past the bound of 16384 KiB" (a jump from about 230 MB to
  630 MB at configuration 525, back to 280 MB by 700). Two reruns of the
  stage at once passed (112 to 115 s, a rise of 0 and 368 KiB).
- macOS keeps freed pages and reports the heap's high-water mark
  (`docs/architecture.md`), so a warm-up that ends before the largest
  configuration lets a later one raise the mark. A fix: a warm-up that
  includes the largest configurations, or a bound read from the live heap
  (as `tests/program_drop.rs` reads it), not the resident size.

## I-147 — `Function` and `FlatArray` stay STC0027 where the prelude declares them

- Program: `function f(g: Function): number { return g.length; }` or
  `type F = FlatArray<number[][], 1>;` in a script (found by INT-029,
  2026-11-15).
- TypeScript: both name global types of its library.
- Here: STC0027 "`Function` is not available in Submilli" (and the same
  for `FlatArray`), as before the re-pin: both are names the pin's
  checker needs, which the internal file declares (row `absent-globals`,
  `CHECKER_ONLY`). Since `3f7ba121` the runtime's prelude declares them
  too (SUB-2202: `Function` with `length`; SUB-2203: `FlatArray`, an
  upstream utility), so following the prelude (O-112) would let a program
  name them. The global scope renders the prelude's `Function` hidden, and
  its `FlatArray` as TypeScript's text recorded as the prelude's entry.
- What naming them needs: a value of type `Function` read and called
  (functions as values, the apparent type of every function), and a
  `FlatArray` that stays generic in a script's own types (an `AliasRef` of
  the prelude's utility, as the lowering already writes `flat`'s declared
  result, `lowering::sweep_tests`).
- Owner: INT-053 (D-350; INT-039 before) for `Function` (a function's own members), which decides
  it with the `absent-globals` row.
- Decided by INT-053 (D-355): the operator rejects the `Function` type
  (O-18, row `no-function-type`), so the name stays STC0027 and a value
  the checker narrows to it (`typeof x === "function"` of an `unknown`)
  is refused as "the type `Function`", until PRF-017's rule (owner of
  what remains; done, STC0072, D-898). A function's own member, `length`, lowers: the
  prelude's `Function#length`, read off any value of a type with a call
  or a construct signature; `name`, `call`, `apply` and `bind` are the
  pin's TS2339, the prelude declaring `length` only (O-112). `FlatArray` is done (INT-036, D-291):
  the name left `CHECKER_ONLY`, so a script names the prelude's utility;
  an application lowers as the type TypeScript evaluates it to, as the
  conditional type it defers over a type parameter, or, where both its
  arguments are type parameters, as the `AliasRef` of the prelude's
  utility (`tests/lowering_generic_calls.rs`
  `a_script_names_flat_array_as_the_preludes_utility`, parity script 355).


## I-148 — A nested object literal's types are written out at each level

- Program: `const v = { a: { a: { … 1 … } } };`, `n` levels (found by
  INT-019, 2026-11-15, measured on this Mac in a release build of the
  lowering alone): 100 levels 105 MB, 200 levels 357 MB, 400 levels
  1,357 MB resident, under a second each; past 512 levels the type is
  past the contract's depth and the compile fails at once with that
  limit.
- Cause: each level is an expression of its own type, which holds every
  type below it; the tree keeps each expression's type, each field
  origin's type, its runtime test and its shape as copies (`Type` has no
  sharing). Upstream's own front end builds the same copies.
- Owner: HRD-002, which bounds the lowering's copies (D-204: such growth
  that ends is no finding until then). The same holds for a read of a
  member of a wide object type at many uses (`o.p` of a 20,000-field
  literal, 20,000 times).
- Also a single spread (review round 2): each field origin of a spread
  names its source's whole layout (`source_ty`, the contract's form), so
  a spread of an `n`-field object writes `n` layouts of `n` fields: four
  spreads of a 2,000-field type reached 1.5 GB resident, 5,000 fields
  past 9 GB.

- Also an object rest of a union of wide members (INT-061's rust review,
  round 1): before D-394 each field origin of the merged layout named the
  whole layout, 100 members of 100 fields past 18 GB; since D-394 a
  union's rest is built by name as `{}` (no field origin), and a single
  object type's rest keeps the spread's `n` layouts of `n` fields.

## I-149 — An object literal's `__proto__` property sets the prototype

- Program: `const p = { __proto__: { a: 1 }, b: 2 }; JSON.stringify(p)` (or
  `"__proto__": …`), found by INT-019's review, round 1 (2026-11-16).
- JavaScript: `{"b":2}`: a `__proto__` property written by name (not
  computed) sets the object's prototype, and is no own property.
  TypeScript types it as a property.
- Here: STC0025 "a `__proto__` property" (`lowering/literals.rs`): the
  contract has no prototype, and an own field `__proto__` would print as
  one. A computed `["__proto__"]` is an own property, and lowers.
- Owner: PRF-009 (row `prototype-mutation`, O-85, the operator's Reject;
  D-262). INT-031 decided it: the operator's row holds the construct, so
  it needs no contract proposal; the lowering's refusal is that row's
  until PRF-009 builds its rule, which reports it beside the checker.

## I-151 — A spread of an unresolved name types the literal `any`, and reads of it cascade

- Program: `const o = { ...alsoNope }; o.q; o.b = 1;` (found by INT-019's
  review, round 1, 2026-11-16; the base has the read's cascade too).
- TypeScript: TS2304 at `alsoNope`; the spread of its error type gives the
  literal plain `any`, not the error type.
- Here: beside TS2304, STC0025 "a `PropertyAccessExpression`" at `o.q` and
  "the write of `o.b`": a read of an `any` that is not the checker's error
  type is no placeholder (D-235's residual cascade of a type TypeScript's
  recovery gives).
- Owner: INT-028 (TypeScript conformance on the tree, which counts such
  cascades) or a later INT-026 follow-up that follows TypeScript's `any`
  from an error back to its root.
- Also an array (review round 3): `const es = [...xs.entries()];
  es[1][0]` gives TS2488 at `xs.entries()` (the prelude's `entries()` is
  an `Iterator`), and beside it STC0025 "the type `any`" at `es[1]`: the
  failed spread makes the literal `any[]`.

## I-152 — An operator on the `any` of an error cascades

- Program: `function f(a: number, b: string | number, c: string | number):
  number { return a + b + c - 5; }` (found by INT-019's review, round 2,
  2026-11-16; the base has it too).
- TypeScript: TS2365 at the first `+`; the checker types `a + b` as `any`,
  not its error type.
- Here: beside TS2365, STC0025 "the operator `-` on `any` and `5`": an
  operand of an `any` that is not the error type is no placeholder (D-235's
  residual cascade, as I-151).
- Owner: as I-151.

## I-153 — Upstream note: `in` misses a member the value inherits

- Program: `const o: { a: number } = { a: 1 }; return "toString" in o ? 0 :
  1;` (found by INT-030, 2026-11-16, through upstream's back end at
  `3f7ba121`; our tree is `Binary { op: In }` of the key and the object).
- JavaScript: `0`: `in` reads the prototype chain, and every object has
  `Object.prototype`'s members.
- The back end: `1`. Own fields, optional fields present or absent, array
  indices, an array's `length` and a `Record`'s number keys agree with
  JavaScript.
- Proposed fix (a runtime change): `ObjectConstructor##hasField`, which
  `emit_in_operator` calls, answers `true` for the members a value
  inherits (the prelude's `Object`'s for an object, the prototype's for
  an array, a string or a function).
- Upstream issue: SUB-2340. Records: row `in-inherited-member` (§12);
  parity script `tests/lowering/223_in_inherited_member.ts`, in the
  ledger.

## I-155 — Upstream note: writing a built-in array's method is rejected (until `fe70ef28`, a module that does not load)

- Program: `const xs = [1, 2]; xs.push = fake; return xs.push(3);` with
  `function fake(n: number): number { return 99; }` (found by INT-030's
  review, round 1, 2026-11-16, through upstream's back end at `3f7ba121`;
  our tree writes the property by name, `AssignField`, and calls
  `Array#push` after it, `MethodCall`).
- JavaScript: `99`: the write gives `xs` an own property, which the call
  reads first.
- The back end: until `fe70ef28` the module did not load (`type mismatch:
  expected (ref $type), found (ref $type)`); the write alone failed;
  `xs.toString = f` too. Since `fe70ef28` (upstream #440, which names
  SUB-2342) the engine's rules reject the write of any name but `length`
  on an array or a tuple ("cannot assign to named property `push` on an
  array", `typechecker/rules/array_writes.rs`): the second fix proposed
  below, which still refuses a program TypeScript accepts and JavaScript
  runs (INT-043's re-pin, D-309).
- Proposed fix (a runtime change): an `AssignField` of a method's name on
  a built-in value stores an own property, which a `MethodCall` on such a
  value calls where it has one.
- Upstream issue: SUB-2342 (to reopen if #440 closed it with the
  rejection; INT-043's session had no Linear access to check). Records: row
  `array-method-write` (§12); parity script
  `tests/lowering/236_array_method_write.ts`, in the ledger with the
  rejection.
- Unreached since PRF-024 (O-192, D-949): the write of a method is row
  `method-slot-write`'s error in `submilli` mode, as the engine's rule
  rejects it, so no accepted program meets the defect. Script 236 replaces
  the method through `Object.assign` since, which the back end throws at
  (SUB-2391's form, I-161), and is in the ledger under SUB-2391.
- A `Uint8Array`'s method written (`u.toString = f`) gives the same
  module that does not load (INT-030's review, round 6).

## I-157 — Upstream note: a `Uint8Array` write past its length throws

- Program: `const u = new Uint8Array(2); u[5] = 3; return u.length;` (found
  by INT-030's review, round 2, 2026-11-16, through upstream's back end at
  `3f7ba121`; our tree is `AssignIndex` on the `Uint8Array`).
- JavaScript: `2`: a typed array never grows, and an out-of-range write
  is ignored.
- The back end: `RangeError: index 5 is out of range for u (length 2);
  indexed writes require an existing element`.
- Proposed fix (a runtime change): an `AssignIndex` on a `Uint8Array`
  outside `0..length` (or at a non-integer index) does nothing.
- Upstream issue: SUB-2343. Records: row `uint8array-write-out-of-range`
  (§12); parity script `tests/lowering/241_uint8array_write_out_of_range.ts`,
  in the ledger. (A missing `Uint8Array` element read is row
  `missing-value`'s, INT-010, whose row names it since INT-030; lowered
  by INT-010, parity `956_missing_reads_of_each_element_kind.ts`.)


## I-158 — Codegen rejects `||` of `&&` on a type parameter narrowed to `boolean`

- Program (found by INT-030's differential fuzz, the default mix, seed 44,
  2026-11-16; the review base `fae68d618` gives the same):
  ```ts
  function f<T>(a: T, b: 0 | 1, c: number): string {
    if (typeof a === "boolean") {
      return String(((a && c) || (c || a)));
    }
    return "";
  }
  function main(): string { return f(true, 1, 0); }
  ```
- JavaScript: `true`. The pin: no error.
- Observed: the lowering gives a tree its validator accepts; upstream's
  back end at `00c48549` refuses it in codegen ("value representation
  does not fit the recorded slot"). `String((a ?? c))` under the same
  narrowing runs.
- Traced by INT-042 (2026-11-19): the tree is TypeScript's. The pin, and
  `tsc` 6.0, type `a && c` as `number`: `a` is `(T & false) | (T & true)`,
  and `getDefinitelyFalsyPartOfType` gives `never` for an intersection, so
  `a`'s `false` is left out of the result, which JavaScript gives where `a`
  is false. This is row `and-falsy-operand`'s cause (an intersection with a
  primitive on the left of `&&`), decided by the operator as O-129 (D-232):
  such an `&&` has the union of both operands' types, which PRF-016 builds
  as an intervention. The back end's refusal is no upstream defect: the
  tree states a `number` where the value may be `false`. (No `tests/causes/`
  program holds it: a script the back end rejects is never a cause's.)
- Owner: PRF-016 (row `and-falsy-operand`, O-129), whose typing gives `a &&
  c` the union `number | (T & false) | (T & true)`; if the back end then
  fails on the tree, that is an upstream defect (D-190).
- Done by PRF-016 (D-888): in `submilli` mode `a && c` is of `number |
  (T & false)`, and the program runs as JavaScript through the back end at
  the contract pin (`truefalse3` for `f(true, 1, 0) + f(false, 1, 0) +
  f(true, 1, 3)`); parity `1013_and_of_a_left_operand_that_may_be_falsy.ts`
  runs it.
## I-159 — Upstream note: `in` on a `Uint8Array` throws

- Program: `const u = new Uint8Array(2); 1 in u` (also `"length" in u`,
  and a `Uint8Array` held at `object`; found by INT-030's review, round 6,
  2026-11-16, through upstream's back end at `3f7ba121`; our tree is
  `Binary { op: In }` of the key's property name and `u`).
- JavaScript: `true` for an index below the length and for `length`,
  `false` past it.
- The back end: `TypeError: property receiver must be an object` (the
  prelude's dynamic `find` needs an object shape). Arrays, records, object
  types and an `Error` answer as JavaScript does.
- Proposed fix (a runtime change): `in` on a typed array answers for its
  indices and its properties.
- Upstream issue: SUB-1834 (already filed upstream, Backlog). Records: row
  `in-typed-array` (§12); parity script `tests/lowering/246_in_uint8array.ts`,
  in the ledger.
- The pattern form (INT-060's behavior review, round 1): a defaulted
  element of a `Uint8Array` by a computed key (`const { [i]: v = 9 } = u`)
  lowers to `ToString(#key) in #p ? #p[#key] : undefined`, the same `in`.
- The pattern form INT-096 lowers (2026-11-30): a defaulted numeric name
  of a union of a class's instance, an array and a `Uint8Array` (`const {
  0: z = 9 } = u` of an `A | number[] | Uint8Array`), whose objects' branch
  tests `"0" in` the value, the same `in`.

## I-161 — Upstream note: a property written by name onto a built-in array throws

- Program: `function f(x: number[] & { tag?: string }): number { x.tag =
  "t"; return 0; }` called with `[1, 2, 3]`, and `x.tag` read before and
  after (found by INT-030's review, round 10, 2026-11-16, through
  upstream's back end at `3f7ba121`; our tree is `AssignField` and
  `FieldAccess` by name on the intersection, its object part's property).
- JavaScript: the read gives `undefined`, the write adds the array's own
  property `tag`, the read after it `"t"`.
- The back end: the read stopped with `cast failure` (SUB-2341's form)
  until `00c48549`, which fixes it (INT-041's re-pin, D-289); the write
  throws `TypeError: Cannot set property 'tag' of a built-in value`.
- Proposed fix (a runtime change): a by-name read or write on a built-in
  value reads or writes its own expando property, as JavaScript does.
- Upstream issue: SUB-2357. Records: row `built-in-expando-property`
  (§12); parity scripts `tests/lowering/253_intersection_member_of_a_built_in.ts`
  and, for a field of the script's interface in such an intersection
  (`x.tag` of a `number[] & I`, round 13's fix check),
  `tests/lowering/267_script_interface_part_of_a_built_in.ts`, a read
  only, which runs as JavaScript since `00c48549` and left the ledger;
  `tests/lowering/334_compound_write_of_a_built_in_expando.ts` (INT-034),
  in the ledger with 253, both at the write.
- The same through the prelude's `Object.assign` (found by INT-036's
  review, its fifth fix checks, 2026-11-18, at `00c48549`): `const a:
  number[] = [1, 2]; Object.assign(a, { extra: 3 });` then `"extra" in a`
  and `a.extra`. JavaScript (and tsc `--strict`): `0`, the array has its
  own `extra`. The back end throws at the call, `TypeError:
  Object.assign cannot add named properties to an array`
  (`runtime/prelude/object/assign.rs`). Proposed fix: the same expando
  storage, written by `Object.assign` for each named key of the sources.
  Upstream issue: SUB-2391 (filed 2026-11-18, related to SUB-2357).
  Records: the row above; parity script
  `tests/lowering/366_object_assign_onto_an_array.ts`, in the ledger.
- The same through a method of the script's interface that a built-in
  value carries (found by INT-039's review, round 1, 2026-11-22, at
  `15a099b1`; INT-039 writes such a method by name, D-351): `interface
  Joins { join(sep: string): string }`, `const l: Joins = [1, 2]; l.join =
  () => "x"; l.join(",")`, and `m.has = () => true` of a `Map` held at
  `interface Sized { has(k: string): boolean }`, by a key of members' names
  too. JavaScript (and tsc `--strict`): the write adds the value's own
  property, which the call then calls (`"x"`, `true`). The back end throws
  at the write, `TypeError: Cannot set property 'join' of a built-in
  value` (the read alone runs, `1,2`). The same defect and fix as above
  (SUB-2357). Records: the row above; parity script
  `tests/lowering/485_written_method_of_a_built_in_at_the_script_interface.ts`,
  in the ledger. Since PRF-024 (row `method-slot-write`, O-192, D-949)
  a method's write is rejected, so the script's interfaces declare fields
  of function types (`join: (separator?: string) => string`), which hold
  the built-ins' methods; the write and the failure are the same.

## I-165 — Members of an intersection with a built-in part, and keys that are names, refused for INT-031

Found by INT-030's fix check of review round 13 (2026-11-16). Under D-259
these refusals are recorded with their owner rather than lowered in
INT-030.

- Programs (each accepted by `tsc --strict`):
  - `interface I { m(): number } function f(x: string[] & I): number {
    return x.m(); }`, and `interface I { g: () => number }` with `x.g()`:
    a call of the script interface part's own member on a built-in value.
  - `interface I { a: number } function f(x: string & I): number {
    return x.a; }`: a field of a primitive's interface part. Its
    object-type form (`string & { a: number }`) is refused as "… of a
    branded primitive's brand".
  - `const K = "size"; function f(m: Map<string, number>): number {
    return m[K]; }`, and `m[E.S]`, `s[Z]` of a `Set`: a member of an
    interface of the global scope by a key that is a name of one literal
    type.
- TypeScript: each type checks. JavaScript calls the array's own
  property `m` or `g`, reads the string's property `a` (`undefined`), and
  reads `K` (it throws `ReferenceError` before `K` is initialized), then
  `m.size`.
- Ours: STC0025. The first two are refused as "the member `x.m` of an
  intersection of types" or "… `x.a` …", INT-031's phrase for an
  intersection's built-in part. The third is refused as "the member `m[K]`
  by a key that is a name": reading the member by name would skip the
  key's read, which JavaScript runs after the receiver. An element of an
  array, a string or a `Uint8Array` by such a key (`xs[K]`, `K =
  "length"`) stays INT-031's "an element index of type `"length"`". A key
  that is a name of an object type's or the script interface's element
  (`o[K]`) lowers: the element by name, the key evaluated (parity 265,
  266).
- Done by INT-031 (D-262): a key of one literal type that is no literal
  runs after its held receiver, the member read or written by name
  (parity 268 to 270); the script interface part's method is called
  through the part's view, its field's function by name (parity 274,
  tree-level for `x.m()`: no array holds a method in the back end); the
  field of a primitive's other part (`x.a` of a `string & I`) is refused
  as a branded primitive's brand, as its object-type form (row
  `intersections`, O-50).

## I-166 — The workspace's tests in a debug build: stack overflows and time bounds

- Repro: `cargo test --workspace --no-fail-fast` in a debug build (found
  at INT-030's final gates, 2026-11-16; at `064f9723f` in an export with
  its own target directory, the same failures, only INT-030's own test
  added).
- Observed:
  - The `submilli-tsc` lib binary aborts with a stack overflow. It does
    so at I-071's test; with that test skipped,
    `global_scope::round_trip_tests::a_generic_function_types_bounds_count_toward_the_renderers_depth`
    overflows; with both skipped, a compile thread, unnamed, still
    overflows. The rest of the binary does not run.
  - The time-bound tests exceed their bounds:
    `a_long_run_of_trivia_before_a_lowered_chain_is_read_once` and
    `a_long_run_of_trivia_before_a_long_chain_is_read_once` (`lowering`),
    `the_aliases_an_alias_leads_to_are_read_once_and_on_no_stack`
    (`lowering_bounds`),
    `a_long_comment_before_a_deep_chain_with_an_error_is_scanned_once`
    (`lowering_errors`),
    `a_generic_call_reads_its_type_arguments_where_the_check_kept_them`
    and `a_call_costs_its_arguments_not_its_callees_parameters` (44 s,
    `lowering_global_scope`). Since INT-030 also
    `members_and_paths_of_large_inputs_lower_in_bounded_time`
    (`lowering_structures`): 10.7 s against 10 s.
- The gates run the tests in release (`scripts/check.sh`'s `test`
  stage, `cargo test --release --workspace`), where every one passes:
  the stack bounds and the time bounds are measured for release.
- Owner: HRD-002, with I-071. Measure the bounds in a debug build too,
  or state that the tests hold for release only and gate debug runs
  accordingly.

## I-167 — An element of an array, a tuple or a string by a key that may name a member

- Program: `function f(xs: number[], k: "length" | 0): number { return
  xs[k]; }` (found by INT-031, 2026-11-16).
- TypeScript: accepted (`number`); JavaScript reads the property of the
  key's name: `xs.length` for `"length"`, the element for `0`.
- Ours: STC0025 "an element index of type `"length" | 0`". The index of
  an element by a key of a string type is its number (`keyed`, D-262),
  which a key that names a member has none of; reading it needs a test of
  the key's value before the read (`k === "length" ? xs.length : …`).
- Owner: INT-033 (D-263): it needs only a test of the key's value with
  forms the contract has (`===`, `Ternary`, a member read by name), and
  every route by index (the array's, a union's, an intersection part's)
  refuses it alike since INT-031's review round 1.
- Done by INT-033 (D-270): the receiver held, the key by its name, the
  name tested and the member or the element read, on every route by index
  (parity 292); a key of a method lowers where the read is only tested since INT-052 (D-353), and is refused where its value is kept, owner EXT-001 (I-266, D-358); a write by such a
  key is I-181's (INT-034, D-273), a key of no literals beside an index signature
  I-185's (INT-131, D-729; was INT-071, CD-027).

## I-168 — An element of a union whose objects read elements in two ways (done)

- Programs: `function f(x: number[] | Uint8Array): void { x[0] = 1; }`,
  `x[0]` of a `string[] | RegExpMatchArray` (found by INT-031, 2026-11-16;
  INT-031's row named the first).
- TypeScript: accepted; JavaScript writes and reads the element of
  whatever the value is.
- Ours: STC0025 "the element `x[0]` of a union of types". The contract
  has no form for it: `IndexAccess` on a union is defined for a union of
  arrays and tuples (`is_array_like_union`) and for a receiver read by
  name (`indexes_by_name`), and `typeof`, its only run-time test of a
  value's type (D-248), gives `"object"` for both values. A test of the
  value's interface (`Array.isArray`, a type guard INT-036 lowers, or the
  run-time test CD-027 proposes, I-067) tells them apart. The same
  refusal covers objects read by index beside objects read by name:
  `x[i]` and `x[0]` of a `string[] | { [k: number]: string }`, `x[i]` of
  a `[string] | { 0: string }`, the write `x[0] = 3` of a `[number] | {
  0: number }`.
- Owner: INT-120 (D-661: `Array.isArray` and `instanceof Uint8Array` tell the readings apart, and upstream needs nothing for them; was INT-071, CD-027, D-443; INT-065, D-412, and INT-024, D-262), with I-067's test of a value's interface. Pick
  up there.
- Done by INT-120 (D-668): the objects of one tag are told apart by
  `instanceof Uint8Array` and `Array.isArray` (`dispatch`'s `Test`), each
  branch reading and writing its view of the held receiver; every program
  above lowers and runs (tests `lowering_runtime_kinds.rs`,
  `lowering_keys.rs`; parity 827 to 831, 833 to 835).

## I-169 — An element of a union whose member is an intersection with an array part

- Programs: `function f(x: (number[] & { extra?: number }) | string):
  number | string { return x[0]; }`, and `x[i]` of a `(number[] & {
  extra?: number }) | number[]` (found by INT-031's review, round 1,
  2026-11-16).
- TypeScript: accepted; JavaScript reads the element of whatever the
  value is (both members of the second are arrays at run time).
- Ours: STC0025 "the element `x[0]` of a union of types": `keyed`'s
  groups read a member by its kind, and an intersection has none of its
  own; its element is its indexed part's, through the part's view
  (`lower_part_element`), which a group of a union would need too. The
  dot form (`x.length`) lowers (parity 274).
- Owner: INT-033 (D-263). Pick up there.
- Done by INT-033 (D-270): the group that holds the intersection reads
  through its view as the indexed part, the one group's receiver through
  its view as the union of its parts, read and written (parity 293).

## I-170 — A member of a branded primitive's other part

- Programs: `interface I { a: number } function f(x: string & I): number
  { return x.a; }` (INT-031's row named it), and INT-030's `b.__brand` of
  a `string & { __brand: "id" }`.
- TypeScript: accepted (with the feature `intersections` on, row
  `intersections`, O-50); JavaScript reads the primitive's property of
  that name, `undefined`, where TypeScript's type is `number`.
- Ours: STC0025 "the member `x.a` of a branded primitive's brand".
- Owner: INT-033 (D-263): lower it as JavaScript reads it (the
  primitive's property, `undefined` where its apparent type has none,
  INT-030's `Reading::Absent`), with a `Proposed` row of §7 for the type
  TypeScript gives a value no primitive has.
- Done by INT-033 (D-270, D-271) where TypeScript's type of the read
  holds `undefined` (an optional brand, `__brand?: "id"`): read as
  JavaScript reads it, the receiver held for its effect and then
  `undefined` (parity 294). A required brand's read (`x.a` above) has no
  tree that is both TypeScript's type and the value `undefined` (the back
  end does not load the module that holds one): it stays refused as "the
  member `x.a` of a branded primitive's brand" for row `brand-member`'s
  decision (§7, `Proposed`; PRF-027 builds the decided rule, D-271), and
  so is such a member named by a key that may name a member (`x[k]`, `k:
  "length" | "__brand"`: "the member `__brand` of `x` read by a key"). A
  call of the brand's method lowers since INT-042: JavaScript's call of
  `undefined`, its `TypeError`. (A type parameter's
  value of such a bound read by a key goes the generic route, by the
  key's name, typed TypeScript's way, `number | "id"`, the base's tree:
  the same question of the row; no program of the subset makes such a
  value without `as`.)
- Closed by PRF-027 (O-135, D-987): a required brand's member is of type
  `undefined` in `submilli` mode, so the read lowers and a use of its type
  is an error with the row's repair (parity 1053). The generic route is
  I-850.

## I-172 — A tuple part's own `length` of an intersection

- Programs: `function n(t: [number, string] & { extra?: number }): number
  { return t.length; }` and `t["length"]` (found by INT-031's review,
  round 2, 2026-11-17; the base has the same tree).
- TypeScript: accepted (`2`); JavaScript reads the array's `length`.
- Ours: `t.length` is a `FieldAccess` by name on the intersection's value,
  which the back end at the pin stops with `cast failure` (SUB-2341's
  class); `t["length"]` is refused as "the element `t["length"]` of an
  intersection of types". A tuple's `length` is the tuple type's own
  property, no interface's, so `part_of` (D-262) does not view it; a
  plain tuple's is read as `Array`'s (`lower_tuple_length`). `t.join(…)`
  of the same type lowers through the part's view.
- Owner: INT-033 (D-264): read it through the tuple part's view as
  `Array`'s `length`, as a plain tuple's is. Pick up there.
- Done by INT-033 (D-270): `Array`'s `length` through the tuple part's
  view (parity 295).

## I-173 — A member of an intersection's part that is a type parameter's bound

- Programs: `function f<T extends number[]>(x: T & { extra?: number }):
  number { return x.length; }`, `x.push(1)`, `x["length"]`, `x[L]` with
  `L = "length"` and the union `(T & { extra?: number }) | string`
  (found by INT-031's review, round 3, 2026-11-17).
- TypeScript: accepted; JavaScript reads the array's member.
- Ours: STC0025 "the member `x.length` of an intersection of types" (the
  base's refusal). The part the member is read through (`number[]`) is
  the apparent type's, a part of the bound, not of the value's own type
  (`T & {…}`), which a part's view refines (D-262); the view would be
  through the bound, then the part. An element by a number (`x[i]`) is
  the erased value's by the key's name (the generic route) and lowers.
- Owner: INT-033 (D-265). Pick up there.
- Done by INT-033 (D-270): through one view of the value's own type as
  the part of its base constraint (parity 296; the back end stops at the
  call that passes an array until `00c48549`, SUB-2366).

## I-174 — A field of an intersection with a type parameter, an internal failure

- Program: `function f<T extends { a: number }>(x: T & { extra?: number }):
  number { return x.a; } function main(): number { return f({ a: 3 }); }`
  (found by INT-031's review, round 3, 2026-11-17; the base has it).
- TypeScript: accepted; JavaScript gives `3`.
- Ours (base and candidate): STC0001 "a field read names no property of
  its receiver's type": the field is the bound's, read by name on a value
  whose type in the tree is `T & { extra?: number }`, which the validator
  finds no `a` in.
- Owner: INT-033 (D-265), with I-173's view through the bound. Pick up
  there.
- Done by INT-033 (D-270): through the view of the value as its base
  constraint (parity 298, the generic spread's literal among them).
- Since INT-032 an ordinary generic spread reaches it too: `function f<T
  extends { a: number }>(t: T): number { const o = { ...t, b: 1 }; return
  o.a + o.b; }` (`o: T & { b: number }`; JavaScript `3` for `f({ a: 2, c:
  3 })`), the same STC0001 (INT-032's review, round 1).

## I-177 — A read of a literal TypeScript types `any` for a spread of an erroneous value

- Program: `function main(): number { const o = { ...nope, a: 1 };
  return o.a; }` (found by INT-032, 2026-11-17; the base has it: INT-019's
  spread of a value of the error type).
- TypeScript: TS2304 at `nope`; the literal is `any` (`getSpreadType` of
  an `any` source, TypeScript's error type among them, is `any`, not the
  error type), so `o` is `any`.
- Ours (base and candidate): the literal is the error's placeholder, and
  the read `o.a` gives STC0025 "the member `o.a` of an object type"
  beside the checker's error, where INT-026 (D-235) wants none of the
  lowering's: an `any` that recovery made is not told from a written one.
- Owner: PRF-015 (D-871; was PRF-002) (row `any-ban`, "`any` stays internal for recovery"):
  when it tells a recovery `any` from a written one, the lowering covers
  the reads of a recovery `any`. Pick up there.
- **Closed by PRF-015 (2026-12-15, D-880):** an expression an error lies
  within is the error's, and the covering roots the literal's and its
  reads' refusals in it: TS2304 alone. Test: `an_any_an_error_makes_is_the_errors`
  (`crates/submilli-tsc/tests/any_rules.rs`).

## I-181 — A write by a key that may name a member

- Program: `function w(x: number[], k: "length" | 0): void { x[k] = 1; }`
  (found by INT-033, 2026-11-17; INT-031's review round 1 refused it with
  the reads).
- TypeScript: accepted; JavaScript writes the property of the key's name:
  `x.length = 1` for `"length"`, the element for `0`.
- Ours: STC0025 "an element index of type `"length" | 0`". A read tests
  the key's name in an expression (INT-033, D-270); a write needs the two
  writes (`AssignField`, `AssignIndex`) chosen by the test, a statement the
  tree holds in no `Sequence` the lowering builds.
- Owner: INT-034 (the writes of members and elements in an expression,
  split from INT-020 by D-273), which builds the statement forms of a
  write in an expression.
- Done by INT-034 (D-277): the key held by its name (`#key_n`) and the
  store chosen by `if (#key_n === "length") { x.length = v } else {
  x[i] = v }`, `i` the number whose canonical name the key's name is, in
  every position; a method of the script's interface a key names was
  refused as `=` of it was (D-246) until INT-039 wrote both by name
  (D-351). Tests:
  `lowering_member_writes.rs`, `lowering_keys.rs`; parity
  `330_writes_by_key_names.ts`.

## I-183 — Upstream note: a regex match array's element through a type parameter's bound

- Program: `function at<T extends RegExpMatchArray>(m: T, i: number):
  string | undefined { return m[i]; }` with `at("ab".match(new
  RegExp("b"))!, 0)`, and the element read by a key that may name a
  member (found by INT-033's matrix, 2026-11-17, through upstream's back
  end at `3f7ba121`; the base's `m[i]` gives the same).
- JavaScript: `"b"`.
- The back end: `TypeError: type mismatch: expected string, got number`.
  The tree reads `IndexAccess` of the bound's view (`Cast` to `Refined {
  original: TypeVar("T"), ty: RegExpMatchArray }`) by the number; a plain
  match array runs. Codegen seems to tell a match array by the receiver's
  own type, not through the refinement, and to read by name.
- Proposed fix (a runtime change): index a match array through a
  refinement as a plain one.
- Upstream issue: SUB-2296 (upstream's front end's form of the same
  gap; the back end's path commented there). Records: row
  `match-array-through-a-bound` (§12); parity script
  `tests/lowering/297_match_array_element_through_a_bound.ts`, in the
  ledger.

## I-185 — A key of no literals where another part reads names through an index signature

- Program: `function at(x: number[] & { [k: string]: number }, k:
  `le${string}`): number { return x[k]; }`, and `k: `${number}`` there
  (found by INT-031's review, round 2, D-264; INT-033 lowers keys of
  literals).
- TypeScript: accepted (the index signature's `number`); JavaScript reads
  the property of the key's name: the array's `length` for `"length"`, an
  element for `"0"`, the object part's property by name for any other
  (`"01"`, `"le1"`).
- Ours: STC0025 "an element index of type `<T>`". The key's values are not
  known names to test, so lowering it needs the array part's members by a
  run-time name and a by-name read of a built-in value (row
  `union-built-in-field`'s class at the pin); and `${string}` beside such a
  part names its methods too, read as the signature's `number`, a type the
  value does not have.
- Owner: INT-131 (D-729; was INT-071, CD-027, D-443, INT-065, D-412, and INT-024) (the members of a built-in's instance and the run-time
  test of a value's interface), with a `Proposed` row for the method's
  type if its lowering reads one.

## I-187 — An element of a union whose group holds a generic intersection beside other values

- Program: `function u<T extends number[]>(x: (T & { e?: number }) |
  number[], i: number): number { return x[i]; }` (found by INT-033's
  behavior review, round 2, 2026-11-17; the base refuses it the same way).
- TypeScript: accepted; JavaScript reads the element of whichever array
  the value is.
- Ours: STC0025 "the element `x[i]` of a union of types". A generic
  intersection's elements are read through the view of the value as its
  constraint's indexed part, a type the tree's lowered union does not
  hold; alone in its `typeof` group it is viewed so (INT-033), beside other
  values of the group the one view of the group would refine a type
  parameter's refinement and an array together, which no view the
  validator admits says.
- The call form (found by INT-042, 2026-11-19), `x.m()` of a `(T & { e?:
  number }) | { m: () => number }` (`T extends M`, `M`'s method `m`),
  lowers since INT-042's review round 3: the objects read the function the
  field holds two ways (through the constraint's view, and by name), which
  a call merges to by name, as a read does.
- Owner: INT-131 (D-729; was INT-071, CD-027, D-443, INT-065, D-412, and INT-024) (the run-time test of a value's interface, by which a
  group's values are told apart and each viewed as its own), or a view of
  such a group the validator admits.

## I-188 — Upstream note: `+` of a string and a value that may be an object

- Program: `interface V { valueOf(): number; } function one(): number {
  return 1; } const v: V = { valueOf: one }; "b" + v`, and `"c" + o` of
  an object, `"d" + xs` of an array, `"e" + u` of an `unknown`, `s += v`
  (found by INT-020's behavior review, round 1, 2026-11-17, through
  upstream's back end at `3f7ba121`; the base refused `+` with a string).
- JavaScript: `b1`, `c[object Object]`, `d1,2`, `e3`, `a1`: `+` converts
  an operand by ToPrimitive (default hint), which runs an own `valueOf`
  (and a Temporal object's, which throws), then ToString.
- The tree (D-275): `Binary { Add }` of the string and the unconverted
  operand, where its type may hold an object; a primitive operand is
  converted by `IntrinsicCall(ToString)`, which ToPrimitive leaves equal.
  (INT-020's first candidate converted every operand by ToString, which
  gave `b[object Object]` for `v`: the review's major.)
- The back end: the module does not load (`type mismatch: expected (ref
  $type), found (ref $type)`, or `found (ref null $type)`).
- Proposed fix (a runtime change): compile `+` of a string and any value
  as JavaScript's addition (ToPrimitive of each operand, then
  concatenation where either is a string).
- Upstream issue: SUB-2376. Records: row `plus-object-operand` (§12);
  parity script `tests/lowering/320_plus_of_a_string_and_an_object.ts`,
  in the ledger.

## I-189 — An update of a value that may be a number or a bigint

- Program: `function f(x: number | bigint): number | bigint { x++; return
  x; }` (found by INT-020, 2026-11-17).
- TypeScript: accepted (`getUnaryResultType`: `number | bigint`);
  JavaScript adds one of the value's kind.
- Ours: STC0025 "the operator `++` on a value of type `number | bigint`":
  the one an update adds is of one kind, chosen by TypeScript's type of
  the result; a value of both needs the value's kind decided at run time
  (`typeof`, as a dispatch decides a member).
- Owner: INT-034 (the updates of every target).
- Done by INT-034 (D-277): the read held (`#updated_n`) and `typeof
  #updated_n === "bigint" ? #updated_n + 1n : #updated_n + 1`, each operand
  the held read viewed as its branch's values, of a local, a global, a
  property or an element, prefix and postfix. Tests:
  `lowering_member_writes.rs`; parity `329_updates_of_numbers_or_bigints.ts`.

## I-190 — Upstream note: a comparison of two values of different kinds

- Programs: `id(1) < id(2n)`, `id(3n) > id(2)` (a number and a bigint),
  `u < s` of a `string | number` and a `string`, `id(false) < id(true)`
  (booleans), `id([1]) < id([2])` (arrays), `a < b` of two objects with an
  own `valueOf` (INT-020's review, round 2), with `function id<T>(x: T): T`
  (found by INT-020, 2026-11-17, through upstream's back end at
  `3f7ba121`; the base refused them).
- JavaScript: `true` for each (the abstract relational comparison: two
  strings compare as strings, any other pair as numbers or bigints after
  ToPrimitive and ToNumeric).
- The back end: the module does not load (`type mismatch: expected f64,
  found (ref $type)`, or `found i32`). Two numbers, two strings and two
  bigints compare.
- Proposed fix (a runtime change): compile the comparison of operands that
  are not both numbers, both strings or both bigints by JavaScript's
  conversions.
- Upstream issue: SUB-2374. Records: row `mixed-comparisons` (§12);
  parity script `tests/lowering/315_comparisons_of_other_values.ts`, in the
  ledger.
- Since PRF-003 (D-887): row `relational-same-type` (O-13, STC0067)
  rejects every such comparison, so no program the profile accepts
  reaches the defect; the parity script left with its ledger entry.

## I-194 — Upstream note: a host setter's value that an element read gave

- Program (found by INT-034, 2026-11-17, through upstream's back end at
  `3f7ba121`; INT-019's `=` of `length` gives it too):

  ```ts
  function main(): number {
    const zs = [4, 2];
    const ys = [4, 5];
    const t = zs[1];
    ys.length = t;
    return ys.length - 2;
  }
  ```

- JavaScript: `0` (`ys.length = 2` keeps both elements). The same with
  `ys.length = t - 1`, a compound write (`ys.length -= zs[1]`), or a write
  by a key that names `length` whose value reads an element (`ys[k] -=
  1`, `k: "length" | 0`, I-181).
- The back end: the module does not load (`type mismatch: expected f64,
  found (ref null $type)`); with a value no element read gave
  (`ys.length = f()`, a constant, a local of a number) it loads and runs.
  An element written with the same value (`ys[0] = t - 1`) loads.
- Proposed fix (a runtime change): pass the value to `Array#length`'s
  host setter as the `f64` the setter takes, unboxing it where codegen
  keeps the element read's value boxed.
- Upstream issue: SUB-2426 (filed 2026-11-22, the Submilli team's `interpreter` project): an
  issue in the Submilli team's `interpreter` project. Records: row
  `host-setter-element-value` (§12); the tree-level test
  `a_host_setters_value_from_an_element_read_lowers` in
  `crates/submilli-tsc/tests/lowering_member_writes.rs`. The parity script
  (the program above, `// result: 0`) and its ledger entry (`load`,
  `type mismatch: expected f64, found (ref null $type)`) wait for the
  issue's id.

## I-195 — A write whose target is a non-null assertion

- **Fixed (INT-023, D-399).** A target through its non-null assertions
  writes what it asserts (`assignments::written_reference`: `o.p! = 3`
  writes `o.p`, also in patterns and `for…of` heads), and a compound or a
  logical write and an update read it through them, checked (O-42); a
  name's postfix update is that read, then the update (`EffectThen`;
  holding the read wrote a number into an enum's slot, which the back end
  could not load, round 3). A target through a cast or a
  `satisfies` is refused by the new `Proposed` row `cast-write-target`:
  TypeScript's flow walk does not see such a write. Parity
  `547_non_null_write_targets.ts`, `548_non_null_write_target_fails.ts`;
  tests in `crates/submilli-tsc/tests/lowering_casts.rs`.

- Program: `type O = { p?: number }; function main(): number { const o: O
  = { p: 1 }; o.p! += 1; o.p! = 3; return o.p === 3 ? 0 : 1; }` (found by
  INT-034's behavior review, round 1, 2026-11-17; the base refuses it the
  same way).
- TypeScript: accepted (`checkReferenceExpression` skips the assertion,
  `skipOuterExpressions`); JavaScript writes `o.p` (`0`).
- Ours: STC0025 "a `NonNullExpression`" at the target, for `=`, a
  compound or logical assignment and an update alike.
- The same of an assignment pattern's target and a loop's head (found by
  INT-059's behavior review, round 2): `[x!] = [1]`, `[o.p!] = [2]`, `({
  p: o.p! } = { p: 3 })`, `for (x! of xs)`, each STC0025 "a
  `NonNullExpression`"; and of a cast as a target, `[(a as number)] =
  [4]` and `(a as number) = 4` ("an `AsExpression`", the latter at the base
  too; `<number>a`, `a satisfies number` alike). TypeScript takes each
  through `checkReferenceExpression`'s `skipOuterExpressions`.
- What `!` means as a write target in `submilli` mode (row O-42 checks a
  read's `x!` at run time; a write's target reads nothing for `=`) needs
  its form decided with the assertions and casts: owner INT-023 (optional
  chains, `as` and `!`).

## I-196 — Upstream note: a closure cannot capture a local declared after it

- Program: `function main(): number { const isEven = (n: number): boolean
  => (n === 0 ? true : isOdd(n - 1)); const isOdd = (n: number): boolean
  => (n === 0 ? false : isEven(n - 1)); if (!isEven(4)) return 1; const g
  = (): number => x + 1; const x = 1; if (g() !== 2) return 2; let fib =
  (n: number): number => (n < 2 ? n : fib(n - 1) + fib(n - 2)); return
  fib(6) === 8 ? 0 : 3; }` (found by INT-021's probes through the back
  end at `3f7ba121`, 2026-11-17).
- TypeScript: accepted. JavaScript: `0`: a closure captures the binding
  and reads it when it is called.
- The back end: a tree that reads the local where the closure does stops
  in `capture` with an internal failure, `missing capture binding
  \`isOdd\``: `typechecker/capture.rs` binds a `Let` or a `Const` when it
  walks the statement, so a `LocalRef` in a closure made before it
  resolves to nothing, or, where an outer local has the name (`const x =
  1; { const g = () => x; const x = 2; g(); }`), to that one: the run
  gives `1` for JavaScript's `2`. Upstream's own front end rejects these
  programs ("cannot access `x` before its initialization").
- Here (D-281): the contract's local is in scope from its declaration on,
  so the tree cannot say such a read; it is `not-lowered`, "a use of
  `<x>` in a closure created before its declaration", until the operator
  decides CD-014 (`Proposed`: the local's scope is its whole block, with a
  cell from the block's start) and upstream builds it (INT-040).
- The same limit in nested functions: a closure captures a local when it
  is created, so the lowering assigns a nested function's closure after
  the last local of its block that it needs (upstream's SUB-1241 form),
  its binding holding an empty placeholder until then. JavaScript's
  function exists from its block's start: `function pick(late: boolean):
  number { return late ? value : 0; } const first = pick(false); const
  value = 5;` gives `0`, `const g = get; const value = 5; g === get` is
  `true`, and a call on a path that reads the local throws
  `ReferenceError` (O-119). No tree of the contract holds the function
  before the local, so a use of its name before then is `not-lowered`,
  "a use of `<f>` before `<x>`, which it needs, is declared" (review
  round 1 of INT-021 replaced a placeholder that threw, which was exact
  on the last of these only).
- Not affected: a global (read through its guard), and a local `const`
  initialized with the closure that reads it, whose name the closure
  binds in its body (`closure_names`).
- Proposed fix (a runtime change): a cell with an initialization flag
  for a captured local from the start of its block, as
  `function_emitter/binding_cells.rs` keeps for parameter bindings;
  `capture` then resolves the forward `LocalRef` to the later
  declaration, a read before the declaration has run throws
  `ReferenceError`, and a nested function's closure can be created when
  its block starts.
- Upstream issue: SUB-2380 (filed 2026-11-17, the Submilli team's
  `interpreter` project; fixed by submilli-runtime #436, merged
  2026-11-18 at `00c48549`). Records: CD-014 (`Approved`, D-287; at the
  pin since INT-041's re-pin, D-289; `Implemented` by INT-040), rows
  `not-lowered` and `nested-function-tdz`. No script is in the ledger:
  the front end refused what the tree could not say.
- Done by INT-040 (D-312): the program above and the forms of the
  note lower and run as JavaScript through the back end at the pin
  (parity `397_forward_captures_in_closures.ts` to
  `406_typeof_of_a_later_let_in_a_closure.ts`); a nested function's
  closure is assigned when its block starts; the ledger holds no script
  of SUB-2380.

## I-198 — Two declarations of one type name that do not merge shared one entry (fixed in INT-021)

- Program: `function make<T>(v: T): T[] { type Box = { items: T[] };
  type Box = { items: T[] }; const box: Box = { items: [v, v] }; return
  box.items; }` (the pin's TS2300, twice; found by INT-021's behavior
  review, round 1, 2026-11-17; the base gives the same in a function's
  block, and closures made it reachable in a closure and a nested
  function).
- Ours before: beside the pin's errors, an internal failure (STC0001),
  "a type names a declaration of the tree with another count of type
  arguments than its type parameters". The second alias is a symbol of
  its own under the first's key, so the lookup by entry took it for no
  alias that lifts its function's type parameters, and wrote its label
  with no argument.
- Fixed in INT-021: a second declaration of a key takes an entry name of
  its own (`<key>%duplicate%<index>`), so each type names the declaration
  it means. Test: `lowering_declarations.rs`,
  `a_second_declaration_of_a_name_that_does_not_merge_has_an_entry_of_its_own`
  (a function's block, a closure, a nested function, an inner block, the
  top level, an interface beside an alias).

## I-199 — The outer type parameters of a type declared in nested closures are found again for each

- Program: a generic function whose body nests closures `k` deep, each
  declaring a type alias (found by INT-021's rust review, round 1,
  2026-11-17).
- Ours: `ScriptTypes::find` asks the checker for the outer type
  parameters of each declaration (`get_outer_type_parameters`), which
  walks the declaration's ancestors and asks of each enclosing closure
  whether it is context sensitive (`is_context_sensitive`,
  `has_context_sensitive_return_expression`), itself a walk down the
  nesting: the timings fit cubic growth in `k` for a chain. Measured by
  the round-3 rust review (2026-11-18) on `const f = () => { type T =
  number; return … }` nested `k` deep: 150 levels 86 ms, 330 0.82 s, 660
  5.7 s, 1,100 26.4 s (a 38 KB source, then refused by the type-nesting
  limit); the same nesting with no type declaration takes 68 ms at
  1,100, and 4,000 nested arrows around one type 0.9 s. It ends, and
  the depth is bounded by the parser's nesting limit; the pin's checker
  does the same walk when it checks the alias.
- No finding until HRD-002 (D-204: work that grows faster than the
  source but ends). Owner: HRD-002 (a memo of the outer type parameters
  by enclosing function, if the measurement there calls for it).

## I-201 — A time-bound test of wall clock fails under load

- Test: `crates/submilli-tsc/tests/lowering_global_scope.rs`,
  `a_call_costs_its_arguments_not_its_callees_parameters`, asserts 15 s
  of wall clock (the base's; found by INT-021's round-4 rust review,
  2026-11-18: five failures with six test processes running, one logged
  run 29 s; alone it passes).
- A second (round 6): `a_generic_call_reads_its_type_arguments_where_the_check_kept_them`
  in the same file asserts 10 s; with seven test processes running it
  failed twice (10.35 s); alone the whole target takes 5.7 s.
- The bound holds a linear cost, so its measure should not be the wall
  clock of a shared machine. Fix: a ratio of two sizes in one process,
  or a count of work (as the budgets count), in place of the seconds.
- Owner: HRD-002 (the lowering's costs and their tests); the same form
  as I-166's time bounds in a debug build.

## I-202 — A `let` or `const` that is a statement's body was a local of no block (fixed in INT-021)

- Program: `function main(): number { while (true) const late = 2; return
  late; }` (the pin's TS1156, "'const' declarations can only be declared
  inside a block"; found by INT-021's round-5 rust review, 2026-11-18).
- The base: beside the pin's error, an internal failure (STC0001), "a
  local is used outside its scope": the body that is no block is wrapped
  in a `Block` of the tree with no scope, the local is bound in the
  scope around it, and a later read is a `LocalRef` the validator
  rejects. INT-021's candidate had it in three more forms (a block of
  the top level, a closure's body, a closure as the local's value).
- Fixed in INT-021: such a statement is refused with the names it
  declares (the pin's error covers it, so no error is added), and a
  `let` or `const` is a local where its parent is a block. A closure or
  a nested function created before it that reads it is that error's too
  (round 6: the names are noted as pending and refused, through the
  bodies of `if`, the loops, a label and `with`; a `var` that is such a
  body, legal TypeScript, is noted the same way, so its statement's
  refusal is the one error. A `for`, `for-in` or `for-of` is a scope of
  its own, `binder.go:2612`: a `let` or `const` that is its body is no
  name of the block around, a read of it there is the pin's TS2304, and
  its note has no effect; a `var` there is the function's name). Tests:
  `lowering_closures.rs`,
  `a_let_that_is_a_statements_body_is_no_local`,
  `a_closures_read_before_a_statement_body_declaration_is_that_errors`.
- Left (the base's: `refuse_declarations` and the read's refusal are
  as at `13c2aaa48`, read there, not run; no closure in it; found while
  finishing round 6, 2026-11-18): a read in the declaring frame after a statement the
  lowering refuses whole, whose body is such a declaration, is still an
  error of the lowering's own beside the statement's. `function main():
  number { do const x = 1; while (false); return x; }` gives the pin's
  TS1156, "a `DoStatement`" and "the reference to `x`"; a label (`here:
  const x = 1; return x;`, the pin's TS1344) and `with (o) const x = 1;
  return x;` (the pin's TS1101 and TS2410) give the reference's error
  beside the pin's. Expected: the statement's error alone (a refused
  declaration is the one error of its reads). The body of an `if` or a
  `while` is walked, so its declaration is refused with its names; a
  statement refused before its body is walked notes none
  (`refuse_declarations` takes the statement's own name only).
- Left too, of the same family (found by the fix checks after round 6):
  a function of the top level that reads a declaration that is the
  body of a top-level `do` (`do const x = 1; while (c);` and `function
  main(): number { return x; }`: the reference's error, as the
  declaring frame's read); and a function declaration that is a
  statement's body, read by a closure created before it (`const g = ():
  number => f(); while (false) function f(): number { return 1; }`: no
  error of the pin, "the reference to `f`" and "a `FunctionDeclaration`"
  for the one refusal expected).
- The `var` forms of the same cause (legal TypeScript, so the
  statement's refusal is the one error expected; unchanged from the
  base's code): `do var x = 1; while (c); return x;` ("a `DoStatement`"
  and "the reference to `x`"), `for (const k of [1]) var x = 1; return
  x;`, and a top-level function's read of such a `var` of the top
  level. And a `var` that is no statement's body but is inside a
  statement refused whole, read by a closure created before it: in a
  `for`'s head (`for (var x = 1;;) ;`) or in a block inside it (`for
  (;;) { var x = 1; }`); `var` itself is row `var`, the syntax gate's
  error since PRF-001.
- Fixed in INT-022 (D-359): the loops lower, so their bodies are walked
  (`do const x = 1; while (c); return x;` and the top-level `do` are the
  pin's TS1156 alone; `do var x = 1; …`, `for (const k of [1]) var x = 1;`
  the `var` statement's refusal alone), and a closure's read before a
  `var` that is in a loop's head (`for (var x = 1;;)`) or in a block
  inside a statement (`for (;;) { var x = 1; }`) is that refusal's (the
  names are noted through blocks and loop heads, `closures`' `note_pending`).
  A `for`'s own scope needs no note: a closure of its head cannot read a
  `let` or `const` that is its body (the pin's TS2304). Tests:
  `crates/submilli-tsc/tests/lowering_closures.rs`
  (`a_closures_read_before_a_statement_body_declaration_is_that_errors`).
- Fixed in INT-055 (D-367): a `var` in a `switch`'s clause (or in a
  `switch` inside one) read by a closure created before the `switch` is
  that `var` statement's refusal alone (`note_pending` walks each
  `switch`'s clauses once). Tests:
  `crates/submilli-tsc/tests/lowering_closures.rs`
  (`a_closures_read_before_a_statement_body_declaration_is_that_errors`).
- Fixed in INT-056 (D-370): a `var` in a `try`'s block, its catch
  clause's or its `finally` read by a closure created before the `try` is
  that `var` statement's refusal alone (`note_pending` walks each `try`'s
  blocks). Tests: `crates/submilli-tsc/tests/lowering_exceptions.rs`
  (`a_var_of_a_try_read_by_an_earlier_closure_is_the_vars_error_alone`).
- Fixed in INT-058 (D-397): a label's body lowers, and a label of a
  declaration (`here: const x = 1; return x;`, at the top level too, a
  labeled function, labels on a label) is the binder's TS1344 alone: the
  labeled statement is covered, and the names its declaration declares
  are refused with it (`refuse_declarations` looks through labels; a
  closure's read before it is noted through the label as before). Tests:
  `crates/submilli-tsc/tests/lowering_labels.rs`
  (`a_labels_declaration_is_the_binders_error_with_its_names`).
- Left: `with`, which stays refused, needs its body's names noted.
- Owner: PRF-001 (`with`, row `with`) (D-359).
- Closed by PRF-001: row `with` is the pin's (TS1101, "'with' statements
  are not allowed in strict mode", and TS2410 in every `submilli`
  program), so a closure's read of a name its body declares is covered by
  the pin's error (`tests/gate.rs`,
  `a_with_is_the_pins_error_and_a_closures_read_of_its_names_none`).

## I-203 — Many statements with an unresolved name are quadratic

- Program: `function main(): number {` and n times `const vI = [1,
  missingI];`, then `return 1; }`, through `TscFrontEnd` (no closure in
  it; found by INT-021's round-6 rust review, 2026-11-18; not profiled).
- Measured: n = 5,000 0.25 s, 10,000 0.85 s, 20,000 3.35 s, 40,000
  12.6 s; the base `13c2aaa48` 0.42 s, 1.24 s, 5.0 s. Another form of
  the same review: `const rI = fs[0];` n times, 20,000 in 7.6 s, with or
  without the call (I-006's family if the flow walk is the cause).
- Owner: SAF-011 (with I-006), the work budget of SAF-002 at the walk.


## I-204 — Upstream note: an interface whose base is an array type fails in codegen

- Program: `interface Tagged extends Array<number> { tag?: string }
  interface Fixed extends ReadonlyArray<string> {}` with functions that
  read `xs.length`, `xs[i]`, `xs.map(…)` and `xs.flat()` of a `Tagged`
  and `xs[0]` of a `Fixed`, and a `main` that passes `[1, 2, 3]` and
  `["a", "b"]` (found by INT-036, 2026-11-18, through upstream's back end
  at `00c48549`; the base refused such an interface for `Array#flat`'s
  `this` parameter). The same with the declaration alone, which nothing
  uses, with a generic interface over an array (`interface G<T> extends
  Array<T> { tag?: string }`, read at `G<number>`), and with an interface
  over a tuple through an alias (`type Tup = [number, string]; interface
  T extends Tup { tag?: string }`, `t.length`; measured in INT-036's
  review, round 1); an interface that extends `Map<string, number>` or
  `Set<number>` compiles and runs.
- JavaScript (and tsc's emit): `main` gives `0` (every check passes).
- The back end: codegen fails, "type nesting exceeds the compiler limit
  of 512 levels" (`CompilerFailure::Limit`, stage `Codegen`), as for a
  base that is a function type did until `e8c43808` (SUB-2287). Our tree: `TypedInterfaceDecl.
  extends` holds the array type as written (`Type::Array(Number)`,
  `Type::Readonly(Array(String))`; CD-005, D-220: any base TypeScript
  accepts), `property_names` `length` and the interface's own, the index
  signature `number` to the element type, and the interface's runtime
  test an interface test whose carrier is the array; a member the
  interface inherits is read and called through `Array`. Upstream's own
  front end rejects the program ("interface base must be an interface or
  structural object type").
- Proposed fix (a runtime change): take a base that is an array type,
  whose values are arrays and whose inherited members are the array's,
  without walking the base's type again.
- Upstream issue: SUB-2390 (filed 2026-11-18; related to SUB-2287).
- Records: row `array-base` (§12); the tree-level test
  `an_interface_over_an_array_has_its_base_and_inherits_flat_without_its_this`
  (`tests/lowering_generic_calls.rs`); the parity script
  `tests/lowering/361_interface_over_an_array.ts` stating `0`, in the
  ledger (codegen's failure).

## I-205 — A method of no type parameter boxes a union of numbers where upstream's rule does not

- Program: `interface Dice { roll(side: 0 | 1): 1 | 2 }` and `d.roll(1)`
  of a value of it (found by INT-036, 2026-11-18, comparing the boxing
  rules with upstream's at `00c48549`).
- Upstream's rule (`infer_method_call`'s `needs_box`): a type parameter,
  `unknown`, or a union that is no primitive's own slot
  (`Type::is_boxed_union`); a union of numbers or of booleans is not boxed.
- Ours (`declared::needs_box`): every union, so the call is a
  `GenericMethodCall` with `is_generic` on the argument and a
  `return_cast`, where upstream's rule gives a `MethodCall`.
- Measured: the program runs with JavaScript's result through the back end
  (a script's interface, dispatched through a vtable). No declaration of
  the runtime's library has such a parameter or result at a method's or a
  function's boundary (scanned), and a caller's interface of direct
  dispatch has no implementation in the harness, so no failing program is
  known. (The same rule for a generic call's result did fail to load, and
  INT-036 moved it to the pin's rule, `result_is_erased`.)
- Closed as harmless by INT-009 (the runtime's suites through this
  compiler): no failure of upstream's workspace, conformance or packages
  suites is a boxed union's (`docs/integration-proof.md`), so no program
  decides the rule; `needs_box` stays.

## I-207 — An element by a literal index of an interface whose base is a tuple is refused

- Program: `type Tup = [number, string]; interface T extends Tup { tag?:
  string } function f(t: T): number { return t[0]; }` (found by INT-036,
  2026-11-18, probing the bases of row `array-base`): STC0025 "an
  `ElementAccessExpression`" at `t[0]`; `t[i]` of a `number` lowers
  through the interface's index signature, and `t.length` as a property.
- TypeScript: `t[0]` is the tuple's property `0`, a `number`; JavaScript
  reads the element.
- Reachable since INT-036 lowers an interface whose base is an array or a
  tuple (the base refused the interface for `Array#flat`'s `this`
  parameter). The interface's entry has the properties `0`, `1` and
  `length` beside the index signature of `number`, and the element read
  by a literal that names such a property has no route. No program of it
  runs at the pin: the back end fails on every such interface (SUB-2390,
  I-204).
- Owner: INT-131 (D-729; was INT-071, CD-027, D-443, INT-065, D-412, and INT-024) (the elements an interface's values read in two ways,
  with I-168); its plan row names it.

## I-209 — TypeScript's `FlatArray<A, -1>` is the array, not its element

- Program: `const xs: number[][] = [[1, 2], [3]]; const ys: number[][][] =
  xs.flat(-1);` type checks at the pin (and in tsc 6.0), and `ys[0][1]`
  is the number `2` where its type is `number[]` (found by INT-036's
  review, round 5, 2026-11-18).
- Cause: `lib.es2019.array.d.ts` declares `flat<A, D extends number =
  1>(this: A, depth?: D): FlatArray<A, D>[]` and `FlatArray<Arr, Depth>`
  as `{ done: Arr; recur: Arr extends ReadonlyArray<infer InnerArr> ?
  FlatArray<InnerArr, […][Depth]> : Arr }[Depth extends -1 ? "done" :
  "recur"]`: `-1` is the recursion's end marker, reached from a depth of
  `0` after one level is taken off, so a depth written `-1` takes none off
  and gives the array type itself, wrapped in `[]` again. JavaScript
  treats every depth below 1 as `0`.
- A defect of TypeScript's own library type; recorded here only (no
  report to microsoft/TypeScript). The internal file's `FlatArray` is the
  pin's text (row `array-api`).
- A fractional depth is mistyped by the same definition: the pin
  accepts `const ys: number[] = xs.flat(0.5)` of a `number[][]`
  (JavaScript gives a copy, a `number[][]`) and `deep.flat(1.5)` of a
  `number[][][]` as `number[]`. `xs.flat(0.5)` runs otherwise through the
  back end by three reads (`[10, 20, 30][ys[0]]`: `RangeError` where
  JavaScript gives `"undefined"`; `Math.max(ys[0], 0)`; `ys[0].valueOf()`);
  seven other reads (`+`, `*`, `Math.floor`, `toFixed`, `length`,
  `toUpperCase`) ran as node, as did `1.5`, `22` and `1e21`.
- `FlatArray` asks of each element's static type whether it is an array
  type; JavaScript asks of each value. An element type that is no array
  type and that an array is a value of (`{ length: number }`, `object`)
  is kept in the type and flattened in the run.
- The signature allows more wrong types that are no defect of
  `FlatArray`: a depth typed by a type parameter that a caller gives
  `-1`, and a call that may run with no depth (none passed, or an
  `undefined` one, which the depth's type leaves out) while its depth's
  type argument is not `1`'s (`xs.flat<number[][], 0>()`, `xs.flat(d)` of
  a `d: 0 | undefined`, both flattened once).
- Records: row `flat-static-type` (§7, `Proposed`, D-293, D-294), its
  detector and programs.
- Owner: PRF-007, once the operator decides the row.

## I-211 — A method under `!` whose values read it as a method and as an optional field is refused

- Program: `function f(x: number | { toFixed?: (n: number) => string }):
  string { return x.toFixed!(1); }` (found by INT-042, 2026-11-19).
- TypeScript: accepted (the assertion takes `undefined` out of the
  member's type); JavaScript calls `Number#toFixed` for a number and the
  object's function for an object, and throws `TypeError` for an object
  without one (O-42 throws at the assertion, before the arguments).
- Ours: STC0025 "the member `x.toFixed` of a union of types": the
  assertion is around the member, which is read as a value (a method's
  read is INT-052's, D-350), as the base read it. A method under `!` whose groups
  all call methods lowers since INT-042 (`v.toString!()`); this one would
  hold the objects' field asserted present in the dispatch's held callee,
  before the arguments, and the number's method in its branch.
- Owner: INT-052 (D-350; INT-039 before) (callables read as values), with
  the dispatch's held callee asserted where `!` asserts it.
- Done by INT-052 (D-353): the number's group calls `Number#toFixed`, the
  objects' field is held asserted present before the arguments (O-42),
  and a field group's call is of the type the field holds (parity 492,
  493).


## I-214 — An arithmetic operator on two values of a type parameter whose bound holds numbers and bigints

- Program: `function f<T extends number | bigint>(a: T, b: T) { return a *
  b; }` (found by INT-042's review, round 1, 2026-11-19).
- TypeScript (`tsc` 6.0): accepted; JavaScript multiplies two numbers or
  two bigints, and throws `TypeError` for one of each.
- Ours: STC0025 "the operator `*` on `T` and `T`": the view through the
  bound is `number | bigint`, which no one kind of the operator takes; the
  operation needs each operand's kind decided at run time (as an update's
  is, I-189's `typeof` test) and JavaScript's `TypeError` where they differ.
- TypeScript types `a * b` `number` (`maybeTypeOfKind` of the type
  parameter itself, which holds no bigint kind), where JavaScript gives a
  bigint for two bigints: no tree is both (INT-088, D-522); the same of a
  `T extends bigint`, which the base wrote at `number` with bigint
  operands, a tree the back end did not load, refused since INT-088.
- Owner: row `generic-arithmetic-kind` (decided by O-175, D-537), built by
  PRF-003 (INT-088 before; D-517, D-446).
- Done by PRF-003 (D-887): STC0071 "TypeScript types '*' of 'T' and 'T'
  as 'number', though a value may be a bigint; …" with the repair of a
  `typeof` test, after the check; the lowering's planned refusal stays
  behind it, covered. Test: `crates/submilli-tsc/tests/operator_rules.rs`
  (`an_operator_typescript_types_without_its_operands_kind_is_rejected`).

## I-219 — Upstream note: a function of fixed parameters held at a rest parameter's function type gets the packed array

- Program: `type A = (x: number, y?: number) => number; type B = (x:
  number, ...ys: number[]) => number; const a: A = (x, y) => (y ===
  undefined ? x : x + y); const h: B = a; h(1, 2, 3); h(1);`, and the
  same call through `f(1, 2, 3)` of an `f: A | B` holding `a` (found by
  INT-037, 2026-11-19, through upstream's back end at `00c48549`; our
  tree is the conversion's `AssignLocal`/`Cast` and a `CallClosure` of the
  type's arguments, the rest packed into an `ArrayLiteral`, as the
  contract binds a call of a rest parameter's function type, §2.6).
- JavaScript: `3` and `1`: `a` gets its arguments one by one, `y` is `2`
  and `undefined`.
- The back end: the call passes the packed array as `a`'s `y` (`[2, 3]`,
  then `[]`), so `x + y` is a string concatenation: the script's checks 1
  to 3 fail.
- Proposed fix (a runtime change): an adapter where a function of fixed
  parameters converts to a function type with a rest parameter, which
  spreads the packed array into the fixed parameters (upstream's own
  checker rejects the conversion today, §1.4, for the same reason).
- Also (INT-037's review, round 3): a dispatched field of a union of such
  function types (`v.f(1)` of a `{ f: (x, y?) => number } | { f: (x,
  ...r: number[]) => number }` holding the first): its cast to the
  union's signature throws `TypeError: type mismatch: expected (arg0:
  number, ...arg1: number[]) => number, got function` (JavaScript `0`).
- Also (INT-044, D-316, 2026-11-20): a closure of fixed parameters held
  at a function type whose rest parameter is a tuple's, `const h:
  (...args: [number, string]) => string = (a, b) => b + String(a); h(1,
  "x")`: JavaScript `"x1"`, the back end `cast failure` (the call packs
  the tuple by the type, as TypeScript reads it). The same adapter fixes
  it.
- Also (INT-044's review, round 2): a dispatched field of a union of a
  function type of a tuple's rest and one of fixed parameters, holding the
  latter, `v.f(1, 2)` of an `{ f: (...a: [number, number]) => number } |
  { f: (x: number, y: number) => number }`: JavaScript `21` (of `(x, y) =>
  x + y * 10`), the back end `TypeError: type mismatch: expected (...arg0:
  [number, number]) => number, got function`. The base's union of `(x,
  y?) => number` and `(x, ...r: number[]) => number` fails so holding
  either member, not only the first.
- Also (INT-038's review, round 2, 2026-11-20): a generic function of
  fixed parameters converted to such a type, `InstantiateFunction` of
  `function id<T>(x: T): T` at `T = number` held at `(...xs: number[]) =>
  number` and called `f(5, 6)`: JavaScript `5`, the back end `[5,6]`; at a
  tuple's rest (`pair<A, B>(a, b)` at `(...xs: [number, string]) =>
  number`), `cast failure`. The same adapter fixes them.
- Also (INT-050, D-342, 2026-11-21): a closure of fixed parameters passed
  where a function of a rest parameter of a type parameter's type is
  taken, the type parameter the tuple of the arguments: `call((a: number,
  b: string) => a + b.length, 1, "ab")` of a `call<T extends
  unknown[]>(f: (...args: T) => number, ...args: T)`, and the common
  `wrap<A extends unknown[], R>(fn: (...args: A) => R): (...args: A) => R
  { return (...args) => fn(...args); }` of a `wrap(add)(1, 2)`:
  JavaScript `3`, the back end `cast failure` (the instance of the
  function type is the tuple's rest, D-316). The same adapter fixes it.
- Also (INT-091's behavior review, round 1, 2026-12-05): the variadic
  forms. A closure of fixed parameters passed where a function of a rest
  parameter of a variadic tuple is taken, `ap((s: string, n: number) =>
  s.length + n, 4)` of an `ap<A extends unknown[]>(f: (...a: [string,
  ...A]) => number, ...a: A)`: JavaScript `5`, the back end `cast
  failure` (parity `864_fixed_closure_at_a_variadic_rest_type.ts`). And a
  function of a rest parameter of an array's type held at a rest of a
  tuple of fixed elements, `fixed(h)` of a `fixed(f: (...a: [string,
  number, number]) => number)` and `ap(h, 1, 2)` (`A = [number,
  number]`) of an `h = (s: string, ...xs: number[]) => xs.length * 10 +
  s.length`: JavaScript `21`, the back end `3` (the packed tuple is
  passed as the function's own arguments; the non-generic form at the
  base too; parity `865_rest_function_at_a_tuple_rest_type.ts`). The same
  adapter fixes them. (A variadic tuple instantiated at an array, whose
  instance is a tuple of a rest element, is refused instead: row
  `tuple-rest`, INT-091.)
- Also (INT-091's behavior review, round 2, 2026-12-05): a function of
  split parameters held in a generic body at a variadic rest type of the
  same type parameter (`const h: (...a: [string, ...B]) => number = g` of
  a `g: (s: string, ...xs: B) => number`): the tree holds `g` at the
  packed type with no conversion, as at ledger `423`, and the run is
  silently wrong (`40` for JavaScript's `23`). Parity
  `867_split_function_at_a_variadic_rest_type_in_a_generic_body.ts`
  (ledger, SUB-1828).
- Upstream issue: SUB-1828 (Backlog), which names the adapter. Records:
  row `fixed-function-at-rest-type` (§12); parity scripts
  `386_fixed_function_in_a_dispatched_rest_field.ts` and
  `424_fixed_function_in_a_dispatched_tuple_rest_field.ts`, in the
  ledger.
- Since PRF-018 (2026-12-16, row `rest-and-overrides`, O-35(b), D-918):
  `submilli` mode rejects a function at a function type of a rest
  parameter unless it declares as many parameters, the last a rest too,
  so the programs of parity `382`, `423`, `432`, `461`, `672`, `712`,
  `864`, `865` and `867` no longer reach the back end; their scripts and
  ledger entries are removed. The union's dispatched field (`386`,
  `424`) and the cast with a spread still do.
- Also (INT-085's rust review, round 2): a union's member of a method and
  a property called through a cast to a function type of a rest parameter
  past the member's parameters (`(u.m as (x: 1, ...y: string[]) =>
  number)(1, "q", "zz")` of a `u: A | B`, `B`'s `m = (x: 1, y?: string) =>
  …`, I-416's form, D-507): the property's function viewed as the cast's
  type gets the packed array ("type mismatch: expected (arg0: 1,
  ...arg1: string[]) => number, got function" where JavaScript gives
  `102`), as the one class's form (I-395) does; no parity script runs it.

## I-221 — Upstream note: a call through a function type passes `undefined` for an omitted argument

- Program: `function g(f: (v?: string) => number): number { return f(); }
  g(Number);` and `const s: (v?: unknown) => string = String; s();`
  (found by INT-037's behavior review, round 1, 2026-11-19, through
  upstream's back end at `00c48549`; our tree is a `CallClosure` of
  `[undefined]`, the written arguments, none, in `authored_arguments`, as
  the contract binds a call, §2.6).
- JavaScript: `0` and `""` (`Number()` and `String()`; with `undefined`
  passed they are `NaN` and `"undefined"`).
- The back end: `NaN` and `"undefined"`: the constructor's closure gets
  `undefined`, and its argument metadata (`OmittedNumber`,
  `OmittedString`) applies only to an absent argument.
- Proposed fix (a runtime change): a call through a function type passes
  the written arguments alone, as calls through an interface do (the
  authored arguments the tree keeps).
- Also (INT-037's review, round 3): a closure of a rest parameter held at
  a function type of an optional one, `const h: (x: number, y?: number)
  => number = (x, ...r) => r.length; h(1)`: JavaScript `0`, the back end
  `TypeError: Cannot read property of null or undefined` (the `undefined`
  where the rest array should be); through a union `A | B` of the two
  types `1`. Passing the written arguments alone fixes both.
- Also (INT-044, 2026-11-20, at `fe70ef28`): a function of a rest
  parameter of a tuple's type held at the fixed parameters' type
  TypeScript reads it as, `function k(...args: [number, string?]) {
  return args.length; } const g: (a: number, b?: string) => number = k;
  g(1)`: JavaScript `1`, the back end `2` (the `undefined` as the tuple's
  second element). Passing the written arguments alone fixes it too.
- Also (INT-050's review, round 13, 2026-11-21): a function of a rest
  parameter of a type parameter's type converted to a function type of
  an optional parameter, `const f: (a: number, b?: number) => number =
  count; f(1)` of a `count<T extends unknown[]>(...a: T): number { return
  a.length; }` (and `run(count)` of a `run(f: (a: number, b?: number) =>
  number)`): JavaScript `1`, the back end `2` (the call passes
  `undefined` for the omitted argument, as for a tuple's rest, parity
  420).
- Upstream issue: SUB-2115 (Backlog). Records: row
  `omitted-argument-through-a-function-type` (§12); parity scripts
  `tests/lowering/383_omitted_argument_through_a_function_type.ts`,
  `385_rest_closure_at_an_optional_type.ts` and
  `420_tuple_rest_function_at_an_optional_type.ts`, in the ledger.

## I-223 — Upstream note: `String` of a host object gives `[object Object]`, not its tag

- Program (found by INT-043 probing its parity script, 2026-11-20,
  through upstream's back end at `fe70ef28`): `function main(): string {
  return String(new TextEncoder()) + "|" + String(new TextDecoder()); }`,
  and the same of a `new` of a `typeof TextEncoder | typeof TextDecoder`.
- JavaScript: `[object TextEncoder]|[object TextDecoder]`:
  `Object.prototype.toString` reads the object's `Symbol.toStringTag`.
- The back end: `[object Object]|[object Object]`.
- Proposed fix (a runtime change): the run time's string conversion of a
  host object gives `[object <tag>]` with its interface's name, as a
  static constructor binding prints by its tag (`static_value_tag`).
- Upstream issue: SUB-2427 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `host-object-tag` (§12). The parity script waits for the
  issue's id (D-219): `tests/lowering/<n>_host_object_tag.ts` with the
  program above, `// result: [object TextEncoder]|[object TextDecoder]`,
  and its ledger entry `<issue>	result	[object Object]|[object Object]	(nothing)`.

## I-224 — Upstream note: a `RegExp`'s `source` does not escape `/`

- Program (found by INT-043's review, round 1, 2026-11-20, through
  upstream's back end at `fe70ef28`): `function main(): string { return
  String(new RegExp("/y/")) + "|" + new RegExp("a/b").source; }`, and the
  same through a `new` of a `typeof RegExp | typeof TextEncoder`.
- JavaScript: `/\/y\//|a\/b`: `source` escapes each `/` of the pattern
  (`EscapeRegExpPattern`), and the string is `/` + `source` + `/` + flags.
- The back end: `//y//|a/b`.
- Proposed fix (a runtime change): the run time's `RegExp#source` (and so
  its string) escapes a `/` that the pattern does not already escape, as
  ECMAScript's `EscapeRegExpPattern` does.
- Upstream issue: SUB-2428 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `regexp-source-escape` (§12). The parity script waits for
  the issue's id (D-219): `tests/lowering/<n>_regexp_source_escape.ts`
  with the program above, `// result: /\/y\//|a\/b`, and its ledger
  entry `<issue>	result	//y//|a/b	(nothing)`.

## I-225 — Upstream note: `delete` of a built-in array's element through an object view does nothing

- Program (found by INT-035's review, round 1, 2026-11-20, through
  upstream's back end at `fe70ef28`): `function rm(o: { 0?: number;
  length: number }): boolean { return delete o[0]; } function main():
  string { const xs: number[] = [1, 2, 3]; const ok = rm(xs); return
  String(ok) + "," + String(xs.length) + "," + String(0 in xs) + "," +
  String(xs[0]) + "," + xs.join("-"); }`; the same of a `[string, number]`
  through `{ 0?: string }`, and through a type parameter's bound
  (`function rm<T extends { 1?: number; length: number }>(t: T): boolean
  { return delete t[1]; }` with `rm(xs)`: JavaScript `1 in xs` is
  `false`, the back end `true`; INT-035's review, round 2). TypeScript
  accepts them all (the array is
  assignable to the object type); this compiler lowers the `delete` as
  CD-009's `DeleteField { name: "0" }` (INT-035, D-310).
- JavaScript: `true,3,false,undefined,-2-3` (the element is removed: a
  hole, `length` unchanged).
- The back end: `true,3,true,1,1-2-3` (`runtime/prelude/object/delete.rs`,
  `delete_builtin`: a built-in array's index is neither a shape field
  nor one of the fixed properties it throws for, so nothing is removed).
- Proposed fix (a runtime change): `delete_builtin` removes an index of a
  built-in array (a hole, as the runtime's array holes are represented),
  or throws where the runtime cannot represent a hole; the language side
  is PRF-020's (rows `writable-member-invariance`, `array-invariance`),
  which reject the assignment that makes the view.
- Upstream issue: SUB-2429 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `delete-builtin-element` (§12). The parity script waits for
  the issue's id (D-219): `tests/lowering/<n>_delete_of_an_arrays_element_through_an_object_view.ts`
  with the program above, `// result: true,3,false,undefined,-2-3`, and
  its ledger entry `<issue>	result	true,3,true,1,1-2-3	(nothing)`.

## I-226 — Upstream note: the back end's call stack is far shallower than JavaScript's

- Program (found by INT-046's review, round 1, 2026-11-20, through
  upstream's back end at `fe70ef28`): `function main(): number { const r
  = (n: number): number => (n <= 0 ? 0 : 1 + r(n - 1)); return r(2000);
  }`; and through a method of the global scope, `const r = (n: number):
  number => (n <= 0 ? 0 : [n].map((m: number) => r(m - 1))[0] + 1);
  return r(100);`, or 120 `map` closures nested in one another.
- JavaScript: `2000` and `100` (node runs some ten thousand frames).
- The back end: `call stack exhausted: wasm backtrace: …`. A closure
  that calls itself runs at depth 1,000 and fails at 2,000; a script
  function still runs at 4,000; through `map` (a host frame between
  each two closures) it runs at 90 and fails at 100. No program of the
  lowered subset is refused for it (D-190).
- Proposed fix (a runtime change): a call stack, for closures and for
  re-entry through the host's methods, at least as deep as JavaScript
  engines give (V8's default, about 10,000 frames of such a function),
  or a `RangeError` (JavaScript's "Maximum call stack size exceeded") at
  the limit, which a program can catch.
- Upstream issue: SUB-2430 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `call-depth` (§12). The parity script waits for the
  issue's id (D-219): `tests/lowering/<n>_deep_recursion_of_a_closure.ts`
  with the first program, `// result: 2000`, and its ledger entry
  `<issue>	throws	call stack exhausted	(nothing)`.

## I-227 — Upstream note: `BigInt.fromString` of a spread argument does not load

- Program (found by INT-044's review, round 1, 2026-11-20, through
  upstream's back end at `fe70ef28`): `function main(): string { const t:
  [string] = ["12"]; return String(BigInt.fromString(...t)); }`. Our tree
  is `IntrinsicCall BigIntFromString` of the read of position 0 of the
  array of the call's arguments (`call_spread_index_reads`, typed
  `string`; D-315).
- JavaScript: the call is `BigInt.fromString("12")` (the prelude's
  intrinsic; without the spread the back end gives `"12"`).
- The back end: the module does not load, `type mismatch: expected (ref
  null $type), found (ref null $type)`: its codegen of the intrinsic
  takes the argument as a `$string` (`StructGet`) without converting the
  read, which is in the erased slot of the array's `unknown` elements.
- Proposed fix (a runtime change): convert the intrinsic's argument to
  its parameter's slot (`emit_cast_to`), as a call's argument is.
- Upstream issue: SUB-2431 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `bigint-from-string-spread` (§12). The parity script
  waits for the issue's id (D-219):
  `tests/lowering/<n>_bigint_from_string_spread.ts` with the program,
  `// result: 12`, and its ledger entry `<issue>	throws	type mismatch	(nothing)`.

## I-228 — Upstream note: a rest function held at a type of as many fixed parameters is called unpacked

- Programs (found by INT-044's review, round 2, 2026-11-20, through
  upstream's back end at `fe70ef28`): `function k(a: number, ...r:
  number[]): number { return a + r.length * 100; } function apply(f: (a:
  number, b: number) => number): number { return f(1, 2); }
  apply(k)`; the tuple's form `function k4(a: number, ...args: [number])`
  at the same type; `const h: (a: number) => number = f` of an `f(...args:
  [number, string?])`, and `const g: (a: number) => number = (...r:
  number[]) => r.length; g(1)`.
- JavaScript: `101`, `121`, the tuple's count `1`, and `1`.
- The back end: `TypeError: type mismatch: expected unknown[], got
  number`, or `TypeError: Member is not callable`. Our tree holds the
  function's value at its own type, of the rest parameter, in a binding
  or a parameter of the fixed type, and calls that with `CallClosure` of
  its arguments, as any function value held at another type (D-315).
- Cause: `codegen/closure_coercions.rs::packs_rest_arguments` builds the
  adapter that packs the trailing arguments only when the parameter
  counts differ; at an equal count the rest closure is called with the
  argument unpacked.
- Proposed fix (a runtime change): build the packing adapter whenever the
  target's parameter at the rest's position is no rest parameter (or by
  the rest flags, not the counts).
- The same of the rest parameters INT-072 lowers (D-456; found by its
  behavior review, round 2): `function f(...xs: [number] | [string,
  string]): string` held as `const g: (a: number) => string = f`, `g(7)`
  (JavaScript `"17"`, the back end `TypeError: Member is not callable`),
  and `function f(...xs: number[] & { tag?: 1 })` held so, `g(1)`
  (JavaScript `"1"`, the back end `TypeError: type mismatch`); added to
  SUB-2432 in a comment (2026-11-26).
- Upstream issue: SUB-2432 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `rest-function-at-as-many-parameters` (§12). The parity
  script waits for the issue's id (D-219):
  `tests/lowering/<n>_rest_function_at_as_many_parameters.ts` with the
  first program (`// result: 101`) and its ledger entry `<issue>	throws
  TypeError: type mismatch: expected unknown[], got number	(nothing)`.
- More programs (INT-052, 2026-11-22, at `15a099b1`): a function of the
  global scope of a rest parameter read as a value is one too: `const l:
  (s: string) => void = console.log; l("x")` throws `TypeError: type
  mismatch: expected unknown[], got string` where JavaScript prints `x`.
  And a string argument is taken as the rest array itself, a wrong
  result with no error: `function once(f: (s: string) => void) {
  f("two"); } function logAll(...xs: unknown[]) { got = String(xs.length);
  } once(logAll)` gives `got === "3"` (the string's length) where
  JavaScript gives `"1"`; the closure's form `once((...xs: unknown[]) =>
  …)` too. Parity 487 keeps `console.log` at a type of a rest parameter
  for that reason.
  The same through a static a copy's `this` reaches below the checker's
  (INT-074's view, D-492; found by its behavior review, round 1): `class
  B { static k: (x: number) => number = (x) => x; static f(): number {
  return this.k(5); } } class D extends B { static k = (...a: number[]):
  number => a.length * 100 + (a[0] ?? 0); }`, `D.f()`: JavaScript `105`,
  the back end `TypeError: Member is not callable`; the tree holds the
  rest function at the base's type, as a `const` of that type does.
- Fixed upstream at `465e9495` (INT-091's re-pin, D-689): SUB-2432
  (submilli-runtime #473); parity
  `857_rest_function_at_as_many_parameters.ts` runs `2|1|1|A` with no
  ledger entry.

## I-229 — Upstream note: a closure of an object-typed parameter given an array fails reading its `length`

- Programs (found by INT-038, 2026-11-20, through upstream's back end at
  `fe70ef28`; the base `def931fa5` gives the same for the plain closure):
  `function main(): number { const f = (x: { length: number }): number =>
  x.length; return f([1, 2]); }`, and the generic closure `const g = <T
  extends { length: number }>(x: T): number => x.length; g([3, 4])`.
- JavaScript: `2` for each.
- The back end: `TypeError: type mismatch: expected { length: number },
  got array` (`… expected T_1 & { length: number } …` for the generic
  one). Our tree reads `x.length` by its value's tag (a `typeof` test for
  a string's `String#length`, a field of the object type otherwise,
  INT-030), the same tree as the function `function g(x: { length:
  number }): number { return x.length; }` at the top level, which runs
  (`2`): only the closure fails, so the back end treats a closure's
  object-typed parameter holding an array unlike a function's.
- Proposed fix (a runtime change): give a closure's parameter the
  representation a function's parameter of the same type has (no cast of
  an array to the object's struct at the closure's boundary), or read
  the field of an array through its `length`.
- Upstream issue: SUB-2433 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `closure-object-parameter-array` (§12). The parity script
  waits for the issue's id (D-219):
  `tests/lowering/<n>_closure_of_an_object_type_given_an_array.ts` with
  the two programs (`// result: 2`) and its ledger entry `<issue>	throws
  TypeError: type mismatch: expected { length: number }, got array
  (nothing)`.
- The same test at a checked cast (INT-023, found by its behavior review,
  round 1): a string, an array, a `RegExp` and a function cast from
  `unknown` to an object type whose members they have (`(u as { length:
  number }).length` of `"abc"`: JavaScript `3`, and TypeScript lets each
  be one) throw `TypeError: type mismatch: expected { length: number },
  got string`: the back end's test of an object type admits only objects.
  A proven cast of a match array to an object type of its fields
  (`(/b/.exec("abc")! as { index: number }).index`, JavaScript `1`, a
  `Cast` of no check) throws `… expected { index: number }, got array`
  too (round 2). Parity `553_casts_of_values_at_object_types.ts`, in the ledger under
  SUB-2433 (to be confirmed as the same root when the issue is worked;
  otherwise a new issue). INT-009 found the cast case's first failure ours
  (I-673): the engine's own front end tests an object type by an
  interface test with carriers, and the same script passes its string,
  array and `RegExp` checks there.
- The same test across packages (INT-007, D-722): a package's generic
  function bounded by an object type with `length` (`export function
  longest<T extends { length: number }>(a: T, b: T): T`) called by a
  script with arrays (`longest([1], [2, 3]).length`): JavaScript `2`; the
  back end throws `TypeError: type mismatch: expected T & { length:
  number }, got array`. Parity case
  `packages/modules/generic_bound_given_an_array`, in the ledger under
  SUB-2433; called with strings, the same function runs (case
  `generics_across_modules`).
- Resolved by INT-142 (D-789): every program above was ours (I-673), not
  the back end's. The lowering tested an object type by its shape, which
  the back end admits objects alone to; with the object type's interface
  test and its carriers (D-784) the closure, the generic closure, the
  package case and `553`'s string, array, `RegExp` and function checks run
  as JavaScript does. The package case and its ledger entry are gone; the
  closures are parity `981_closure_of_an_object_type_given_an_array.ts`;
  `553`'s one remaining failure, its match array, is I-307's (SUB-2466).
  SUB-2433: commented 2026-12-09 (the root was this compiler's lowering; close it).

## I-230 — Upstream note: an instantiated generic function is no longer `===` to itself

- Program (found by INT-038's review, round 2, 2026-11-20, through
  upstream's back end at `fe70ef28`): `function id<T>(x: T): T { return
  x; } const g: (x: number) => number = id; const h: (x: number) => number
  = id;` then `g === id`, `g === h`; and a generic closure `f` held at
  `const k: (x: number) => number = f`, then `k === f`.
- JavaScript: each `true` (a conversion is no new value).
- The back end: each `false`. Our tree is upstream's form, an
  `InstantiateFunction` of the value at its type arguments (§14.2), which
  the back end builds as a copy of the closure with the descriptors bound
  (`codegen::generic_binding::emit_instantiation`), a new reference.
- Proposed fix (a runtime change): compare a function value by the closure
  it was instantiated from (the copy keeps its source, and `===` of two
  functions compares their sources), or bind the descriptors without a
  copy where identity is read.
- Upstream issue: SUB-2406 (filed 2026-11-22, the Submilli team's `interpreter` project, its reified-generics design covers it).
  Records: row `instantiated-function-identity` (§12). The parity script
  waits for the issue's id (D-219):
  `tests/lowering/<n>_instantiated_function_identity.ts` with the program
  (`// result: 1111`, of `r += 1`, `10`, `100`, `1000` for `g === id`, `g
  === h`, `f === id` and `k === f`) and its ledger entry `<issue>	result
  100	(nothing)`.

## I-231 — Two contextual generic closures share their type parameters

- Program (found by INT-038's review, round 3, 2026-11-20): `function
  id<T>(x: T): T { return x; } function main(): number { const a: typeof
  id = (x) => { const b: typeof id = (y) => x; const s: string = b("s");
  return s.length === undefined ? x : x; }; return a(3); }`.
- TypeScript (`tsc --strict`): no error; JavaScript: `3`. A
  context-sensitive literal takes its generic contextual signature's type
  parameters themselves (`assignContextualParameterTypes`), so `a`'s and
  `b`'s `T` are one checker type, and `b` may return `a`'s `x` as its own
  `T`: `s` is typed `string` and holds `3` (an unsoundness of TypeScript).
- Ours: each closure is written by its own names (`T_2`, `T_4`, D-323),
  `b`'s result of `T_4` holds a value of `T_2`, and the back end throws
  `TypeError: Member is not callable`. The tree is TypeScript's typing,
  which no value of the program's types meets.
- Record: row `shared-contextual-type-parameters` (`Proposed`, rule 4):
  reject such a read in `submilli` mode; until the operator decides,
  TypeScript's acceptance stays.
- Owner: the operator's decision on the row (O-143, D-381), then PRF-017 (D-886).
- Fixed in PRF-017 (D-899): STC0073 at `x` in `b`'s body (row
  `shared-contextual-type-parameters`, `generic_rules.rs`); the lowering's
  failure "a closure does not list the type parameters in scope" of a
  generic closure nested in a literal that shares its function's type
  parameters is fixed with it (D-901).

## I-234 — The rule of row `generic-value-conversions` leaves a pair past its walk's bounds unreported

- Program (found by INT-048's review, round 2, 2026-11-21): a `number[]`
  nested deeper than 64 levels of `{ a: … }`, held at the same nesting
  with `{ map(f: (x: number) => number): number[] }` at its bottom, then
  `w.a.….map((x) => x + 1)`.
- TypeScript (`tsc --strict`): no error; JavaScript: the mapped array.
  The array's generic `map<U>` is held where a plain `map` is received
  (row `generic-value-conversions`' G1), which STC0036 reports at two
  levels.
- Ours: past the walk's 64 levels (or its program budget of 2^20 pairs,
  D-326) the pair is not reported, and the program compiles and runs: a
  prelude method's type argument is unobservable at the pin (the host's
  `map` ignores `U`), so the run gives JavaScript's result. A script's
  generic function at such a depth, which INT-049 writes inside other
  types, is refused where it flows ("a value of the type `…` used as
  `…`", `generic_values::check_nested_generic_flow`): the lowering asks
  the rule's walk of the flow and refuses one it could not decide
  (D-330; tests `a_flow_deeper_than_the_rules_walk_is_refused_not_passed`,
  `a_flow_of_an_interface_that_holds_a_generic_function_is_read_past_the_rules_walk`).
- Undecided flows the lowering refuses (D-330): past the rule's walk a
  flow is refused whatever its generic functions' positions, so a value
  held at a slot of the same generic member 70 levels down is refused
  too (TypeScript accepts it; the base refused its type). Plain data
  nested that deep (no function type anywhere) lowers: the walk of what a
  type holds goes to the type nesting limit (INT-049's review, round 12,
  found it refused when that walk stopped at 64 levels).
- Owner: INT-047 (erased instances make the row's forms run, so the
  bound decides nothing then, and the lowering's refusal goes with it).

## I-235 — Upstream note: a call through a generic call signature of a closure drops its type arguments

- Program (found by INT-049, 2026-11-21, through upstream's back end at
  `fe70ef28`): `import { get, set } from "submilli:session"; interface G
  { <T>(key: string): T | undefined; } function pick(x: G): number {
  return x<number>("n") ?? -1; } function main(): number { set("n", 4);
  return pick(<T,>(key: string): T | undefined => get<T>(key)); }`.
- JavaScript (TypeScript accepts it): `4`; the call passes `T = number`,
  which `session.get<number>` reads the stored `4` at.
- Ours: the closure is held at `G` as it is (its type parameters are the
  signature's by position, D-328), and the call is `GenericMethodCall {
  member: CallSignature, type_args: [number] }`, the contract's call
  through a generic call signature. The back end throws `TypeError:
  session.get("n"): the stored value does not match \`a type argument its
  caller could not pass\``: `emit_call_signature_on_stack`
  (`codegen/function_emitter/expr.rs`, the `MemberKey::Call` branch of a
  `GenericMethodCall`) calls the value's closure without
  `generic_binding::emit_rebind`, which a `CallClosure` and a method
  value's call do.
- Proposed fix (a runtime change): rebind the closure's generic
  environment with the call's type arguments in the call-signature path,
  as `emit_closure_call` does.
- Upstream issue: SUB-2434 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `call-signature-type-arguments` (§12). The parity script
  waits for the issue's id (D-219): `tests/lowering/<n>_call_signature_type_argument.ts`
  with the program above, `// result: 4`, and its ledger entry `<issue>
  throws	TypeError: session.get("n"): the stored value does not match
  \`a type argument its caller could not pass\`	(nothing)`.

## I-236 — A generic property of an object literal under `satisfies` would be converted at the `satisfies` type

- **Fixed (INT-023, D-399).** `satisfies` is its operand, and the
  generic flows already read a value under it as flowing where the
  `satisfies` does (`generic_conversions::slot_type`, `flow_place`): the
  property keeps the generic function, and `o.f<number>("s")` passes `T =
  number` (parity `549_satisfies.ts`).

- Program (found by INT-049, 2026-11-21): `const o = { f: load }
  satisfies { f: (k: string) => string | undefined }; o.f<string>("s")`
  of a `load<T>(key: string): T | undefined`.
- TypeScript (`tsc --strict`): no error; `o`'s type is the literal's, `{
  f: <T>(key: string) => T | undefined }`, so the call passes `T =
  string` (the `satisfies` relates the literal to its type and converts
  nothing).
- Ours: refused, "a `SatisfiesExpression`" (INT-023). Once INT-023
  lowers `satisfies`, the property's slot is its contextual type, the
  `satisfies` type's member (`generic_conversions::slot_type`), so INT-038
  would instantiate it there (at `T = string` here by chance, at the
  member's type in general) where `o` holds the generic function: a
  property of a literal under `satisfies` flows where the literal does,
  as the literal's own field.
- Owner: INT-023 (`satisfies`), with `slot_type`.


## I-237 — Upstream note: `in` on a function value throws

- Program (found by INT-049's review, round 1, 2026-11-21, through
  upstream's back end at `fe70ef28`): `interface H { (key: string): number
  | undefined; } function loadN(key: string): number | undefined { return
  key.length; } function main(): number { const g: H = loadN; const u: H |
  { z: number } = g; return "z" in u ? 1 : 2; }`; the same with a plain
  function type (`((k: string) => number) | { z: number }`) and, since
  INT-049 lowers it, a generic one.
- JavaScript (TypeScript accepts it): `2`; `"z" in f` of a function is
  `false`.
- Ours: the tree is the contract's `Binary { op: In }` of the value; the
  back end throws `TypeError: property receiver must be an object`. The
  base gives the same for the plain forms.
- Proposed fix (a runtime change): `in` takes a function (a closure) as
  an object of no such property, as JavaScript does.
- Upstream issue: SUB-2435 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `in-function-value` (§12). The parity script waits for the
  issue's id (D-219): `tests/lowering/<n>_in_a_function_value.ts` with
  the program above, `// result: 2`, and its ledger entry `<issue>
  throws	TypeError: property receiver must be an object	(nothing)`.

## I-238 — The rule's walk relates a value at a union to the union's first member it fits

- Program (found by INT-049's review, round 1, 2026-11-21; the base gives
  the same): `function load<T>(key: string): T | undefined { return
  undefined; } type L = <T>(key: string) => T | undefined; type P = (key:
  string) => number | undefined; function main(): number { const box: {
  f: L } = { f: load }; const u: { f: P } | { f: L } = box; return "f" in
  u ? 1 : 0; }`.
- TypeScript (`tsc --strict`): no error; `box` fits `{ f: L }` as it is.
- Ours: STC0036 (G1): `generic_conversions::pairs` relates a value
  received by a union to the first member it is assignable to
  (`typeRelatedToSomeType`'s order), here `{ f: P }`, though D-326 holds
  that the union's order is no fact of the program (`conversion_at`
  passes a value every fitting member of which takes it as it is).
- Owner: INT-047 (which runs such a value as an erased instance, so no
  member decides), or the rule's walk reading every member the value
  fits (one that takes it as it is passing it) first.

## I-239 — STC0036's G1 message names its two types the other way round where the generic function is in a parameter

- Program (found by INT-049's review, round 2, 2026-11-21; the base gives
  the same text): `type L = <U>(k: string) => U | undefined; type P = (k:
  string) => number | undefined; function load<T>(k: string): T |
  undefined { return undefined; } function main(): number { [load].forEach((f: P) =>
  {}); return 0; }`, or `const s: <T>(g: L, t: T) => number = (g: P, t:
  unknown) => 0;`.
- TypeScript (`tsc --strict`): no error. Row `generic-value-conversions`
  rejects it rightly (G1: the slot passes a generic function that the
  value's function receives as `P`).
- Ours: "a value of the type `(g: P, …) => …` … holds the generic
  function type `L` where `…` holds `P`": it is the slot that holds `L`
  and the value that receives it as `P`; the first repair ("hold there a
  function of the type `P` …") does not apply, the one that does is to
  declare the value's parameter with the generic type.
- Owner: INT-047 (which removes the rule), or a fix of the rule's
  messages first (the walk knows the direction of each pair: a pair
  under a parameter is the other way round).

## I-240 — `slot_type` of each argument of a call is linear in the call's arguments

- Program (found by INT-049's review, round 4, 2026-11-21; the base has
  it): `f(p, p, …)` of `function f(...fs: Array<(x: number) => number>)`
  with 10,000 to 40,000 arguments: 0.27 s, 0.93 s, 3.85 s at the base
  (0.54 s, 1.90 s, 8.05 s on INT-049's candidate, whose lowering asks it
  of each argument holding a function too).
- The cause: `generic_conversions::slot_type` asks the checker's
  `getContextualType` of each argument, which finds the argument's index
  by a search of the call's arguments (`indexOf`, the pin's own), so a
  call of n arguments costs n² there.
- TypeScript (`tsc`): the same search (`getContextualTypeForArgument`'s
  `indexOf`), quadratic too; no wrong result.
- Owner: HRD-002 (the lowering's work bounds), with a per-call index.

## I-241 — STC0036 (G2) rejects an array of arrays given to a readonly array of readonly arrays three levels deep

- Program (found by INT-049's review, round 6, 2026-11-21; the base gives
  the same): `function f(a: number[][][]): number { const r: readonly
  (readonly (readonly number[])[])[] = a; return 0; }`. Two levels
  (`number[][]` to `readonly (readonly number[])[]`) pass. A tuple at a
  readonly array one level deep gives the same: `type Recursive<Id> = {
  id: Id; children: readonly Recursive<Id>[] }; function main(): number {
  const items: readonly [{ readonly id: "a"; readonly children: readonly
  [] }] = [{ id: "a", children: [] }]; const r: readonly
  Recursive<"a">[] = items; return r.length; }` (the base too); the
  corpus case `inferFromNestedSameShapeTuple.ts` meets it through
  `getIds(items)` and the `satisfies` operand, which INT-049 reads.
- New rejections relative to the base (INT-049's review, round 10): since
  D-335 a type parameter is read through its bound where the bound holds
  a generic function, and an array's bound holds the prelude array's
  generic methods, so the same false G2 reaches generic calls the base
  accepted: `function total<X extends readonly (readonly (readonly
  number[])[])[]>(x: X): number { return x.length; }` called as
  `total(m)` with `m: number[][][]`; `cells(h)` of `function cells<G
  extends readonly (readonly (readonly string[])[])[]>(g: G)` with `h:
  string[][][]`; and the tuple program above through `function
  getIds<T extends readonly Recursive<"a">[]>(items: T)`. Two levels, and
  a tuple at a simpler bound, pass. TypeScript accepts each.
- TypeScript (`tsc --strict`): no error; an array is assignable to a
  readonly array of an assignable element.
- Ours: STC0036 (G2) at `a`: "the generic function type `<U>(callback:
  (arg0: number | readonly number[], …) => U[]) => U[]` is used as the
  generic function type `<U>(callback: (arg0: number | number[], …) …`":
  the rule's walk pairs the two arrays' `flatMap` members (generic
  methods of the instantiated `Array` and `ReadonlyArray`), whose
  signatures differ only in instantiations of the same declaration
  pair, and calls them two different generic functions (at three
  levels only; the exact step where the walk leaves the arrays' type
  arguments for their members is not yet traced).
- Owner: INT-047 (which runs such values as erased instances, so the
  rule goes), or the walk pairing two instantiations of the global
  scope's array types by their type arguments at any depth (the
  `ReadonlyArray`/`Array` pair as one reference) first.

## I-242 — Each deep flow the lowering refuses as undecided costs its question's whole budget

- Program (found by INT-049's review, round 7, 2026-11-21): interfaces
  `A0 … A69` and `B0 … B69` of two members per level (`m0`, `m1`, the
  last `A69 { f: <T>(x: T) => T }`, `B69 { f: (x: number) => number }`),
  and n functions `function fK(x: A0 & { wK: 1 }): number { const y: B0
  = x; return 0; }`: 50 flows 3.8 s, 200 flows 13 s, each refused.
- The cause: the lowering's question about each flow walks until its
  budget (`FLOW_BUDGET`, 2^18 pairs, D-332) is spent, and a cut walk is
  not memoized as clean; the work is bounded per flow (linear in the
  flows) but its constant is some 65 ms. Accepted programs are not
  affected (a complete walk is memoized).
- TypeScript (`tsc --strict`): accepts it (its relation memoizes the
  pairs, and deep nesting is `Maybe`).
- Owner: HRD-002 (the lowering's work bounds: a program-wide cap on
  undecided questions, after which each is refused unwalked), or INT-047,
  which removes the defence.

## I-243 — A generic value spread from an array literal into an array literal is refused by the defence

- Program (found by INT-049's review, round 9, 2026-11-21): `function
  id<T>(x: T): T { return x; } function main(): number { const u: ((x:
  number) => number)[] = [...[id]]; return u[0](3); }` (and
  `[...[...[id]]]`).
- TypeScript (`tsc --strict`): no error; JavaScript gives 3.
- Ours: STC0025, "this compiler cannot lower a value of the type `(<T>(x:
  T) => T)[]` used as `((x: number) => number)[]`" (INT-049's defence):
  the inner literal is of the generic element's type, and its spread
  flows to the outer literal's contextual type; neither the rule (its
  G1 would reject it, row `generic-value-conversions`) nor the
  conversion of `id` at its root reaches the spread's element. It does
  not run wrongly. The base refused the type.
- Since D-339 (the fail-safe default, 2026-11-21) the same holds of a
  tuple literal spread as arguments, `rest(...[id])` of `rest(...ps: ((x:
  number) => number)[])` (TypeScript: no error, JavaScript gives each
  call's result): refused, "a value of the type `[<T>(x: T) => T]` used as
  `(x: number) => number`"; on D-338's candidate it lowered and ran with
  no type arguments. Of a nested generic member (`[...[a]]`, `rest(...[a])`
  of an `a: A0`, `A0 { f: <T>… }`, at a plain member) refused alike; at a
  slot of the same generic member each lowers (parity
  `451_fail_safe_flows.ts`).
- Owner: INT-047 (generic values as erased instances), or the conversion
  of an element of an inner literal at the outer literal's element type.

## I-244 — A generic value through `unknown` and back through a type predicate runs with no type arguments

- Program (found by INT-049's review, round 12, 2026-11-21; the base gives
  the same): `import { get, set } from "submilli:session"; function
  load<T>(key: string): T | undefined { return get<T>(key); } type P =
  (key: string) => number | undefined; function isP(u: unknown): u is P {
  return true; } function main(): number { set("s", 5); const u: unknown
  = load; if (isP(u)) { return u("s") ?? -100; } return -1; }`.
- TypeScript (`tsc --strict`): no error; JavaScript gives 5.
- Ours: it lowers; the value flows to `unknown` as it is and is called
  through the predicate's narrowing as a `P`, with no type arguments:
  upstream's back end gives `TypeError: session.get("s"): the stored
  value does not match 'a type argument its caller could not pass'`.
  Since INT-049 the nested form (a `P0 { f: <T>… }` through `unknown` to
  `Q0 { f: (key: string) => … }`) does the same. Row
  `generic-value-conversions`' forms cover a generic function received
  as a plain one; a flow through `unknown` and a narrowing is none of its
  forms.
- Not changed by D-339 (the fail-safe default): the flow into `unknown`
  is one the lowering recognizes (the value is held at a type of no
  function type), and the call through the narrowing is the contract's
  stated route to poisoned type arguments (`Type::Function`: "reached
  anyway (through `unknown`), its type parameters are poisoned").
- Since INT-056 a thrown value is held so too, at the catch variable's
  `unknown` (`throw load;` … `catch (u) { if (isP(u)) … }`), the same
  route.
- Owner: INT-047 (erased instances run such a call as JavaScript does).

## I-245 — Upstream note: `JSON.stringify` does not call a value's `toJSON`

- Program (found by INT-049's review, round 14, 2026-11-21, through
  upstream's back end at `fe70ef28`): `function pstr(): string { return
  "abc"; } function main(): number { const o = { toJSON: pstr }; return
  JSON.stringify(o).length; }`.
- JavaScript (TypeScript accepts it): `5` (`"abc"`, `JSON.stringify`
  calls `toJSON`, `SerializeJSONProperty`).
- Ours: the tree is the contract's call of the prelude's
  `JSON.stringify`; the back end serializes the object's fields, `{}`,
  and gives `2`.
- Proposed fix (a runtime change): `JSON.stringify` calls a value's
  `toJSON` member where it has one, as JavaScript does.
- Upstream issue: SUB-2423 (filed 2026-11-21, the Submilli team's
  `interpreter` project; upstream's own hook is `toJson`, with `(): string`
  appended as raw JSON text, so the fix is JavaScript's `toJSON(key)`, its
  result serialized). The parity script and its ledger entry are the next
  row's in this area.
  Records: row `json-to-json` (§12). The parity script waits for the
  issue's id (D-219): `tests/lowering/<n>_json_stringify_to_json.ts` with
  the program above, `// result: 5`, and its ledger entry `<issue>
  result	2	(nothing)`.

## I-246 — A type of a generic member the runtime calls on its own is refused

- Program (found by INT-049's review, round 14, 2026-11-21): `function
  gstr<T>(): string { return "abc"; } function main(): number { const o =
  { toString: gstr }; return `${o}`.length; }` (and `valueOf` at `+o`,
  `String(o)`, `[o].join()`, `console.log(o)`; `toLocaleString`,
  `toJSON`; an object of a string index signature, or a `Record<string,
  …>`, of a generic function type, which may hold such a member stored at
  run time: `r["toString"] = gstr; String(r)`, found by round 14's fix
  check; a number's index signature holds no such name and lowers).
- TypeScript (`tsc --strict`): no error; JavaScript gives 3.
- Ours: STC0025, "the type `{ toString: <T>() => string; }`": JavaScript's
  `ToPrimitive` and `ToString` (and the host's formatting) call such a
  member with no type arguments from any place the value reaches, so the
  lowering refuses the type itself, as the base did (D-339; on round 13's
  candidate each program lowered and ran with no type arguments). A
  plain `toString` beside a generic member lowers and runs (parity
  `452_plain_to_string_beside_a_generic_member.ts`).
- Owner: INT-047 (erased instances run such a call as JavaScript does).


## I-248 — Upstream note: a function of a trailing optional parameter held at a type of fewer parameters fails its call

- Programs (found by INT-045's review, round 1, 2026-11-21, through
  upstream's back end at `15a099b1`): `function call(f: (s: number) =>
  string): string { return f(1); } const g: (s: number, n?: number) =>
  string = (s, n) => "x"; call(g)`; a dispatched field of a union whose
  members are `(s: readonly string[]) => string` and `(s: readonly
  string[], n?: number) => string`, holding the latter: `v.f(["x"])`, and
  the same as a tagged template, `` v.f`x` `` (the base has the call's
  form; with `number` parameters the dispatched form runs).
- JavaScript: `"x"` (the extra parameter is `undefined`).
- The back end: `cast failure` (the plain form) and `TypeError: type
  mismatch: expected (arg0: readonly string[]) => string, got function`
  (the dispatched form). Our tree holds the closure at its own type,
  `(arg0: number, arg1?: number) => string`, passed to the parameter of
  the fewer-parameter type, or cast with no check to the union's
  signature (`cast_up_to_union_signature`), as TypeScript relates the
  types (a trailing optional parameter is assignable away).
- Proposed fix (a runtime change): the closure coercion between function
  types that differ by trailing optional parameters (an adapter that
  passes `undefined` for them, or a function-type check that admits
  them), in the family of SUB-1828's adapters (I-219) and I-228's.
- Upstream issue: SUB-2436 (filed 2026-11-22, the Submilli team's `interpreter` project).
  Records: row `optional-function-at-fewer-parameters` (§12). The parity
  script waits for the issue's id (D-219):
  `tests/lowering/<n>_optional_function_at_fewer_parameters.ts` with the
  first program (`// result: x`) and its ledger entry `<issue>	throws
  cast failure	(nothing)`.
- Fixed upstream at `465e9495` (INT-091's re-pin, D-689): SUB-2436
  (submilli-runtime #473); parity
  `858_optional_function_at_fewer_parameters.ts` runs
  `xundefined|yundefined`.

## I-252 — I-212's failed call under a suppression directive is an internal failure

- Program (found by INT-050's review, round 2, 2026-11-21): I-212's
  `fn6({ x: null }, y => { }, { x: "" })` of a `fn6<T extends { x:
  string }>(n: T, fun: (x: T) => void, n2: T)`, the call under `//
  @ts-ignore` (or `// @ts-expect-error`).
- TypeScript: no error shown; JavaScript runs `fn6`.
- Ours (with `test-support`, the records' audit): "internal compiler
  failure during Infer: lowering: the record of the expression at …
  is of another check than its operand's at …": the directive hides the
  error that tells the lowering the call matched no signature
  (`matched_no_signature`, INT-050's elaboration test), so the call is
  lowered from records of two checks; the base has it too. Without the
  directive the checker's error alone (INT-050).
- Owner: PRF-002 (row `suppression-directives`: a suppression
  suppresses nothing in `submilli` mode, so the error shows and covers
  the call), or a checker query that tells a failed resolution.
- More programs (found by INT-076's rust review, round 3, 2026-11-28, each
  under directives; the base gives the same): the pin's `genericReduce.ts`,
  `typeArgInferenceWithNull.ts` and
  `genericCallWithObjectTypeArgsAndConstraints2.ts` with `// @ts-ignore`
  above every line: "the record of the expression … is of another check
  than its operand's".
- Done by PRF-002 (D-873): the failed call's error is reported, which
  covers the call (a placeholder), so no internal failure. Test:
  `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-254 — A callee of a generic intersection whose constraint's one call signature is generic is refused

- Program (found by INT-050's review, round 3, 2026-11-21): `function
  k<F extends (<U>(x: U) => U) & { tag?: 1 }>(g: F & {}): string { return
  g("a"); }`.
- TypeScript: accepted; JavaScript `"a"` for an identity function.
- Ours: STC0025 "a call of a value of type `F & {}`":
  `callees::intersection_callee_view` views a generic intersection's
  callee through its constraint where that lowers to a function type, or
  through the function type of its one call signature, which a generic
  signature has none of (`lower_signature_type`). `g!(3)` of an `F
  extends (<U>(x: U) => U) | undefined` lowers (the constraint is the
  generic function type).
- Owner: INT-053 (D-350; INT-039 before) (functions as objects, beside I-249): the view by a
  generic function type of the signature, called at the call's type
  arguments.
- Done by INT-053 (D-355): `callees::intersection_callee_view` views
  the callee by the generic function type of the constraint's one call
  signature, called at the call's type arguments (parity
  `496_intersection_callees.ts`).

## I-255 — A generic and a plain function reduced away where a reference narrows is refused

- Programs (found by INT-050's review, round 4, 2026-11-21), with
  `function load<T>(key: string): T | undefined` and `function plain(key:
  string): number | undefined`: `const r: typeof load | typeof plain = c ?
  load : plain`, `r = c ? load : plain`, `o.f = c ? load : plain`, `const
  r: … = m ?? plain`, `(l ??= load)` of an `l` of the inline union, `{
  f: c ? load : plain }` (an object literal keeps the checker's field
  type), a closure's `return c ? load : plain` of an inferred return
  type, and an array literal `[load, plain]` at an object literal's
  property (INT-050's review, round 5).
- TypeScript: accepted; JavaScript calls the function the value holds
  (`r("s")` reads the stored value through `load`).
- Ours: STC0025 "a conditional of the type `(arg0: string) => number |
  undefined`" (and "the operator `??`/`??=` of the type …", D-344):
  TypeScript types the expression as the plain function type it reduces
  `load` into, and narrows the reference by that, so `r("s")` is a call
  of a plain function; holding `load` as it is would run it with no type
  arguments, and converting it (`InstantiateFunction`) would lose its
  identity (I-230). As an argument, a value returned from a function of
  a written return type or an array literal's element it lowers (parity
  466, 470).
- Owner: INT-047 (a generic value run as an erased instance, which needs
  no type arguments where the checker's reads drop them).

## I-256 — A generic callee's declared slot spliced in a caller of a type parameter of the same name

- Programs (found by INT-050's review, round 6, 2026-11-21), with a
  package's `generic<T>(xs: T[] = [])` (and, at the base, any generic
  call's packed rest arguments, `count<T>(...items: T[])`): `function
  w<T>(x: T): number { return d.generic<string>(); }`.
- TypeScript: accepted; JavaScript passes `[]`.
- Ours: the spliced `[]: T[]` (and the packed `[…]: T[]`) is of the
  callee's declared slot (upstream's `fill_omitted_defaults` and
  `pack_rest_tail`), whose `T` the caller's tree names as its own type
  parameter; the validator's slot check (`is_generic_default`) admits it
  as an ordinary argument there. Whether the back end reads the slot by
  the callee's or the caller's binding of `T` is not tested.
- Owner: INT-047 (generic values and erased instances at the back end),
  with a run of each form; until then the convention is the base's.

## I-257 — A generic value passed to a member of a union is refused

- Programs (found by INT-050's review, round 8, 2026-11-21; the base ran
  them poisoned), with `function load<T>(key: string): T | undefined {
  return get<T>(key); }`, `function plain(key: string): number |
  undefined`, `function a(f: typeof load | typeof plain)` and `function
  b(f: typeof plain)`: `k(load)` of a `k: typeof a | typeof b` holding
  `b`, and `o.f = load` of an `o: { f: typeof load | typeof plain } | {
  f: typeof plain }` holding a `{ f: typeof plain }`.
- TypeScript: accepted; JavaScript calls `load` from `b` (`b`'s `f("s")`
  reads the stored value).
- Ours: STC0025 "a value of the type `<T>(key: string) => T | undefined`,
  which may hold a generic function, passed to a member of a union": the
  call goes through the union signature, whose parameter takes `load` as
  it is, but the member held may take a plain function type there (the
  base ran `load` with no type arguments: `session.get` failed). A
  conversion at the union signature (`InstantiateFunction`) lowers.
- Also refused (INT-050's review, round 9; minor over-refusals the
  fail-safe reading makes, TypeScript accepts them and the base ran them
  right): a value of a type parameter's type, or that holds one, at such a
  place where every member's slot is that type, `u(t)` of a `u: ((x: T)
  => number) | ((x: T) => string)`, `u(ts)` of a `ts: T[]`, `o.p = t` of
  an `o: A<T> | B<T>` whose members' `p` are `T`; and a call of a union
  with a member of a type parameter bounded by a generic function type
  (`f("n")` of an `f: F | P`, `F extends <T>(key: string) => T |
  undefined`, which the base ran with no type arguments), or of another
  type built from one (an indexed access `O["f"]`, a conditional type;
  review round 10).
- Owner: INT-047 (a generic value run as an erased instance, which needs
  no type arguments).
- So is a value of a type parameter's type passed to a call of a union of
  `StringConstructor` and a function type (`vcMixed(!!b)(({ v: a }).v)` of
  an `a: T`, `vcMixed(c: boolean): StringConstructor | ((v: unknown) =>
  string)`), which INT-097's long seed of the causes fuzz meets
  (`CAUSES_FUZZ=6000 CAUSES_FUZZ_SEED=9097`, 2026-12-01; the base refuses
  it too): the fuzz's one refused script, not INT-097's. INT-111's seed
  (`CAUSES_FUZZ_SEED=9113`, 2026-12-02; the base refuses it too) meets the
  same through `vcPick(!!z)(({ w: h.c, v: h.a }).v)` of a union of two
  function types (`String(vcPick(true)(a))` of an `a: T` alone shows it).
  INT-146's seed (`CAUSES_FUZZ=20000 CAUSES_FUZZ_SEED=146`, 2026-12-10)
  meets `vcMixed(!!(g1))(a)` of an `a: T`, its one refused script, in a
  program with no `?.` (INT-146 changes only `?.`).

## I-259 — STC0036's bound text names a union bound whose generic member takes type arguments

- Program (found by INT-050's review, round 13, 2026-11-21): `function
  call<F extends L | P>(f: F)` called `call<typeof load | typeof
  plain>(load)`, `L` a generic and `P` a plain function type.
- Ours: "… is used as `F`, whose bound `L | P` takes no type arguments",
  though `L` does: the rejection prints the declared bound, where the
  member that receives the value is `P`.
- Owner: DIA-004 (the repairs of the STC diagnostics): name the plain
  member, as the nested rejections do.

## I-260 — A call at a contextual generic type an outer inference instantiates gives an extra STC0025

- Program (found by INT-051's review, round 2, 2026-11-22; the base has
  it): `function lift<A, B, C>(f: (a: A, b: B) => C): (a: A, b: B) => C`,
  `function first<T, S>(t: T, s: S): T`, `function app<R>(f: <U>(u: U, r:
  R) => U, r: R): R`, then `app(lift(first), 1)`.
- TypeScript: TS2345 ("Two different types with this name exist").
- Ours: TS2345 and STC0025 "this compiler cannot lower the type `(a: U,
  b: number) => U`": the contextual generic signature is the outer
  inference's instance, whose `U` is a clone of the one
  `get_contextual_type` gives, so `free_contextual_type` does not see the
  call's type arguments name it, and the lowering refuses the type
  (INT-026: an error covers what the lowering refuses for its facts only
  inside it). TypeScript rejects every such program; only the extra
  diagnostic shows.
- Owner: INT-047, with the held calls of row
  `generic-value-conversions` (the reading of a contextual signature's
  type parameters through an outer mapper).

## I-261 — A conditional callee nested in a comma branch is rejected as held

- Program (found by INT-051's review, round 3, 2026-11-22): `(flag ?
  pipe(id) : (tick(), flag ? pipe(id) : pipe(id)))(1)` of `pipe<A,
  B>(f: (a: A) => B): (a: A) => B` and `id<T>(x: T): T`.
- TypeScript: accepted; JavaScript `1`.
- Ours: STC0036 "a call whose generic result `<T>(a: T) => T` TypeScript
  infers from a generic argument is held as a value" at the inner calls:
  a conditional callee's branches are read through parentheses only
  (`generic_conversions::conditional_callee`, `has_higher_order_branch`),
  so the comma is one branch, of a generic value, and the conditional in
  it gets no instance. A branch that is a higher-order call through a `!`
  or a comma (`(flag ? (tick(), pipe(id)) : pipe(id))(3)`, `(flag ?
  pipe(id)! : pipe(id)!)(3)`) is called at once (parity 479).
- Owner: INT-047 (the forms of row `generic-value-conversions`): read a
  conditional callee's branches through a `!` and a comma, with the
  wrapper's own type retyped as the branch's instance.

## I-262 — `super` in an object literal's method is refused by phrases of other owners

- Program (found by INT-039's review, round 1, 2026-11-22; reachable since
  INT-039 lowers an object literal's methods): `function main(): string {
  const o = { m(): string { return super.toString(); } }; return o.m(); }`,
  and `super.x` read in such a method.
- TypeScript: accepted (`tsc --strict`); JavaScript reads `super` as the
  literal's prototype (`Object.prototype`): `[object Object]`.
- Ours: STC0025 "a call of a callee that is not a name" (a defence of
  other owners) and "the member `super.x` of an object type": the contract
  has `SuperMethodCall` for a class's parent only, no form of an object
  literal's home object.
- Owner: INT-063 (D-412; was INT-024) (classes and `super`), which decides the form (a call of
  `Object.prototype`'s member through the receiver, or a contract
  proposal) and gives the refusal a phrase of its own until then.

## I-265 — A written function type with a `this` parameter that is not first lowers under a suppression directive

- Program (found by INT-039's review, round 3, 2026-11-22): `// @ts-ignore`
  before `type F = (a: number, this: void) => number;`, `F` a parameter's
  type.
- TypeScript: TS2680 ("A 'this' parameter must be the first parameter"),
  which the directive hides.
- Ours: no diagnostic; the checker's signature has no `this` parameter
  (it takes only the first), so the type lowers with a parameter named
  `this`. A closure's and an interface's method's such parameter are
  refused by its name (O-60, D-351).
- Owner: PRF-002 (row `suppression-directives`, which makes a suppression
  suppress nothing).
- Done by PRF-002 (D-873): the pin's TS2680 is reported, and covers the
  function type. Test: `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-266 — A method read off a value whose value is kept has no form

- Programs (INT-052, 2026-11-22): `const m = s.charAt` of a `string`,
  `xs.map(s.trim)`, `const push = xs.push`, `return xs[k]` of a `k:
  "length" | "push"`, `const o = { f: "".charAt }; o.f(0)`.
- TypeScript: accepted, the methods' function types. JavaScript reads the
  prototype's built-in, unbound: a call of it runs the built-in on the
  receiver the call gives. With none, most built-ins throw `TypeError`
  (`String.prototype.charAt called on null or undefined`), but not all:
  `Object.prototype.toString` gives `"[object Undefined]"` (`const m = ({
  a: 1 }).toString; m()`, INT-052's review, round 2). A call through
  another object runs the built-in on that object (`o.f(0)` is `"["`,
  `String(o).charAt(0)`), and `Function#call` gives it a receiver (the
  prelude's `Function` declares no `call`, D-355; row
  `runtime-evaluation`).
- Ours: STC0025 "the method `<x>` read as a value", with a note naming the
  unbound method and the repair (D-353). Where the read's value is only
  tested (`typeof`, a condition, `!`, a comparison with `undefined`) it
  lowers, as a closure of its type whose body throws the `TypeError` of a
  call with no receiver (nothing calls it, so the body, which for
  `Object#toString` is not JavaScript's result, is never run). The gap
  (INT-052's review, round 2): the contract does pass a call's receiver to
  a function expression's `Closure` (`closure_this`, since INT-039), so a
  closure that reads `this` could be built; what no form expresses is
  running the built-in method on whatever receiver the call passes, which
  for a receiver of another interface (`Array.prototype.push` on an
  array-like, `Map#get`'s receiver test) needs CD-027's run-time test of
  a value's interface or a new shape. (`String(this).charAt(…)` alone
  could be built.)
- Owner: EXT-001 (D-358, D-433; INT-054 by D-353, D-357): CD-020's part
  (a), `BuiltinMethod`, was rejected for now (most unbound built-in
  methods throw in JavaScript, and an exact build runs every built-in's
  algorithm on any receiver); the refusal names the owner and the repair
  (call the method where it is read, or pass a function that calls it on
  its receiver). A class's method read as a value is the same construct
  and refusal (D-433).

## I-267 — Upstream note: an object at an interface of static dispatch is called as the built-in

- Program (found by INT-052's review, round 1, 2026-11-22, through
  upstream's back end at `15a099b1`): `function main(): number { let got
  = 0; const c: Console = { log: (...d: unknown[]) => { got = got + 1; }
  }; c.log("x"); return got; }`.
- JavaScript: `1`, nothing printed (the object's function runs).
- The back end: `0`, and `x` printed: the built-in `console.log` runs.
- Our tree: `MethodCall { receiver: c, iface: Console, name: log }`, the
  contract's call of a member of an interface on a receiver, as
  upstream's front end builds it; codegen calls `Console#log` without the
  receiver (a value of `Dispatch::Static` is not carried,
  `emit_static_value`). Since `b13b1727` (row `static-interface-value`) a
  function or a constructor of another type in such a place is itself;
  an object with members is not.
- Proposed fix (a runtime change): carry a value of a static interface
  where its static type admits an object of the script (or dispatch the
  member through the value where it is no built-in), as the re-pin did
  for functions.
- Ours: the call form as above (the base's too); the value read of such a
  member (`const l = c.log`) is refused, "the method `c.log` of a value
  of the interface `Console` read as a value" (D-353, owner INT-131, D-729; was INT-071, CD-027, INT-065 and INT-024, D-412, D-443).
- Upstream issue: SUB-2450 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `static-interface-object` (§12). The parity script waits
  for the issue's id (D-219): `tests/lowering/<n>_static_interface_object.ts`
  with the program (`// result: 1`) and its ledger entry `<issue>	result
  0	x\n`.

## I-268 — Upstream note: a function that calls the BigInt intrinsic read as a value does not load

- Programs (found by INT-052's review, round 1, 2026-11-22, through
  upstream's back end at `15a099b1`): `function g(s: string): bigint {
  return BigInt.fromString(s); } function main(): string { const f = g;
  return String(f("12")); }`; and `const f = BigInt.fromString;
  String(f("12"))`, which INT-052 lowers as the `FunctionRef` of a
  function of the tree that calls the intrinsic (D-353), and `typeof
  BigInt.fromString`.
- JavaScript (with Submilli's `BigInt.fromString` a decimal parse):
  `"12"`, `"12"`, `"function"`.
- The back end: the module does not load, `type mismatch: expected (ref
  null $type), found (ref null $type)`. A call of `g` or of
  `BigInt.fromString` runs; a function of a `bigint` result that calls no
  intrinsic read as a value runs.
- Cause, as observed: the closure adapter codegen builds for a function
  read as a value (`emit_function_ref`, `adapter_func_idx`) and the
  intrinsic `BigIntFromString` in its body give two types the validator
  of the module does not take as one.
- Proposed fix (a runtime change): emit the adapter of such a function
  with the type the intrinsic's call has.
- Upstream issue: SUB-2451 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `big-int-intrinsic-function-value` (§12). The parity
  script waits for the issue's id (D-219):
  `tests/lowering/<n>_big_int_from_string_as_a_value.ts` with the first
  program (`// result: 12`) and its ledger entry `<issue>	unloaded	type
  mismatch`.


## I-271 — A built-in method held at an object type, called as the field's function

- Programs (found by INT-052's review, round 2, 2026-11-22, through
  upstream's back end at `15a099b1`):
  - (a) `type At = { at: (i: number) => unknown }; function t(x: At):
    string { return String(x.at(1)); } function main(): string { const
    arr: At = [5, 6]; return t(arr) + t({ at: (i: number) => "o" }); }`:
    JavaScript `"6o"`; the back end `TypeError: Cannot read property of
    null or undefined` (the base's too).
  - (b) `interface HasPush { push(x: number): number } function main():
    number { const h: HasPush = [1]; return h.push(2); }`: JavaScript
    `2`; the back end `TypeError: Invalid method argument` (the base's).
  - (c) `type At2 = { at?: (i: number) => unknown }; function t2(x:
    string | At2): string { if (x.at) { return String(x.at(0)); } return
    "none"; }` with `const arr: At2 = [5, 6]; return t2("ab") + t2(arr) +
    t2({});`: JavaScript `"a5none"`; ours `TypeError: Cannot read
    property of null or undefined`. The base refused it; INT-052's
    narrowed call of a field group (the field's non-nullable type) lowers
    it. `x.at!(1)` of `string | At2` and of `At2` alike. The base's `x.at(1)`
    of a `string | { at: … }` holding an array fails the same way.
- Two parts. The back end (a, b): the tree is a `CallClosure` whose
  callee is the `FieldAccess` (or the interface's member call), with the
  receiver in the access, and a built-in method of an array reached so
  does not run on it (row `interface-carriers` says such an object is
  read and called through the interface; `push` with an argument does
  not run). The lowering (c, the base's INT-030 held callee, D-248): in
  the dispatched form the field's function is held (`#callee_n`) and then
  called with no receiver (`dispatch`'s `held_callee`, `closure_call`),
  which drops JavaScript's `this`; `closure_call`'s reason, that no
  function the lowering builds reads `this`, does not cover a built-in
  method an array holds at an object type.
- Proposed fix (a runtime change, a, b): call a built-in method reached
  as an object's field on that object. Upstream issue: SUB-2452 (filed 2026-11-23, the Submilli team's `interpreter` project; the lowering's part is SUB-2441, CD-020 (b)); records: row
  `builtin-method-as-field` (§12); the parity script waits for the
  issue's id (D-219): `tests/lowering/<n>_builtin_method_as_field.ts`
  with program (a) (`// result: 6o`) and its ledger entry.
- The same through an interface with a call signature (INT-053 lowers
  such a field's call through the interface's call signature, where the
  base refused it, review round 2): `interface AtFn { (i: number):
  unknown } function t(x: { at: AtFn }): string { return String(x.at(1));
  } function t2(x: string | { at: AtFn }): string { return
  String(x.at(0)); }` with `const arr: { at: AtFn } = [5, 6]` and `t(arr)
  + t2("ab") + t2(arr)`: JavaScript `"6a5"`; the back end `TypeError:
  Cannot read property of null or undefined`, for `t` alone (the back
  end's part) and `t2` alone (the lowering's part).
- The lowering's part is fixed by INT-054 (D-433) with CD-020 (b)'s
  `CallClosure.receiver` (built upstream at `85407f5c`, SUB-2441): a
  dispatched group's held field function is called with the dispatch's
  held receiver, and a field held at an interface with a call signature
  is called as the signature's function with it (program (c), `t2`
  above: `"a5none"`, `"6a5"`; parity
  `622_dispatched_field_receivers.ts`). The same was found of a call's
  `?.` of a member (`x.at?.(1)`, held by INT-062's chain and called with
  no receiver) and fixed alike (parity `623_optional_call_receivers.ts`).
- At the pin `d9907470` program (a) and `t` above run as JavaScript
  (`6o`, parity `624_builtin_method_as_field.ts`); program (b) still
  throws (parity `625_builtin_method_at_an_interface.ts`, in the ledger
  under SUB-2452), and so does `Array#push` held at an object type and
  called as the field's function, whatever the tree's form (INT-054's
  review, round 1: `type H = { push: (x: number) => number }; const xs:
  number[] = [1]; const h: H = xs; h.push(5)`, JavaScript `2` and
  `1,5`, the back end `TypeError: Invalid method argument`; also
  dispatched, `x.push(5)` of a `string | H`, and under `?.`, `h.push?.(5)`
  of a `push?:`; parity `627_builtin_push_as_field.ts`, in the ledger
  under SUB-2452: the same fix, a built-in method run on the receiver it
  is called with).
- Fixed upstream at `465e9495` (INT-091's re-pin, D-689): SUB-2452
  (submilli-runtime #473): the back end's part (a, b) runs as JavaScript,
  `Array#push` too; parity 625 and 627 left the ledger. The lowering's
  part was INT-054's (D-433). Kept as the record of both parts.

## I-272 — Upstream note: `Object.groupBy` orders its keys by name

- Program (found by INT-052's review, round 2, 2026-11-22, probing
  beyond what the issue lowers, D-195): `function main(): string { return
  JSON.stringify(Object.groupBy([1, 2, 3], (x: number) => (x > 1 ? "big"
  : "small"))); }`; also through the value `const g = Object.groupBy`.
- JavaScript: `{"small":[1],"big":[2,3]}` (keys in the order first
  inserted). The back end (the base's too): `{"big":[2,3],"small":[1]}`.
- Proposed fix (a runtime change): build the result's keys in the order
  the callback first returns them.
- Upstream issue: SUB-2453 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `object-group-by-order` (§12). The parity script waits for
  the issue's id (D-219): `tests/lowering/<n>_object_group_by_order.ts`
  with the program (`// result: {"small":[1],"big":[2,3]}`) and its
  ledger entry.

## I-273 — Upstream note: a generic static method read as a value at more fixed parameters than its rest

- Programs (found by INT-052's review, round 4, 2026-11-22, through
  upstream's back end at `15a099b1`): `function main(): number { const xs
  = [[1], [2]].map(Array.of); return xs[0].length; }`; `function main():
  number { const f: (a: number, b: number) => number[] = Array.of; return
  f(7, 8).length; }`; also `[1, 2].map(Array.of)` and `const of =
  Array.of; const f: (a: number, b: number) => number[] = of;`.
- JavaScript: `3` (`map` passes the element, the index and the array to
  `Array.of`) and `2`.
- The back end: `1` (a silently wrong result) and `TypeError: type
  mismatch: expected T[], got number`.
- Our tree: the `FunctionRef` of `ArrayConstructor#of` (INT-052, D-353),
  converted to the target function type by `InstantiateFunction` with the
  type arguments the checker instantiates it at (INT-038), the
  conversion packing the fixed arguments into the rest parameter. The
  script's own generic function of the same shape (`function myOf<T>(...
  items: T[]): T[]`) in the same places runs as JavaScript (`3`, `2`); a
  non-generic static method of a rest parameter at more fixed parameters
  (`String.fromCodePoint` at `(a: number, b: number) => string`) runs, and
  `Array.of` at `(...a: number[]) => number[]` runs. Upstream's own front
  end makes no `FunctionRef` of a generic static method
  (`namespace_method_as_value` returns `None` for a generic signature,
  `crates/interpreter/src/typechecker/infer/namespace_symbol.rs:533` at
  `15a099b`), so its codegen has not met the form.
- Proposed fix (a runtime change): pack the arguments of an
  `InstantiateFunction` of a host generic function's `FunctionRef` into
  its rest parameter at the instantiated element type, as the script's
  generic functions' adapter does.
- Upstream issue: SUB-2454 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `generic-host-function-rest-packing` (§12). The parity
  script waits for the issue's id (D-219):
  `tests/lowering/<n>_generic_static_method_packed.ts` with the second
  program (`// result: 2`) and its ledger entry `<issue>	result
  TypeError: type mismatch`.

## I-274 — Upstream note: a function's `length` stops at an optional parameter, and a built-in's is its declaration's

- Programs (found by INT-053, 2026-11-22, through upstream's back end at
  `15a099b1`): `function opt(a: number, b?: number): number { return a;
  }`, then `opt.length`; `const mixed = (a?: number, b: number = 1):
  number => b`, then `mixed.length`; `parseInt.length`,
  `Math.max.length`, `String.length`.
- JavaScript: `2` and `1` (TypeScript erases `?`, so the function has
  the parameter, and `length` counts those before the first defaulted or
  rest one); ECMA-262's `2`, `2` and `1`.
- The back end: `1` and `0`; `1`, `0` and `0`. Its argument metadata
  records `x?` as `x = undefined` (`codegen/call_arguments.rs`
  `typed_metadata`), and `Function#length` counts the parameters before
  the first of either (`runtime/prelude/closure.rs` `length`); a host
  function's `length` is its declaration's count. The tree writes `b?` as
  an optional parameter with no default (`TypedParam { optional: true,
  default: None }`) and `b = 1` with `DefaultValue::Undefined`, so the
  two are apart in it.
- Proposed fix (a runtime change): count a function's `length` up to its
  first parameter with a default or a rest (`TypedParam::default`,
  `rest`), not its first optional one; give each host function
  ECMA-262's `length`.
- Upstream issue: SUB-1829, which upstream's fixtures name for the
  optional parameter (`tests/fixtures/function_length.ts`: "Submilli
  stops at it (SUB-1829)") and for a native constructor's `length`
  (`constructor_interface_members.ts`: "Native-constructor length
  metadata itself is tracked separately in SUB-1829"; the `String`
  check of script 500). That it also covers `parseInt` and `Math.max`,
  which are no constructors, is unverified (this session has no Linear
  access to read the issue): file them apart if it does not. Records: row
  `function-length` (§12); parity `498_function_length_of_optional_parameters.ts`
  and `500_built_in_function_length.ts`, in the ledger.

## I-275 — Upstream note: a closure fails the test of a type parameter refined by an intersection whose object part has a test

- Program (found by INT-053's review round 1's fixes, 2026-11-22, through
  upstream's back end at `15a099b1`):

  ```ts
  function f<F extends (x: number) => number>(o: { m: F; a: 1 } | { m: F & { tag?: 1 }; b: 2 }): number { return o.m(9); }
  function g<G extends ((x: number) => number) & { tag?: 1 }>(o: { g: G; a: 1 } | { g: G; b: 2 }): number { return o.g(4); }
  function main(): number { const double = (x: number): number => x * 2; return g({ g: double, a: 1 }) + g({ g: double, b: 2 }); }
  ```

- JavaScript: `16`.
- The back end: `TypeError: type mismatch: expected G & ((arg0: number)
  => number) & { tag?: 1 }, got function`. The tree's runtime tests hold
  `{ tag?: 1 }`'s structural test (from `f`'s field), and the back end
  tests the dispatch's held callee of `G`'s refinement by its bound by
  each part's test, the object part's on a closure, which no object test
  admits; without `f` (no test of `{ tag?: 1 }` in the tree) it runs as
  JavaScript. A plain intersection fails so too where the back end tests
  it (review round 2): `type Part = { tag?: 1 }; type Tagged = ((x:
  number) => number) & Part; function tests(x: Part | number): number {
  return typeof x === "number" ? x : 1; }` and, in `main`, `tests({});
  const r: Record<string, Tagged> = { d: (x: number): number => x * 2 };
  const d = r.d; return d !== undefined ? d(5) : -1;`: JavaScript `10`,
  the back end `TypeError: type mismatch: expected Tagged, got function`
  (`10` without `tests`).
- Proposed fix (a runtime change): test an intersection with a function
  part as upstream's own hybrid (`assignable::hybrid_parts`): its function
  part on the value, its object parts only on a callable shape, a closure
  passing an object part of optional fields.
- Upstream issue: SUB-2455 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `closure-at-function-intersection` (§12); the tree-level
  test `a_closure_at_a_bound_intersection_with_a_tested_object_part_lowers`
  in `crates/submilli-tsc/tests/lowering_functions_as_objects.rs`. The
  parity script (the program above, `// result: 16`) and its ledger entry
  (`result`, failing with the `TypeError` above as `throws`) wait for the
  issue's id.

## I-276 — A wrong argument a suppression directive hides traps in a dispatch

- Program (found by INT-053's review, round 1, 2026-11-22): `function
  g(x: string | { charAt: (i: number) => string }): string { // @ts-ignore
  return x.charAt("q"); }` called with `"ab"` and with `{ charAt: (i) =>
  "o" + i }`; the same with the object's `charAt` of an interface with a
  call signature (INT-053).
- TypeScript: the error the directive hides (TS2345); JavaScript `"aoq"`.
- Ours: the run stops with `cast failure`: the held `"q"` is passed to
  `String#charAt`'s number parameter. The base has it (the dispatch of
  INT-030).
- Owner: PRF-002 (row `suppression-directives`, O-10: the directive is
  ignored in `submilli` mode, so the error shows and nothing runs).
- Done by PRF-002 (D-873): the pin's TS2345 is reported, and the program
  does not run. Test: `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-277 — A write of a function's `length` a suppression directive hides

- Program (found by INT-053's rust review, rounds 1 and 2, 2026-11-22,
  through upstream's back end at `15a099b1`): `function f(g: () =>
  number): number { // @ts-ignore
  g.length = 3; return 0; }`; the same of a `k: ((x: number) => number) &
  { tag?: 1 }`, a `k: NumFn` (an interface with a call signature) or a
  `k: string | ((x: number) => number)`.
- TypeScript: TS2540 (`length` is read-only), which the directive hides;
  JavaScript (a module is strict) throws `TypeError` at the write.
- Ours: the tree writes the field by name (`AssignField`, as the base
  does); the back end does not load the module of a plain function's
  (`type mismatch: expected (ref $type), found (ref $type)`) and throws
  `TypeError: Cannot set property 'length' of a built-in value` for the
  others, JavaScript's result.
- Owner: PRF-002 (row `suppression-directives`, O-10: the error shows in
  `submilli` mode and nothing runs); the back end's load failure is
  upstream's (D-190), its issue to file, once a program reaches the write
  without a hidden error (none does: `length` is read-only).
- Done by PRF-002 (D-873): the pin's TS2540 is reported, and the program
  does not run. Test: `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-278 — A `for…of` head outside the loop is refused where its values may hold a generic function

- Program (INT-022, 2026-11-22): `function id<T>(x: T): T { return x; }`
  and, in a function, `let f: (x: number) => number = (x) => x; for (f of
  [id]) {}`; likewise any head that names a variable declared outside the
  loop, of another type than its iterated values, whose values' type may
  hold a generic function (row `generic-value-conversions`' fail-safe
  reading, D-339: a prelude interface of generic methods, a `Uint8Array`,
  an interface of the script). Values of the variable's own declared type
  need no conversion and lower (`let f = id; for (f of [id])`, `let u =
  new Uint8Array(0); for (u of [new Uint8Array(2)])`; found by INT-022's
  review, round 1).
- TypeScript: accepted; each pass writes the value to `f`.
- Ours: STC0025, "a value of the type `<T>(x: T) => T`, which may hold a
  generic function, flowing into a `ForOfStatement`", at the head, with
  the repair in a note (declare the loop variable in the head and assign
  it in the body): the
  lowering writes each value to the variable from the loop's fresh
  `const` (`#element_n`), with no conversion of a generic function at the
  variable's type, which the conversions of D-326 and D-328 make only of a
  value's own expression. A declared head is of the iterated type itself
  and lowers. Test: `crates/submilli-tsc/tests/lowering_loops.rs`
  (`a_head_outside_the_loop_of_values_that_may_hold_a_generic_function_is_refused`),
  `lowering_nested_generic_functions.rs` (`forof_target`).
- Owner: INT-047 (row `generic-value-conversions`' lift, whose
  conversions then apply to the write of each value).

## I-279 — Upstream note: a `for…of` over a value whose members share no one iterator interface

- Program (found by INT-022, 2026-11-22, through upstream's back end at
  `15a099b1`): `function main(): string { const pick = (n: number):
  number[] | Set<number> => (n > 0 ? [1, 2] : new Set([3, 4])); let out =
  ""; for (const v of pick(1)) out += v; for (const v of pick(0)) out +=
  v; return out; }`.
- JavaScript: `"1234"`.
- The back end: codegen fails, "method dispatch was not registered for
  `submilli:prelude#Iterable.iterator`": the tree's `ForOf` is of kind
  `Iterable` (no array kind holds a `Set`, upstream's own
  `classify_for_of_source` classifies no such union), and `desugar`'s
  iterator loop calls `iterator` through the prelude's `Iterable`, which
  codegen dispatches for no receiver of a union. The same of `string |
  Set<string>` (JavaScript `"q"` for a `Set` of `"q"`) and of a `Set`
  intersected with an object type (`Set<number> & { tag?: 1 }`, which the
  lowering writes as an object type of both parts' members; JavaScript
  iterates the set; the same of a `Map`, round 2), found by INT-022's
  review, round 1. A union of sets
  (`Set<string> | Set<number>`), of strings and arrays, and of a `Map`
  and a `Set` of pairs run; a union of a `Uint8Array` and an array
  (`function h(u: Uint8Array | number[]) { for (const x of u) … }`, JavaScript
  `2|1` of `[2]` and of a `Uint8Array` of `1`) fails the same way (INT-061's
  behavior review, round 2; it was listed as running here).
- The same of a `for…of` over an intersection of more than one part that
  iterates (`number[] & string[]`, the `T & any[]` of an `Array.isArray`
  narrowing of a `T extends number[] | { a: 1 }`) and over a generic
  value whose bound the contract keeps in the erased slot too
  (`Readonly<T>` of a `T extends Set<number>` or `Map<string, number>`,
  `Required<T>` of a `T extends string`), which INT-072 lowers as the value
  iterated by its own iterator (D-455): JavaScript `2|3|2` and `3|3|cba`,
  parity `670_for_of_intersection.ts` and `671_for_of_erased_bound.ts` in
  the ledger (SUB-2456, `codegen`; the receivers and the fix they need,
  dispatch on any value of the erased slot, added to SUB-2456 in a comment,
  2026-11-26).
- Proposed fix (a runtime change): dispatch `Iterable#iterator` on a
  union's values by each one's own iterator (an array's by its
  `[Symbol.iterator]`), as a method call on a union of interface
  instances dispatches since SUB-2274.
- Upstream issue: SUB-2456 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `union-iterable-dispatch` (§12); the tree-level test
  `a_for_of_iterates_by_the_kind_its_values_type_decides` in
  `crates/submilli-tsc/tests/lowering_loops.rs`. The parity script (the
  program above, `// result: 1234`) and its ledger entry (`codegen`, the
  message above) wait for the issue's id.
- **The pattern form (INT-061, D-387):** an array pattern of such a value
  with a default between the iterator's steps, `const [a = "z"] = u` of a
  `string | Set<string>` (JavaScript `"q"` of `"q"`), of a `number[] |
  Set<number>`, or of a `Set<number> & { tag?: 1 }`, takes its iterator as
  the `for…of` does, `Iterable#iterator` of the value, and codegen fails
  the same way. Parity script `535_pattern_iteration_of_a_union.ts` (its
  ledger entry, SUB-2456, `codegen`); a union of a `Set` and a `Map`
  runs.
- Fixed upstream at `465e9495` (INT-091's re-pin, D-689): SUB-2456
  (submilli-runtime #473): parity 535, 670 and 671 left the ledger; 670's
  value is now of both parts (`[1, 2]` at `number[] & (number |
  string)[]`), as `submilli` mode checks the cast (O-40). Kept as the
  record of the dispatch the lowering writes.

## I-280 — Upstream note: `desugar` makes a loop deeper than the height its tree met

- Program (found by INT-022, 2026-11-22, through upstream's back end at
  `15a099b1`): `function f(): number { for (let i = 0; i < 1; i++) {
  return 0 + (0 + (… 7)); } return 0; }` with 1,019 additions (and the
  same in a `do`, a `for…of`, a `for…in`, a `for…of` whose head names a
  variable outside the loop: 1,019, 1,019, 1,017, 1,018), whose tree is
  1,024 levels high, the contract's limit (`tree_height::check_typed`,
  which the tree meets at infer's end).
- JavaScript: `7`.
- The back end: the compile stops, `Limit`, "lowered expression nesting
  exceeds the compiler limit of 1024 levels": `desugar` writes the loop as
  a `while` of a block of an `if` (a `for…of` and a `for…in` as an index
  or an iterator loop), two to four levels deeper, and codegen's entry
  check measures the desugared tree. It runs with 1,016, 1,017, 1,015,
  1,013 and 1,014 additions. A `for…of`'s iterated value grows so too
  (`for (const x of E)` of an `E` of `xs` in 1,020 conditionals; found by
  INT-022's review, round 3), and nested loops grow with each level: our
  bound takes about 590 nested `for`s or `do`s and 340 nested `for…in`s
  (290 of heads outside the loop), where the back end fails from 250, 300,
  200 and 150 (round 4).
- Proposed fix (a runtime change): measure the tree codegen checks before
  `desugar`, or let `desugar`'s forms add no level to the measure (the
  contract's limit is the tree's that infer's check passes).
- Upstream issue: SUB-2457 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `loop-height-desugar` (§12); parity `tests/limits.rs`
  (`a_loop_is_within_the_contracts_height_and_runs_below_the_back_ends`:
  our bound and the back end's of each loop). The run test at our bound,
  held to the back end's limit in the ledger (`limits/…`), waits for the
  issue's id.

## I-281 — Upstream note: `Object.keys` of a `Uint8Array` gives no key

- Program (found by INT-022's review, round 1, 2026-11-22, through
  upstream's back end at `15a099b1`): `function main(): string { let out =
  ""; const u = new Uint8Array(2); for (const k in u) out += k; return out +
  String(Object.keys(u).length); }`.
- JavaScript: `"012"` (a typed array's own enumerable keys are its indices).
- The back end: `"0"`: the prelude's `Object.keys` gives a `Uint8Array` no
  key, so a `for…in` over one (row `for-in`) visits none.
- Proposed fix (a runtime change): `Object.keys` (and `Object.values`,
  `Object.entries`) of a `Uint8Array` give its indices, as of an array.
- Upstream issue: SUB-2458 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `uint8array-own-keys` (§12). The parity script (the program
  above, `// result: 012`) and its ledger entry wait for the issue's id.

## I-282 — A write of another type a suppression directive hides, through a loop's head

- Program (found by INT-022's rust review, round 1, 2026-11-22): `let k =
  0; // @ts-ignore\n for (k in { a: 1 }) {}` and `let x = ""; //
  @ts-ignore\n for (x of [1]) {}`.
- TypeScript: TS2405 or TS2322 at the head, which the directive hides;
  JavaScript writes the key (a string) or the number to the variable.
- Ours: the head's write is an `AssignLocal` of the fresh `#element_n` (a
  string, a number) into the variable's slot of another type (`number`,
  `string`), as the base writes a plain `x = 1` of a `string` slot under a
  directive; what the back end does with the mistyped write is unchecked.
- The same of a `const` written through a head under a directive (`const
  x = 0; // @ts-ignore\n for (x of [1]) {}`, TS2588 hidden): it runs and
  writes the `const`, where JavaScript throws `TypeError`, as the base's
  plain `x = 1` of a `const` under a directive does (round 5).
- The same through an assignment pattern (found by INT-059's rust review,
  round 2): `const y = 1; // @ts-ignore\n [y] = [2];` writes the `const`
  (JavaScript throws `TypeError`); `// @ts-ignore\n [o?.p] = xs;` and `for
  (o?.p of xs)` write `o.p` where JavaScript gives a `SyntaxError` (TS2779
  hidden; the plain `o?.p = 1` under a directive at the base too); `//
  @ts-ignore\n [a, ...r,] = xs` lowers where JavaScript gives a
  `SyntaxError` (TS1013 hidden).
- Owner: PRF-002 (row `suppression-directives`, O-10: the directive is
  ignored in `submilli` mode, so the error shows and nothing runs).
- Done by PRF-002 (D-873): the pin's errors (TS2405, TS2322) are reported,
  and the program does not run. Test:
  `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-285 — Upstream note: a `case null` of a `switch` on a number fails its module's load

- Program (found by INT-055's fuzz, 2026-11-23, through upstream's back
  end at `15a099b1`): `function f(x: number): number { switch (x) { case
  null: return 1; default: return 2; } } function main(): number { return
  f(1); }`; the same of `case undefined`, of a `boolean` and of a numeric
  enum's discriminant, and of a variable narrowed to `number` by an
  assignment (`let x: string | number | null = 2; switch (x) { case null:
  … }`).
- JavaScript: `2` (TypeScript compares any value with `null` and
  `undefined`, `isTypeEqualityComparableTo`, so it accepts the label; no
  value of the discriminant matches it).
- The back end: the module fails to load, "type mismatch: expected ref but
  found f64" (`case undefined`: "expected anyref, found f64"; a boolean:
  "… i32"): `emit_switch` keeps the discriminant unboxed (`f64`, `i32`), and
  `emit_case_comparison` tests it with `ref.is_null` or the `undefined`
  test, which take a reference. A discriminant of a string type, and `x ===
  null` of the number, run. The same of any literal label of a primitive
  type an unboxed discriminant cannot hold, which TypeScript rejects
  (TS2678) and a suppression directive hides (found by INT-055's behavior
  review, round 1): `case "1":` of an `n: number` ("type mismatch: expected
  (ref $type), found f64"; JavaScript takes no such case, `f(1) + f(2)` of
  `case "1": return "s"; case 1: return "n"; default: return "d"` gives
  `"nd"`), `case 1:` of a `b: boolean` ("expected f64, found i32";
  JavaScript `"tf"`); a string discriminant's `case 1:` runs.
- Proposed fix (a runtime change): compare a `Null` or `Undefined` value,
  or a literal of another primitive type than the discriminant's, only
  where the discriminant's value type can hold it (a reference, or the
  literal's own unboxed type), and give `false` otherwise (no value of an
  unboxed number is `null` or a string).
- Upstream issue: SUB-2459 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `switch-nullish-case-unboxed` (§12); the tree-level test
  `a_nullish_label_of_a_value_of_no_nullish_type_lowers` in
  `crates/submilli-tsc/tests/lowering_switches.rs`. The parity script (the
  program above, `// result: 2`) and its ledger entry (`load`, the message
  above) wait for the issue's id. The fuzz generator's `switch` labels
  leave `null` and `undefined` out until then.
- Fixed upstream at `465e9495` (INT-091's re-pin, D-689): SUB-2459
  (submilli-runtime #473); parity `859_switch_nullish_case_unboxed.ts`
  runs `2|4`.

## I-286 — Upstream note: a `throw` of a value that is no `Error` traps or fails its module's load

- Program (found by INT-056, 2026-11-23, through upstream's back end at
  `15a099b1`): `function main(): string { try { throw "s"; } catch (e) {
  return typeof e; } }`; the same of `throw 5`, `throw true`, `throw {
  code: 1 }`, `throw [1, 2]`, `throw null`, `throw undefined`, `throw
  5n` and `throw () => 1`.
- JavaScript (TypeScript accepts each, `checkThrowStatement`): `"string"`
  (`"number"`, `"boolean"`, `"object"`, `"object"`, `"object"`,
  `"undefined"`, `"bigint"`, `"function"`): a `throw` throws any value,
  and the catch clause binds it as it is.
- The back end: our tree is the contract's `Throw` of the value and a
  `Try` whose catch clause binds `unknown`; `emit_error_throw` casts the
  value to `$Error` (`RefCastNonNull`) before the exception tag's `throw`,
  so a reference value traps at run time ("cast failure", the run fails
  where JavaScript's catch clause runs), and a value the back end keeps
  unboxed fails the module's load ("type mismatch: expected anyref, found
  f64" for a number, "… found i32" for a boolean). The catch dispatch
  stashes the caught value in a `(ref null $Error)` local too.
- Proposed fix (a runtime change): an exception tag that carries any
  value (`anyref`, a primitive boxed as for an `unknown` slot), thrown
  without the cast; a catch clause of no class (`unknown`, the untyped
  one) binds it as it is, and a typed clause's brand test fails on a value
  that is no `Error` (row `typed-multi-catch`'s dispatch). The
  contract's comment "Value must be `Error`" is upstream's front end's
  rule (O-19's), which row `throw-error-only` holds in `submilli` mode
  since PRF-012 (STC0043, D-796); the tree's meaning is JavaScript's
  `throw` (D-370).
- Reachable only in a program with errors since PRF-012: row
  `throw-error-only` (O-19, `strict`) reports every `throw` of a value
  that is no `Error` in `submilli` mode, and a program with errors does
  not run. The note stays for the record of the tree's meaning (D-190);
  its filing is of no priority now, and it may be withdrawn if still
  unfiled.
- Upstream issue: SUB-2460 (filed 2026-11-23, the Submilli team's `interpreter` project).
  Records: row `throw-non-error` (§12); the tree-level test
  `a_throw_is_its_value_of_any_type` in
  `crates/submilli-tsc/tests/lowering_exceptions.rs`. The parity script
  (the program above of `throw "s"`, `// result: string`, its ledger entry
  `throws` "cast failure", `(nothing)`; and of `throw 5`, its entry `load`
  "type mismatch: expected anyref, found f64") waits for the issue's id.
  The fuzz generator throws `Error`s only until then.

## I-287 — A value of the type `any` reports the type at each read that writes it again

- Program (found by INT-056's rust review, round 1, 2026-11-23; the base
  gives the same of a local): `function main(): number { let x: any =
  "ab"; const g = () => x; const n: number = x.length; return n; }`, and
  of a catch variable `catch (e: any) { const g = () => e; const n:
  number = e.length; … }`.
- TypeScript: no error (`any`); JavaScript gives 2.
- Ours: three errors, the type `any` at the annotation, again at the
  closure (its result type is `any`) and "the member `x.length` of an
  object type" at the read: a plain read of the refused name is no error
  of its own (the name is refused with its declaration), but a type
  written from the value's type, and a member of it, are refused where
  each is.
- Row `any-ban` (O-04, PRF-015) reports `any` in `submilli` mode; after
  it, each such program has the rule's error and these refusals are
  cascades of it.
- Owner: PRF-015 (D-871; was PRF-002) (row `any-ban`), which decides whether a refusal of the
  type `any` elsewhere is rooted in the rule's error.
- So for a `this` narrowed to a generic class in a branch no value
  reaches (`instanceof` gives `Other<any>`, INT-093, D-543): its use whose
  place and type the tree has none of, a name TypeScript types `any`
  (`const v = this.a`, `const { k } = this`, `const v = this`, `for
  (const x of this.k)`), an array or an object literal of such values
  (`[this.a]`, `{ p: this.a }`), an arrow's `any` result, an operator of an
  `any` operand that is no operand read first (`1 + this.a`), and a
  generic call's `any` type argument (`id(this.a)`): refused, "the type
  `any`" (or `any[]`, `this & Other<any>`) or "… which TypeScript types by
  `any` type arguments …"; beside an error at such an operator
  (`1 + this.k`, TS2365) the refusal of the read's type stands too; and a
  spread of such a member, `Math.max(...this.k)` (INT-093's behavior
  review, round 1), refused "the type `any[]`"; and a read of `any`'s
  member with no typed place, `const v = this.a.length` of an `a: T`
  (round 2), refused "the member `this.a.length` of an object type"; of
  a generic part whose class declares the member too, read through the
  class's own-member route, a refusal of the type (`any`, `number[] &
  any[]`) stands beside the checker's error (`size(this.a, 2)`, TS2554;
  `const n: boolean = this.k`, TS2322; the base's; round 4); and, since
  INT-097 (D-595), a generic part's member as a destructuring assignment's
  or a loop head's target written a value its type at the constraints
  does not take (`({ a: this.a } = { a: 5 })`, `for (this.a of [5])` of an
  `a: T`, `T extends string`), refused "… written a value its type at the
  type parameters' constraints does not take".
- **Closed by PRF-015 (2026-12-15, D-880):** the written `any` is row
  `any-ban`'s error (STC0065 at the keyword), whose type node roots the
  type; the closure's result, the member read and the catch variable's
  uses are covered (the covering's written-`any` mark, D-618's, removed).
  Test: `the_uses_of_a_written_any_are_its_errors`
  (`crates/submilli-tsc/tests/any_rules.rs`).

## I-473 — A pattern of an unreached `this` of a computed name, or of an array pattern's element, is refused

- Programs (found by INT-093, 2026-11-29; the base refuses them too):
  with `class Other { k = 1; }` and `this instanceof Other` in a method of
  a class `C { j = 5 }`, `const { ["k"]: k } = this` and `const [{ k, j }]
  = [this]`.
- TypeScript: accepts them. JavaScript: the branch is never taken.
- Ours: STC0025 "a pattern of `this` narrowed in a branch no value
  reaches, whose names no one class has" and "`this` narrowed in a branch
  no value reaches, read as a value where no one class it may be an
  instance of is taken": the pattern holds the value at TypeScript's
  `this & Other`, which the tree types as `C` refined by `Other`, and a
  computed key's read views the held value as no part the validator
  takes (an internal failure if the value were cast, `receivers`'
  `unreached_use`); an array pattern's element's place is the pattern's
  implied `{ k: any; j: any }`.
- So for a pattern a name of which only a part of no class has (`const {
  z, b } = this` after `this instanceof Other && "z" in this`; `const { q,
  b } = this` after an interface's guard `isI(this)`; INT-093's behavior
  review, round 1): no candidate has `z`, and the value's checked use
  would hold an intersection of a class's instance, which the pattern's
  routes read as no part (an internal failure in round 1, refused since);
  and an array pattern of the value itself, `const [x] = this` of two
  parts, whose refusal stands beside TypeScript's TS2488 (the base's; the
  coverage reads object patterns alone, `pattern_of_value`; round 5).
- Fix: the per-name view of INT-090 (D-539 (3)) for a computed name of one
  literal type, and the element's view at TypeScript's type of the
  element; a name of a part of no class read off the instance as an own
  property (INT-075's `Reading::Own`).
- Owner: INT-097 (D-552; INT-077 before: the audit's forms left).
- Done by INT-097 (D-595): the pattern's value is checked at TypeScript's
  type of `this` (`this & Other`, or the intersection of the classes and
  parts), whose names a held pattern reads through the part that declares
  each, a key of several names by the chain of its names; `this` as an
  array's element whose slot is only the pattern's implied type is at its
  own type; a name of a part of no class reads through that part (parity
  `803_unreached_this_forms_left.ts`).

## I-474 — A `this` narrowed to a generic class in a branch no value reaches as a comma's value is refused

- Programs (found by INT-093, 2026-11-29; the base refuses them too, and
  failed internally of one part beside an `in` guard, which INT-093
  fixed): `class Other<T extends string> { a!: T; t = 2; }`, `(size(1),
  this).t`, `if ((size(1), this))`, `typeof (size(1), this)` under `this
  instanceof Other`.
- TypeScript: accepts them (`t: number`, the comma `this & Other<any>`).
  JavaScript: the branch is never taken.
- Ours: STC0025 "the type `this & Other<any>`" or "`this` narrowed to a
  generic class …, read as a value": the comma's value is a `this` no
  view types (a part at its constraints is no value's view, D-513), and
  the use that would check it is the comma, whose left operand runs
  before `this` (`unreached_use` stops at it).
- So is a generic part's member as a comma's value, `(size(1), this.a);`
  (INT-093's behavior review, round 1): the comma's left runs first.
- Fix: the comma's value viewed through the comma as the receiver it is
  (`narrowed_this`' `this_through_commas` in the receiver routes), or
  checked at the comma's place's type.
- Owner: INT-097 (D-552; INT-077 before: the audit's forms left).
- Done by INT-097 (D-595): a comma whose value holds `this` wraps it: a
  receiver through it is the member's receiver, viewed as the part at its
  constraints; any other use is checked at the comma's place, the comma's
  left operands kept before the checked use (`EffectThen`, outermost
  first), as JavaScript runs them (parity
  `803_unreached_this_forms_left.ts`).

## I-476 — A value of TypeScript's `this & Other` held in a local, an element or a call's result, then taken apart by a pattern

- Programs (found by INT-093's reviews, round 2, 2026-11-29; the base
  fails internally of one part and refuses of two): with `class Other { a
  = 1; t = 5; }` and `this instanceof Other` (or a guard `isOther(this)`,
  or beside `"z" in this`) in a method of a class `C { c = 3 }`, `const u = this; const { t } = u;`, `for (const { t } of
  [this]) {}`, `[this].forEach(({ t }) => {})`, `const { t } = id(this)`
  of an `id<U>(u: U): U`, `const { a } = { ...this }`, a part's method's
  result typed `this` (`self(): this | undefined`, `pair(): [this,
  number]`: `const u = this.self()!; const { t } = u;`, `const [u] =
  this.pair(); const { t } = u;`, `for (const { t } of [this.self()!])
  {}`, INT-093's rust review, round 4), a pattern of a default and a rest
  beside an `in` guard or a guard, `const { a = 1, ...r } = this` ("a cast
  that is no view of a literal built by name", round 7); and of two parts
  (`this instanceof Third` too, `class Third { a = "x"; t = 2; }`), the
  same and `const u = this` itself, `(f(), this)`, `const o = { p: this
  }`.
- TypeScript: accepts them. JavaScript: the branch is never taken.
- Ours: of one part, "internal compiler failure … a cast that is no view
  of a held receiver" (the base's: the value is the part's view, but the
  local, the array's element and the call's result are of TypeScript's
  `this & Other`, which the tree types as `C` refined by `Other`, and a
  pattern of it views the held value as `Other` with no test the
  validator takes); of two parts, STC0025 "`this` narrowed in a branch no
  value reaches, read as a value where no one class it may be an instance
  of is taken" (INT-093 checks no value at a type that holds the class's
  `this` type, D-545, so that no such pattern is reached).
- Fix: a value of `this & Other` held at the part's instance (the type
  the lowered value is), or the pattern's read of a part's member off a
  refined class's instance by the part's declaration.
- Owner: INT-097 (D-552; INT-077 before: the audit's forms left); the internal failure of one part is INT-077's.
- INT-077 (D-554) took the internal failure of one part: a pattern of a
  held value of `this & Other` lowers, each name read off the value held
  at its type (its one group's view of a refined receiver is the receiver
  itself), a rest whose type holds the class's `this` viewed as the object
  type the tree writes; beside another part (an `in` test's), a member read
  through the base constraint of its `this` is refused ("a member of a
  narrowed `this` held at the type `…`", owner INT-097) or read in two ways
  (`refuse_unread`). Of two parts the value stays refused (INT-097). Parity
  `794_patterns_of_held_narrowed_this.ts`.
- Done by INT-097 (D-595): a value of TypeScript's `this & Other & …` is
  checked at that type, which the tree writes as the intersection of the
  class's instance and the parts; a pattern of it held reads each member
  by name through the part that declares it as a property (the class's
  own through its instance), a method read as a value refused as the
  kept method it is (D-353, EXT-001); INT-077's refusal beside another
  part is withdrawn (parity `803_unreached_this_forms_left.ts`).

## I-477 — The slot of each use of an unreached `this` in nested object literals asks the checker once per level

- Program (found by INT-093's rust review, round 7, 2026-11-29): under
  `this instanceof Box` (`class Box<T extends string> { a!: T; }`), `const
  v: unknown = { p: this.a, q: { p: this.a, q: … 0 } };` nested 1,000
  levels with four properties each: 13.4 s (the base 0.8 s); 2,000 levels,
  110 s.
- Ours: `receivers`' `unreached_use` asks `generic_conversions`'
  `slot_type` of each use no view types, whose contextual type of an
  object literal's element walks the literals around it
  (`getContextualTypeForObjectLiteralElement`), once per level; the base
  pays the same for a `this` value at each level (`{ p0: this, … }`, 14 s
  in both).
- Fix: the slot type asked once per literal (a memo by node), or only of a
  use whose own type the tree has none of.
- Owner: HRD-002 (the lowering's work and its checker questions, D-204).

## I-475 — A member of an unreached `this` as a destructuring assignment's or a loop head's target is refused

- Programs (found by INT-093's reviews, round 1, 2026-11-29; the base
  refuses them too, and INT-093's first candidate failed internally): of
  a member its class does not declare (one its class declares is the
  instance's, which the base lowered and INT-093 keeps, round 3, of one
  part; of two parts, or of one beside an `in` guard, `for (this.a of []
  as never[])`, `[this.a] = [1 as never]`, `({ a: this.a } = { a: 1 as
  never })` of a `C { a = 1 }` under `this instanceof Other && this
  instanceof Third`, fail internally, "a cast that is no view through a
  bound", at the base and since: INT-093's rust review, round 4), with
  `class Other { a = 1; }`, `class Third { a = "x"; }` and `this`
  narrowed to both, `[this.a] = [1 as never]`, `({ p: this.a } = { p: 1
  as never })`, `for (this.a of [] as never[]) {}`; of a generic part
  (`class Box<T extends string> { a!: T }`), `for (this.a of ["x"]) {}`,
  `({ a: this.a } = { a: "x" })`.
- TypeScript: accepts them. JavaScript: the branch is never taken.
- Ours: STC0025 "the member `this.a` of `this` narrowed in a branch no
  value reaches, which neither its class nor one class it is narrowed to
  has at the access's type" (of a generic part, "… read where its use is
  of a type the tree has none of"): the pattern's and the loop's write routes lower
  the target part by part, so no checked use of it is noted
  (`receivers`' `unreached_use` stops at an assignment target that is no
  direct write).
- Fix: the target's write viewed as a part that declares the member at a
  type the written value fits, or the write's statement checked whole
  where the target is the pattern's first evaluated part.
- Owner: INT-097 (D-552; INT-077 before: the audit's forms left).
- Done by INT-097 (D-595): such a target (with a default too) is written
  through the first of the class's instance and the parts that declares
  it writable at a type TypeScript's type of the access is assignable to;
  of a generic part, at its constraints, where each write route refuses a
  value its type there does not take (TypeScript's `any`, I-287) (parity
  `803_unreached_this_forms_left.ts`).

## I-288 — A function declared in a catch block of the catch variable's name

- Program (found by INT-056's rust review, round 1, 2026-11-23):
  `function main(): number { let t = 0; try { t = 1; } catch (e) {
  function e() { return 2; } t = e(); } return t; }`.
- TypeScript at the pin (`tsc --strict`): no error. JavaScript (a module,
  strict code): `SyntaxError: Identifier 'e' has already been declared`,
  an early error (ECMAScript's catch clause: a lexically declared name of
  the block may not be the catch parameter's).
- Ours: it lowers (the block's function shadows the catch variable in the
  clause's block scope) and runs, giving 1 (the `try` throws nothing).
- A gap of TypeScript itself (it reports no early error JavaScript makes
  there), not of the lowering, which writes what TypeScript accepts
  (D-173). Never reported to microsoft/TypeScript (AGENTS.md).
- Owner: PRF-009, which owns the layer's remaining rules and may add
  JavaScript's early error as one, a `Proposed` row first (rule 4: a
  rejection TypeScript does not make needs the operator). The catch
  clause's rows (`typed-multi-catch`, `catch-binding-error`) moved to
  PRF-012 (D-791), which built them and does not change this: a later
  clause's block declares its names as the first's does (each clause's
  variable shadowed alike).

## I-289 — Under `// @ts-nocheck` every read of a local is refused as "an `Identifier`"

- Program (found by INT-056's rust review, round 2, 2026-11-23; the base
  gives the same, no `try` needed): `// @ts-nocheck\nfunction main():
  number { let t = 0; t = 1; return t; }`.
- TypeScript: no error (the file is not checked); JavaScript gives 1.
- Ours: two errors, "this compiler cannot lower an `Identifier` to the
  runtime's typed AST yet", at the write and the read of `t`: with the
  file unchecked, the checker records no facts of its expressions, and
  the lowering refuses a read it has no recorded type of.
- Owner: PRF-002 (row `suppression-directives`, O-10), which makes the
  directives suppress nothing in `submilli` mode, so the file is checked.
- Done by PRF-002 (D-873): a `// @ts-nocheck` file is checked in
  `submilli` mode (an intervention in
  `can_include_bind_and_check_diagnostics`), so its reads are typed and
  lower, and the pragma has its STC0022 warning. Test:
  `crates/submilli-tsc/tests/directive_rules.rs`
  (`a_nocheck_file_is_checked_and_warned`).

## I-290 — A default of an unannotated array pattern that reads an earlier name of it is refused as the type `any` (done)

- Program (found by INT-057, 2026-11-23): `function f(xs: number[]):
  number { const [a, d = a + 1] = xs; return d; }`.
- TypeScript at the pin (`tsc --strict`): no error; `a` and `d` are
  `number` (`const t: string = a + 1` is TS2322 of `number`). JavaScript
  gives `xs[0] + 1` where `xs[1]` is `undefined`.
- Ours: "this compiler cannot lower the type `any` to the runtime's typed
  AST yet", at the read `a` in the default. The checker checks the default
  first while it computes the pattern's implied type, the contextual type
  of the initializer, before `a`'s type is resolved, where the read of `a`
  is `any`; the recording point keeps that check's record of the read
  (D-230: a later check of a node already recorded records nothing). An
  annotation (`const [a, d = a + 1]: number[] = xs`) or an object pattern
  lowers.
- An over-refusal (no unsound tree). Owner: INT-060 (destructuring's
  keys and reads, D-377; was INT-059), which may record the read's final
  check or read the default's types from the symbol's.
- **Reopened by INT-060's behavior review, round 1 (D-384):** it
  reproduces where the initializer is a generic call: `function id<T>(x:
  T): T { return x; } function f(xs: number[]): number { const [a, d = a +
  1] = id(xs); return d; }` gives "this compiler cannot lower the type
  `any`" (TypeScript at the pin: no error, `a: number`; the same with `d =
  7` lowers): the pattern's implied type is the call's contextual type,
  whose check records `a` as the circular `any`. Owner: INT-061 (D-384),
  which may record the read's final check (a recording point, an
  intervention) or read the default's operands from the symbols' types.
- **Done by INT-061 (D-392):** the program's check records `a: number`;
  the record of the circular `any` came from the lowering's question
  `getTypeForBindingElementParent`, which checks the default again for
  the pattern's implied type and replaced the check's record. The typed
  facts are settled once the program's check is over
  (`Checker::settle_typed_facts`, an intervention of D-230's module): a
  question's check records only a node no check recorded. Tests
  `i_290s_generic_call_form_lowers` (`crates/submilli-tsc/tests/lowering_pattern_rests.rs`),
  `once_the_check_is_over_a_check_again_keeps_the_checks_records`
  (`typed_facts.rs`); parity `534_pattern_reads_by_index.ts`.
- **A variant stays refused (INT-061's behavior review, round 2):** a
  default that is itself a generic call, `const [s, t = id(s)] =
  id(["x"])`, gave "this compiler cannot lower the narrowing of `s`"
  (I-301); since INT-073 (D-468) the read is the plain read of `s`'s slot.
- Earlier note (INT-060, D-382): not reproduced at INT-060's
  base (2bddd52b8): the program lowers and runs as node (the fuzz judge),
  and so do a top-level, a `let`, a literal, a call, an object pattern, a
  contextual parameter, a `for…of` head, a nested pattern, a tuple, a
  closure and the assignment form; the cause of the change is not
  bisected (INT-057's D-376 changed which query the generic-value rule
  asks of a pattern's initializer, the likeliest). Tests
  `i_290s_and_i_292s_programs` (`crates/submilli-tsc/tests/lowering_pattern_reads.rs`)
  and parity `531_pattern_reads.ts` hold it.

## I-291 — The check of a deeply nested binding pattern grows with the square of its depth

- Program (found by INT-057, 2026-11-23): `interface R { a: R; v: number }
  function f(r: R): number { const { a: { a: … { v } … } } = r; return v; }`
  with the pattern nested 600 deep (a source of about 6 KB).
- The pin's checker (at the base, the declaration refused by the lowering
  too): about 6 s and 11 GB of resident memory at depth 600, 1.4 GB at
  300; TypeScript's `getTypeForBindingElement` computes the parent's type
  again up the whole pattern for each element, and `getFlowTypeOfDestructuring`
  builds a synthetic element access up the whole pattern each time
  (`getSyntheticElementAccess`), each a node of the program's store.
- The lowering adds no work of its order: a nested pattern's type is
  `getBindingElementTypeFromParentType` of the value it holds (D-373).
- The assignment form (found by INT-059's rust review, round 1): the
  pin's check of nested assignment-pattern defaults grows exponentially
  with their depth (`type N = N[]; function f(xs: N): N { let a: N = [];
  [[[a = []] = []] = []] = xs; return a; }` nested d deep: 0.01 s at 12,
  0.11 s at 16, over 100 s and 10 GB at 50), the check alone (the CLI),
  at the base too; the lowering adds nothing of its order. The object
  form has the same cause (`checkDestructuringAssignment` checks
  `<pattern> = d` and then the pattern again; found by DIA-006's rust
  review, round 2): `({ a: { a: … { z: y } … = {} as any } = {} as any }
  = v)` under `// @ts-ignore` takes 0.06 s at depth 16, 0.21 s at 18 and
  1.07 s at 20, the check alone. DIA-006's member hint of such a pattern
  reads at most 8 types and 32 levels.
- Owner: HRD-002 (budgets: work and memory end within a budget as a
  limit). Until then, a test of the lowering stays at depth 300 or less.
- INT-068 (2026-11-25): the rule of row `static-method-value-this`
  (`class_rules`) asks the checker for the type of a nested object
  pattern's parent (`get_type_for_binding_element_parent`) at each
  element named as one of the sources' static methods, a pass of the
  same order (measured by INT-068's rust review: depth 300, 2.5 s and
  4.3 GB against 1.7 s and 2.9 GB; HRD-002's with the rest).

## I-292 — A generic function as a default of an unannotated declaration's pattern is refused as a use at the pattern's implied type

- Program (found by INT-057's behavior review, round 1, 2026-11-23):
  `const o: { f?: (x: number) => number } = {}; const { f = <T,>(x: T):
  T => x } = o; console.log(f(4));`.
- TypeScript at the pin: no error; node prints 4. The parameter form
  (`function g({ f = <T,>(x: T): T => x }: { f?: (x: number) => number })`)
  lowers and runs.
- Ours: STC0036, "a value of the type `{ f?: ((x: number) => number) |
  undefined; }` used as `{ f?: (<T>(x: T) => T) | undefined; }`", at the
  initializer: the check of the initializer against the pattern's implied
  type (its contextual type, which a default widens), which the
  generic-value rule reads as a slot the value flows into
  (`generic_values`).
- An over-refusal (D-339's fail-safe). Fixed in INT-057's review, round
  2 (D-376): a pattern's initializer flows into the value the pattern
  takes apart, of TypeScript's `getTypeForBindingElementParent`
  (`generic_conversions::slot_type`), which also lowers `const { a: [x,
  y] } = r` of an interface `R`.
- Left: a plain function default of an element of an array of generic
  functions (`const [h = (x: number) => x] = xs`, `xs: (<T>(x: T) =>
  T)[]`) is refused as "a value of the type `(x: number) => number` used
  as `<T>(x: T) => T`": the default's contextual type is the element's.
  Owner: INT-060 (D-377; was INT-059).
- **Closed by INT-060 (2026-11-23, D-382):** the default of an element
  that binds a name flows into the name, of the type of its symbol
  (`generic_conversions::slot_type`), not its contextual type: no
  STC0036 at the default. TypeScript reduces the name's union of the
  element's and the default's types by subtype (here to `(x: number) =>
  number`), so the element's read flows into a plain function type: the
  write's own D-339 fail-safe ("a value of the type `<T>(x: T) => T`,
  which may hold a generic function, flowing into a pattern's name"),
  now also where a default replaces the read (an internal failure
  without it), recorded in I-293 (owner INT-047). Test
  `i_290s_and_i_292s_programs`.

## I-293 — A generic function written through an assignment pattern to a slot of another type is refused

- Program (found by INT-059, 2026-11-23): `function main(): number {
  const id = <T,>(x: T): T => x; const gs: (<T>(x: T) => T)[] = [id];
  let g: <T>(x: T) => T = id; [g] = gs; return g(1); }`.
- TypeScript at the pin: no error; JavaScript gives 1. The binding form
  (`const [g2] = gs`) lowers, and so does `g = gs[0]`.
- Ours: STC0025, "a value of the type `<T>(x: T) => T`, which may hold a
  generic function, flowing into a pattern's name", at `g`: the element's
  read and the target are two checker types, each written out as a
  generic function type of its own type parameter (`T_2`, `T_3`), so the
  lowered types differ, and D-339's fail-safe (a write converts no
  generic function) refuses the write (`patterns`' `is_value_of`).
- The same fail-safe refuses, as "… flowing into a pattern's target",
  writes TypeScript accepts whose plain forms lower (INT-059's behavior
  review, round 1): `const id = <T,>(x: T): T => x; let f: (x: number)
  => number = (x) => x; [f] = [id];`, `({ g } = { g: id })` of a `let g:
  (x: number) => number`, and `const o = { f: (x: number): number => x +
  1 }; [o.f] = [id];` (each a generic function written at a plain
  function type with no conversion; `f = id`, `o.f = id` and `const [f]:
  [(x: number) => number] = [id]` lower). JavaScript gives each target
  the function itself.
- And (INT-060, D-382) an element read past a default whose present
  read is a generic function and whose name is of another type (I-292's
  form: `const [h = (x: number) => x] = xs` of a `(<T>(x: T) => T)[]`,
  the name `(x: number) => number` by subtype reduction, or a union with
  a plain member): "… flowing into a pattern's name" at the element.
- And (INT-060's behavior review, round 2) a defaulted element by a
  generic key of an object literal (`function f<K extends "a">(k: K) {
  const { [k]: w = 0 } = { a: 1, b: 2 }; }`): the read `{ a: number; b:
  number; }[K]` flows into the name of the type `0 | { a: number; b:
  number; }[K]`; and (the rust review, round 2) a generic key in an
  assignment pattern (`function f<K extends "a" | "b">(o: { a: number; b:
  number }, k: K) { let w = 0; ({ [k]: w } = o); }`: "… flowing into a
  pattern's target", the binding form lowering).
- An over-refusal (no unsound tree), of the fail-safe that holds for a
  binding pattern's name of an annotated pattern too. Owner: INT-047
  (the conversion of generic values at writes, which D-339's defence
  waits for).

## I-294 — A deep pattern's initializer is refused as a generic value's use at its implied type

- Program (found by INT-059's rust review, round 1; the base gives the
  same of a binding pattern): `type N = N[]; function f(xs: N): N { let
  v: N = []; ({ a: [[[ … [v] … ]]] } = { a: xs }); return v; }` with the
  array pattern nested 600 or more deep (and `const { a: [[ … v … ]] } =
  { a: xs }`).
- TypeScript at the pin: no error; JavaScript takes the value apart.
- Ours: STC0036, "a value of the type `N` used as `[[[[…`", at `xs`: the
  object literal's contextual type is the pattern's implied type, which
  the generic-value rule reads at the property past its depth budget as
  undecided (D-339's fail-safe). At depth 300 it lowers.
- An over-refusal at a depth the budgets own. Owner: HRD-002.

## I-295 — A pattern as an object rest's target in an assignment

- Program (found by INT-059's behavior review, round 2, 2026-11-23):
  `function main(): void { const o = { g: 5, m: 1 }; let g = 0; ({ ...{ g
  } } = o); console.log(g); }` (and `({ a: { ...{ b } } } = o)`, `for ({
  ...{ g } } of [o]) {}`, `const v = ({ ...{ m } } = o)`).
- TypeScript at the pin: no error where the right operand is no object
  literal (TS2501, "A rest element cannot contain a binding pattern", is
  reached only through `checkObjectLiteral` of the pattern, when the right
  operand's contextual type is asked: `= { g: 1, m: 2 }` gives it); `tsc`
  accepts it too. JavaScript: an early error, `SyntaxError: \`...\` must
  be followed by an assignable reference in assignment contexts`.
- Ours: it lowers as the tree's statements say and runs, `g` written 5 (the
  rest's object, taken apart by the nested pattern), as D-371 lowers
  TypeScript's meaning where JavaScript has an early error TypeScript does
  not report (I-288).
- A gap of TypeScript itself, not of the lowering (D-173). Never reported
  to microsoft/TypeScript (AGENTS.md). PRF-001 proposed JavaScript's early
  error as a rule of the layer: row `early-error-rest-pattern`, approved (O-183, D-863)
  (rule 4: a rejection TypeScript does not make needs the operator).
  Owner: PRF-013, once the operator approves the row; until then the
  program keeps TypeScript's acceptance.


## I-296 — A string's element read past its end under `??` traps

- Program (found by INT-060's behavior review, round 1, 2026-11-23; at the
  base too): `function f(s: string): string { return s["-1"] ?? "q"; }`.
- TypeScript at the pin: no error; JavaScript gives `"q"`.
- Ours: the back end throws `MissingValueError: index -1 is out of range`;
  row `missing-value` (INT-010) says a read under `??` takes the missing
  path, which the string's element read does not.
- Owner: PRF-007 (indexing, records and arrays, §9), which builds row
  `missing-value`'s rules; an upstream note if the back end's `??` is
  the cause.
- Done by INT-010 (D-767): the read under `??` is widened and takes its
  missing path; parity `955_*.ts`.

## I-297 — The prelude's `Object` declares only `toString`

- Found by INT-060's behavior review, round 1 (2026-11-23): in `submilli`
  mode `({}).hasOwnProperty`, `valueOf`, `constructor`, `isPrototypeOf`,
  `propertyIsEnumerable` and `toLocaleString` are the pin's TS2339, as
  the runtime's prelude declares no such member of `Object`, while every
  JavaScript object inherits them. A pattern's defaulted property of an
  object literal of such a name is refused (row
  `literal-inherited-member`, D-384); a plain read is TypeScript's error.
- The prelude is the truth for the global scope (D-025): whether those
  members belong in it is the runtime's question. Owner: PRF-009 (the
  prelude rules), which may ask upstream to declare them.

## I-298 — Upstream note: a member every object inherits read by a key

- Program (found by INT-060's behavior review, round 2, 2026-11-23; at the
  base too, by `o[l]`): `function f(l: "a" | "toString"): number { const
  o = { a: 1 }; const w = o[l]; return typeof w === "function" ? -1 :
  w; }` with `f("toString")`, and its pattern form `const { [l]: w } = {
  a: 1 }`.
- TypeScript at the pin: no error (`toString` is the prelude's `Object`
  member). JavaScript gives `-1` (the inherited function).
- The back end: `MissingValueError: key "toString" is missing`: a read by
  key does not reach a member the object inherits; nor does `in`
  (`"toString" in { a: 1 }` is `false`, JavaScript's `true`: a pattern's
  defaulted read by a key of literals gives the default where node reads
  the function).
- Proposed fix (a runtime change): a read by a key that names a member of
  `Object.prototype` reads it. Upstream issue: SUB-2463 (filed 2026-11-24, the Submilli team's `interpreter` project). A `runtime` row and
  a ledger entry follow with it (D-195: found by probing beyond what the
  issue's tests reach).

## I-299 — An array held at an object type of a number index signature is read as a dictionary (done)

- Program (found by INT-061's behavior review, round 1, 2026-11-23; at
  the base too): `function f(o: string | { [n: number]: string }, i:
  number): string { return o[i]; }` called with an array from a
  `{ [n: number]: string }[]` of `[["x", "y"]]`; the pattern form `const {
  [i]: c = "d" } = o` of an `o: { [n: number]: string }` the same.
- TypeScript: accepted (an array is a value of the object type).
  JavaScript: `"x"`.
- Ours: the back end stops, "TypeError: type mismatch: expected { [key:
  number]: string }, got array": the tree reads the value by name as the
  object type's dictionary, and the value is an array, which reads
  elements by index (`keyed`'s two readings of objects, which `typeof`
  does not tell apart: I-168's class).
- Owner: INT-120 (D-661; was INT-071, CD-027, D-443; INT-065, D-412, and INT-024) (a run-time test of a value's interface, I-168: `Array.isArray`).
- Done by INT-120 (D-668 (2)): a value of an object type that TypeScript
  lets an array be is in the arrays' group too, read by index after
  `Array.isArray`, and by name otherwise; the pattern form too (test
  `an_array_held_at_an_object_type_is_told_from_the_object_by_is_array`,
  `lowering_pattern_reads`; parity 831, 835).

## I-300 — A defaulted element of a match array whose group took no part throws

- Program (found by INT-061's behavior review, round 1, 2026-11-23; at
  the base too): `const m = "ab".match(/(a)(x)?/); if (m !== null) {
  const [w, g1 = "G", g2 = "H"] = m; }`.
- TypeScript: `g2: string`; JavaScript: `g2` is `"H"` (group 2 took no
  part, its element is `undefined`, the default replaces it).
- Ours: the back end throws "MissingValueError: group 2 did not take part
  in the match; use `?? …` at the read": the read `m[2]` (typed `string`,
  as the global scope types a match group, INT-012) is within the array's
  length, and the back end's missing-value check decides a group's read by
  its own type, which the pattern's default does not widen.
- Owner: INT-010 (row `missing-value`: the reads a check reaches, listed in
  `widened_missing_reads`).
- Done by INT-010 (D-767): the pattern's default is a check of its
  element read; parity `955_*.ts`.

## I-302 — A held key's canonical index is counted a level deeper than it sits

- Found by INT-061's rust review, round 3 (2026-11-23), while fixing the
  member key's chain end (`pattern_rests::literal_chain`, which counted
  its end a level shallower than it sits; the two cancelled).
- `keyed::key_index` builds its `Sequence`'s statement and result two
  `enter`s below the sequence, but the contract's measure
  (`tree_height::check_typed` at 15a099b1) puts a `Sequence`'s result a
  level below it. Program: parity `limits.rs`' `in_blocks_member_key`
  (`xs: number[], k: "length" | "0"`, `const { [k]: v } = xs;` in `k`
  nested blocks): the contract's measure holds and the back end runs it
  at 1014 blocks; ours refuses past 1013.
- An over-refusal of one level at the tree-height limit (conservative, no
  tree past the contract's measure). Owner: HRD-002 (budgets at their
  edge), which measures each height row against the contract's own
  measure.

## I-304 — A value of `String` beside a type parameter's value in `??` is refused

- Found by INT-058's long fuzz (seed `0x4058`, 2026-11-23; not a label's).
  Program: `let g0: String = "a"; function f<T>(a: T): number { return
  [(a ?? g0), 1].length; }`, `main` returning `f("")`.
- TypeScript: accepted; JavaScript `2`.
- Ours: STC0025 "a value of the type `String` used as `T`" (the generic
  conversion's fail-safe refusal, D-339): the `String` interface's value
  converted to the slot of the type parameter in the `??`'s value. An
  over-refusal (no unsound tree). The same run's other refusal, a `T`
  passed to a callee of `StringConstructor | ((v: unknown) => string)`,
  is I-257's.
- The same with `||` (INT-071's long fuzz, seed `0x71`, 2026-12-06; no
  construct of that issue): `function f<T>(a: T, b: Object, c: String):
  string { const h = { a: a, b: b, c: c }; return (a || h.c) ? "y" : "";
  }`.
- Owner: INT-047 (the lift of row `generic-value-conversions`).

## I-305 — Upstream note: a checked cast to a bigint literal type always throws

- Program (found by INT-023's behavior review, round 1, 2026-11-24,
  through upstream's back end at `15a099b1`): `function main(): number {
  const u: unknown = 5n; try { const v = u as 5n; return Number(v); }
  catch { return 7; } }`.
- JavaScript `5`; TypeScript accepts it, and the value is a `5n` (O-40's
  check passes it).
- The back end: `7`: its structural test (`emit_structural_test_inner`,
  `codegen/cast_check.rs` at the pin) has no arm of `BigIntLiteral` and
  answers false (upstream's own front end rejects the target, "bigint
  literal types aren't supported as `as` targets").
- Proposed fix (a runtime change): test a bigint literal as a number
  literal is tested, by its value.
- Upstream issue: SUB-2464 (filed 2026-11-24, the Submilli team's `interpreter` project). Records: row `cast-bigint-literal` (§12);
  parity `853_cast_to_a_bigint_literal.ts` (the program above, `// result:
  5`) with its ledger entry (`result 7`), and, since INT-121, the getter's
  check of a static narrowed to a bigint literal read before its
  initializer (I-422: `class D extends B { static override s: 1n | 2n = 1n;
  … }` over `static s: bigint = 1n`, JavaScript `1`; the back end throws
  the field's `TypeError`), parity `852_static_narrowed_to_a_bigint_literal.ts`
  with its ledger entry (INT-121's rust review, round 3).

## I-306 — Upstream note: a checked cast of `null` to `T & {}` traps

- Program (found by INT-023's behavior review, round 1, 2026-11-24):
  `function nn<T>(x: T): T & {} { return x as T & {}; } function main():
  number { try { nn<number | null>(null); return 1; } catch { return 2;
  } }`.
- JavaScript `1` (the cast is nothing); O-40: the check of `T & {}`
  fails for `null`, a catchable `TypeError`, so `2`.
- The back end: an uncatchable Wasm trap, `null reference`: the test of
  the intersection's type parameter part dereferences the value before
  the `{}` part rules `null` out.
- Proposed fix (a runtime change): test an intersection's parts with the
  `null` and `undefined` checks first, or the type parameter's descriptor
  test on a null value without a dereference.
- Upstream issue: SUB-2465 (filed 2026-11-24, the Submilli team's `interpreter` project). Records: row `cast-generic-intersection-null`
  (§12); the parity script waits for the issue's id (D-219):
  `tests/lowering/<n>_cast_of_null_to_a_generic_intersection.ts` with the
  program above (`// result: 2`) and its ledger entry `<issue>	throws
  null reference	(nothing)`.

## I-307 — Upstream note: a match array's carrier in another interface's test fails codegen

- Program (found by INT-023's behavior review, round 1, 2026-11-24):
  `interface Hit { index: number; input: string } function main(): number
  { const u: unknown = /b/.exec("abc"); try { const h = u as Hit; return
  h.index + h.input.length; } catch { return 70; } }`.
- JavaScript `4`; TypeScript accepts it (`const h: Hit = r` checks), and
  the value is a `Hit` (O-40's check passes it).
- Our tree: `Hit`'s runtime test names the `RegExpMatch` carrier (I-110,
  D-399: a host value whose interface TypeScript relates to the instance;
  no array carrier admits it, as `Hit` requires `index`).
- The back end: codegen fails, internal failure "regex array declares
  groups": its test of a match array's carrier reads the tested
  interface's `groups` member (`cast_check.rs` at the pin), which only the
  match arrays' own interfaces have (also `interface HasIndex { index:
  number; length: number }`, whose `length` the match's `Array` base
  gives, round 2). (Where an array carrier admits the
  value, as at `Object` or `{ length: number }`, the lowering names no
  match-array carrier, which would add nothing.)
- Proposed fix (a runtime change): test a match-array carrier by the
  match's own fields, not by the tested interface's members.
- Upstream issue: SUB-2466 (filed 2026-11-24, the Submilli team's `interpreter` project; Done upstream on 2026-12-08, after the contract pin `19268bf9`). Records: row `match-array-carrier` (§12); the
  parity scripts `962_cast_of_a_match_to_an_interface.ts` (the program
  above, `// result: 4`) and `961_match_array_held_at_an_interface.ts`
  (INT-009: upstream's curated package `@submilli/google-sheets` fails
  codegen on our tree by this cause, for `interface SheetPropertiesPatch`,
  all of whose members are optional, one `index?: number`, in a package
  that calls `RegExp#exec`), each listed in the ledger under SUB-2466; the
  re-pin that brings the fix removes them. Since INT-142 an object type's
  test names the carrier too where no array carrier admits the value
  (I-673, D-784): `553_casts_of_values_at_object_types.ts` (`(match as {
  index: number }).index`) is in the ledger under SUB-2466 as well. Since
  PRF-025 (D-962) the package stops before codegen at row
  `path-narrowing-across-calls`'s errors, so the curated comparison no
  longer shows the codegen line; the two parity scripts keep the cause.

## I-308 — A cast of a value that holds a generic and a plain function is refused

- Programs (found by INT-023's rust review, round 1, 2026-11-24, by
  casting the values of parity `442`, `445`, `466`, `467`, `470` to `472`
  and `480` to their declared types): a value that holds a generic
  function at a type its slots convert it to, cast to that type (`load as
  Loader | undefined` of a `load<T>(key: string): T | undefined`).
- TypeScript: accepted; the cast is the value.
- Ours: STC0025 "a value of the type `<T>(key: string) => T | undefined`
  used as `Loader | undefined`" (`refuse_unconverted`: a cast to a type
  the generic value converts to in no one way, row
  `generic-value-conversions`). The same flow without the cast lowers.
- Owner: INT-047 (the conversions of generic function values), with the
  cast as a flow of its operand.

## I-309 — A method read through `satisfies` or a cast to its own type and called is refused

- Programs (found by INT-023's rust review, round 3, 2026-11-24):
  `const xs = [1, 2]; (xs.push satisfies unknown)(4)` and `(xs.push as
  typeof xs.push)(3)`.
- TypeScript: accepted. JavaScript: a method call with `this` bound, as
  `(xs.push)(4)` is (the array grows).
- Ours: STC0025 "the method `xs.push` read as a value": the callee route
  takes the parenthesized member as the method's call, but not through a
  `satisfies` or an identity cast, which `lower_expression` and
  `named_receiver` step through (`(Math.max satisfies …)(2, 3)`, a
  namespace's function, lowers).
- Owner: INT-054 (a method read as a value and its receiver), stepping
  the callee through `casts::transparent_operand`.
- Done by INT-054 (D-433): the call route steps its callee through a
  `satisfies` and a cast to its own type as through parentheses (parity
  `626_method_called_through_a_transparent_cast.ts`, `1,2,4,3|6|b|3`); a
  cast to another type is a value's, the method read as a value
  (EXT-001).

## I-310 — An optional method of a script's interface is a required one in the tree

- Program (found by INT-062's probes, 2026-11-24, through upstream's back
  end at `15a099b1`): `interface O { p: number; om?(): string }
  function main(): number { const o: O = { p: 2 }; const x = ((v: O): O
  => v)(o) as O | undefined; return x === undefined ? 0 : x.p; }`.
- JavaScript `2`; TypeScript accepts it (`om` is optional).
- Ours: the interface's `om` is a `TypedInterfaceMember::Method`, which
  has no `optional` (the contract's shape: upstream's own front end
  drops it there too, keeping it only in its `MethodSig`), so the back
  end's run-time test of `O` requires it: where a value of `O` is tested
  (a value the runtime-values pass widened, then cast), the run throws
  `TypeError: type mismatch: expected O | undefined, got object at
  $["om"] (expected () => string, got undefined)`. An optional property
  of a function type (`om?: () => string`) runs as JavaScript.
- A plain cast reaches it (above). An optional chain did too, on a value
  the back end widened (`m.get("a")?.p`, `xs.find(…)?.p`, an argument of
  an array's element: the chain's view was a `Cast`, which the back end
  tests against `O` where the value was widened; found by INT-062's
  behavior review, round 2): the chain's view is a `Narrowed` read since
  D-405, as the plain `x === undefined ? undefined : x.p` is, and runs
  (parity `566`).
- Owner: INT-063 (D-412; was INT-024; a class's optional method is refused there, D-414) (the methods of classes and interfaces, and the run-time
  test of a value's interface): lower an optional method as an optional
  property of its function type where every route reads it so, or
  propose `optional` on `TypedInterfaceMember::Method` (a `Proposed`
  contract row); until then the tree keeps the method required.

## I-311 — `?.` of a read TypeScript types as present, which may find no value, is the plain access

- Programs (found by INT-062's design and its behavior review, round 1,
  2026-11-24): `function f(r: Record<string, { x: number }>, k: string):
  number | undefined { return r[k]?.x; }` called with a key `r` lacks; and
  the commoner array and tuple forms, `function g(xs: { x: number }[]):
  number | undefined { return xs[3]?.x; }` of `[{ x: 1 }]` (the back end:
  `MissingValueError: index 3 is out of range for xs (length 1); …`).
- JavaScript `undefined`; TypeScript accepts it and types `r[k]` as `{ x:
  number }` (no `noUncheckedIndexedAccess`), so the `?.` tests nothing
  in its eyes.
- Ours: a `?.` of a value TypeScript types as never nullish is the plain
  access (D-403), and the back end throws `MissingValueError` at the read
  of the missing key. Row `missing-value` (INT-010) names "the base of
  `?.`" among the checks a maybe-missing read reaches, which takes its
  missing path: the read is held at `T | undefined` and tested.
- Owner: INT-010, which lowers the missing reads and their side tables:
  a `?.` whose value is a read that may find no value tests it as a
  testing `?.` does.
- Moved to INT-140 (D-766, the split of INT-010): the chain's held form
  is chosen where the lowering builds the chain, before INT-010's
  post-pass runs.
- Done by INT-140 (D-775): a `?.` of a value TypeScript types as never
  nullish tests it where the value is a read that may find no value
  (row `missing-value`'s criterion) and the chain's type has room for
  `undefined` (no member a type parameter, not `never`): the held value
  is typed `T | undefined`, and where the chain's type has no
  `undefined`, its missing value is a local the post-pass holds, read at
  the chain's type, so a check or a place whose type names `undefined`
  sees `undefined` and every other read throws the read's
  `MissingValueError` ("`xs[3]` on line 3 found no value"). Parity
  `967_*.ts` to `970_*.ts`. A chain whose type has a type parameter
  member stays the plain access (I-684, owner INT-143 once the operator
  approves CD-047); a read TypeScript narrows to `never` stays I-669's
  (INT-141).

## I-312 — A member read through a generic intersection `T & {}` fails internally

- Program (found by INT-062's behavior review, round 1, 2026-11-24; the
  base has it): `interface X { a: number } function g<T extends X>(x: T &
  {}): number { return x.a; }`.
- TypeScript: accepted (`x.a` is `number`).
- Ours: an internal failure, "the typed AST is invalid: a field read names
  no property of its receiver's type" (the read's receiver is the
  intersection's view, whose object part `{}` declares no `a`). A chain
  reaches it only where the author writes `(T & {}) | undefined`; the
  chain's own view of `T | undefined` (`T & {}` of an unbounded `T`) is
  read through `T`'s members (parity `565`).
- Done by INT-073 (D-466): this program, a member of a written `T & {}`
  of a bounded `T`, is read through the value's view as its constraint
  (`lower_receiver`; parity `682_non_nullable_generic_receivers.ts`). The
  unbounded `T`'s below stays.
- A method the value decides, of the same receiver, fails too (INT-062's
  behavior review, round 2): `function f<T>(v: T & {}): string { return
  v.toString(); }` with `f(1)`, and the same after a narrowing, `function
  f<T>(v: T) { if (v !== undefined && v !== null) { return v.toString(); }
  return undefined; }`: "a cast that is no view of a held receiver"
  (JavaScript `"1"`); a chain reaches it only through `(T & {}) |
  undefined` (`x?.toString()`).
- Owner: INT-047 (generic values). (I-217, of the same family, is done by INT-088, D-523; I-258,
  a member of a bounded `T`'s value made non-nullable, `t!.m()`, is done
  by INT-073, D-466: viewed through the constraint where it has members.)

## I-313 — `o.m?.()` calls the member's function without its receiver

- Program (found by INT-062's behavior review, round 1, 2026-11-24): `o.m?.()`
  of an optional method or field function, held and called as a value
  (`CallClosure`), where JavaScript passes `o` as `this`.
- Not observable at INT-024: O-60 refuses `this` outside a class, and a
  class's method held through an object type's optional method and called
  (`o.m?.()` of a `{ m?(): number }` given an instance whose `m` reads
  `this`) runs as JavaScript (probed 2026-11-24); a class's own optional
  method is refused (INT-063), and the prelude declares no optional method.
- Owner: INT-063 (D-412; was INT-024): once a class's own optional method lowers,
  the held call passes the receiver (a `MethodCall` on the held receiver,
  or the closure's receiver), as `o.m()` does.

## I-314 — A missing key read through `T[K]` throws where JavaScript gives `undefined`

- Program (found by INT-062's rust review, round 3, 2026-11-24, with and
  without a chain; the base has it): `function h<T>(o: Partial<T>, k:
  keyof T): string | undefined { const v = o[k]; return v === undefined ||
  v === null ? undefined : String(v); }` with `h<{ a: number }>({}, "a")`
  (and `o[k]?.toString()` alike).
- JavaScript `undefined`; TypeScript types `o[k]` as `T[keyof T] |
  undefined`.
- Ours: the back end throws `MissingValueError: key "a" is missing from
  `o``: the lowering lists no generic read whose missing key reads
  `undefined` (the contract's `missing_reads_undefined`, row
  `missing-value`).
- Owner: INT-010, which lowers the missing reads and their side tables.
- INT-080 (2026-11-26): the same of an interface's value by a key of a
  type parameter of one name's bound, `i[k] === undefined` and `i[k]?.()`
  of an `i: { f?: () => number }`, `K extends "f"`, given `{}` (the
  read is the element by the key's name, `I[K]`, viewed through its
  constraint where it is called, D-471).
- INT-064 (2026-11-25): the same of a class's instance by a key of a
  type parameter (row `class-generic-key`): `class P { m(): number {
  return 1; } n?(): number; }`, `p[k]?.()` and `p[k] !== undefined` of a
  `K extends "m" | "n"` at `"n"`: JavaScript `undefined`, `false`; ours
  `MissingValueError: key "n" is missing` (a bodyless optional method has
  no slot until written). Same owner.
- Done by INT-010 (D-767) for the reads with no `?.`: the generic read
  whose base constraint holds `undefined` is in `missing_reads_undefined`,
  and the interface's and the class's forms run (`true`, `false`); parity
  `955_*.ts`. The chain forms (`o[k]?.toString()`, `i[k]?.()`,
  `p[k]?.()`) are INT-140's (D-766).
- Done by INT-140 (D-775) for the chain forms: `o[k]?.toString()`,
  `i[k]?.()` and `p[k]?.()` give `undefined` where the key is missing
  (parity `970_*.ts`).

## I-315 — A method of a value of `Parameters<F>` gives a module that does not load

- Program (found by INT-062's round-4 sweep, 2026-11-24, with and
  without a chain; the base has it): `function f<F extends (a: number)
  => unknown>(x: Parameters<F> | undefined): string | undefined { return
  x === undefined ? undefined : x.toString(); }` with `f<(a: number) =>
  number>([3])`.
- JavaScript `"3"`; TypeScript accepts it.
- Ours: the back end's module does not load (`type mismatch: expected
  (ref $type), found (ref null $type)`); the same with `x?.toString()`.
  Not decided whose (the lowering of a generic tuple `Parameters<F>`, or
  the back end's): the owner decides and records it as D-190 says.
- Owner: INT-047 (generic values).

## I-316 — A member of a value of `Exclude<T, null>` is refused by a kind's name

- Program (found by INT-062's rust review, round 4, 2026-11-24; the base
  has it, with no chain): `function f<T extends { a: number } | null>(x:
  Exclude<T, null>): number { return x.a; }`.
- TypeScript: accepted.
- Ours: STC0025 "a `PropertyAccessExpression`" (a defence's phrase); the
  same in a chain, `x?.a` of `Exclude<T, null> | undefined`.
- Owner: INT-047 (generic values: a member through a conditional type's
  constraint).

## I-317 — Upstream note: `JSON.stringify` of a class's instance writes its accessors

- Program (found by INT-024's behavior review, round 1, 2026-11-24,
  through upstream's back end at `e8c43808`): `class P { n = 1; get dbl():
  number { return this.n * 2; } } function main(): number {
  console.log(JSON.stringify(new P())); return 0; }`.
- JavaScript: `{"n":1}`: `JSON.stringify` writes an object's own
  enumerable properties, and an accessor of a class is its prototype's.
- The back end: `{"dbl":2,"n":1}`. `Object.keys`, a spread, `for…in` and
  `Object.values` leave the accessor out, as JavaScript does.
- Our tree: upstream's own form of a class with an accessor (the
  property in the entry's `fields`, its `AccessorSig` beside it; the
  `TypedClassDecl`'s `accessors`), as upstream's `infer/classes.rs`
  writes it.
- Proposed fix (a runtime change): let `JSON.stringify`'s walk of a
  class's instance skip the accessors' names, as its key enumeration
  does.
- Upstream issue: SUB-2483 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `json-stringify-class-getter`
  (§12); the parity script waits for the issue's id (D-219).

## I-318 — Upstream note: a `private` field is hidden from `in` and `JSON.stringify`

- Program (found by INT-024's behavior review, round 2, 2026-11-24,
  through upstream's back end at `e8c43808`; reproduced by the
  implementer): `class P { private secret: number = 1; pub: number = 2; }
  function main(): string { return String("secret" in new P()) +
  JSON.stringify(new P()); }`, and the parameter property's form
  `class P { constructor(private secret: number) {} }`.
- JavaScript: `true{"secret":1,"pub":2}`: TypeScript's `private` is a
  check of the compiler alone, and the field is an own enumerable
  property of the instance.
- The back end: `false{"pub":2}` (`false{}` of the parameter property).
  `Object.keys`, a spread, `for…in` and `Object.hasOwn` see the field;
  `protected` is not affected.
- Our tree: upstream's own form of a `private` member
  (`Visibility::Private` on the `TypedClassField`), which the runtime
  reads as hidden where `in` and `JSON.stringify` walk an object.
- Proposed fix (a runtime change): let `in` and `JSON.stringify` see a
  `private` field as an own property, as the key enumeration does;
  `Visibility` stays the compiler's check (a `#private` name, which
  JavaScript does hide, is CD-028's, INT-130, D-729).
- Upstream issue: SUB-2484 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `private-field-visibility`
  (§12); the parity script waits for the issue's id (D-219).
- Fixed upstream at `465e9495` (INT-091's re-pin, D-689): SUB-2484
  (submilli-runtime #473); parity `855_private_field_visibility.ts` runs
  `true|true|true|true`.

## I-322 — An interface whose base is a class renders without its base

- Program (INT-063, D-420): `class P { x = 1 } interface Q extends P { z:
  number }`, the interface exported by a package.
- TypeScript: `Q`'s base is `P` (`getBaseTypes`): an importer's checker
  reads `x` as `P`'s and a value of `Q` as one of `P`'s type where `P`
  has no private member.
- Ours: the interface's entry and declaration hold `P`'s members and no
  base (CD-005's row leaves a class base out, and a `ClassRef` in
  `extends` stops upstream's back end at `e8c43808`: "type nesting
  exceeds the compiler limit of 512 levels"). A script reads the same
  members and runs as JavaScript; a package's rendered declaration
  (INT-007) would write `interface Q { … }` with no `extends P`.
- Owner: INT-135 (D-750; D-720, D-721). INT-007 decided it: an exported
  interface over a class of public members alone is its flattened
  members, which TypeScript reads the same (such a class is structural);
  one over a class's private, protected or `#` member is a planned refusal
  (STC0025 "the interface `Q`, which a package exports, over a class's
  non-public member `x`"), since a consumer would read the member as
  public. INT-135 proposes CD-005's class base if the form needs it. Test:
  `crates/submilli-tsc/tests/lowering_packages.rs`
  (`an_exported_interface_over_a_class_s_non_public_member_is_a_planned_refusal`).
- **Re-owned by INT-135 (2026-12-08, D-755) to INT-139:** the class base
  needs a contract form CD-005's approval excludes; CD-044 (`Proposed`)
  proposes a `ClassRef` in an interface's `extends`. The refusal's note
  names CD-044 and INT-139.

## I-323 — An instance field read before its initializer has run

- Program (found by INT-063's behavior review, round 1, 2026-11-24): a
  base's field initializer or constructor that calls a method a subclass
  overrides, which reads a field of the subclass: `class A { a: number =
  this.m(); m(): number { return 1; } } class B extends A { b: number =
  10; m(): number { return 2 + (this.b ?? 100); } }`, `new B().a`; the
  class alone reaches it too (`class C { a = this.m(); b = 1; m() {
  return this.b; } }`).
- TypeScript: accepts it, and types `this.b` as `number`.
- JavaScript: the subclass's fields are defined after the base's
  constructor returns, so `this.b` is `undefined`: `102`.
- Upstream's back end (at `e8c43808`): the field's slot holds its
  type's default before its initializer runs, `NaN` of a number: `NaN`.
- A variant (found by INT-063's behavior review, round 2): a field a
  subclass redeclares with no initializer, assigned in its constructor
  and read between `super()` and the assignment (`class A { x: number =
  1; getX(): number { return this.x; } } class B extends A { x: number;
  constructor() { super(); const seen = this.getX(); this.x = seen + 1;
  } }`, `new B().x`): TypeScript accepts it (`strictPropertyInitialization`
  trusts the assignment); JavaScript defines `B`'s `x` as `undefined`
  when `super()` returns, `NaN`; the back end keeps `A`'s value (one slot
  a name along the chain), `2`. Under a suppression directive (TS2612)
  the redeclaration alone reads `A`'s value where JavaScript reads
  `undefined`.
- A variant through `in` (found by INT-065's review, round 4,
  2026-11-26): `class P { constructor() { console.log("z" in this); } }
  class Q extends P { z = 5; }`, `new Q()`: JavaScript prints `false` (the
  subclass's field is defined after the base's constructor returns); the
  back end's instance has the field's slot already, `true`; and where
  `"z" in this` narrows a read (`this.z`, INT-065's dispatch by class,
  D-444), the read gives the slot's default where JavaScript reads
  nothing.
- A soundness hole of TypeScript's: row `instance-field-early-read`
  (`Proposed`, rule 4), whose decision picks the meaning (the back end's
  default, a run-time check, or a rejection). Owner: PRF-008 (the
  soundness rows' rules), once the operator decides.
- The operator decided row `instance-field-early-read` (O-165, D-450): the
  read throws. INT-121 (D-685): the tree is the program's, and the throw is
  the back end's to give: upstream note I-576 (to file), with the `in` and
  `Object.keys` variant, which the same tracking of a slot's initialization
  makes JavaScript's.


## I-324 — Upstream note: a derived constructor's `this` is not checked

- Programs (found by INT-063's behavior review, round 1, 2026-11-24,
  through upstream's back end at `e8c43808`): a second `super()`, which
  TypeScript accepts (`class A { constructor() { console.log("A"); } }
  class B extends A { constructor() { super(); try { super(); } catch (e)
  { console.log(String(e instanceof ReferenceError)); } } }`); and under
  a suppression directive, `this.v = 3` before `super()` (the pin's
  TS17009), `super.m()` before `super()` (TS17011, found by INT-063's
  rust review, round 2) and a derived constructor with no `super()`
  (TS2377).
- JavaScript: the second `super()` runs `A`'s constructor, then throws a
  `ReferenceError` (`this` is bound already): `A`, `A`, `true`. `this`
  or `super.m` before `super()` throws a `ReferenceError`, and so does a derived
  constructor that returns with no `super()`.
- The back end: `A`, `A`, and no throw; `this.v = 3` before `super()`
  writes; `new B()` of no `super()` returns an instance.
- Our tree: upstream's own `SuperCtorCall`, at each `super()` where the
  program calls it.
- Proposed fix (a runtime change): track whether a derived constructor's
  `this` is bound, and throw JavaScript's `ReferenceError` at a second
  `super()`, at a use of `this` before the first, and at a return with
  none.
- Upstream issue: SUB-2485 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `derived-constructor-this`
  (§12); the parity script waits for the issue's id (D-219).

## I-325 — Upstream note: a class's base declared after it is read as initialized

- Program (found by INT-063's behavior review, round 1, 2026-11-24,
  through upstream's back end at `e8c43808`): `function main(): number {
  console.log("ran"); return 0; } // @ts-ignore\n class B extends A { b =
  2; } class A { a = 1; }` (the pin's TS2449, under a suppression
  directive).
- JavaScript: the `extends` clause reads `A` where `B` is defined, before
  `A`'s declaration: a `ReferenceError` where the script loads, and
  `main` does not run.
- The back end: `ran`, `0`: the class's base is no read its
  `class_declaration_points` guard covers.
- Our tree: upstream's own form (`ClassExtends` of `A`, both classes'
  declaration points in the order of the source).
- Proposed fix (a runtime change): read a class's base where its
  declaration point is, through the guard of a use before the base's
  declaration (`codegen/init_guard.rs`).
- Upstream issue: SUB-2486 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `class-base-before-declaration`
  (§12); the parity script waits for the issue's id (D-219).

## I-326 — Upstream note: an `Error` subclass's own `message` field is not enumerable

- Program (found by INT-063's behavior review, round 1, 2026-11-24,
  through upstream's back end at `e8c43808`): `class E2 extends Error {
  override message = "fixed"; code = 4; } const b = new E2("x");
  Object.keys(b).join(",") + "|" + JSON.stringify(b)`.
- JavaScript: the field defines the instance's own enumerable `message`
  over the one `Error`'s constructor defined (not enumerable):
  `message,code|{"message":"fixed","code":4}`.
- The back end: `code|{"code":4}`: the redeclared `message` keeps the
  base's slot, not enumerable (the reverse of I-180's spread, which
  copied a plain error's `message` until `a9c910fb`, row `error-spread`).
- Our tree: a field `message` of the subclass's declaration over the
  global `Error`'s, as upstream's front end writes a redeclared field.
- Proposed fix (a runtime change): make a class field that redeclares
  an `Error`'s `message` or `name` an own enumerable property, as
  JavaScript's field definition does.
- Upstream issue: SUB-2487 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `error-subclass-message-field`
  (§12); the parity script waits for the issue's id (D-219).

## I-327 — Upstream note: an override with more parameters stops the compile

- Program (found by INT-063's reviews, round 2, 2026-11-24, through
  upstream's back end at `e8c43808`): `class A { m(x: number): number {
  return x; } } class B extends A { m(x: number, y: number = 10): number {
  return x + y; } } function main(): number { console.log(new B()
  instanceof A); return 0; }`; also `m(x: number, y?: number)`, and a rest
  override (`m(...xs: number[])` over `m(x: number, y: number)`).
- TypeScript: accepts each (an override may take more optional
  parameters, and a rest).
- JavaScript: `true`; `new B().m(1, 2)` is `3`, and `(b as A).m(1)` is `11`.
- The back end: codegen stops, "class method slot ABI has the wrong
  parameter count", with no call of `m`; with one, "call ABI argument
  count mismatch". Upstream's own front end rejects only an override of
  fewer parameters (`typechecker/infer/classes.rs`).
- Our tree: each method of its own parameters, as TypeScript declares
  them (`TypedClassMethod`), the override in the subclass's vtable slot.
- Proposed fix (a runtime change): give a vtable slot the base's
  parameters, and fill an override's extra parameters with their
  defaults (`undefined` of an optional one) where it is called through
  the slot; a rest override packs the slot's arguments.
- Upstream issue: SUB-2488 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `override-extra-parameters`
  (§12); the parity script waits for the issue's id (D-219). The rest
  form may also be row `rest-and-overrides`' (O-35, PRF-018), which
  decides whether an override may replace parameters with a rest.
- Fixed upstream at `465e9495` (INT-091's re-pin, D-689): SUB-2488
  (`2deb070f`); parity `856_override_extra_parameters.ts` runs
  `true|11|3|2`.

## I-330 — Upstream note: `super(…)` in a `for` loop's head stops the compile

- Program (found by INT-066, 2026-11-24, through upstream's back end at
  `e8c43808`; I-329's form): `class A { v: number = 1; } class Looped
  extends A { constructor() { for (super(); false; ) {} this.v = 9; } }
  function main(): number { return new Looped().v; }`; and the
  incrementor's (found by INT-066's behavior review, round 2): `let n =
  0; class A { constructor() { n++; } } class L extends A { constructor()
  { let i = 0; for (; i < 1; super()) { i++; } } } function main():
  number { new L(); console.log(n); return 0; }` (JavaScript prints `1`).
- TypeScript: accepts it. JavaScript: the initializer runs `super()`
  once and its value is discarded; `9`.
- The back end: the compile stops, "a subclass constructor must call
  `super(...)` on every path: this constructor can finish without calling
  `super(...)`", where the loop's initializer runs on every path.
- Our tree: the `For`'s initializer the `SuperCtorCall` of the base, as
  an expression statement's (INT-066 lowers a `super(…)` in a `for`
  loop's initializer and incrementor, I-329).
- Proposed fix (a runtime change): count a `for` loop's initializer as
  run on every path in the rule that a derived constructor calls
  `super(...)`, and its incrementor where the loop's body runs once (or
  leave the rule to JavaScript's run-time `ReferenceError` there).
- Upstream issue: SUB-2489 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `super-in-for-head` (§12); the
  parity script (the program above, `// result: 0` of a self-check)
  waits for the issue's id (D-219).

## I-331 — A key of hundreds of names stops at the nesting limit with a help that does not apply

- Program (found by INT-066's rust review, round 1, 2026-11-24): a class
  of 600 fields `f0` … `f599`, and `function f(p: P, k: "f0" | … |
  "f599"): number { p[k] = 1; return p[k]; }`.
- TypeScript: accepts it. JavaScript: writes and reads the property the
  key names.
- Ours: the tree's chain of the key's tests (`class_keys`, two levels a
  name in a write) passes the lowering's nesting limit, a
  `CompilerFailure::Limit` ("lowered expression nesting exceeds the
  compiler limit of 1024 levels") whose help, "split long operator
  chains, template literals or spreads into intermediate declarations",
  names no repair such a program can follow. Bounded (3,000 names stop at
  the same limit), no crash.
- Owner: HRD-002 (budgets: a limit's help that names the construct, or a
  chain of the tests balanced so its height grows with the logarithm of
  the names).

## I-332 — A checked cast to an intersection of two classes is tested as an object shape

- Program (found by INT-066's behavior review, round 1, 2026-11-24; the
  base `c06f3d69e` lowers it the same): `class N { n = 1; } class M { m =
  2; } function main(): number { const x = new N() as N & M; return x.n;
  }`.
- TypeScript: accepts it; JavaScript returns `1` (a cast runs nothing).
- Ours: a `Cast` whose check is the object shape `{ m: number; n: number
  }`, which the back end tests and throws `TypeError: type mismatch:
  expected { m: number; n: number }` (row `checked-as`, O-40's checked
  cast), where a cast to `N & { extra?: number }` is refused ("a cast to
  `N & Extra`", row `cast-targets`). Whether a class's instance passes
  the test of an intersection with another class is the run-time test of
  a value's interface.
- Also (INT-120's behavior review, round 1, 2026-12-03; the base the
  same): an intersection of a class of no method with other data, which
  the lowering writes as one object type (`u as Shape & { code: number }`,
  `(e as Error & { code: number }).code`), is tested by that shape, not
  nominally (D-667): `class Shape { constructor(readonly sides: number)
  {} } function c(u: unknown): Shape { const s = u as Shape & { code:
  number }; return s; } function main(): number { const s = c({ sides: 1,
  code: 2 }); return s instanceof Shape ? 1 : 2; }` stops with an
  uncatchable `cast failure` trap where JavaScript returns 2 (the object
  passes the shape's test and is then held as a `Shape`). A class of
  methods there is refused (row `cast-targets`).
- Owner: INT-131 (D-729; the run-time test of a value's interface, CD-027, I-067; was INT-071, INT-065, D-443).

## I-334 — A value of another type under a suppression directive gives a module that does not load, or a trap

- Program (found by INT-066's rust reviews, rounds 2 and 4, 2026-11-25;
  the base `c06f3d69e` fails the same, no class's): `function main():
  void { // @ts-ignore\n const k: "x" | "y" = 3; console.log(k); }`; also
  `const a: A = 5` of a class `A`, `const q: string = g` of a `number`
  global, `= f()` and `= A.s`; and stores, `g = "s"`, `A.s = "s"` (and
  INT-066's static accessors: `const q: string = A.p`, `A.p = "s"`; and
  INT-067's own property of a subclass and its held static methods,
  `D.s = "x"` of a `D` that inherits a `number` static, `C.sm = 5`).
- TypeScript: the pin's TS2322, hidden by the directive. JavaScript:
  holds and prints the value.
- Ours: the tree declares or writes the binding at its declared type and
  stores the value; upstream's back end does not load the module ("type
  mismatch: expected (ref $type), found (ref $type)") where a read is
  stored, and traps ("cast failure") where a store is checked.
- Owner: PRF-002 (row `suppression-directives`, which decides what a
  hidden error's program is).
- Also (INT-071's rust review, round 1, 2026-12-06; the base `74b150793`
  fails the same): a value of `unknown` at a `number` place, `function
  main(): number { const u: unknown = 1; // @ts-ignore\n const x: number =
  u; return x; }` (and `const u: unknown = Map`, the contract's
  `ClassValue`): the back end's `Internal { stage: Codegen, "dynamic
  number conversion collected" }`, where JavaScript returns the value.
- Done by PRF-002 (D-873): the value's TS2322 is reported, and the program
  does not run. Test: `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-336 — The pin names a class member `[-0]` or `[+1]` otherwise than JavaScript keys it

- Program (found by INT-066, D-425; measured by INT-067, 2026-11-25):
  `class C { [-0] = "neg zero"; [+1] = "plus one"; } const c = new C();
  console.log(Object.keys(c).join(","), c["-0"], c["+1"]);`.
- TypeScript: accepts it, and types `c["-0"]` and `c["+1"]` as `string`:
  the binder names a class member's computed name of a signed numeric
  literal by the operator's text and the digits (`"-0"`, `"+1"`;
  `binder/binder.go:333-340`; the helper
  `GetPropertyNameForPropertyNameNode`, `ast/utilities.go:3290-3302`,
  gives `"-0"` and `"1"`), while `c[0]`,
  `c[1]` and `c["0"]` are TS7053. JavaScript: the keys are ToPropertyKey of
  the values, `"0"` and `"1"`: `0,1 undefined undefined`. An object
  literal's `{ [-0]: "a" }` is named `"0"` by the checker
  (`checker/checker.go:13477-13482`), as JavaScript keys it; only a class's
  member, an instance's or a static, takes the binder's name.
- A defect of TypeScript itself; recorded here only (no report to
  microsoft/TypeScript). Row `computed-name-key` (`Proposed`).
- Ours: refused, "the computed name `[-0]` of a member of the class `C`"
  (INT-066, D-425).
- Owner: INT-068, done (D-431): the operator approved row
  `computed-name-key` (O-155, D-430); the rule after the check rejects
  `[-0]` and every `[+n]` of a class member (STC0037, `class_rules`).

## I-337 — Upstream note: a method named `constructor` duplicates the constructor's export

- Program (found by INT-067, 2026-11-25): `class C { v: number = 2;
  ["constructor"](): number { return 1; } } function main(): void {
  const c = new C(); console.log(c.constructor(), c.v); }`.
- JavaScript: `1 2`: a computed name `["constructor"]` defines a method of
  the prototype named `constructor` (no constructor), which the call reads.
- Back end at `e8c43808`: does not load the module ("duplicate export name
  `main#C#constructor` already defined"): `codegen/classes.rs`
  (`exported_funcs`) exports a class's constructor as `<class>#constructor`
  and each method as `<class>#<method>`, which a method named
  `constructor` shares.
- Ours: upstream's own form, a `TypedClassMethod` named `constructor`
  (`lowering_class_forms`), which the validator accepts.
- Proposed fix (a runtime change): name the constructor's export apart from
  any method's (a name no method can have), or a method's apart from the
  constructor's.
- Upstream issue: SUB-2490 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `constructor-method-export` (§12);
  the parity script waits for the issue's id (D-219): the program above,
  `// console: 1 2`, its entry the failure above at `codegen`.

## I-338 — Upstream note: a method over a bodyless optional method is an own property

- Program (found by INT-067, 2026-11-25): `class O { v: number = 1;
  m?(): number; } class P extends O { m(): number { return 2; } } function
  main(): void { const p = new P(); console.log(Object.keys(p).join(","),
  p.m(), "m" in p); }`.
- JavaScript: `v 2 true`: `O` defines nothing for its bodyless optional
  method, `P`'s method is on `P`'s prototype, and `Object.keys` lists own
  properties alone.
- Back end at `e8c43808`: `m,v 2 true`: it fills `O`'s field with `P`'s
  method where the instance is made (`emit_fill_optional_method`,
  `codegen/classes.rs`), so the key enumeration sees an own `m`.
- Ours: upstream's own form (`TypedClassField.method_signature` of `O`, a
  `TypedClassMethod` of `P`), as its front end accepts it
  (`check_optional_method_override`).
- Proposed fix (a runtime change): read a filled optional method's field as
  the prototype's member, not an own property, in `Object.keys`, a spread,
  `for…in`, `Object.hasOwn` and `JSON.stringify` (or call the method
  through the vtable and leave the field absent).
- Upstream issue: SUB-2491 (filed 2026-11-25, the Submilli team's `interpreter` project). Records: row `optional-method-own-key` (§12);
  the parity script waits for the issue's id (D-219): the program above,
  `// console: v 2 true`, its entry the console above at `result`.

## I-339 — An accessor named `constructor` by a string, which TypeScript accepts and JavaScript rejects

- Program (found by INT-067's behavior review, round 2, 2026-11-25):
  `class E { get "constructor"(): number { return 4; } } function main():
  void { console.log(new E().constructor); }`.
- TypeScript: accepts it (TS1341, "Class constructor may not be an
  accessor", is reported for the identifier `get constructor()` only).
  JavaScript: the class is a `SyntaxError` ("Class constructor may not be
  an accessor") where the script is parsed: nothing runs.
- Ours: lowered as TypeScript means it (D-380's rule for an early error
  TypeScript accepts, D-428): an accessor named `constructor`, which the
  back end runs (`4`).
- A defect of TypeScript itself; recorded here only (no report to
  microsoft/TypeScript).
- PRF-001 proposed JavaScript's early error as a rule (row
  `early-error-constructor-accessor`, approved: O-184, D-863). Owner: PRF-013,
  once the operator approves the row.

## I-341 — A member of a value typed `this & { … }` is an internal failure

- Program (found by INT-068, 2026-11-25, probing the review's union
  form): `class P { v = 1; m(): number { return 2; } c(): number { const u:
  this & { extra?: number } = this; return u.m(); } } function main():
  number { return new P().c(); }`; also `"m" in u ? u.m() : 0` of a `u:
  (this & { extra?: number }) | { w: string }`.
- TypeScript: accepts it. JavaScript: `2`.
- Ours (at the base `b793765ad` too): "internal compiler failure … the
  typed AST is invalid: a cast that is no view through a bound". The value
  is lowered as the class's instance refined by the object type
  (`Refined { original: ClassRef P, ty: { extra? } }`, the class's `this`
  read as the class), and the member's receiver is viewed again through
  a part of the intersection, a refinement of that refinement the
  validator takes as no view of a generic value nor of an intersection's
  part.
- Owner: INT-064 (generic classes: a class's own type parameter `this`
  in an intersection, its members read through the class); pick up with
  that row. Until then the program publishes nothing (one internal
  diagnostic, the process alive).
- Fixed in INT-064 (D-437): a value of the class's instance refined by
  an object type is read as the class's instance, whatever names it (not
  `this` alone), and the validator takes a member of the class or of the
  refinement (`tests/lowering/638_class_this_intersections.ts`).
  A pattern's read of such a value (`const { v } = u`, a `for…of`
  pattern) reads the class's field by name too (INT-064's review, round
  4: it was an internal failure at the base and after the read by name's
  fix).

## I-342 — O-157 does not see a static method read by a destructuring assignment

- Program (found by INT-068's behavior review, round 1, 2026-11-25):
  `class C { static s = 1; static m(): number { return this.s; } } let f:
  () => number; ({ m: f } = C); f();`.
- TypeScript: accepts it. JavaScript: `TypeError` (`this` is `undefined`
  in the call of `f`).
- Ours: the class read as a value is refused ("the class `C` read as a
  value", row `class-values`, EXT-001), so nothing is published; the rule
  of row `static-method-value-this` (O-157, `class_rules`) takes an
  access and an object binding pattern's element (`const { m } = C`),
  not an assignment pattern's property, whose source the checker types
  through the assignment (no recorded fact of the property).
- Also a binding pattern's computed key of no literal (`const k = "m";
  const { [k]: f } = C;`, found by the rust review, round 3): the rule
  takes a name or a computed literal key only, not the name a key's
  literal type gives (the class read as a value is refused here too).
- Owner: EXT-001 (row `class-values`): before a class's object lowers as
  a value, O-157 must reach a destructuring assignment's read of a static
  method that reads `this` (a property of an object literal assignment
  target whose source type holds the method), and a pattern's computed
  key by its literal type.

## I-343 — A refusal beside an STC0037 error says it outlives the repair

- Programs (found by INT-068's behavior review, round 2, 2026-11-25):
  `const o = { k() { return super.toString(); } }; console.log(o.k());`
  (an object literal's method of no return annotation, its result typed
  `any` through `super`, O-154's form): STC0037 at `super.toString`, then
  STC0025 "a `PropertyAccessExpression`" at `o.k` (and "the member
  `o.k().length` of an object type" for `o.k().length`); and a static
  setter alone over a base's static pair (O-156) read as `S.g` later:
  STC0037 at the setter, then STC0025 "the static accessor `S.g` of no
  getter, read" (row `setter-only-read`).
- TypeScript: accepts both. Ours: the extra refusals' help reads "even
  once the program's errors are fixed, it cannot be compiled to run …",
  which is false here: the rule's repair (a class, or the getter) removes
  their cause (the `any`, the missing getter).
- Since INT-069 (its behavior review, round 2) a copy's read through
  `this` of such a setter alone (`static get2() { return this.p; }` of the
  base, run on the subclass) is the same refusal beside the same error.
- Owner: PRF-015 for the first (D-871) (the `any` ban, O-04, rejects the
  method's implied `any` and takes these uses as its own), PRF-008 for
  the second (row `setter-only-read`, O-120, whose rule replaces the
  refusal); pick up with those rows.
- **The first closed by PRF-015 (2026-12-15, D-880):** an expression an
  error lies within is that error's, and the method's `any` flows from
  the caller's own declaration: STC0037 alone, no refusal at `o.k` or
  `o.k().length`. Test: `an_any_another_rule_rejects_is_that_rules`
  (`crates/submilli-tsc/tests/any_rules.rs`). The second stays PRF-008's.

## I-347 — Upstream note: a class's method read as a field's value is bound to its instance

- Program (found by INT-054's review, round 2, 2026-11-25, through
  upstream's back end at `d9907470`, probing beyond the issue, D-195):
  `class C { v = 3; m(): number { return this === undefined ? -1 : 1; } }
  type O = { v: number; m: () => number }; function main(): string {
  const o: O = new C(); const g = o.m; return String((0, o.m)()) +
  String(g()); }`.
- JavaScript: `"-1-1"` (the method read unbound, called with no
  receiver). Not seen by the scan, and so still the prototype's call (the
  base's defect, found by INT-070's review, round 1): a write the library
  makes, `Object.assign(c, { m: undefined })` (JavaScript `undefined`, the
  back end `TypeError: Value is not callable`); lowered since INT-084
  (D-502): a `?.` or `!` call of a class's optional method reads the
  property's value off the instance, whatever writes made it, with no scan. The back end: `"11"` (bound to the instance where it is
  read); `(0, o.m)?.()` the same.
- Our tree: the field's `FieldAccess`, then a `CallClosure` with no
  receiver (a local's or a comma's value). INT-054's receivers (D-433)
  rely on the back end calling a held field function with the receiver it
  passes; where it passes none, JavaScript's `this` is `undefined`.
- Proposed fix (a runtime change): read a class's method as a field value
  unbound, the prototype's function, so a call takes `this` from the call.
- Upstream issue: SUB-2495 (filed 2026-11-25, the Submilli team's
  `interpreter` project). Records: row `class-method-bound-on-read`
  (§12); parity `628_class_method_read_unbound.ts`, in the ledger.

## I-348 — Upstream note: a spread of `console` copies nothing

- Program (found by INT-054's review, round 2, 2026-11-25, through
  upstream's back end at `d9907470`, probing beyond the issue, D-195):
  `function main(): string { const c = { ...console }; return
  String(typeof c.log); }`.
- JavaScript: `"function"` (`console`'s methods are its own enumerable
  properties). The back end: `"undefined"`.
- Our tree: an `ObjectLiteral` spreading the prelude's `console`, its
  field `log` taken from the spread.
- Proposed fix (a runtime change): a spread or `Object.assign` of
  `console` copies its methods.
- Upstream issue: SUB-2496 (filed 2026-11-25, the Submilli team's
  `interpreter` project). Records: row `console-spread` (§12); parity
  `629_console_spread.ts`, in the ledger. (STC0038's repair says a spread
  of a namespace copies nothing only of `Math`, `JSON` and `Temporal`,
  whose members are not enumerable.)
- Fixed upstream at `4df3e80e` (INT-123's re-pin, D-702): SUB-2582
  (#504) makes `console` an object whose `log` is a closure, so the
  spread copies it; `629_console_spread.ts` runs as JavaScript and left
  the ledger.

## I-351 — Writes through long chains of `const` aliases check in quadratic time

- Program (found by INT-054's rust review, round 3, 2026-11-25; the
  base's too): `const a0 = Math; const a1 = a0; …` of N aliases, with N/2
  writes `a{i}.floor = f`: 10,000 aliases take 0.63 s, 20,000 2.5 s,
  40,000 9.7 s (the aliases alone are linear, 34 ms to 131 ms).
- Cause: about half the time is the checker's flow walk for each write's
  contextual type (`generic_conversions::check`'s `slot_type`,
  `get_contextual_type_for_assignment_expression`,
  `get_flow_type_of_reference`); the rule of row
  `builtin-namespace-write` resolves each alias once.
- Owner: HRD-002 (bounded work of the checks after the check).

## I-355 — A long chain of classes whose statics read `this` lowers in cubic time

- Program (found by INT-069's rust review, round 1, 2026-11-25): a chain of
  N classes, each with a static method that reads `this.s` and
  `this.m0()` (the test `copies_of_a_long_chain_lower_in_bounded_time`):
  240 classes 0.73 s, 480 classes 5.6 s (49 KB of source).
- Cause: N²/2 copies (each class has a copy of each method above it,
  D-204), each access walking up the chain (`class_extending`,
  `resolved_static`).
- Owner: HRD-002 (bounded lowering work; a memo of the resolution by the
  running class and the name, or a budget).

## I-357 — The copies of statics see the script's classes only

- Program (found by INT-069's behavior review, round 2, 2026-11-25; the
  base's too): a static method that reads `this` of a class another module
  or a caller's package extends (CD-006 allows a class across packages).
- TypeScript: accepts it. JavaScript: `D.m()` runs the method with `this`
  `D`.
- Ours: not reachable (INT-074, D-492): a script is one module (an import
  of a relative module is refused, owner INT-007); a class of a package
  that upstream's front end compiled reads no `this` in a static member (it
  rejects one), so `D.m()` of a script's class extending it calls the
  package's function as JavaScript runs it; and no package this compiler
  emits exists before INT-007. Once INT-007 emits a package whose class's
  static member reads `this`, a subclass in another package would run the
  base's own function (no copy is a `TypeSymbol`'s static), and a
  package's modules would see the script's classes alone.
- Owner: INT-135 (D-750; D-715) for a dependent package's subclasses (D-492;
  INT-074 before): carry the copies across packages (a contract form for
  a static member that reads `this`, proposed there if the declaration
  needs one). INT-007 carries them across a package's modules (parity
  case `packages/modules/static_this_across_modules`), and refuses what
  crosses a package (D-720): a static read, written or called through a
  dependency's subclass that inherits it ("the static `Base.describe`
  through `Sub`, a package's class that inherits it"), and a
  dependency's static method or accessor run on a class of the tree,
  through it, its `this` or `super` ("the static `Base.describe` of a
  package's class, run on `Mine`": JavaScript's `I am mine`, the
  package's function would give `I am base`); since its review (D-724),
  a dependency class's static method read as a value ("the static method
  `C.m` of a package's class, read as a value": JavaScript calls it with
  `this` `undefined`), and an exported class's static inherited from a
  class the root does not export; since its second round (D-725), a
  static of a dependency's class read through a class of the tree below a
  dependency's subclass (`Mine.count`, `this.count`, `super.count` of a
  `class Mine extends Sub`, `Sub extends Base` of a package: JavaScript
  reads it through `Sub`, which may have an own property over it), and a
  dependency's static getter run through `super` on a class of the tree. A
  static field inherited through a script's subclass of the declaring
  class itself lowers (parity case
  `packages/modules/script_subclass_statics`). Tests:
  `crates/submilli-tsc/tests/lowering_packages.rs`.
- **Closed by INT-135 (2026-12-08, D-756) within a package; the crossing
  forms re-owned to INT-138 (D-755):** a package's declaration lists each
  static a class inherits from a class of its package as the class's own
  (its copy where the static reads `this`, the declaring class's function
  or global otherwise, an own property over each writable field), so a
  consumer reads `Sub.describe()` as `I am sub`, writes `Sub.count`
  without touching `Base.count`, and finds a static inherited from a
  class the root does not export (parity `package_subclass_listed_statics`,
  `test_module_listed_statics`). What crosses a package (a dependency's
  static run on a class of the tree, read as a value, or through another
  package's subclass) needs the declaration to say whether the static
  reads `this` (CD-042, `Proposed`): its refusals name CD-042 and
  INT-138.

## I-359 — A static accessor read after a write is narrowed to the written value

- Program (found by INT-069's rust review, round 3, 2026-11-25; the
  base's): `class C { static get s(): number | string { return 2; } static
  set s(v: number | string) {} }`, `C.s = "w"; String(C.s)`.
- TypeScript: accepts it, narrowing `C.s` to `string`. JavaScript: the
  getter gives `2`: `"2"`.
- Ours: the read lowers at the narrowed type, and upstream's back end's
  view traps (`cast failure`). An instance's accessor prints `2`. Row
  `getter-narrowing` (O-38, approved: no narrowing of getter reads) covers
  it; copies reach it too.
- Closed by PRF-028 (D-989): row `getter-narrowing`'s rule, STC0079, rejects
  the read where its use needs the written value's type
  (`tests/narrowing_rules.rs`,
  `a_write_of_an_accessor_narrows_no_read_of_it`).

## I-361 — A long chain of classes costs the lowering more than linear time

- Program (found by INT-064, 2026-11-25): a chain of 1,000 classes, each
  extending the one before (`class C1 extends C0 {}` …), generic or not,
  with `main` using the last; the base's too.
- TypeScript: accepts it; the pin's checker takes 0.8 s here.
- Ours: the lowering takes about 15 s (500 classes: 2 s): `script_subclasses`
  (`receivers`, INT-069's static copies) asks for each class every class
  that extends it, each through its chain, and the class tables walk each
  instance's chain.
- Owner: HRD-002 (work the lowering does that grows faster than the
  source, D-204): one pass over the classes for every class's subclasses.

## I-367 — A value of the type `(typeof C)[K]` is refused

- Program (found by INT-064's behavior review, round 2, 2026-11-25): `class
  S { static x = 1; static y = "a"; static f(): number { return 10; }
  static g(): number { return 20; } }`, `function a<K extends "x" | "y">(k:
  K) { const v = S[k]; return typeof v; }`, a parameter `v: (typeof
  S)[K]`, and `S[k]()` of a `K extends "f" | "g"`.
- TypeScript: accepts them. JavaScript: `"number"`, `20`.
- Ours: "the type `(typeof S)[K]`": a type over the class's value (its
  statics), which no type of the tree is; a read whose value is held at
  the bound's constraint lowers (`C[k] + 1`, `const v: number = C[k]`).
- Owner: EXT-001 (row `class-values`: the class's value and its types).

## I-373 — A member of a narrowed `this` that a guard asserts and no subclass may hold is refused

- Program (found by INT-065, 2026-11-26): `interface Tagged { tag: string
  } class C { isTagged(): this is Tagged { return this instanceof D; }
  t(): string { if (this.isTagged()) { return this.tag; } return "none";
  } } class D extends C { tag = "d"; }`.
- TypeScript: accepted; `this.tag` is a `string`. JavaScript: the `tag` of
  whatever object `this` is: `"d"` for a `D`; for an instance of `C` that
  no subclass declaring `tag` is, `undefined`, which only a guard that
  lies reaches.
- Ours: refused, "the member `this.tag` of `this` narrowed, which an
  instance of `C` that no subclass declaring it is reads as `undefined`"
  (`narrowed_this`, D-444): no tree is both a `string` and `undefined`. A
  member whose type holds `undefined` (`"z" in this`, `unknown`) lowers;
  since INT-075 (D-499) the rest of the values reads its own property, which
  a write may have given it, and the test is of TypeScript's type before
  the flow walk (a read narrowed by a write or a `typeof` test after the
  guard lowers). Also (INT-075): a member a generic subclass declares at a
  type that, at the subclass's instance of its type parameters'
  constraints, is not the access's (`z?: T` of a `D<T>` read as the guard's
  `number`), refused as "the member `z` of `this` narrowed, which the
  generic class `D` declares at a type of its type parameters that is not
  the access's": only a guard that lies reaches a `D<string>`.
- Owner: PRF-006 (row `user-predicates`, O-43): once a guard's body must
  prove its predicate, a guard of `this` returns true only for instances of
  classes that have the member, and the rest's branch is never taken; the
  lowering may then read it so.

## I-379 — A dispatched read through an index signature ignores the `??` that checks it

- Program (found by INT-065's review, round 1, 2026-11-26; the base's route
  for `string | Record<string, number>`): `function f(u: string |
  Record<string, number>): number { return u.length ?? -1; }` of a `{}`;
  through INT-065's dispatch, `(A | Record<string, number>).x ?? -1` of a
  record without `x`.
- TypeScript: accepted. JavaScript: `-1`.
- Ours: the back end throws "MissingValueError: key … is missing": the
  read sits inside the dispatch's branch, where row `missing-value`'s check
  (which reads the `??`) does not reach it.
- Owner: INT-010 (row `missing-value`): the dispatch's branch read as the
  plain read is under `??`.
- Done by INT-010 (D-767): a union's read that a member reads through
  an index signature keeps the `??`'s right operand, and the dispatch's
  branches carry the read to it; parity `955_*.ts`.

## I-381 — A dispatch by class over a wide union writes the union's type at every branch's read

- Measured (INT-065's review, round 4, 2026-11-26): a union of 100
  classes read and written 1,000 times passed 8.5 GB before it ended; 200
  classes and 100 reads peaked at 3.2 GB; a 450-class chain and 100 reads
  about 5 GB in the lowering and the validator.
- Cause: each branch of a dispatch by class (`dispatch`'s `Reading::Class`,
  D-444) reads the held receiver at its declared type, the whole union of
  N classes, so an access writes N reads of an N-member type: work and
  memory grow with N² per access. The work ends; D-204 holds it no finding
  until HRD-002.
- A read by value over a wide union of utilities has the same cost
  (INT-095's rust review, round 8, 2026-11-30): 64 functions each reading
  `a.x` of a different instantiation of a local 1,401-member union of
  `Readonly<Ti>` take 3 s and 3.6 GB, in the lowering's runtime tests and
  `dispatch`' `read_by_groups`, which clone and compare the union's whole
  type at each read; the views' questions take under 2 % of it.
- Owner: HRD-002 (budgets and adversarial closure): a budget on the
  lowered tree's size, or a shared type the reads name.


## I-385 — An import or a re-export whose names TypeScript's import elision drops still loads its package

- Programs (found by INT-025's rust review, round 5, 2026-11-26; the
  import half is the base's): `import { decodeQuery } from
  "submilli:url"` that nothing reads; `export { URL } from "submilli:url"`
  of a name that is a type, written with no `type` keyword.
- TypeScript: with the options the product sets (no
  `verbatimModuleSyntax`), the pin's emitter elides every import or export
  specifier that is no referenced value alias
  (`transformers/tstransforms/importelision.go`), and a statement left
  empty with it: JavaScript loads no module.
- Ours: the package is in `imported_packages` (since INT-025, a list of
  `type` specifiers alone, `import type`, `export type` and an empty list
  load nothing; the elision by reference does not run).
- Observable only where a package's initialization has an effect (a
  caller's package; the host's are host-backed).
- Fix: decide `Load` by the pin's criterion (`isValueAliasDeclaration`,
  `isReferencedAliasDeclaration`) in `exports`' and `lower_import`'s one
  place.
- Owner: INT-134 (D-750; D-715, from INT-007: packages' modules and their
  initialization). A package's own modules follow the pin's criterion
  since INT-007's review, round 2 (D-725): `module_set`'s
  `evaluates_its_module`, which `Load` can take for a package's import.
- **Closed by INT-134 (2026-12-07, D-754):** an import or a re-export of
  a package loads it where TypeScript's emit keeps the statement
  (`exports::load_of`, `module_set`'s `evaluates_its_module`), one
  criterion for a package's own modules and another package, a script's
  and a package test's imports too. Tests: `tests/lowering_global_scope.rs`
  (the imports' loads), `typechecker/infer/tests.rs`,
  `tests/lowering_package_modules.rs`
  (`a_packages_import_loads_its_package_where_typescripts_emit_keeps_it`,
  `a_tests_import_of_its_owners_module_loads_the_package_where_typescripts_emit_keeps_it`).

## I-386 — A bodyless optional method over a base's optional method is refused

- Program (found by INT-070, 2026-11-26; the base refuses it the same
  way): `class A { m?(): number { return 1; } } class B extends A { m?():
  number; } function main(): number { return new B().m?.() ?? 0; }`.
- TypeScript: accepted (the two members' types are equal; over a base's
  method that is not optional it is the pin's TS2416). JavaScript: `B`
  defines nothing, so `new B().m` is `A.prototype.m`: `1`.
- Ours: refused, "the bodyless optional method `m` of the class `B` over
  the method `m` of `A`": the contract writes a bodyless optional method
  as a field of no initializer (`method_signature`), which upstream's
  codegen gives a slot of its own (no `over_prototype`: it shadows no
  prototype's member), so a read of `m` would not find the base's method.
- Owner: EXT-001: the form needs a contract row (the field defines
  nothing and hides nothing, as an abstract property, CD-023, does not
  either) or leaving the declaration out of the tree, with the checker's
  type of `B`'s `m` (`T | undefined`) read where the base's method is.

## I-388 — `super[k]` by a key of no literal in the source is refused

- Program (found by INT-070's review, round 1, 2026-11-26): `class B {
  get x(): number { return 1; } } class D extends B { q(): number { const
  k = "x"; return super[k]; } }`; also `q(k: "x" | "y") { return
  super[k]; }` over accessors `x` and `y`.
- TypeScript: accepted. JavaScript: the base's getter of the key's name,
  `1`.
- Ours: refused, "the member `super[k]` of a base read through `super`":
  `super_accessor` takes a literal key alone, as `SuperGet`/`SuperSet`
  carry a name and no key, so the key's evaluation (its effects) needs a
  sequence of its own, and a key of several names a test of each (as
  `class_keys` does for an instance).
- Owner: EXT-001 (a rare form): the key evaluated first, then the
  `SuperGet`/`SuperSet` of the name its single literal type names, or of
  each name a key of several tests.

## I-389 — A base's accessor read through `super` into a slot of another type, under a suppression directive

- Program (found by INT-070's review, round 1, 2026-11-26): `class B {
  get x(): number { return 1; } set x(v: number) {} } class E extends B {
  g(): string { // @ts-ignore
  const s: string = super.x; return s; } }` (the pin's TS2322, hidden).
- JavaScript: `1` (the value a `string` slot holds is the number).
- Upstream's back end (`a9c910fb`): the program fails to load, `type
  mismatch: expected (ref $type), found (ref $type)`; the same tree with
  `this.x` (`Const { ty: String, value: FieldAccess }`) runs and gives
  `1`, so `SuperGet`'s codegen lacks the conversion `FieldAccess` has.
- Owner: PRF-002 (row `suppression-directives`): a value the checker
  rejects at its slot reaches it only under a directive, which PRF-002
  makes inert; no upstream issue is filed for a program TypeScript
  rejects.
- Done by PRF-002 (D-873): the slot's TS2322 is reported, and the program
  does not run. Test: `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-390 — Upstream note: `super.toString()` through `Error` calls the instance's own `toString`

- Program (found by INT-070's rust review, round 2, 2026-11-26): `class E
  extends Error { toString = (): string => "own"; s(): string { return
  super.toString(); } } function main(): string { return new E("x").s();
  }`; also a write, `e.toString = () => "own"` before `e.s()`, which row
  `method-slot-write` rejects since PRF-024 (O-192, D-949; the script
  writes it through `Object.assign` since, which the back end runs alike,
  `own|own|own`).
- JavaScript: `Error: x` (`Error.prototype.toString` on the instance).
- The back end (`a9c910fb`): `own`.
- Our tree: `SuperMethodCall { owner: submilli:prelude#Error, name:
  toString, args: [] }` (CD-021 (c)), the contract's form.
- Proposed fix (a runtime change): the codegen of a `SuperMethodCall` of a
  global-scope owner calls that prototype's built-in `toString` on the
  receiver, past any own property.
- Upstream issue: SUB-2504 (filed 2026-11-26, the Submilli team's
  `interpreter` project). Records: row `super-to-string-own` (§12); parity
  script `660_super_to_string_own.ts` and its ledger entry.

## I-391 — Upstream note: an accessor over an abstract property finds a base's method of the name

- Program (found by INT-070's behavior review, round 2, 2026-11-26):
  `class A { m(): number { return 1; } } abstract class B extends A {
  abstract m: () => number; } class D extends B { get m(): () => number {
  return (): number => 4; } }`, `d.m()`, `(d as B).m()`, `(d as A).m()`.
- JavaScript: `4` each (`D`'s accessor is first on the chain).
- The back end (`a9c910fb`): `1` each (`A`'s method); a call in `A`'s
  constructor too.
- Our tree: `D`'s accessor `m`; `B`'s field `m` of `abstract_property` and
  `over_prototype`; `d.m()` a `CallClosure` of `FieldAccess(d, m)`.
- Proposed fix (a runtime change): a class's accessor shadows a base's
  method of its name through every read and call of the name, as an own
  field does since SUB-2481.
- Upstream issue: SUB-2505 (filed 2026-11-26, the Submilli team's
  `interpreter` project). Records: row `accessor-over-method` (§12);
  parity script `661_accessor_over_abstract_over_method.ts` and its ledger
  entry.

## I-392 — A spread of a value of `Parameters<F>` into a call of `F` of a fixed closure fails its run (SUB-1828)

- Program (found by INT-072, 2026-11-26): `function call<F extends
  (...a: number[]) => number>(fn: F, ...args: Parameters<F>): number {
  return fn(...args); }` called `call((a: number, b: number) => a + b, 1,
  2)`; the same of `args: Parameters<F>` and of `args: number[]`.
- TypeScript: accepted; JavaScript `3`.
- Ours: the tree is TypeScript's (the call through `F`'s bound,
  `(...a: number[]) => number`, of the spread of `args`), and upstream's
  back end stops the run, "cast failure": the closure of fixed parameters
  held at the bound's rest parameter, whose adapter it does not convert.
  Decided by INT-072's review (round 1): upstream's SUB-1828 (I-219, row
  `fixed-function-at-rest-type`), not `Parameters<F>` (a closure of a rest
  parameter, `call((...a: number[]) => a.length, 1, 2)`, runs: `2`). Parity
  `672_parameters_rest_fixed_closure.ts` in the ledger (SUB-1828,
  `throws`, `cast failure`).
- Closed by PRF-018 (2026-12-16, D-918): the closure of fixed parameters
  at the bound's rest is rejected in `submilli` mode (row
  `rest-and-overrides`, O-35(b), TS2345 at the closure); parity `672` and
  its ledger entry are removed.

## I-393 — The type `[...U]` of an array-bounded `U` is refused

- Program (found by INT-022's review, round 5, 2026-11-23, in I-284's
  list; INT-072 split it off): `function f<U extends number[]>(u: U):
  number { const t: [...U] = [...u]; let n = 0; for (const x of t) n += x;
  return n; }`.
- TypeScript: accepted; JavaScript `3` (of `[1, 2]`).
- Ours: STC0025 "the type `[...U]`": a variadic tuple of a type
  parameter, which the contract's tuple, of no rest or variadic element,
  cannot write. INT-088 lowered the other program of the note
  (`Partial<U> & { t?: 1 }`, D-523) and proposed the form (CD-032).
- Owner: INT-091, once the operator decides CD-032 (D-522; INT-088 before).
- Lowered by INT-091 (D-690, CD-032 `Implemented` at `465e9495`): `[...U]`,
  `[A, ...U]`, `[...U, B]` and `[A, ...U, B]` of a type parameter's
  variadic element, its reads, writes, spreads, iteration and patterns,
  and calls of a rest parameter of such a tuple (parity
  `861_variadic_tuple_values.ts`, `862_variadic_tuple_rest_calls.ts`).
  Left: two variadic elements or an optional element after one
  (`[...T, ...U]`, `[...U, B?]`), which the contract's tuple cannot write
  (CD-034, `Proposed`, owner INT-124), and a rest element (`[...number[],
  B]`, row `tuple-rest`: the syntax gate's error since PRF-001 with the
  feature `tuple-rest` off; its contract form with the feature on, owner
  EXT-001).

## I-397 — Upstream note: an absent optional field named after a member every object inherits reads `undefined`

- Program (found by INT-073's behavior review, round 1; lowered since
  INT-073): `function t(h: { toString?: () => string }) { return
  h.toString?.(); }` with `t({})`; `typeof h.valueOf` of a `{ valueOf?: ()
  => unknown }` with `{}`.
- TypeScript: accepts it. JavaScript: `"[object Object]"`, `"function"`
  (the object inherits `Object.prototype`'s members).
- The back end (at `a9c910fb`): `undefined`: the field read by name
  (`FieldAccess`, the program's meaning) finds no own property. A read by
  key misses it the same way (I-298, SUB-2463).
- Proposed fix (a runtime change): an absent optional field whose name is
  a member of `Object.prototype` reads the inherited member, as `Object`'s
  method call on the same value already finds it. Upstream issue:
  SUB-2526 (filed 2026-11-28, the Submilli team's `interpreter` project).
  Row `optional-inherited-member-read` (runtime); parity
  `782_optional_fields_named_after_object_members.ts`, in the ledger
  (INT-089, D-530). For `valueOf`, which the prelude's `Object` does not
  declare, TypeScript's type of the read can differ from the inherited
  function's: row `optional-inherited-member-type` (`Proposed`, rule 4).
- A member a built-in's prototype holds, read by name (INT-096's
  behavior review, round 2, 2026-11-30): `u.toString("q")` of a `u: T1 |
  R1` (`interface T1 { toString(x?: string): string }`, `R1` likewise)
  holding an `Error` (`const e: T1 = new Error("m")`): JavaScript
  `"Error: m"`; the back end `TypeError: non-null assertion failed` (the
  read by name finds no member of `Error.prototype`). SUB-2526's proposed
  fix names `Object.prototype`'s members: to add to SUB-2526 (or to file
  apart, as its owner decides); a parity script waits for that (D-219).
- A required member (INT-142's behavior review, round 1, 2026-12-09):
  `type S = { n: number; toString(): string }; function str(x: S) { return
  x.toString(); }` with `str({ n: 1 })`, which TypeScript accepts (the
  prelude `Object`'s member counts, I-675): JavaScript `"[object
  Object]"`; the back end `TypeError: type mismatch: expected () =>
  string, got undefined`. Commented on SUB-2526 (2026-12-09); parity
  `986_required_object_member_of_a_structural_value.ts`, in the ledger
  under SUB-2526.

## I-398 — A value of an interface whose method's parameters a class's static method does not take

- Program (found by INT-073's behavior review, round 1; the base has it):
  `interface I { m(x: string | number): number } class C { m(x: string):
  number { return x.length; } } const i: I = new C(); i.m(5);`.
- TypeScript: accepts it (a method's parameters compared both ways).
  JavaScript: `x.length` of `5`, `undefined`.
- Ours: `TypeError: Member is not callable`: the tree calls `m` with a
  number where its parameter is `string`. Row `method-parameter-variance`
  (O-23) rejects the assignment once PRF-018 builds it.
- Owner: PRF-018 (row `method-parameter-variance`).
- Fixed by PRF-018 (2026-12-16, D-918): `i` is TS2322 naming row
  `method-parameter-variance` (`signature_hooks.rs`,
  `a_method_whose_parameter_is_narrower_is_rejected`).

## I-399 — A spread of a value held at an interface whose method a class's instance has copies the method

- Program (found by INT-080's behavior review, round 1; the base has it):
  `class Q { x = 1; m(): number { return 2; } } interface I { x: number;
  m(): number }`, `function s<T extends I>(v: T): number { const o = {
  ...v }; try { return o.m(); } catch (e) { return -1; } }` with `s(new
  Q())`; and the plain form, `const v: I = new Q(); const o = { ...v };
  o.m()`.
- TypeScript: accepts both and keeps `m` in the spread's type.
  JavaScript: `-1` (`o.m is not a function`: a spread copies own
  enumerable fields, and `m` is the prototype's).
- Ours: `2`: the tree copies the field `m` TypeScript's type names, which
  the back end reads off the instance. No tree is both TypeScript's type
  and JavaScript's copy: row `interface-instance-spread` (`Proposed`, rule
  4, D-476).
- Owner: PRF-009 (rows `spread-built-in`, `generic-instance-spread`,
  `interface-instance-spread`), once the operator decides.

## I-404 — A spread of a generic value a caller instantiates with a class's instance traps at the caller

- Programs (found by INT-080's behavior review, round 2): `class Q { x =
  1; m(): number { return 2; } }`, `function u<T extends { x: number
  }>(v: T): T { return { ...v }; }` with `try { return u(new Q()).m(); }
  catch (e) { return -1; }` (the base's); and, newly lowered by INT-080,
  `interface J { a: { x: number } }`, `function u<P extends J, K extends
  "a">(p: P, k: K): P[K] { return { ...p[k] }; }` with `u({ a: new Q() },
  "a").x`.
- TypeScript: accepts them, typing the copy as `T` (`Q` at the caller).
  JavaScript: `-1` (the copy has no `m`) and `1`.
- Ours: `cast failure`: the caller views the plain copy as `Q`. No tree is
  both for such an instantiation; for an instantiation by an object type
  the tree is right, so the lowering keeps TypeScript's behavior.
- Owner: PRF-009, with row `generic-instance-spread`'s second part
  (`Proposed`, D-477), once the operator decides.

## I-405 — A method of a generic element whose constraint is an object type literal is refused with no owner

- Programs (found by INT-080's behavior review, round 2): `interface I {
  o: { x: number; m(): number } }`, `function g<K extends "o">(i: I, k:
  K): number { return i[k].m(); }`, and a field's function, `i[k].f()`.
- TypeScript: accepts them. JavaScript: the method called on `i.o`.
- Ours: STC0025 "a call of a callee that is not a name": the dispatch's
  groups of a receiver of `I[K]` read no member of an object type literal
  (an interface's or a class's constraint lowers, and so does `t.m()` of a
  `T extends { m(): number }`; `i[k].x` lowers).
- Also (INT-080's rust review, round 2): a member of a held one, `const v =
  i[k]; v.n()`, and the `length` of a tuple constraint, `i[k].length` of
  an `interface I { t: [number, string] }`, `K extends "t"` (STC0025 "a
  `PropertyAccessExpression`"; `t.length` of a `T extends [number,
  string]` and `i[k][0]` lower).
- Owner: INT-096 (D-552; INT-077 before, the audit that closes the full lowering): read the
  receiver's groups through its constraint, as a type parameter's.
- Done by INT-096 (D-588): a type variable's value (an indexed access's,
  `i[k]` of an `I[K]`) holds its base constraint's members, as a type
  parameter's (`dispatch`' `reading_of`, TypeScript's apparent type): the
  method, the field's function, the held value's member and the tuple's
  `length` (parity `798_members_and_keys.ts`).

## I-407 — A member of a name of the global scope in parentheses after a comma, by a key, is refused with no owner

- Programs (found by INT-080's rust review, round 2 fix check): `(n++,
  Number)[k]` of a `k: "MAX_SAFE_INTEGER" | "EPSILON"`; the base's
  `(Number)["EPSILON"]` and `const k = "EPSILON"; (Number)[k]` (a constant
  of the built-in's interface by a key, its name in parentheses or after
  a comma).
- TypeScript: accepts them. JavaScript: the constant (after `n++`).
- Ours: STC0025 "an `ElementAccessExpression`" (a defence's phrase): the
  element route reads a constant of an interface of static dispatch only
  by its name (`Number.EPSILON`) or, by a key of several names, off a
  name with no comma around it (`key_names`; `(Number)[k]` of a union key
  lowers since INT-080).
- Owner: INT-096 (D-552; INT-077 before, the audit that closes the full lowering).
- Done by INT-096 (D-588): a constant of an interface of static dispatch
  by a literal key, a key of one literal type or one of several names is
  read off the built-in's name its receiver names after the commas'
  operands, `!`, `satisfies` and identity casts (`function_values`'
  `NamedReceiver::name`, `key_names`' `named_constant_read`), after those
  operands and the key, as JavaScript evaluates them (parity
  `798_members_and_keys.ts`).

## I-410 — A spread of a tuple of optional elements before a rest parameter of a tuple's type shifts the rest off its type

- Program (found by INT-081's behavior review, round 1; the base has it):
  `function f(a: number, b?: number, ...ys: [number, number]): number {
  return ys.length * 100 + (ys[1] === undefined ? 1 : 0); }` called
  `f(...opt, ...xs)` of an `opt: [number, number?] = [1]` and an `xs:
  [number, number] = [5, 6]`.
- TypeScript: accepts it (the optional element is an argument of
  `number | undefined`, so `xs` is the rest's value). JavaScript: `101`
  (`b` is `5`, `ys` is `[6]`).
- Ours: lowered as JavaScript means it (the arguments' positions read at
  run time, row `call-spread-optional-tuple`), and the read of `ys[1]` at
  `number` stops the run, "MissingValueError: index 1 is out of range for
  `ys` (length 1)": the rest's value is no `[number, number]`, TypeScript's
  own unsoundness, the tuple form of row `optional-spread-generic-rest`
  (`Proposed`, INT-081, D-479).
- Another form (INT-081's behavior review, round 2): a spread of a tuple
  of optional elements followed by more arguments in a rest parameter of a
  union or a tuple, `function u(...xs: [number, string | undefined, number]
  | [boolean])` called `u(...one, 5)` of a `one: [number, string?] = [1]`:
  TypeScript reads `5` as the third element; JavaScript passes it second,
  so `xs[1]` is `5` and node's `xs[1].length` is `undefined`, ours `TypeError:
  Member is not callable` (the value is no `string | undefined`). The plain
  tuple's form (`v(...one, 5)`) is the base's. And at a fixed parameter of
  another type than the element's (INT-081's behavior fix check): `function
  h<T extends number[]>(f: (a: number, b: string | undefined, ...ys: T) =>
  number, xs: T, pair: [number, string?])` with `f(...pair, ...xs)`, called
  `h((a, b, ...ys) => (b === undefined ? 100 : b.length) + ys.length, [5,
  6], [1])`: `b` is `5`, node gives `NaN`, ours `TypeError: Member is not
  callable`.
- And at the fixed parameters before a rest parameter of a union
  (INT-083, D-485, which counts the tuple's elements as the pin does):
  `function f(a: number, ...xs: [number | undefined, number] | [string])`
  called `f(...opt, 5)` of an `opt: [number, number?] = [1]`: TypeScript
  reads `xs` as `[undefined, 5]`, JavaScript passes `[5]` (so `xs[1]`, of
  the type `number`, is `undefined`); lowered as JavaScript means it. And
  an optional element spread across the rest's position (INT-083's
  behavior review, round 1): `function opt(a: number, ...xs: [number |
  undefined] | [string, string])` called `opt(...short)` of a `short:
  [number, number?] = [1]`: TypeScript types `xs` as `[number |
  undefined]`, JavaScript passes `[]`, so `xs.length` is `0` and a read of
  `xs[1]` (narrowed by the length to `[string, string]`) gives node's
  `undefined` and ours `MissingValueError: index 1 is out of range`.
- Owner: PRF-009 (row `optional-spread-generic-rest`), once the operator
  decides.

## I-412 — A generic function value at a union of function types it fits at other instances is refused

- Program (found by INT-081's behavior review, round 2; narrowed by
  INT-083): `const id = <T,>(x: T): T => x;` passed where a union of
  function types takes it, `function h(f: ((x: number) => number) | ((x:
  string) => string))` called `h(id)`.
- TypeScript: accepts it (the relation instantiates `id` at `number` at
  one member and at `string` at the other). JavaScript: the callee calls
  `id` itself, with whatever it passes.
- Ours: STC0025 "a conversion of a value of the generic function type
  `<T>(x: T) => T` to the union type `…`, more than one member of which it
  fits", with a note naming row `generic-value-conversions` and INT-047:
  the lowering converts a generic function value to one instance, and no
  one instance is what the program means where the members' differ.
  Where TypeScript instantiates the value at the same type arguments at
  each member it fits (`f(k, id)` at `["a", (x: number) => number] | ["b",
  (x: number) => number | string]`, two equal members), and an argument a
  call packs into one member of a rest union, INT-083 lowers it (D-485).
- Owner: INT-047 (generic values run with their type arguments, row
  `generic-value-conversions`).
## I-414 — An instantiation expression of a union of generic function types is refused

- Program (INT-082's behavior review, round 2; INT-089 lowered the other
  forms of the note, a value that may be `null`, `void` or `undefined` and
  a type parameter's value whose bound is a generic function type, D-530):
  `function f(h: (<T>(x: T) => T) | (<T>(x: T) => T[])): unknown { const g
  = h<number>; return g; }`.
- TypeScript: accepts it, instantiating member by member (`((x: number) =>
  number) | ((x: number) => number[])`). JavaScript: the value itself.
- Ours: STC0025 "an instantiation expression of a value of type `(<T>(x:
  T) => T) | (<T>(x: T) => T[])`", with a note naming CD-033 and EXT-001 (INT-092 before INT-077):
  the contract's `InstantiateFunction` converts a value of one generic
  function type, and no run-time test tells the members apart.
- Owner: EXT-001 (CD-033 rejected for now, D-537; INT-077 moved the refusal's owner from INT-092 and closed that row, D-553). Before: INT-092, once the operator decides CD-033 (D-529; INT-089
  before).

## I-417 — A tagged template's object at a rest member of an element that holds `raw` is refused

- Program (found by INT-081's behavior review, round 2, as a form of
  I-409; recorded by INT-083): `function t(...xs: [{ readonly raw:
  readonly string[] }] | [number]): number { return xs.length; }` called
  ``t`a` ``.
- TypeScript: accepts it (the template object is a `TemplateStringsArray`,
  which holds `raw`). JavaScript: `1`.
- Ours: STC0025 "a call that packs its arguments into `[number] | [{
  readonly raw: readonly string[] }]`", with a note naming EXT-001: the
  contract types the template object `readonly string[]` (CD-016), which
  is of no member, and has no type of an array that holds a property, so
  no tree views it as an object of `raw` (CD-016 leaves such trees
  refused). Of a member the contract's type is of (`[readonly string[]] |
  [number]`), the call lowers.
- Owner: EXT-001 (a type of a tagged template's strings, D-341, D-485).

## I-419 — A spread of `any` into a rest parameter of a union claims the pin's hidden error

- Program (found by INT-083's rust review, round 2; the base has it):
  `function g<T>(...xs: [T, number] | [string, string])` called `g(...v as
  any)`.
- TypeScript: accepts it (a spread of `any` is of the rest's type).
  JavaScript: the callee gets the copy.
- Ours: STC0025 "a spread into a rest parameter of the type …" with
  PRF-002's note ("TypeScript rejects these arguments …"): the lowering's
  arguments' tuple `[...any]` is no member's nor the union's, where the
  pin's spread type is `any`. In `submilli` mode the `any` ban (PRF-015)
  rejects the cast first.
- Owner: PRF-015 (D-871; was PRF-002) (the `any` ban; the note then).
- **Closed by PRF-015 (2026-12-15, D-880):** the cast's written `any` is row
  `any-ban`'s error, which covers the spread's refusal: STC0065 alone. Test:
  `the_uses_of_a_written_any_are_its_errors`
  (`crates/submilli-tsc/tests/any_rules.rs`).

## I-422 — A static field redeclared at a narrower type, read before its initializer

- Program (found by INT-074, 2026-11-27): `class B { static s: number |
  string = "b"; } class D extends B { static x: number = D.k(); static s:
  number = 5; static k(): number { return D.s; } }`, `D.x`.
- TypeScript: accepts it, typing the read `number`. JavaScript: `"b"`, the
  base's, until `D.s`'s initializer has run.
- Ours: the field keeps its global (D-492: no own property where
  TypeScript does not assign the inherited static's type to the field's),
  and upstream's back end guards it until its initializer has run
  (`ReferenceError`); row `field-redeclaration-narrowing` (O-163) decided a
  check at the read (a value the field's type excludes throws a
  `TypeError`). The same where the inherited static is an accessor of no
  getter (JavaScript reads `undefined`, row `setter-only-read`) or a method
  that reads `this` (row `static-method-value-this`).
- Owner: INT-121 (split from INT-078, D-669; O-163's run-time check: the inherited value checked at
  the field's type, `ShadowOver::Own`'s getter).
- Done by INT-121 (D-682): the field has the own property over the
  inherited static where the back end tests a value at its type, whose
  getter checks the inherited value there and throws O-163's `TypeError`
  naming the field ("field `s` holds a value its declaration does not
  admit: …"); a value of the field's type reads as it is (parity
  `845_field_narrowing_chains.ts`, check 9 and 10;
  `lowering_static_copies.rs`). Over an accessor of no getter, a method that
  reads `this` or a generic value the field keeps its global, as before; of a type no cast tests (a function type, an interface of methods) too, left to I-581 (owner INT-131, D-729).


## I-423 — A static field written before its initializer throws at the back end's guard

- Program (found by INT-074, 2026-11-27; the base has it):
  `class S { static a: number = S.put(); static b: number = 1; static
  put(): number { S.b = 5; return 0; } }`, `S.b`.
- TypeScript: accepts it. JavaScript: `S.b = 5` defines the property, the
  initializer then writes `1`: `1`.
- Ours: the write is an `AssignGlobal` of `S.b`'s global in `put`, which
  upstream's back end guards like a read before the field's declaring
  statement (`codegen/init_guard.rs`, `function_emitter/stmt.rs`: every
  non-declaring `AssignGlobal` checks the flag): `ReferenceError: Cannot
  access 'S' before initialization`. Row `static-field-early-read` (O-164)
  decided the guard's throw for a read, which JavaScript gives `undefined`;
  a write JavaScript runs has no row.
- Where the field redeclares a static the class inherits (found by
  INT-074's behavior review, round 2): over a base's accessor, JavaScript's
  early write runs the base's setter on the class and defines nothing
  (`class B { static get k(): number { return 40; } static set k(v:
  number) { log += "s" + v; } static write(v: number): void { this.k = v; }
  } class D extends B { static e = (D.write(3), 0); static k: number = 5;
  }`: log `"s3"`); over a base's field it defines the class's own (`D.k =
  3` while `B.k` stays); ours throws at the guard in both, as the own
  property's setter (`ShadowOver::Own`) would be wrong over an accessor.
- Owner: INT-121 (split from INT-078, D-669; the static fields' early-access checks): an upstream note
  (the guard on a write) with its Linear issue and a `runtime` row, or a
  form that defines the property early where the inherited static is a
  field and runs the inherited setter where it is an accessor.
- Done in part by INT-121 (D-683): over a base's static accessor, the own
  property's setter (where the class's code may reach the field early) runs
  the inherited setter until the field is present, and a write by the
  class's name inside its body goes through it (parity
  `848_static_early_write_over_accessor.ts`,
  `849_static_early_writes_by_name.ts`: JavaScript's results). The plain
  write and the one over a base's field are the program's tree, which the
  back end's guard throws at: an upstream defect, I-575 (to file).


## I-425 — A class's name read outside its body before the class is defined gives its statics

- Programs (found by INT-074's behavior review, round 1; the base has
  them): `function readT(): number { return D.t; } class D { static t =
  1; static x = readT(); }` and the same through `D.k()` of a static
  method of another class.
- TypeScript: accepts them. JavaScript: `ReferenceError: Cannot access
  'D' before initialization` (the class's outer binding is initialized
  once the class is defined; inside its body its inner binding already
  is).
- Ours: `1`: the read is of `D.t`'s global, initialized by then. A
  redeclared field its class's code may read early reads the field's
  global outside the body (the guard's throw), the inherited static inside
  (INT-074, D-492).
- Owner: INT-121 (split from INT-078, D-669; the static fields' early-access checks): a read of the
  class's outer binding before its declaration has run, as upstream's
  `init_guard` guards the class's uses.
- Done by INT-121 (D-684): a class of the top level whose static
  initialization may run code, and whose name code run when called uses
  outside its body, has the global of whether it is defined, declared
  after its last static initializer and read first by each such use (a
  read, a call, `new`, a write, `instanceof` after its left operand):
  `ReferenceError: Cannot access 'D' before initialization`, JavaScript's
  (parity `847_class_outer_binding.ts`, `lowering_field_checks.rs`).


## I-426 — A redeclared static of a generic type at another generic type, through a copy

- Programs (found by INT-074's rust review, round 3): `class B { static
  k<T>(x: T): T { return x; } static m(): number { const f = this.k;
  return f(3); } } class D extends B { static k: <T>(x: T) => T = <T>(x:
  T): T => x; }`, `D.m()`; a generic method redeclared at another generic
  signature (`static k<T>(x: T): T | string` under `static k<T>(x: T):
  T`), called through `this` of a copy; the same read early by the
  class's own initializer.
- TypeScript: accepts them. JavaScript: `D.m()` reads and calls `D.k`:
  `3`.
- Ours: refused ("the static `D.k`, which redeclares `B.k` at another
  generic type, through `this` …", with this owner's note): the copy's
  view holds a value at the checker's type (D-492), which converts no
  generic function and no value of a type its type parameters name; a
  generic method of a signature identical to the checker's (its type
  parameters renamed) is called with the checker's type arguments and
  lowers (D-495), and a redeclared field over such a value keeps its
  global, so a read of it before its initializer has run throws at the
  back end's guard (`ReferenceError: Cannot access 'D' before
  initialization`, as row `static-field-early-read`'s, O-164) where
  JavaScript reads the inherited value (`class B<T> { static id<U>(u: U):
  U { return u; } } class D extends B<string> { static a = D.k(); static
  id = <U>(u: U): U => u; static k(): number { return D.id(5); } }`:
  JavaScript `D.a === 5`).
- Owner: INT-047 (generic values run with their type arguments, row
  `generic-value-conversions`): the conversion of a generic value at the
  base's generic type.


## I-427 — A `unique symbol` brand is refused without a repair

- Programs (the operator's question, 2026-11-26, D-496): `declare const
  brand: unique symbol; type Cents = number & { readonly [brand]:
  "Cents" }` and `type Cents = number & { readonly __brand: unique
  symbol }`, with `const c = 5 as Cents`.
- TypeScript: accepts them. A string-literal brand (`number & {
  readonly __brand: "Cents" }`) is accepted here too and runs end to end
  (CD-004 peels an intersection with a primitive to the primitive).
- Ours: refused with a message that names no repair ("this compiler
  cannot lower the type `Cents` to the runtime's typed AST yet", or
  STC0019's "use string keys" for the symbol-keyed form). Symbols stay
  behind the `symbols` flag (D-021); the operator wants no symbol
  support for brands, only a better error.
- Proposed: where a `unique symbol` (or a symbol key) sits in an object
  type that is a member of an intersection with a primitive, the
  diagnostic adds the repair "for a brand, use a string literal: `number
  & { __brand: "Cents" }`" (the primitive and the alias's name from the
  program), with a golden of each form.
- Owner: DIA-004 (profile repair hints).

## I-428 — `new this(…)` run on a generic subclass whose `extends` does not decide its type arguments

- Program (found by INT-075, 2026-11-27, the remainder of I-421):
  `class Box<T> { static empty(): Box<number[]> { return new this(); } }
  class G<U> extends Box<U[]> {}`, `G.empty()`.
- TypeScript: accepts it, checking the `new` against the base's
  constructor (`this` is `typeof Box`). JavaScript: a `G` instance.
- Ours: STC0025 "a `new` of `this` in a static member run on the generic
  class `G`, whose type arguments its base's do not decide", with this
  owner's note: INT-075 (D-499, D-501) constructs a generic subclass at the
  type arguments its base's decide where its `extends` names each type
  parameter alone (`G<U> extends Box<U>`); one named inside another type
  (`U[]`) would need an inference of the class's arguments from the base's
  that TypeScript never makes. (A subclass of no instance of the `new`'s
  type, `Twin<U> extends Pair<U, U>` at `Pair<number, string>`, a decided
  argument outside its constraint, is rejected at its `extends` by the
  rule of row `static-this-construct`, O-160, since INT-078.) Also
  refused so (found by INT-075's behavior fix check, round 2): a type
  parameter `extends` names nowhere whose constraint and another's refer
  to each other (`class G<U, W extends { v: V } = never, V extends { w: W
  } = never> extends Box<U>`), which the repeated passes of its
  constraints decide no argument for: since INT-078 this STC0025 (its note
  names both forms: the `extends` names the parameter inside another type,
  or its type parameters' constraints refer to each other), no rule's
  error; TypeScript accepts it and JavaScript gives a `G`.
- Owner: EXT-001 (a rare form): infer the arguments as TypeScript's
  `inferTypes` would from the base's instance to the class's `extends`, or
  propose the form.

## I-444 — A call of another arity under a suppression directive is refused naming no construct

- Programs (found by INT-085's rust review, round 1; the base gives the
  same): `class A { v = 1; a(x: number): number { return this.v + x; } }`
  with `// @ts-ignore` above `return o.a();`; and a call by a key of
  several names, `o[k]()` of a `k: "a" | "b"` that names a method and a
  field's function, under the directive.
  With type arguments (INT-085's rust review, round 2): `o[k]<number>(1)`
  of a method and a field's function under the directive (TS2558 hidden),
  refused by `keyed_calls`' check of type arguments the same way.
- TypeScript: TS2554, which the directive hides. JavaScript: the call with
  `undefined` for the parameter.
- Ours: STC0025 "a `CallExpression`" (`calls`' `refuse_arity` outside a
  reported error: a defence's refusal, naming no construct and no owner).
- Fix: the planned refusal of row `suppression-directives` (O-10): the
  pin's hidden error shown, as `bind_packing`'s rest refusal notes it.
- Owner: PRF-002 (row `suppression-directives`).
- Done by PRF-002 (D-873): the pin's TS2554 is reported, which covers the
  call: no refusal. Test: `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-453 — A plain call of a member a union's objects hold by name as a generic method is refused

- Program (found by INT-087 and its behavior review, round 1, 2026-11-28):
  `interface Err<T> { f<U>(a: (err: T) => U): U[] } interface Ok<T> {
  f(a: (err: T) => unknown): unknown[] }` with `e.f((x) => x)` of an `e:
  Err<0> | Err<1> | Ok<2>` (the pin's
  `unionCallMixedTypeParameterPresence.ts` without `declare`). INT-089
  lowered the note's other program (`Object`'s member `toString` of an `I
  | B`, called as `Object`'s method on the objects, D-530).
- TypeScript: accepted. JavaScript: the method each object has.
- Ours: STC0025 "a call of `e.f`, a member some values of a union hold by
  name as a generic method", whose note names row
  `generic-value-conversions` (O-141: a call of a union-typed value with a
  generic member) and INT-047: no run-time test tells the interfaces'
  objects apart (INT-131, D-729), and a call through the member's read by name
  passes no type arguments.
- Owner: INT-047 (the row's lifting, D-530; INT-089 before).

## I-452 — Upstream note: a package class's method read by name through an object type or a structural interface is `undefined`

- Program (found by INT-087, 2026-11-28; the base gives the same for its
  forms): `import { Repository } from "submilli:git"`, `const r =
  Repository.init("repo")` (the harness gives the store a git identity),
  `const o: { branches?: () => { name: string }[] } = r; typeof
  o.branches`; `const p: { branches: F } = r; p.branches().length`; the
  same through `interface HasBranches { branches(): { name: string }[] }`;
  and INT-087's `u.branches?.()` of a `u: Repository | { branches?: F }`.
- JavaScript: `function`, `0` (the method on the prototype, called with
  the instance).
- The back end (`a9c910fb`): `undefined`; `TypeError: type mismatch:
  expected F, got undefined`; `TypeError: Value is not callable`; the `?.`
  call gives `undefined` and the `!` call throws `TypeError: non-null
  assertion failed`.
- Our tree: the receiver held at the object view of the member alone
  (`{ branches?: F }`, a `Cast` with no check), `FieldAccess` of its name,
  called with the receiver (`own_calls`' `Reading::Own`), which runs as
  JavaScript for a script class's instance.
- Proposed fix (a runtime change): a read by name of a host-backed
  class's instance finds the class's methods, bound to the instance, as a
  script class's instance does (own property first, then the method).
- Upstream issue: SUB-2518 (filed 2026-11-28, the Submilli team's
  `interpreter` project; related SUB-664). Records: row
  `package-class-method-by-name` (§12); parity script
  `767_package_class_method_by_name.ts` and its ledger entry.

## I-460 — An element read under a suppression directive gives a tree the validator rejects

- Program (found by INT-076's rust review, round 3, 2026-11-28; the base
  gives the same): `function fx3<T extends Record<keyof T, string> |
  undefined, K extends keyof T>(obj: T, key: K) { // @ts-ignore\n const x1
  = obj[key]; }`.
- TypeScript: TS18048 (`obj` is possibly `undefined`), which the directive
  hides.
- Ours: an internal failure, "the typed AST is invalid: an element read of
  a value no element is read of", nothing published.
- Fix: the planned refusal of row `suppression-directives` (O-10) where
  the read's receiver holds `undefined` the pin rejects, or the element
  route's own refusal before the tree.
- Owner: PRF-002 (row `suppression-directives`).
- Done by PRF-002 (D-873): the pin's TS18048 is reported, which covers the
  read: no tree the validator rejects. Test:
  `crates/submilli-tsc/tests/directive_rules.rs`
  (`the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal`).

## I-463 — The value of a postfix update of a bigint-bounded type parameter's value is lowered at `number`

- Program (found by INT-088's rust review, round 4, 2026-11-28; the base
  has it): `function f<T extends bigint>(a: T): string { const x: number =
  a++; return typeof x; }` with `f(1n)`; `const x = b++` of a `T extends
  number | bigint`.
- TypeScript: accepts it, typing `a++` `number` (`getUnaryResultType` asks
  `maybeTypeOfKind` of `T` itself). JavaScript: `"bigint"`.
- Ours: lowered as the contract's `PostfixUnary` at TypeScript's `number`,
  the run keeping the bigint: a tree of `number` holding a bigint. Row
  `generic-update-kind` records a name's postfix form as kept lowered
  (the operator's O-144 decides it: a rule after the check rejects such an
  update), so the lowering does not refuse it on its own.
- Owner: PRF-003 (row `generic-update-kind`, O-144): the rule rejects it;
  until then, whether the lowering refuses the postfix form's value too is
  that row's question.
- Done by PRF-003 (D-887): STC0070 "TypeScript types '++' of 'T' as
  'number', though a value may be a bigint; …" at `a++`, after the check:
  the program is rejected, so no tree is published. Test:
  `crates/submilli-tsc/tests/operator_rules.rs`
  (`an_update_typescript_types_without_its_operands_kind_is_rejected`).

## I-464 — A spread of a utility type over a type parameter intersected with an object fails internally

- Programs (found by INT-088's rust review, round 5, 2026-11-28; the base
  has them): `function f<T extends object>(o: Partial<T> & { t?: 1 }):
  unknown { const r = { ...o }; return r; }`, `Readonly<T> & { t: 1 }`,
  `Partial<T> & { extra: number }` of a `T extends { w: number }`, and
  `Pick<P, K> & { c: number }` of a `K extends "a"`.
- TypeScript: accepts them. JavaScript copies the value's own enumerable
  properties.
- Ours: "internal compiler failure during Infer: lowering: the typed AST
  is invalid: an object literal's fields are not its type's fields": the
  intersection is flattened to the object part's fields (a generic mapped
  type over a bound that is no array has no properties of its own there),
  while the spread's literal holds the copy's.
- Owner: INT-077: the spread of such an intersection built as a spread of
  a generic value (INT-032, INT-080), or refused by its construct.
- Done by INT-077 (D-554): a literal of spreads alone of such a value is
  the generic literal, `{}` built by name and viewed as the object type
  the tree writes (`literals`' `lower_generic_object`, listed for the
  validator); beside a written property it stays the literal of computed
  keys; an object rest whose generic type the tree writes as an object
  type (a narrowed `this`'s, whose class has a method typed by its
  `this`) is viewed so too (parity
  `793_spreads_of_generic_intersections.ts`). A spread of a generic mapped
  type over a type parameter whose bound holds a class's instance
  (`Partial<T> & { t: 1 }`, `Required<T>` of a `T extends K`) is refused as
  a spread of `T` is (row `generic-instance-spread`, owner PRF-009, D-555):
  whether O-168's rule covers it is that row's question. So is one beside
  a class's instance (`Partial<T> & K`) and a mapped type over a generic
  type whose bound holds one (`Required<T["a"]>`, `Partial<T & { x: 1
  }>`, `Partial<NonNullable<T>>`; round 2, D-556). Left, the base's: a
  `Pick<T, "m"> & { t?: 1 }` of a `T extends K` (TypeScript's `{ m:
  T["m"] }`, no generic mapped type) is lowered and its copy read as
  holding `m`, which JavaScript's has not (node `undefined`, ours the
  method): owner PRF-009 (row `generic-instance-spread`).

## I-465 — A `new` of a class expression in a pattern's later default fails internally

- Program (found by INT-088's rust review, round 5, 2026-11-28; the base
  has it): `const [a, t = new (class {})()] = [1];`, and `class extends B
  {}`.
- TypeScript: accepts it.
- Ours: "internal compiler failure during Infer: lowering: a construct was
  refused for a declaration that has no error"; as a first default, or in
  a parameter's pattern, the same expression is refused with STC0025.
- Owner: INT-077: the class expression refused at its place as it is
  elsewhere.
- Done by INT-077 (D-554): a class expression whose instance a type meets
  and no walk reached is refused at its place once the walk is done
  (`script`' `refuse_unvisited_class_expressions`), so a use of its
  instance's type is rooted there (tests `lowering_unloaded_forms.rs`).
- A class declared below the top level in such a default (`const [s, t =
  ((): object => { class C { m() { return 1; } } return new C(); })()] =
  ["m"]`) failed the same way until INT-095's round 12 (D-584): it is
  collected and refused at its place as the class expression is, where
  the script has no other error (with one, the search reports it, as at
  the base) (tests `lowering_unloaded_forms.rs`).

## I-466 — Withdrawn: a built-in's member read at its constraint through `?.` (no upstream defect)

- Recorded by INT-089 as an upstream defect (SUB-2527) and withdrawn in its
  review round 4 (2026-11-28, D-534): `t?.[k]` of a `Map<string, number> |
  undefined` by a `K extends "size"` did not load because the lowering
  typed the member's read with the chain's `undefined` (the access's
  recorded type), not the back end. The read is now of the member's own
  type, and parity `783_built_in_member_reads_by_a_key_of_one_name_in_unions.ts`
  runs as JavaScript does; SUB-2527 is canceled with that note.

## I-467 — An element of a union of a class's instance and an array by a key of a number does not load

- Program (found by INT-089, 2026-11-28; the base `25326b2cf` gives the
  same): `class A { 0 = "a0"; x = 1; }` with `function r(u: A | number[],
  k: 0): string | number { return u[k]; }`.
- TypeScript: accepts it. JavaScript: `"a0"`, the array's element.
- Ours: a tree the back end does not load ("type mismatch: expected (ref
  $type), found (ref $type)"): the key of one literal's type is read by
  the property the checker resolved, by name on the array too. A key of
  a type parameter (`K extends 0`) stays refused ("the element `u[k]` of a
  union of types": its numbers name the array's elements, INT-089).
- Owner: INT-077 (the internal failures and forms found beside the full
  lowering).
- Done by INT-077 (D-554): an array's (or a tuple's rest's) element at an
  array index that its index signature reads is an element of its group
  by index (`dispatch`' `Reading::Element`, at the element's type, with
  `undefined` where TypeScript's read holds it, `u?.[0]`), and written by
  index (`class_writes`); objects of no class beside the array still read
  the name on the union (parity `791_array_elements_in_class_unions.ts`).
  A missing element whose read reaches a check outside the dispatch
  (`u[0]?.toString()` of an empty array; JavaScript `undefined`) stops the
  run with the back end's `MissingValueError`, as a string's element of a
  dispatch does: the retyping of such reads is row `missing-value`'s, owner
  INT-010; the `?.` form is INT-140's (D-766).
- Done by INT-140 (D-775) for the `?.` form: `u[0]?.toString()` of an
  empty array gives `undefined` (parity `970_*.ts`).

## I-468 — Upstream note: `Object`'s `toString` skips a class's getter of the name

- Program (found by INT-089's behavior review, round 1, 2026-11-28): `class
  G { get toString(): () => string { return () => "g"; } }` with `u.toString()`
  of a `u: T | B` (`interface T { toString(): string }`, `type B = {
  toString: () => string }`) holding a `new G()`, and `String(new G())`.
- TypeScript: accepts it. JavaScript: `"g"` each (the property read finds
  the getter, and the call runs its function).
- The back end (at `a9c910fb`): `"[object Object]"`: the tree calls
  `Object`'s method (INT-089, D-530), whose universal slot takes a class's
  method but not its accessor (`codegen/classes.rs` `user_method_thunk`
  filters `s.accessor.is_none()`).
- Proposed fix (a runtime change): the slot of a class that defines the
  name as a getter calls the function the getter returns. Upstream issue:
  SUB-2528 (filed 2026-11-28, the Submilli team's `interpreter` project).
  Row `object-slot-getter` (runtime); parity
  `784_object_members_of_a_getter.ts`, in the ledger.

## I-469 — A built-in's member of a union of built-ins by a key of a type parameter of one name is refused (done)

- Program (found by INT-089's behavior review, round 1): `t[k]` of a `t:
  Map<string, number> | Set<string>` by a `K extends "size"`.
- TypeScript: accepts it. JavaScript: the value's `size`.
- Ours: STC0025 "the element `t[k]` of a union of types": the values read
  the name through two interfaces, which no run-time test tells apart (a
  value's interface, INT-071); by name (`t.size`) it is refused the same
  way.
- Done (INT-123, D-444; confirmed by INT-071, 2026-12-06): `Map` and
  `Set` are classes since the re-pin to `4df3e80e`, so the read is
  dispatched by the value's class and the program runs with JavaScript's
  result (`size(m, "size") * 10 + size(s, "size")` of a map of one entry
  and a set of two gives `12`); by name the same (parity
  `868_built_in_classes_read_as_classes.ts`).

## I-470 — Forms beside INT-089's refused with no owner of their own

Found by INT-089's reviews, round 2 (2026-11-28); each accepted by
TypeScript and run by node, each refused (STC0025) at the base too unless
said:

- An instantiation expression of a type parameter's value of a bound that
  may be `void` (`h<number>` of an `h: F`, `F extends typeof id | void`:
  `NonNullable<F>`'s constraint keeps a `void & {}` part), and of an
  interface's generic call signature (`interface Gen { <T>(x: T): T }`,
  `h<string>` of an `h: Gen` or of an `F extends Gen`, which the tree holds
  as the interface); and of a generic intersection the tree holds as no
  type parameter's own (`F & {}` a test of `!== null` narrows `h: F` to,
  or written, `h: F & {}`; an indexed access, `o[k]<number>` of an `o: {
  a: F | null }`). The refusal names this note.
- `Object`'s member of a union's objects whose member is of another type
  than `Object`'s (`u.toString("q")` of a `T | S` whose `toString(x?:
  string)`, `toString(radix: number)`, `toString(): number`): no read by
  name finds an inherited member (SUB-2526), and `Object`'s method takes
  other arguments. "the member `u.toString` of a union of types".
- `u.toString()` of a `T | number[]` (an interface's member beside an
  array's): "the member `u.toString` of a union of types".
- A write or a compound assignment by a type parameter's key of one name
  (`xs[k] = 0`, `xs[k] += 0` of a `number[]`, `K extends "length"`): "an
  element index of type `K`" (the read lowers since INT-089).
- `[xs[k]] as const` of such a key: refused as "a value of the type
  `readonly [number[][K]]`, which may hold a generic function, flowing
  into an `AsExpression`", a reason that does not apply (the base refused
  `xs[k]`).
- `t?.[k] ?? -1` of a `number[] | undefined` by a `k: "length"` (a key of
  one literal type, no type parameter; the base gives the same): a tree the
  back end does not load ("expected (ref null $type), found f64"): the
  `length` read is typed with the chain's `undefined` (the access's
  recorded type), a wrong tree, the class INT-089 fixed for a type
  parameter's key (D-534). Done by INT-077 (D-554): an element access in
  a chain whose key names a member every value declares is that member's
  read, of its own type (`chains`' `may_miss`; `t?.["length"]` and `m?.[k]`
  of a `k: "size"` too; parity `792_member_keys_in_chains.ts`).
- Owner: INT-096 (D-552; INT-077 before), but the `t?.[k]` of a key of one literal type, which does not load, INT-077's (every refusal gets the row that owns it, and the forms
  found beside the full lowering), and the instantiation expressions of the first bullet, INT-100's (D-587).
- Done by INT-096 (D-588), but the instantiation expressions: `Object`'s
  member of a union of objects whose members are of another type than
  `Object`'s is the read by name of the property JavaScript reads and its
  call (an inherited one, which no read by name finds in the back end, is
  SUB-2526's: parity `800_inherited_object_member_by_name.ts`, in the
  ledger); beside a built-in's value, every member of `Object`'s type,
  `Object`'s method, which the back end runs as each value's own (`1,2`,
  `Error: m`, `[object Map]`; a built-in's beside a member of other
  parameters stays INT-131's, D-248, D-729); a write, a compound assignment, an
  update and a logical assignment by a type parameter's key of one name is
  the write of its one member (`keyed`' `key_write_chain`, the held read at
  the access's constraint read as it is); and a const assertion is a
  wrapper a value flows through as it is (`generic_conversions`'
  `is_value_wrapper`, TypeScript's contextual type of its operand), so
  `[xs[k]] as const` lowers and `[id] as const` at a plain function type is
  row `generic-value-conversions`' G1 (STC0036) (parity
  `798_members_and_keys.ts`, `799_members_and_keys_throws.ts`).
- Done by INT-100 (D-591, D-593), the instantiation expressions: an
  interface's generic call signature (of an `h: Gen` or an `F extends
  Gen`) is the value viewed as the signature's generic function type (a
  `Cast` with no check, as its call views it, `callees`' `signature_view`)
  and instantiated; `F & {}` written is viewed as `NonNullable<F>` is; a
  generic indexed access (`o[k]<number>`, `K extends "a"`, and `{ a: F
  }[K] & {}`) through its base constraint (parity
  `801_utility_views_and_instantiations.ts`). A type parameter's value of
  a bound that may be `void` is refused: a `void` value may be any value,
  which TypeScript's instance keeps beside the function, and row
  `void-position` (O-07) rejects such a bound in `submilli` mode (I-520,
  owner PRF-002). The forms left (a bound of a generic function type
  beside other values, a value made non-nullable twice, an interface's
  generic call signature beside other members) are I-517's.

## I-478 — Upstream note: a spread of a class's instance holds its methods to `in`

- Program (found by INT-077's behavior review, round 1, 2026-11-29; the
  base has it): `class K { a = 1; m(): number { return 9; } }` with
  `function main(): number { const r = { ...new K() }; return "m" in r ? 1
  : 0; }`.
- JavaScript: `0` (the copy holds the instance's own field `a` alone).
- The back end (at `a9c910fb`): `1`; `Object.keys(r).length` is `1` in
  both. The tree is the program's: an `ObjectLiteral` of `{ a: number }`
  spreading `K`, then `Binary In`.
- Proposed fix (a runtime change): `in` (and every own-property question)
  of a spread's copy answers by the copied fields, not the source class's
  prototype.
- Upstream issue: SUB-2578 (filed 2026-12-01); row
  `spread-class-methods` (runtime); parity script
  `805_spread_class_methods_in.ts`, listed in the ledger (D-219).

## I-479 — An element of a union of a class's instance and a typed array, or of an array by a numeric name that is no index, does not load

- Programs (found by INT-077's behavior review, round 1, 2026-11-29; the
  base gives the same): `class A { 0 = 1; }` with `function f(u: A |
  Uint8Array): number { return u[0]; }`; `class B { 1.5 = 2; }` with
  `function g(u: B | number[]): unknown { return u[1.5]; }` (and
  `4294967295`).
- TypeScript: accepts them. JavaScript: the typed array's element; the
  array's `undefined` at `1.5`, `B`'s `2`.
- Ours: trees the back end does not load ("type mismatch"): the array's
  or the typed array's group reads the name by `FieldAccess` (INT-077's
  element read by index, `Reading::Element`, takes an array or a tuple at
  an array index only).
- Fix: a typed array's element by index as an array's; a numeric name
  that is no array index of an array read as JavaScript reads it
  (`undefined`), or refused by its construct.
- So is a pattern of such a union by an array index (`const { 0: z } = u`
  of an `A | number[]`, INT-077's behavior review, round 2; the base gives
  the same): STC0025 "the read of `0` in a pattern, of a value of the type
  `A | number[]`".
- Owner: INT-096 (members and keys left of the full lowering).
- Done by INT-096 (D-588): a value read by index (an array's, a tuple's
  rest's, the prelude's `Uint8Array`'s) reads any numeric name
  (`isNumericLiteralName`: `0`, `1.5`, `-1`, `4294967295`) of a union by
  index, as its plain read by that key (`dispatch`' `Reading::Element`,
  `elements::numeric_name_value`; no element at a number that is no array
  index, row `missing-value`), and a pattern of a union with a class's
  instance reads it by the groups, as the plain read (`pattern_reads`'
  `holds_class_instance`) (parity `798_members_and_keys.ts`).

## I-481 — Derived `any`s through places the covering walk does not follow

- Programs (found by INT-094's behavior review, round 1, 2026-11-29; the
  base gives the same), each with `const f = (x) => x;` (TS7006): `const a
  = []; a.push(f(1)); const o = { a };` (an evolving array's push); `let
  v; [v] = [f(1)];` (a destructuring assignment) and `let v; v ??= f(1);`
  (a logical assignment) with `const o = { v }`; `let e; for (e of
  [f(1)])` (a loop over a declared variable); `const v = f(1); type T =
  typeof v;` with `const w: T[] = []; const o = { w }` (a type query of a
  tainted value); and an evolving variable's read of an object or an
  array its tainted assignment gives (`let v; v = { a: f(1) };`, read
  `{ a: any; }`, which INT-094 does not taint: it taints a read of an
  evolving variable only where the checker typed it `any`, D-557).
- TypeScript: the implicit-`any` error alone; fixed, the programs check.
- Ours: the error and STC0025 "the type `any[]`", "`{ v: any; }`", "`{ e:
  any; }`", "`{ w: any[]; }`".
- Fix: follow the `any` through those places (an array's evolving
  operations, assignment patterns and logical assignments of an evolving
  variable, a loop over a declared variable, a type query), and taint an
  evolving variable's read where its type holds the tainted assignment's.
- Owner: INT-099 (D-558).
- Done by INT-099 (D-601): the walk's deciding values (`value_decided`) take an evolving array's `push`, `unshift` and numbered element assignment, a destructuring and a logical assignment of evolving names and a loop over declared ones; a type alias is a declaration whose reads (`typeof v`) decide it and a type reference to it is its read; an evolving read whose type holds the `any` is the error's (`holds_any`). The `[]` of an evolving array stays refused for its type, as in the fixed program (row `no-evolving-any`, PRF-015); a logical assignment of an evolving variable is lowered at the slot's `unknown` (`v ??= 1`). Tests: `lowering_derived_anys.rs`, parity `804_derived_anys_fixed.ts`.

## I-482 — A type through a refused alias beside a cause of its own, or written outside a type node

- Programs (found by INT-094's reviews, round 1, 2026-11-29): `type S =
  symbol; function f(x: S | symbol)` (the alias's refusal alone, though
  `S | symbol` stays refused once `S` is fixed: `type S = number` gives
  "the type `number | symbol`"); and values typed through a refused alias
  outside the type nodes INT-094 reads: `const t = mk(); const o = { t };`
  of an `mk(): S`, `{ k: 1 as unknown as S }`, `[v]` of an `i.k: S`, and
  `typeof s` of an `s` of a cast to `S` (the base gives the same for
  these).
- TypeScript: accepts the declarations (`symbol` is refused by the
  lowering, row `not-lowered`).
- Ours: one root too few for the first; one too many (the alias's and the
  value's) for the others.
- Fix: root a use at the alias only where the alias is its whole cause
  (the use's type with the alias's body lowerable), and follow a value's
  type to the alias it is written through.
- Owner: INT-103 (D-558, D-600).
- Done by INT-103 (D-608 (1)): `alias_roots` follows a use's type to where it is written (type nodes by their parts, a cast's type, a call's type arguments or declared return type, a read's annotation or initializer, a literal's parts) and roots the use at the alias only where no part is refused for itself; `S | symbol`, `[S, symbol]`, `{ a: S; b: symbol }` are refused beside the alias, `{ t }` of an `mk(): S`, `{ k: 1 as unknown as S }`, `[s]` and `typeof s` of a cast to `S` are the alias's alone. Fail-safe as at the base: a call of a generic signature, a literal's method; inside type declarations the base's rule, or the walk where every part is the alias's (D-610), the rest recorded in I-526. Tests: `lowering_roots_outside_the_walk.rs`.

## I-483 — A generic argument check of a call under TS2722 lowered as its fix reads the callee before the `!`

- Program (found by INT-094's behavior review, round 1, 2026-11-29; the
  base gives the same): `type H<T> = { at?: (i: T) => T }; function g<T>(x:
  { h: H<T> } | undefined, t: T): T { return (x?.h.at)(t); }`.
- TypeScript: TS2722 alone; fixed, `(x?.h.at!)(t)`, it checks.
- Ours: TS2722 and STC0025 at `t`, "a value of the type `T`, which may hold
  a generic function, passed to a member of a union" (STC0036's argument
  check reads the callee's recorded `F | undefined`; the `!` form gives no
  refusal).
- Fix: the argument check of a call lowered as its asserted chain
  (`chains`' `parenthesized_member_chain`, D-557 (1)) at the callee's
  non-nullable type.
- Owner: INT-103 (D-558, D-600).
- Done by INT-103 (D-608 (2)): the argument check reads the callee's `getNonNullableType`, as `checkNonNullExpression` resolves every call (TS2721 to TS2723 where it strips one; under a directive too, D-610) (`(x?.h.at)(t)`, `f(t)` of an `f: F | undefined`); a callee present of a union stays refused, as its fix is. Tests: `lowering_roots_outside_the_walk.rs`, parity `807_error_roots_left.ts`.

## I-484 — A body's unreturned read of a name of a type an error made marks its function

- Program (found by INT-094's behavior review, round 1, 2026-11-29; the
  base gives the same): `const f = (x) => x; function g() { f(1); return 1
  as unknown as symbol; } const o = { g };`.
- TypeScript: TS7006 alone; fixed, the program checks.
- Ours: TS7006 alone, though `g`'s refusals ("the type `symbol`", `{ g:
  () => symbol; }`) stay once the error is fixed: a body of no written
  return type decides its function by every read in it (D-518), its
  errors by what it returns alone (D-557 (4)).
- Fix: a body's reads decide its function only where they reach what it
  returns, as its errors do.
- Owner: INT-099 (D-558).
- Done by INT-099 (D-601): a body's reads decide its function only in what it returns; and a refusal of a type of no `any` (`symbol`, `{ g: () => symbol; }`) is not covered by an error inside it that did not make it (`covers_type_refusal`). Test: `a_bodys_reads_decide_its_function_only_in_what_it_returns`.

## I-485 — An auto-typed variable initialized with `null` or `undefined` is refused as `any`

- Program (found by INT-094, 2026-11-29; the base gives the same):
  `function main(): void { let v = null; v = 1; const o = { v }; }` (and
  `let v = undefined;`).
- TypeScript: accepts it; `v` is of TypeScript's auto type, read as
  `number` after the assignment.
- Ours: STC0025 "the type `any`" at `null`: the initializer is lowered at
  the variable's declared type, the auto type `any`, where `let v;` of no
  initializer lowers.
- Fix: the initializer of an auto-typed variable at its own type, as the
  declaration of no initializer is lowered.
- Owner: INT-099 (D-558).
- Done by INT-099 (D-601): the initializer is of its own type and the slot `unknown`, as `let v;` (`lower_declarator`, `closures`' `ahead`). Tests: `an_auto_typed_variables_initializer_is_of_its_own_type`, parity 804.

## I-486 — A refusal of a construct an error lies inside is covered though the error decides nothing of it

- Program (found by INT-094's review, 2026-11-29; the base gives the
  same): `interface I { // @ts-ignore` over `m<T extends Nope>(); }`, then
  `const i: I = { m() { return 1; } };` and `const r = i.m();` in `main`.
- TypeScript: TS2304 at `Nope`; the implicit `any` of `m`'s return
  (TS7010) is hidden by the directive. Fixed (`type Nope = number;`), `m`
  is still of an implicit `any`.
- Ours: TS2304, and `[r]`'s refusal ("the type `any[]`") beside it, as the
  fixed program has it; but the signature's own refusal ("the type `any`"
  at `m<T extends Nope>();`), which the fixed program has, is covered by
  the error inside it (INT-026's rule: a construct refused for its facts
  while an error lies inside it reports nothing of its own).
- A second form (INT-094's review, round 7): `const g = () => nope;
  const o = [g, 1 as unknown as symbol];` gives TS2304 alone, the array's
  refusal covered by the tainted read of `g`, though its `symbol` part,
  which the error does not make, keeps it refused once fixed (the type
  `(symbol | (() => number))[]`).
- Fix: a construct's refusal covered only by an error that decides the
  refused type (the covering walk's `Counting`, D-557 (3)), not by any
  error inside its span, nor by a tainted read of a part the refusal is
  not of.
- Owner: INT-099 (D-561, D-564).
- Done by INT-099 (D-601) for the first form: a type refusal at an interface's property or method signature the walk found no error deciding is reported beside the error (`is_undecided_declaration`). The second form already gives a root of its own at the base and now: the `symbol` cast's refusal beside TS2304 (the array's refusal is covered by `g`'s `() => any`, which holds the error's `any`; the fixed program reports the array). Test: `a_signatures_refusal_is_not_covered_by_an_error_that_decides_nothing_of_it`.

## I-487 — A default's error reported at its parameter marks the function

- Program (found by INT-094's review, 2026-11-29; the base gives the
  same): `let v; function q(p: number = v = "a"): void {} const o = [q, 1
  as unknown as symbol];`.
- TypeScript: TS2322 (`string` is not assignable to `number`), reported
  at the whole parameter; `q` stays `(p?: number) => void`.
- Ours: TS2322 alone: the error, at a declaration's own span, marks the
  parameter and through it `q`, so `[q, …]`'s refusal, which the fixed
  program (`v = 1`) has, is covered.
- Fix: an error at an annotated declaration's span past its annotation
  (its initializer's check) is no part of its type.
- Owner: INT-099 (D-562).
- Done by INT-099 (D-601): an error at an annotated declaration's own span counts for nothing of its type (`whole`). Test: `an_error_at_an_annotated_declarations_initializer_is_no_part_of_its_type`.

## I-488 — A computed name of an unresolved name in an interface is refused beside the error

- Program (found by INT-094's review, 2026-11-29; the base gives the
  same): `interface I { [nope]: number; }`.
- TypeScript: TS2304 at `nope` (and TS1169, a computed name in an
  interface must be of a literal or `unique symbol` type).
- Ours: those errors and STC0025 "a `PropertySignature`": the member's
  refusal is not covered by the error in its name. Fixed (`const nope =
  "k";`), the program lowers.
- Fix: the member's refusal covered by an error in its computed name.
- Owner: INT-099 (D-562).
- Done by INT-099 (D-601): such a member is refused for its facts (`refuse_kind`, in `build_interface` and the search of a type left out), covered by an error in its name. Test: `a_computed_names_error_covers_its_member`.

## I-489 — A read of an exported variable of an implicit `any` is refused beside its error

- Program (found by INT-094's review, 2026-11-29; the base gives the
  same): `export let v;\nconst o = { v };\nfunction main(): void {}` (and
  with `v = 1;` after the declaration).
- TypeScript: TS7005 at `v` (its implicit `any`).
- Ours: TS7005 and STC0025 "the type `{ v: any; }`" at `{ v }`: the read's
  symbol is the exported variable's local (`ExportValue`), of no value
  declaration, so the covering walk notes no read of the declaration the
  error marks. A variable not exported is rooted at its error.
- Fix: a read of an export's local resolved to its exported symbol's
  declaration before it is noted.
- Owner: INT-099 (D-563).
- Done by INT-099 (D-601): `covering`'s `value_declaration`. Test: `a_read_of_an_exports_local_is_a_read_of_its_declaration`.

## I-490 — A called closure's parameter default marks the closure

- Program (found by INT-094's review, 2026-11-29; INT-094's candidate of
  round 6 gives the same): `const r = ((x = nope) => 1 as unknown as
  symbol)(); const o = [r];`.
- TypeScript: TS2304 at `nope`; the call is of the closure's return type,
  `symbol`, whatever the default.
- Ours: TS2304 alone: the default's error marks the parameter and through
  it the closure, whose call takes the closure's counting
  (`closures_deciding`), so `[r]`'s refusal ("the type `symbol[]`") and
  the closure's, which the fixed program (`const nope = 1;`) keeps, are
  covered.
- Fix: of a closure that decides a call, only its returned values count,
  not its parameters (as a call's arguments do not).
- Owner: INT-099 (D-565).
- Done by INT-099 (D-601): a called closure's parameters are held by nothing (`Walked::called`), and the closure's `symbol` is no type the error made. Test: `a_refusal_of_a_type_of_no_any_is_not_covered_by_an_error_inside`.

## I-491 — A callee's own refusal of a type an error made is reported beside it

- Program (found by INT-094's review, 2026-11-29; INT-094's candidate of
  round 6 gives the same): `let f = undefined as (() => number[]) |
  undefined; const x = (f ?? (() => [...5]))();`.
- TypeScript: TS2488 at `5`; the callee is of type `() => any[]`, its
  `any` the error's.
- Ours: TS2488 and STC0025 "the type `() => any[]`" at `f ?? (() =>
  [...5])`: the callee expression's refusal of a type the error made is
  not covered (the walk marks declarations, not expressions). The fixed
  program lowers.
- Fix: an expression whose type holds an `any` an error made (through a
  closure of no written return type) covered as the reads of a marked
  declaration are.
- Owner: INT-099 (D-565).
- Done by INT-099 (D-601): an operand whose type holds an `any`, with an error inside it, covers the operator's refusal (`is_covered`). Test: `a_callee_of_a_type_the_errors_closure_made_is_covered`.

## I-492 — A call through a union of a written function type and a closure keeps its reads' refusals

- Program (found by INT-094's review, 2026-11-29; INT-094's candidate of
  round 7 gives the same): `let f = undefined as (() => number) |
  undefined; const x = (f ?? (() => [...5]))(); const o = { x };`.
- TypeScript: TS2488 at `5`; the callee is of `(() => number) | (() =>
  any[])`, the call of `number | any[]`, its `any` the error's. (Where the
  union reduces to the closure's type, `(() => number[]) | undefined`, the
  signature is the closure's and the read's refusal goes, D-566.)
- Ours: TS2488, STC0025 "the type `(() => number) | (() => any[])`" at
  the callee (I-491) and "the type `{ x: number | any[]; }`" at `{ x }`:
  the signature the call resolved to is the union's, declared by the
  written type `() => number`, not by a closure of no written return
  type, so `closures_deciding` finds none and the call stays at a
  declared type. The fixed program lowers.
- Fix: of a union signature, the closures of its members' declarations.
- Owner: INT-099 (D-566, D-567).
- Done by INT-099 (D-601): `closures_deciding` reads a union signature's members' declarations. Test: the same.

## I-493 — The check's time grows with the square of its errors

- Program (found by INT-094's review, 2026-11-29; the base gives the
  same): `n` lines of `const x = [...5];` checked by `submilli-tsc check`:
  user time 0.06 s at 2,000, 0.22 s at 4,000, 0.83 s at 8,000, 3.31 s at
  16,000 lines; 0.02 s for 16,000 lines of no error.
- TypeScript: not measured (whether the pin has the same cost, and its
  cause, is not known; INT-094's review saw spelling suggestions and the
  sort of deferred diagnostics in a profile of a similar program).
- Fix: find the quadratic step (compare the pin), and bound or remove it.
- Owner: HRD-002 (D-566).

## I-494 — A read of an evolving variable of a type holding the error's `any` deeper is refused beside it

- Program (found by INT-094's review, 2026-11-30; the base covers it, a
  regression of INT-094's evolving rule): `function main(): void { let
  k; k = () => k; const kk = { k }; }` (and `k = []; k = [k];`, `k = {
  g }` of a `g = () => k`).
- TypeScript: TS7034 at `k` and TS7005 at the read inside the closure;
  `{ k }` reads `k` at `() => any` (`any[][]`, `{ g: () => any; }`), its
  `any` the error's.
- Ours: the errors and STC0025 "the type `{ k: () => any; }`" at `{ k }`:
  an evolving variable's read is the error's only where the checker typed
  it `any` or an array of `any` (`Read::made`, D-557 (4)), so a type that
  holds the `any` deeper is not. Taking every read of a variable of its
  own TS7034 (tried in round 9, D-567) hid the refusals of reads typed by
  flow at a type no error made (`k = h(); k.has`), so it was reverted
  (D-568). Of no TS7034 too (INT-094's behavior fix check, round 10):
  `let v; v = () => [...5]; const o = { r: v() };` gives TS2488 and
  "the type `{ r: any[]; }`", the read `v` of `() => any[]`; the fixed
  `[...[5]]` lowers.
- Fix: `Read::made` by a bounded walk of the read's type for an `any`
  (a signature's return and parameters, elements, members), with the
  checker's resolved types only.
- Owner: INT-099 (D-568).
- Done by INT-099 (D-601): `Read::made` by `holds_any`, bounded at 512 types reached. Tests: `an_evolving_variables_read_of_a_type_holding_the_errors_any_is_its`, `the_walks_new_questions_are_bounded`.

## I-495 — The check's time grows with the cube of a `||` chain of closures

- Program (found by INT-094's review, 2026-11-30; the base gives the
  same; the checker alone, `submilli-tsc check`): `function main(): void
  { const x = ((() => [1]) || (() => [1]) || … n times)(); const o = { x
  }; }`: 0.44 s at n = 400, 3.20 s at 800, 30.1 s at 1,600 (24.9 s at
  1,600 with `[...5]` errors); one error (TS2872 at the first operand) or
  none, so not I-493.
- TypeScript: not compared (`tsc` 6.0.3 overflows its stack on the 1,600
  program).
- Fix: find the step whose work grows with the chain's square per operand
  (compare the pin), and bound it.
- Owner: HRD-002 (D-570).

## I-496 — The places of a circular pattern read no criterion decides yet

- Programs (found by INT-095, 2026-11-30), with `function id<T>(x: T): T
  { return x; }`: a logical assignment to an element whose type at the
  read's resolved key is not the one TypeScript typed with the read `any`,
  `const w: { a: 1 | 2; [k: string]: number } = { a: 1 }; const [s, t =
  id((w[s] ??= 2))] = id(["a" as const])`; a spread among more than 256
  arguments in the place of a rest parameter of no array type (`u(...s,
  …)` of a `u(...r: [number] | number[])`, D-573); an element's key in a
  destructuring assignment's target, `[w[s]] = [4]`, and a computed key of
  one, `({ [s]: counter } = o)` (INT-095's behavior review, round 2; the
  pin reports nothing of the first, D-574, D-575); more than 65,536
  questions of the arguments a call's tuple spreads move, their shifts
  together (`MAX_MOVED_CHECKS`, D-575; the bound is per call, so many calls
  each below it cost linear time, about ten times the pin's per call,
  D-576); a class's accessor of the name of its other accessor, `class {
  get [s]() { return 1; } set a(v: number) {} }` of `s` read as `"a"`
  (INT-095's rust review, round 9, D-581; the class expression is refused
  for itself too; since round 12, D-584, every computed key of a class of
  a string, a number or a symbol is undecided, as at the base: its
  duplicates, its overrides by kind and type, TS2300, TS2416, TS2423 to
  TS2425, TS2611, TS1166, asked once per class, side and name when classes
  in such defaults lower); a class's computed accessor over a base property of
  its name (TypeScript's TS2611 but of an abstract, an interface's or a
  mapped one; round 11, D-583); a class's property declaration of an
  inherited name,
  `class extends B { [s] = "x"; }` (round 10, D-582; TypeScript reports
  TS2416 there, and the class is refused for itself); a compound
  assignment's right operand, `let n = 1; … id((n -= s))` (round 10's
  audit; TypeScript accepts it, JavaScript gives `-1`); an object literal's
  later spread of a computed key of the read, `{ [s]: 1, ...{ [s]: 2 } }`
  of `s` read as `"a"` (round 12: the spread's type is read as recorded,
  an index signature of the read's `any`, so TypeScript's TS2783 at the
  resolved key is missed; not unsound, the value fits).
- TypeScript: accepts them (the first checks `w[s] ??= 2` with `s` read
  as `any`, of the index signature's `number`; at `"a"` the element is
  `1 | 2`, which `2` fits). JavaScript: `t` is `1`; `u` counts its
  arguments.
- Ours: STC0025 "a read of `s` that TypeScript types `any`, its type
  circular where the read is checked" (no criterion decides a logical
  assignment's target, `checkAssignmentOperator` after the operator's
  short circuit; the rest's tuple of every argument is not made again per
  spread past the bound), or "the type `any`" where a route asks the
  read's type first.
- Owner: INT-104 (D-572, D-573, D-600): the logical assignment's criterion (the
  right operand of the target's type at the resolved key, where it runs;
  an accessor pair by the getter's and setter's types as TypeScript
  relates them);
  the rest's tuple made once per call (the rest's arguments with one
  spread replaced), with no bound.

## I-497 — A member of a union of a utility type and a generic mapped type of the script

- Program (found by INT-095, 2026-11-30): `type M<T> = { [K in keyof T]:
  T[K] }; function f<T extends { w: number }>(o: Partial<T> | M<T>):
  number { return o.w ?? 0; }`.
- TypeScript: accepts it. JavaScript: `f({ w: 3 })` is `3`.
- Ours: STC0025 "the member `o.w` of a utility type over a type
  parameter": `M<T>` has no base constraint, and a mapped type of the
  script is no utility the lowering views, so the union has no view.
- Owner: INT-100 (utility views; D-573, D-587 from INT-096): a view of
  a generic mapped type of the script, as TypeScript reads its members, or
  a refusal of that member alone.
- Done by INT-100 (D-591): a generic mapped type of the script (an
  alias's, or written in place) is viewed as a labelled utility is, its
  instance at the bounds the checker relates it to, and one that maps
  each property to its own type and makes it required (`-?`) as
  `Required` is, as its modifiers type (parity
  `801_utility_views_and_instantiations.ts`).

## I-498 — A type of an alias applied twice in each of many nested aliases

- Program (found by INT-095's rust review, round 1, 2026-11-30): `type
  L0<T> = Readonly<T> & Partial<T>; type L1<T> = Readonly<L0<T>> &
  Partial<L0<T>>;` … to `L30`, `function f<T extends { w?: number }>(o:
  Required<L30<T>>): number | undefined { return o.w; }`.
- TypeScript: accepts it (the check asks no relation of it); JavaScript
  reads `o.w`.
- Ours: STC0025 "the member `o.w` of a utility type over a type
  parameter": the views' questions (the checker's relation, its
  instantiations) cost as the type written out as a tree, about two to
  the number of nested aliases, so past 16,384 places (`named`'
  `MAX_VIEW_EXPANSION`, D-573) the lowering asks for no view. Apart from
  the view, the base takes about 150 s on `L30` (from 0.3 s on `L20`): the
  lowering writes the type out at its uses (D-204), and the checker's
  relation of `Required<Lk<T>>` to its instantiation, which the pin asks
  when a program assigns one to the other, is itself steep (0.28 s at
  `k` 16). The refusal itself is not cheap either (measured 2026-12-02,
  release build, D-637): with `L20<T>` under `Partial<T & { a: … }>` as
  an index signature's value, a function's return or an array's element,
  the compile takes about 2.3 s (the same before and after INT-109),
  against about 0.2 s with `L20<T>` as the member's type itself; the
  test `the_views_bound_counts_every_position_of_a_member` bounds it at
  5 s.
- Owner: HRD-002 (the lowering's work and memory, budgets): a bound of
  the lowering's type writing and the views' questions as a `Limit`, and
  views of such types within it.

## I-499 — A circular read as a computed key of a member whose value is a function is not seen

- Program (found by INT-095's behavior review, round 2, 2026-11-30; the
  base gives the same): `function id<T>(x: T): T { return x; } const [s,
  t = id({ b: 1, [s]: () => 1 })] = id(["b" as const]); function main():
  number { const b: number = t.b; return typeof b === "number" ? 0 : 1; }`
  (and `function () { return 1; }`, a method `[s]() {}`).
- TypeScript: accepts it. JavaScript: `1` (`b` holds the function).
- Ours: no diagnostic; the back end fails "type mismatch: expected number,
  got function". The member's value is context-sensitive, so the check
  defers it, and the read `s` is not recorded as a circular read (its
  record is not the `any` of no declared type), so neither O-171's rule
  nor the lowering's criterion sees it; with `(x: number) => x`, a
  variable or a cast the read is seen and rejected (TS1117 at the resolved
  key, D-574).
- Owner: INT-104 (D-574, D-600): find such a read by the
  literal's recorded type (its computed member made of the key `any`), and
  decide it as the place's criterion does.

## I-500 — A member of a utility type over a type parameter of a primitive's bound

- Programs (found by INT-095's rust review, round 2, 2026-11-30):
  `function f<T extends string>(o: Partial<T>): number | undefined {
  return o.length; }`, `function g<T extends number>(o: Readonly<T>):
  string { return o.toFixed(); }`.
- TypeScript: accepts them (a homomorphic mapped type over a primitive is
  the primitive). JavaScript: the string's `length`, the number's
  `toFixed()`.
- Ours: STC0025 "the member `o.length` of a utility type over a type
  parameter": `Partial<string>` is `string`, which the checker does not
  relate the generic application to, and no second view applies.
- Owner: INT-100 (utility views; D-574, D-587 from INT-096): a view by the bound's primitive (the
  checker's apparent type of the application), or a refusal naming it.
- Done by INT-100 (D-591, D-593, D-594): the application at a primitive
  bound that is identical to the bound (`Readonly<string>` is `string`: a
  homomorphic mapped type gives each primitive as it is), where no mapped
  type of it maps a property to another type or makes it optional, is the
  view, the type parameter's own value read through its bound (`Partial<T>`
  is refused: an empty object is a value of it, I-518); a getter's read whose checker type is
  generic (`T["length"] | undefined`) is of the property's declared type,
  which the getter gives (`members`' `declared_where_generic`: the tree of
  the generic type did not load) (parity
  `801_utility_views_and_instantiations.ts`).

## I-501 — A logical assignment to a missing key of an index signature fails at run time

- Programs (found by INT-095's behavior review, round 2, 2026-11-30; the
  base gives the same): `const w: { [k: string]: number } = {}; const k:
  string = "q"; const t = (w[k] ??= 3);`, and `||=`, `&&=`.
- TypeScript: accepts them. JavaScript: assigns, `t` is `3` (`&&=` leaves
  `undefined`).
- Ours: the run fails "MissingValueError: key \"q\" is missing from `w`";
  row `missing-value` reads a key under `??` by its missing path, which the
  logical assignment's read does not take. Whether the lowering or the back
  end is at fault is not determined.
- Owner: INT-010 (missing-value lowering, D-574): the read of a logical
  assignment's target by the missing path, or an upstream note if the
  tree is right.
- Done by INT-010 (D-767): `??=` and `||=` read the missing key as
  `undefined` and assign (parity `955_*.ts`). `&&=`'s read is no check of
  row `missing-value` (its value is the read where it is falsy, as `xs[0]
  && 1` outside a test), so a missing key throws `MissingValueError`, the
  row's result.

## I-502 — The uncalled-function check of a condition is cubic on a deep member chain

- Program (found by INT-095's rust review, round 3, 2026-11-30; the base
  gives the same): `interface G { a: G } function h(init: [() => void, G,
  unknown?]) { const [f, g] = id(init); const t = f ? g.a.a…a : 0; return
  t; }` with a chain of 1,000 to 4,000 members.
- TypeScript: accepts it (TS2774 is not reported: no use of `f`).
- Ours: 2.8 s at 1,000 members, 22 s at 2,000, 183 s at 4,000 (0.02 s
  without the condition): the checker's TS2774 walk
  (`isSymbolUsedInConditionBody`) asks the symbol of each name of the
  chain, and each asks along the chain again.
- Owner: HRD-002 (budgets, D-575): the walk's work bounded as a `Limit`,
  or the symbols of a chain found once.

## I-503 — A narrowing by `Array.isArray` of a utility type over a mixed bound does not load

- Program (found by INT-095's rust review, round 4, 2026-11-30; the base
  gives the same): `function f<T extends { length: number } | number[]>(o:
  Readonly<T>): number { return Array.isArray(o) ? o.length : 0; }
  function main(): number { return f([1, 2]) + f({ length: 5 }) === 2 ? 0
  : 1; }`.
- TypeScript: accepts it. JavaScript: `0`.
- Ours: the tree passes the validator; upstream's back end does not load
  it ("type mismatch: expected (ref null $type), found f64"). With `o: T`
  it runs. Since INT-095's views, `Array.isArray(o) ? o.length :
  o.length` lowers its other branch too and fails the same way, where the
  base refused it; the narrowed branch's tree is the base's.
- Owner: INT-100 (utility views; D-576, D-587 from INT-096): find whether the narrowed view's tree
  or the back end is at fault; a lowering fix, or an upstream note, row
  and ledger entry by rule 3.
- Done by INT-100 (D-591): the narrowed view's tree was at fault, not the
  back end: the read of `length` (an `InterfacePropertyAccess`, whose
  getter gives a number) was typed `T["length"]`, a generic type the back
  end holds boxed; a getter's read whose checker type is generic is of the
  property's declared type (`members`' `declared_where_generic`), as
  I-500's (parity `801_utility_views_and_instantiations.ts`).

## I-504 — A member of a utility type the checker relates to no view

- Program (found by INT-095, 2026-11-30): `function f<T extends { w?:
  number }>(o: Partial<T & { a: (x: T) => void }>): number | undefined {
  return o.w; }`.
- TypeScript: accepts it (reads `o.w` by the application's members).
  JavaScript: the property.
- Ours: STC0025 "the member `o.w` of a utility type over a type
  parameter": the view at the bound, `Partial<P & { a: (x: P) => void }>`,
  holds a function of the bound, which the application's function (of `T`,
  a parameter's place) does not fit, so the checker relates the value to
  it as to no view.
- Owner: INT-100 (utility views; D-577, D-587 from INT-096): a view of the members the read names
  alone (as TypeScript reads them by `getPropertyOfType`), or a refusal of
  that member.
- Done by INT-100 (D-591): where the checker relates the application to
  no view as a whole, the view is its members (`named`' `members_view`):
  the prelude's `Pick` of the instance at the bounds by the names whose
  members the application's own are related to, and the application's
  own `Pick` by the others (`a`, of a function of `T`), which the checker
  relates the application to, each member read by its own type as
  TypeScript reads it (parity `801_utility_views_and_instantiations.ts`).

## I-505 — STC0036's rule is exponential on a generic interface of an alias applied twice per level

- Program (found by INT-095's rust review, round 6, 2026-11-30; the base
  gives the same): with `type L0<T> = Readonly<T> & Partial<T>; type
  L1<T> = Readonly<L0<T>> & Partial<L0<T>>;` … to `L24`, `interface I<U>
  { w?: number; a: L24<U> } function f<T extends { w?: number }>(o:
  Partial<I<T>>): number | undefined { return o.w; }`.
- TypeScript: accepts it in 0.4 s.
- Ours: about 38 s at the base and the candidate (11 s at 22 levels):
  `generic_conversions`' `Rule::holds` walks the type through
  `is_deeply_nested_type` and `has_matching_recursion_identity` once per
  path, as the type written out.
- The same walk on a function member (INT-095's rust review, round 8,
  2026-11-30): `Partial<T & { a: (x: L22<T>) => void }>` read as above,
  37 ms at 14 levels, 520 ms at 18 (the base 535 ms), 12.3 s at 22, from
  `check_nested_generic_flow` before the views' refusal (I-498).
- Owner: HRD-002 (budgets, D-578): the rule's walk once per type, or
  bounded as a `Limit`.

## I-506 — A destructuring assignment's target of a circular pattern variable is not met as its write

- Program (found by INT-095's rust review, round 11, 2026-11-30; the base
  gives the same): `function id<T>(x: T): T { return x; } let [s, t =
  id([s] = [2])] = id(["x"]); function main(): void { const n: string =
  s; console.log(n.toUpperCase()); }`.
- TypeScript: accepts it (the default is checked while `s`'s type waits
  for the initializer, so the target `s` is `any` there); at the resolved
  type, `[s] = [2]` of an `s: string` is TS2322. JavaScript: `s` is `2`,
  and `n.toUpperCase` throws a `TypeError`.
- Ours: lowered, `s: string` holding a number: unsound. The plain write
  `s = 2` is rejected by O-171's rule (STC0039, since INT-095's `=` arm,
  D-571); the identifier of a destructuring assignment's target is never
  met as a read of the circular variable, so no place of it is asked.
- Owner: INT-104 (D-583, D-600): the targets of a destructuring assignment in a
  default (array and object patterns, rests, defaults) met as writes of
  the circular variable, each decided as `=` is, or refused. O-171's
  approved rule covers it (a write of the variable whose value its
  resolved type does not fit, as `s = 2`): no new row.

## I-507 — A keyed write through a utility type over a type parameter whose view is a union failed internally

- Programs (found by INT-095's behavior fix check, round 12, and its rust
  review, round 13, 2026-11-30): `function wo<T extends { a: number; b:
  string } | { a: number }>(o: Partial<T>, k: "a"): void { o[k] = 6; }`
  (the base failed internally on it), and the union views INT-095 adds
  (`Omit<T, "b"> | Partial<U>`, `T | Partial<U>`, `Partial<T> | { a:
  number }`, `Partial<T> | Partial<U>`), with a later read.
- TypeScript: accepts them. JavaScript: the member is written and read
  back.
- Ours, until INT-095's round 14: "the typed AST is invalid: a cast that
  is no receiver's view": the receiver held for its key was the view's
  cast.
- Done by INT-095 (D-585, D-586): a receiver viewed as a union whose
  member the key names by name holds the key inside its own lowering
  (`elements`' `lower_held_element_receiver`), as a bounded type
  parameter's does; a write by the view's field or a tuple's index takes
  the unheld route, as before; a read and a write take the utility's view
  before the apparent type (`keyed`' `receiver_view`). Tests: parity
  `797_utility_views.ts` 29 to 35 (order of evaluation, compound
  assignments, a tuple's index), `lowering_circular_places_and_utility_views.rs`.

## I-508 — Upstream note: an interface's `toString` of a parameter runs without its argument

- Program (found by INT-096, 2026-11-30; the base gives the same):
  `interface T1 { toString(x?: string): string }` with `function f(u: T1):
  string { return u.toString("q"); }` called on a `const a: T1 = {
  toString(x?: string): string { return "t" + (x ?? ""); } }`.
- JavaScript: `"tq"`.
- The back end (at the contract pin): `"t"`: the tree is the program's (a
  `MethodCall` of `main#T1`'s `toString` with the argument), and the call
  runs the method without it (the universal `toString` slot,
  `codegen/classes.rs`, `analysis.rs`, takes no argument). A class's
  `toString("q")` and an object literal's own run with it (`"cq"`,
  `"oq"`); a method of another name through the interface does too. So
  does the interface's branch of a dispatch by class (`u.toString("w")` of
  a `T1 | C`, `C` a class with its own `toString(x?: string)`: the class's
  branch passes it, the interface's not); a union of such interfaces,
  whose call reads the member by name (INT-096, D-588), passes it.
- Proposed fix (a runtime change): a call of an interface's `toString`
  (or `toJson`) passes its arguments, the universal slot serving only the
  call of no argument.
- Upstream issue: SUB-2579 (filed 2026-12-01); row
  `interface-to-string-arguments` (runtime); parity script
  `806_interface_to_string_arguments.ts`, listed in the ledger (D-219).

## I-509 — A member read of an indexed access of a generic mapped type of the script is refused by a defence's phrase

- Programs (found by INT-096's corpus sweep, 2026-11-30; the pin's
  `correlatedUnions.ts`): `type U<K extends keyof M> = { [P in K]: { v:
  M[P]; f: (v: M[P]) => void } }[K]` with `function r<K extends keyof
  M>(rec: U<K>) { rec.f(rec.v); }`, and `const l = v.letter` of a `v:
  LetterCaller<K>`.
- TypeScript: accepts them (correlated unions). JavaScript: the property,
  and its call.
- Ours: STC0025 "a `PropertyAccessExpression`" (the base: "a call of a
  callee that is not a name"): the value's base constraint is a union of
  the mapped type's instances, which the property route reads off no
  view; a pattern of it lowers since INT-096 (D-588, through its view as
  the bound).
- Owner: INT-100 (utility views and a generic mapped type of the script,
  I-497): read such a member through the value's view as its base
  constraint, as the pattern does, or refuse it by its construct.
- Done by INT-100 (D-591): the receiver's indexed access was the tree's
  `Alias` of `U<K>`, which `calls`' `is_bounded_indexed_access` did not
  look through; with an alias's label aside it is viewed through its base
  constraint, as a receiver's indexed access is (parity
  `801_utility_views_and_instantiations.ts`).

## I-510 — Withdrawn: a duplicate of I-159

- Recorded by INT-096's round 1 as a new upstream note of `in` of a
  `Uint8Array`; it is I-159 (SUB-1834, row `in-typed-array`), where the
  form INT-096 reaches is now listed (D-590).

## I-511 — An optional member read by a type parameter's key of one name throws where it is missing

- Programs (found by INT-096's behavior review, round 1, 2026-11-30): of an
  `o: { a?: number }` by a `k: Q`, `Q extends "a"`: `o[k] ?? 3`, `const r =
  o[k]; return r ?? 3`, `o[k] ? 1 : 2` (the base gives the same), and the
  forms INT-096 lowers, `o[k] ??= 3`, `o[k] ||= 3` and `i[k]?.m()` of an
  `interface I { o?: { m(): number } }`, each of a value that has no `a`
  (`o`).
- TypeScript: accepts them (the access's type, `{ a?: number }[Q]`, has
  `undefined` in its base constraint). JavaScript: `3`, `2`, `undefined`.
- Ours: `MissingValueError: key "a" is missing`: the read is the element
  by the key's name (`keyed`' generic element), typed as TypeScript's
  `{ a?: number }[Q]`, which row `missing-value`'s rule finds no
  `undefined` in, so the read throws before the check it reaches. Of an
  `a: number | undefined` it runs. So does a tuple's element at a number
  that is no index read under a cast (`u[1.5] as number` of an `A |
  [number, string]`: the run gives `undefined` there, then the cast's
  check throws `TypeError`; an array's read throws `MissingValueError`).
- Owner: INT-010 (missing-value lowering): retype such a read `T |
  undefined` where it reaches a check or a place whose type names
  `undefined` (its base constraint's `undefined`), as INT-010's row says of
  every read that may miss.
- Done by INT-010 (D-767): such a read, whatever route lowers it, is
  decided by TypeScript's base constraint of it (`missing_reads_undefined`
  here); `o[k] ?? 3`, the held `r ?? 3`, `o[k] ? 1 : 2`, `o[k] ??= 3` and
  `o[k] ||= 3` give JavaScript's results (parity `955_*.ts`). `i[k]?.m()`
  is INT-140's (D-766). The cast form: `u[1.5]` of an `A | [number,
  string]` is TypeScript's TS7053 for an interface `A` and for an `A` of a
  string index signature, so no program reaches it; a tuple's element by a
  key TypeScript reads through its index signature is a read that may miss
  (parity `956_*.ts`).
- Done by INT-140 (D-775) for `i[k]?.m()`: `undefined` of an `i`
  without `o` (parity `970_*.ts`).

## I-512 — An element of a union of a class's instance and a tuple by a numeric name is refused

- Programs (found by INT-096's behavior review, round 1, 2026-11-30; the
  base gives the same): `class A { 0 = 1; }` with `u[0]` of a `u: A |
  [number]`, and `const { 0: z } = u`.
- TypeScript: accepts them. JavaScript: the class's field, the tuple's
  element.
- Ours: STC0025 "the element `u[0]` of a union of types" and "the read of
  `0` in a pattern, of a value of the type `A | [number]`": a tuple
  declares its elements as properties, which no group reads (an array's
  and a typed array's element by its index signature is
  `Reading::Element` since INT-077 and INT-096); reading a tuple's
  numeric property as its element in `dispatch`' `reading_of` moved every
  union of tuples off its own route (INT-096's round 1, reverted).
- Owner: INT-098 (the audit that closes the full lowering): a tuple's
  element beside a class's instance read by the class's dispatch, its
  other values on their element route.

## I-513 — A const assertion of a literal holding a generic function is judged whole by STC0036's rule

- Programs (found by INT-096's behavior review, round 2, 2026-11-30):
  `use([id] as const)`, `<const>[id]` and `const o: { readonly f: (x:
  number) => number } = { f: id } as const` of a `function id<T>(x: T): T`,
  at slots of plain function types (`use(f: readonly [(x: number) =>
  number])`).
- TypeScript: accepts them. JavaScript: each calls `id`.
- Ours: STC0036 (row `generic-value-conversions`' G1), where the same
  literal without the assertion (`use([id])`) lowers: the rule splits an
  array or object literal into its parts, each at its own slot
  (`generic_conversions`' `is_composite`), and since INT-096 a const
  assertion is a wrapper a value flows through (`is_value_wrapper`), but
  no composite, so the literal is judged as one value of TypeScript's
  type `readonly [<T>(x: T) => T]`. `satisfies` gives the same at the base.
- Owner: INT-047 (row `generic-value-conversions`, O-141): a wrapped
  literal's parts at their own slots, as the bare literal's.

## I-514 — A spread of a wrapped literal holding a generic function gives two diagnostics

- Program (found by INT-096's behavior review, round 2, 2026-11-30):
  `const u: ((x: number) => number)[] = [...([id] as const)];` (and the
  base's `[...([id] satisfies readonly [<T>(x: T) => T])]`).
- Expected: STC0036 alone (one root).
- Ours: STC0036 and STC0025 "a value of the type `readonly [<T>(x: T) =>
  T]` used as `((x: number) => number)[]`".
- Owner: INT-103 (error roots, D-600): the rule's error at the spread's operand
  covers the lowering's refusal of the spread.
- Done by INT-103 (D-608 (3)): the search under the statement's placeholder steps through the cast as the walk does, and the rule's error at it makes the value inside searched as none. Tests: `lowering_roots_outside_the_walk.rs`.

## I-515 — A class's numeric method called beside an array's element is refused as a read

- Program (found by INT-096's behavior review, round 2, 2026-11-30): `class
  A { 0(): number { return 1; } }` with `function f(u: A | (() =>
  number)[]): number { return u[0](); }`.
- TypeScript: accepts it. JavaScript: `f(new A()) + f([() => 2])` is `3`.
- Ours: STC0025 "the method `0` of the class `A` read as a value" (a call,
  not a read; `a[0]()` of an `A`, `u[0]()` of a field's function and
  `u["m"]()` of an `A | { m(): number }` lower).
- Owner: INT-098 (the audit that closes the full lowering), beside I-512.

## I-516 — A tuple's `length` of an optional element read by a type parameter's key does not load

- Program (found by INT-096's behavior fix check, round 2, 2026-11-30; the
  base gives the same): `function g<Q extends "length">(t: [number,
  number?], k: Q): number { return t[k]; }` with `g([1], "length")`.
- TypeScript: accepts it. JavaScript: `1`.
- Ours: a tree the back end does not load ("type mismatch: expected (ref
  null $type), found f64"); `t[k]` of a `[number, number]`, `t[k]` by a
  plain `k: "length"` and `t.length` run. The read at the access's
  constraint (I-442) is of the tuple's `length` type `1 | 2`.
- Owner: INT-098 (the audit that closes the full lowering): find whether
  the read's tree or the back end is at fault; a lowering fix, or an
  upstream note, row and ledger entry by rule 3.

## I-517 — The instantiation expressions left of INT-100

- Programs (found by INT-100, 2026-11-30), each accepted by TypeScript and
  run by node: `h<number>` of an `h: F`, `F extends typeof id | number`
  (TypeScript instantiates the function member and keeps `number`: `((x:
  number) => number) | number`), and of an `h: { a: F | null; b: number
  }[K]`, `K extends "a" | "b"`; of an `h: NonNullable<NonNullable<F>>`, `F
  extends typeof id | null` (made non-nullable twice, which the tree
  writes as the prelude's alias of its alias, no instantiated value's
  form); of an `h: F & Gen` (a generic intersection beside an object type,
  which TypeScript instantiates part by part; INT-100's rust review, round
  2); and
  `h<string>` of an `h: Gen`, `interface Gen { <T>(x: T): T; tag: number
  }` (TypeScript's instance is `{ (x: string): string; tag: number }`).
- Ours: STC0025 "an instantiation expression of a value of type `…`",
  naming this note. The first two need a run-time test of the value's
  kind (`typeof h === "function"`) between the instance and the value as
  it is; the third the view of the nested alias; the fourth the view of
  each part; the fifth a type of an object of a call signature beside
  properties, which the lowering writes none of (`{ (x: string): string;
  tag: number }` is refused as a type wherever it is written).
- Owner: INT-101 (D-592).

## I-518 — The utility views left of INT-100

- The paths (INT-100, 2026-11-30) where a member read of a labelled
  utility over a type parameter, or of a union that holds one, still finds
  no view (`named`' `utility_view`): a union's generic member whose base
  constraint is none or deferred, or that the checker does not relate to
  it; an application whose instance at the bounds is no evaluated object
  type, or has no member the application has, where the checker relates
  it to no view as a whole nor to the application as TypeScript reads it
  (or that has a member of a name the checker keeps internal, a unique
  symbol's: reached by `T extends { [Symbol.iterator](): Iterator<number>
  }`, which `submilli` mode rejects, "`Symbol` is not available in
  Submilli"); and a mapped type of the script whose template is no
  `T[K]` over a type parameter of a primitive's bound (`type S<T> = { [K
  in keyof T]: () => string }`, `T extends number`: its values may be the
  number or an object of its keys, a `Record<keyof T, () => string>`, which
  the checker relates to it by keys and template; INT-100's behavior
  review, round 1, D-593); and a generic mapped type of the global scope
  (`obj.a` of an `obj: Record<Exclude<keyof T, "b"> | "c", string>`, the
  pin's `mappedTypeConstraints.ts`, whose refusal named no owner at the
  base: "a `PropertyAccessExpression`"); a utility that makes its members
  optional over a type parameter of a primitive's bound (`o.length` of a
  `Partial<T>`, `T extends string`: the checker relates an empty object to
  any mapped type with a `?` modifier, so a value of it may be the string
  or an object of no members; INT-100's behavior review, round 2, D-594;
  the view would be the bound beside the empty object, told apart by the
  value); and an intersection holding such a utility that no route reads
  (`o.length` of a `Readonly<T> & any[]`, `T extends string[] | string`,
  narrowed by `Array.isArray`; INT-100's rust review, round 2).
- Program (found by INT-100's guard audit, 2026-11-30): `function f<T
  extends { w?: number }, K extends "w">(o: Pick<Partial<T & { a: (x: T)
  => void }>, K | "a">): number { return o.a === undefined ? 1 : 2; }`
  (a key of a type parameter beside a utility the checker relates to no
  view at the bounds: the instance at the bounds is deferred). TypeScript
  accepts it; JavaScript: `f({})` is `1`. The pin's corpus (the single-file
  cases, `zz_corpus`) reaches none.
- Ours: STC0025 "the member `o.w` of a utility type over a type
  parameter", naming this note.
- Owner: INT-101 (D-592): view such a member by the checker's type of it
  (TypeScript's `getPropertyOfType`), or refuse it by its own construct.

## I-519 — An object literal of an excess property in a generic call fails the lowering inside

- Program (found by INT-100's guard audit, 2026-11-30; the base gives the
  same): `function f<T extends { w?: number }>(o: { a?: (x: T) => void },
  t: T): number { return 2; }` with `function main(): number { let n = 0;
  return f({ w: 1, a: (x: { w?: number }): void => { n = 7; } }, {}); }`.
- TypeScript: TS2353 at `w` ("Object literal may only specify known
  properties").
- Ours: TS2353 and an internal failure, "the record of the expression at
  135..195 is of another check than its operand's at 191..194": the
  closure's record, made by the check of the call's inference, and its
  body's differ; a program with errors gets one internal diagnostic beside
  the checker's (INT-026 says none of the lowering's own).
- Owner: INT-103 (error roots, D-600): the record the closure's body is lowered
  by, or the error's covering of the literal.
- Cause (INT-103): not the closure; the call's record and its `{}` argument's (`f({ w: 1 }, {})` fails alike): the pin infers the type arguments again from arguments it checks again for its candidate.
- Done by INT-103 (D-608 (4)): an error within an argument of a call that infers its type arguments makes it one that matched no signature (D-343's fail-safe), a placeholder. Under a directive it is I-252's (PRF-002). Tests: `lowering_roots_outside_the_walk.rs`, parity `807_error_roots_left.ts`.

## I-520 — An instantiation of a value of a bound that may be `void` is not TypeScript's

- Programs (found by INT-100's behavior review, round 1, 2026-11-30): `function
  viaVoid<F extends typeof id | void>(h: F): number { if (h) { const k =
  h<number>; return typeof k === "function" ? k(3) : 2; } return 0; }`
  with `const fv: () => void = five; viaVoid(fv())`, `five` returning
  `5`; and, at the base, `h<number>` of an `h: typeof id | void` (INT-089,
  D-530: "`void` is `undefined`") and `h<number>(4)` of a narrowed `h: F`
  of such a bound.
- TypeScript: accepts them; the instance is `((x: number) => number) |
  (void & {})` (or `| void`), the value as it is where it is no function.
  JavaScript: `2` (`h` is `5`).
- Ours: since INT-100 (D-593), a type parameter's value of such a bound is
  refused (STC0025, naming this note); the base's forms of a plain `void`
  union are lowered with a test of `undefined` alone and instantiate any
  other value, which throws (a type mismatch at the instantiation).
- Owner: INT-101 (D-594): the run-time test of the value's kind (`typeof
  h === "function"`) between the instance and the value as it is, I-517's;
  row `void-position` (O-07 as D-920 revised it, PRF-022) rejects a union
  written there with `void` or with an alias of it (`ReturnType<() =>
  void>` too) in `submilli` mode, but not a bound that holds `void` by a
  type argument (`F extends Or<void>` of `type Or<T> = typeof id | T`,
  row `void-union-instantiation`, `Proposed`; INT-100's behavior review,
  round 2).
  Until then the base's forms keep their lowering and the type parameter's
  form this refusal.

## I-521 — An instantiation whose checker error a directive suppresses is refused naming class values

- Program (found by INT-100's rust review, round 1, 2026-11-30; the base
  gives the same): `interface Gen { <T>(x: T): T }` with `function f(h:
  Gen): number { // @ts-ignore
  const k = h<number, string>; return 0; }` (and a type argument outside
  its bound, `<T extends string>` at `number`).
- TypeScript: TS2558 (or TS2344), suppressed; JavaScript runs.
- Ours: STC0025 (and `o[k]<number, string>` of a generic indexed access
  too, INT-100's rust review, round 2); at the base with the note "… a
  host's constructor is a class's value (row `class-values`, EXT-001)",
  since INT-100 (D-594) naming this note: the checker leaves the value as
  it is, or an instance of no member. TypeScript's type of the expression
  is then the value's own, which JavaScript gives.
- Owner: INT-103 (error roots, D-600): the note of an instantiation the checker's
  suppressed error leaves with no instance.
- Done by INT-103 (D-608 (5)): such an instantiation (the type the operand's own, or an object of no member) is its operand, which JavaScript erases it to. An instance of members beside (`{ <T>(x: T): T; tag: number }`) stays refused (I-517, INT-101); a call of such an instance, `(id<number, string>)(3)` (TS2349 hidden too), stays refused as a call of no signature, as at the base (I-252, PRF-002). Tests: `lowering_roots_outside_the_walk.rs`, `lowering_calls_and_chains.rs` (parity `807_error_roots_left.ts` ran these forms under a directive until PRF-002, which reports their errors, removed them).

## I-522 — A target of an unreached `this` only a part of no class declares, and a member read at a type no part declares it at

- Programs (found by INT-097's guard audit and its review, round 1,
  2026-12-01): beside an interface's guard or an `in` guard (`this & Other
  & I`, `this & Other & Record<"z", unknown>`) in a method of a class `C {
  c = 3 }`, `[this.q] = [1];` and `[this.z] = [1];`; and with `class Other
  { a = 1; }`, `class Third { a = "x"; }` and `this instanceof Other &&
  this instanceof Third`, `const u = this; const { a } = u;` and `const n:
  never = u.a;` (TypeScript types `a` as `number & string`, `never`); so
  for any read TypeScript types narrower than every part's declaration
  (`k: number | string` beside `k: number | boolean`, read as `number`;
  `o?: number` beside `o?: string`, read as `undefined`; INT-097's
  behavior review, round 2).
- TypeScript: accepts them. JavaScript: the branch is never taken.
- Ours: the target is refused, STC0025 "the member `this.q` of `this`
  narrowed in a branch no value reaches, which neither its class nor one
  class it is narrowed to has at the access's type" (a target is written
  through a class that declares it, and only an interface's or an object
  type's part does), with this note's owner; the read lowers through the
  first part that declares the member, typed TypeScript's (`never`,
  `number`, `undefined`), a type that part's field does not hold, as the base reads a held `this &
  Other`'s one part (D-595 (5), D-596): no value reaches it, but the tree's
  read is typed as no field is.
- Fix: a write of an own property no class declares (INT-075's
  `Reading::Own`) or the write checked whole as a `this`'s use is (D-543);
  a read typed by the part's declaration and cast to TypeScript's type
  where that is a view, or the use checked whole.
- Owner: INT-102 (D-596).

## I-523 — A held `this & Other` read by a key TypeScript reduces to `never`, and a class's method beside a part's field read by a pattern beside an `in` guard, fail internally

- Programs (found by INT-097's rust review, round 2, 2026-12-01; the base
  fails the same): with `class Other { kind: "o" = "o"; t = 1; }` and `class
  C { kind: "c" = "c"; c = 1; }`, under `this instanceof Other`, `const u =
  this; size(u["t"]);` (and `"z" in this` beside it, a private member
  beside a public one); with `class Other { k = (): number => 3; }` and `C`
  declaring `k(): number`, under `this instanceof Other && "z" in this`,
  `const { k } = this; size(k());` (held too, and as a value).
- TypeScript: accepts them. JavaScript: the branch is never taken.
- Ours: "internal compiler failure … an element read of a value no element
  is read of" (the checker reduces `this & Other` to `never` at the access,
  which TypeScript reads by the key unchecked, and the held value is the
  class's instance refined by the part, which reads no element); "… a cast
  that is no view of a held receiver" (the method's group views the held
  value as no part). Of two classes the value itself is refused since
  INT-097 (D-597), as at the base.
- Fix: the key's read by its name through the part (as `this["k"]` reads
  it), or the value refused where the checker reduces its type to `never`;
  the class's method read through the class's instance.
- So, the base's too (INT-097's rust review, round 3, and behavior fix
  check, 2026-12-01): a held `this & D & E` of two classes along one chain
  (`this instanceof D && this instanceof E`) read by a pattern, and a held
  reachable `this & Record<"z", unknown>` or `this & J` whose class's own
  method a pattern reads, fail with "a cast that is no view of a held
  receiver"; a held reachable `this & Record<"z", unknown>` read by an
  element access fails with "an element read of a value no element is read
  of"; `for (this[k] of [1])` of a `k: "t" | "r"` whose `r` is readonly
  (TS2540) fails with "a field read names no property of the global scope";
  a held `this & D` beside an `in` guard keyed by a key of several names,
  and a held `this & D` keyed by names one of which is a method, fail too.
  A held `this & D` beside another part read by a pattern is refused, the
  base's refusal ("a member of a narrowed `this` held at the type `…`")
  kept since D-598.
- Owner: INT-102 (D-597, D-598).

## I-524 — A refusal of a type an error made in part hides the refusal of its other parts

- Programs (found by INT-099's guard audit, 2026-12-01), each with `const
  f = (x) => x;` (TS7006): `const a = []; a.push(f(1)); a.push(1 as
  unknown as symbol); const o = { a };` (the base reported `{ a }`, which
  INT-099's evolving reads of an `any` deeper now cover); `let v; v = (y =
  f(1)) => 1 as unknown as symbol; const o = { v };` and `let v; v = class
  { constructor(p = f(1)) {} }; const o = { v };` (the same); the base
  already hides the `const` forms (`const v = (y = f(1)) => …`), `[g, 1 as
  unknown as symbol]` of a `g = () => nope` (I-486's second form, rooted
  at the cast), and an alias type literal holding a tainted `typeof v`
  beside `symbol`.
- TypeScript: TS7006 alone; fixed, the refusals of `{ a }` (`(number |
  symbol)[]`), of the closure and `{ v }`, of `{ v }` (`typeof v`) stay.
- Ours: TS7006 alone: the refused type holds the error's `any` (an
  element, a parameter, a constructor's parameter), so the refusal is
  covered, though a part of it the error did not make (`symbol`, a class's
  value) keeps it refused once the error is fixed. Holding the error's
  `any` is needed for a type to be the error's, not enough.
- Also met by the audit, each the base's too: a covered refusal of an
  enclosing construct (a function's return type of the error's `any`, a
  closure's parameter of the error's default) stops the walk before an
  inner refusal of its own (`[]` of an evolving array in a body, a
  closure's `symbol` return); an object rest target's silent error type
  (`({ ...v } = { a: f(1) })`) covers `{ v }`; `m<T extends Nope>(): any`
  hides `[r]`; TS2352 at `"a" as symbol` covers the cast's own `symbol`
  refusal; an alias's own TS1047 covers its refusal of a written `any`.
- Also (INT-099's review, round 1, D-603): an evolving read whose type
  holds a written `any` that a later assignment of no error gives it
  (`let v; v = f(1); v = { a: 1 as any }; const o = { v };`: `{ v }`
  hidden, the fixed program refuses it); a read of an evolving array
  before the push of the error's value (`foo(a.push); a.push(f(1));`:
  the method read as a value hidden); and a logical assignment of an
  evolving variable whose value is dropped by a comma or a `for` update
  (`v ??= 1, v ??= 2;`), refused as TypeScript's `any` where the statement
  form lowers.
- Also (INT-099's review, round 2, D-604; each the base's): an error
  that makes a type of no `any` reaching an evolving read (`function k(x:
  unknown): y is string`, then `let v; v = k; const o = { v };`, or `a.push(k)`,
  or `for (e of ks)` of a `ks: (keyof Nope)[]`: `{ v }` and `[e]` refused
  beside the error) or in a type node in an unannotated value (`const i = {
  p: "a" as keyof Nope }; const o = { i };`) or through an alias (`type K =
  keyof Nope; const r2: K[] = []; const o = { r2 };`) or narrowing by a
  predicate of such a type (`isK(u)` of `v is keyof Nope`): the use refused
  beside it; such an error, or a gate's, covering parts it does not make
  (`type M = { [P in keyof Nope]: symbol }`'s `M`; `((x: Nope) => 1 as
  unknown as symbol)(1)`'s closure; `function k(x = Symbol) { return 1 as
  unknown as symbol; }`'s `symbol`); a returned conditional's condition
  deciding its function (`return [f(1)].length > 0 ? s : 2;` hides `{ g
  }`); an evolving `??=` statement in parentheses or under `void`, refused
  as the `any` of a used value; and a refusal under `@ts-ignore` (a read of
  `nope`) covered by an unrelated error elsewhere in the program.
- Also (the fix check of D-605): D-605's cover by an error in an
  argument of a call that infers its type arguments takes any such error,
  where the call's type is not made of it (`{ r: h(nope) }` of an `h<T>(x:
  T): symbol[]`; `{ r: h(() => { nope; return s; }) }` of an `h<T>(x: T):
  T`, the error in a statement of the closure's body): the refusal the
  fixed program keeps is hidden, as at the base.
- Fix: a refusal covered only where the refused type is refused for the
  parts the error made (the type with those parts at the fixed program's,
  or the lowering's question asked of each part), and an enclosing
  construct's covered stop that searches what is under it for refusals of
  their own.
- Owner: INT-105 (the part-wise covering, D-602, D-607; split from INT-103).
- Done by INT-105 (D-617): a type refusal is covered only where no part of its own refused for itself (a `symbol`, a written `any`, a class's value, a type the lowering has no form for) is held by what is refused; a covered header asks the rest of itself and a function's body; the walk's marks take each form above (writing marks, predicate guards, a conditional's condition, rest targets, error types of no root, TS2352, the inferring arguments' holders, built-in methods read as values, dropped evolving writes). The object rest target's refusal is at its read (`v`), where the fixed program's is at `{ v }`. Tests: `lowering_part_wise_covering.rs`, parity `808_dropped_evolving_writes.ts`.

## I-525 — An error in a body inside a generic call's argument makes the call a placeholder, with a derived `any` refused beside it

- Program (found by INT-103's corpus sweep, 2026-12-01): the pin's
  `thislessFunctionsNotContextSensitive2.ts`, `result5 = defineOptions({
  context: …, consume(_data) {}, produce() { function inner() { return
  this; } return inner(); } })` of a `defineOptions<Context, Data>(options:
  Options<Context, Data>)`.
- TypeScript: TS2683 at `this`; fixed (`inner(this: void)`), `Data` is
  inferred from what `produce` returns, of no `any`.
- Ours: TS2683 and STC0025 "the type `any`" at `_data`: D-343's fail-safe
  (I-519, D-608 (4)) takes any error within an argument of a call that
  infers its type arguments for a failed resolution, the call is a
  placeholder, and the search under it reports `_data`'s parameter type,
  the `any` the error made (`Data`), which the covering walk would have
  covered in the call's lowering. The base gave the same for a call with a
  closure argument (D-343). A narrower test (no function's block body
  searched, where the pin elaborates nothing) moved other calls off the
  placeholder's search and hid their refusals (D-608 (4)).
- Fix: a checker query that tells a failed resolution (I-252's), or the
  covering walk's derived `any`s asked under a placeholder's search too.
- Owner: INT-108 (the derived `any`s left of INT-105, D-616, D-625;
  split from INT-106).
- Done by INT-108 (D-644 (1)): a closure's parameter the call's instance
  types is decided by the callee and the arguments no context types, and
  by the closures before it; where one of them is of a type an error made,
  the parameter's `any` is covered, so `_data` is the error's beside
  TS2683. The cascades it leaves are I-548's.

## I-526 — Uses written through a refused alias that the alias-root walk does not follow, or follows too far

- Programs (found by INT-103's reviews, round 1, 2026-12-01; the base
  gives the same refusals), each with `type S = symbol;`:
  - values the walk does not follow (`alias_roots`), refused beside the
    alias where the fixed program (`type S = number`) refuses none: an
    element read `[arr[0]]` of an `arr = [1 as unknown as S]`, a binding
    element (`const { k } = o; [k]`, `const [a] = …; [a]`), an evolving
    variable's read (`let u; u = a; [u]`), a called closure (`[(() =>
    a)()]`), `typeof o.k` of a literal's member, a literal's method, a call
    of a generic signature (`mk(1 as unknown as S)` of an `mk<T>(x: T):
    T`), and a value through a type a generic alias or an operator builds
    (`[mk()]` of an `mk(): Partial<{ a: S }>`, a conditional, a mapped
    type), refused for itself too where the walk cannot tell what the
    operator makes of the part;
  - inside a generic signature's names (a generic arrow function, a
    generic function expression, a generic method of an object literal,
    a generic closure in a generic function) and at a higher-order call's
    instance, where no answer is kept, the base's rule (D-613): hidden,
    `const a: S | symbol = …`, a parameter `(x: S | symbol) => 1`, `const
    a: [S, T, symbol] = …`; cascades, `[s, 1]`, `{ s, n: null }`, `[1 as
    unknown as S, "x"]` (INT-103's behavior fix check of D-613);
  - an alias application decided by its generic parts: `[S,
    Uppercase<T & string>]` of a function's `T`, the alias's alone, where
    the fixed program refuses `[number, Uppercase<T & string>]`
    (INT-103's rust review, round 6);
  - a type read through an interface's member that writes the alias,
    refused beside it where the fixed program refuses none: `[S, P["k"]]`
    and `[S, P extends { k: infer U } ? U : never]` of an `interface P {
    k: S }` (the walk does not read an interface's members; INT-103's rust
    fix check of D-615);
  - a `for…of` variable (`for (const x of [1 as unknown as S]) {}`),
    refused at `x` beside the alias, a declaration of no annotation and no
    initializer (D-612);
  - a read of a declaration refused for a part of its own: `const a: S |
    symbol = …; const v = [a];` refuses `S | symbol` and `[a]`, where the
    fixed program refuses `S | symbol` alone;
  - type nodes the walk leaves the alias's as the base did, though the
    fixed program refuses the use: `F<S>` of a `type F<T> = T extends
    number ? symbol : T`, `S extends string ? 1 : symbol`.
  - while the script's types are declared (an alias's body, an
    interface's or a class's member), the base's rule (D-610): a type
    that writes the alias anywhere is the alias's, `type U = S | symbol`
    and `type A = { b: B; s: S } | symbol` rooted at `S` alone, though
    their `symbol` stays once `S` is fixed;
  - an application of a generic alias whose own part the instance keeps
    (`Partial<{ a: S; b: symbol }>`, `Readonly<[S, symbol]>`, `Omit<{ a:
    S; b: symbol }, "a">`), the alias's alone, where `Pick<…, "a">` of
    the dropped part is rightly so, and so an intersection's (`{ a: S }
    & { b: symbol }`, D-611; through a value, `[{} as unknown as { a: S }
    & { b: number }]`, refused for itself too, as at the base) (found by
    INT-103's behavior review,
    round 2);
  - a cascade: `S | { [K in keyof T]: T[K] }` of a function's `T` refused
    beside the alias (`symbol | { [K in keyof T]: T[K]; }`), the fixed
    program none (the mapped type asked out of its signature; INT-103's
    rust review, round 2).
- TypeScript: accepts the declarations; the lowering refuses `symbol` (row
  `not-lowered`).
- Fix: follow the remaining forms (an element's type through its array's
  written element type, a pattern's element, an evolving variable's
  assignments as the covering walk's deciding values do), a read of a
  refused declaration rooted at it where its refusal is its own, an
  operator's type asked of its instance with the alias's parts lowerable,
  and the walk's questions inside type declarations with no trace on
  their builds.
- Owner: INT-106 (the precision of the roots, D-607, D-609 to D-614, D-616).
- Done by INT-106 (D-626): the walk follows binding elements (the member
  of the pattern's source at its key), `for…of` and evolving variables
  (their values, `value_decided`'s, indexed once), closures' and calls'
  returned values, a generic call's or an instance member's arguments and
  receiver, `typeof o.k`, a literal's methods, interfaces' members, and a
  `const` of a union annotation read at its initializer's type; an
  operator is refused for itself where a part of its own reaches its
  result (a conditional's branches and what an `infer` takes of the check
  type, a generic alias's arguments its body keeps, by the instance's
  members for `Partial`/`Pick`/`Omit`, its defaults and the body's own
  parts; an intersection's members); a type parameter of the use's scope
  is asked of its own type; where no answer is kept, the checker's type
  tells each part (a `symbol` refused for itself, a primitive or a literal
  lowered); what is under a rooted use is searched for refusals of its own,
  and a function's body after a rooted result. Tests:
  `lowering_alias_roots.rs`. The forms left: I-534 (owner INT-107), I-535
  (owner INT-111, D-643), and an intersection's shape beside the alias (I-528).

## I-527 — A generic `toString` member's test reads a union's members once per object type

- Program (found by INT-103's rust review, round 5, 2026-12-01; the base
  gives the same cost where it lowers such types): `type Big = ((a0: 0)
  => 0) | … (20,000 members)` with `function f(x: { k: S; c0: {
  toString: Big }; …; c40000: { toString: Big } }): void {}`, or 40,000
  functions of a `{ toString: Big }` parameter (4.7 s at the base).
- TypeScript: accepts it.
- Ours: `structures`' `calls_a_generic_member_implicitly` asks
  `has_a_generic_call_signature` of `Big` once for each object type that
  holds it, reading its members each time: work of the object types times
  the union's size (`alias_roots`' `callable_by_type` keeps the answer per
  object type, D-612, not per member type).
- Fix: keep `has_a_generic_call_signature`'s answer per member type, or
  charge the union's size.
- Owner: HRD-002 (the lowering's work bounds, D-204, D-613).


## I-528 — A composite of a shape the lowering refuses whatever its parts, beside an error in a part, is covered

- Program (found by INT-105's corpus sweep, 2026-12-01): the pin's
  `returnInfiniteIntersection.ts`, `function recursive() { let x = <T>(subkey:
  T) => recursive(); return x as typeof x & { p }; }` (TS7008 at `p`).
- TypeScript: TS7008 alone; fixed (`{ p: number }`), the function's type is
  an intersection of a function type and an object of a member, which the
  lowering refuses whatever its parts are (row `not-lowered`).
- Ours: TS7008 alone: the error in the cast's type node makes the part the
  result is (D-617's writing mark), and the intersection's shape is no part
  of its own the walk asks (its members lower). The base reported the
  refusal (the cast's type node was under a type of its own, its error
  counted for nothing), at the price of the cascades D-617 removes.
- Fix: ask a marked composite's shape apart from its parts (an
  intersection of a callable and members, a tuple of a rest element, a
  constructor type: `alias_roots`' "no lowering whatever their parts are"),
  as a part of its own.
- The alias-root walk's form (INT-106, D-626): an intersection beside a
  refused alias is the alias's where its members lower, though its shape
  may have none whatever they are (`(<T>(x: T) => T) & { p: S }`, the
  fixed program's `(<T>(x: T) => T) & { p: number }`): its members are the
  walk's parts, and its shape is asked of nothing (a callable beside
  members lowers, `((y: number) => void) & { p: number }`, so the shape
  question is the lowering's own, of the type with the alias fixed).
- Owner: INT-108 (D-617, D-625; split from INT-106).
- Done by INT-108 (D-644 (2), (3)) for a shape written in the script (a
  tuple of a rest or variadic element, a constructor type, a type literal
  of a construct signature or of a call signature beside members, in a
  declaration's annotation or a cast) and for a type that holds itself
  with no name between (`returnInfiniteIntersection.ts`' `typeof x & { p
  }`): each stays refused beside an error in a part. The alias-root form,
  a callable intersection the lowering decides by its members, and a shape
  under a built reference, are I-548's.

## I-529 — Covered stops that still hide the refusals of their own: a body after a covered parameter, a class method's header, a class's fields

- Programs (found by INT-105's behavior review, round 1, 2026-12-01; the
  base gives the same), each with `const f = (x) => x;` (TS7006):
  `const g = (y = f(1)) => { const a = []; a.push(1); return 1; };`, the
  same body as `function g(y = f(1)) {…}` and as a class method (the fixed
  programs refuse `[]`); `class C { m(y = f(1)): symbol { return 1 as
  unknown as symbol; } }` and `class C { a = f(1); m(): symbol { … } }`
  (the fixed programs refuse `symbol`); `class C { a = f(1); s = 1 as
  unknown as symbol; } const c = new C(); const r = [c];` (the fixed
  program refuses `s = …;`).
- TypeScript: TS7006 alone; the fixed programs refuse what is named.
- Ours: TS7006 alone. D-617 (4) asks the rest of a function's or a
  closure's header after a covered part, and a function's body after a
  covered result; a covered parameter's default is lowered in the body's
  prologue, where it stops the body again, and classes' members keep the
  first stop.
- Fix: a covered parameter's binding as a placeholder (its default's
  covered value too), and the class lowering's members asked past a
  covered one, as D-617 (4) does for functions.
- Owner: INT-107 (D-618), but a class method's body (the class refused
  for a covered member): INT-110 (D-629).
- Done by INT-107 (D-630 (1), (2)): a covered parameter is set aside (its
  names refused, its default searched) and the rest of the header and the
  body are walked, of a top-level function, a closure, a function
  expression, a nested function, an object literal's method and a generic
  closure of the type parameters it declares; a class's and an interface's
  build asks its other members, a method its other parameters and its
  result. Left: a class method's body (the class refused), INT-110.
  Tests: `lowering_covered_and_rooted_stops.rs`.
- Done by INT-110 (D-640): a class refused for a covered member alone has
  its members' bodies walked past its stop (its methods', constructor's
  and accessors', its fields' initializers, its static blocks), nothing of
  them kept, a use of the class there its stop's. Left: a covered bound of
  a method's type parameter (I-540) and a class refused through another
  declaration (I-542), INT-112 (D-643). Tests: `lowering_refused_class_bodies.rs`.

## I-530 — Narrowing by a predicate of a type an error made, beyond `if`, `?:` and `&&`

- Programs (found by INT-105's behavior review, round 1, 2026-12-01; the
  base gives the same), each with `function isK(u: unknown): u is keyof
  Nope` and `const u: unknown = 1;`: `if (isK(u) && u) { const o = [u]; }`,
  `while (isK(u)) { const o = [u]; break; }`, `if (!isK(u)) {} else {
  const o = [u]; }`, `if (!isK(u)) { throw 1; } const o = [u];`; a property
  argument (`if (isK(o.p)) { const w = [o.p]; }` of an `o: { p: unknown }`,
  INT-105's rust review, round 6).
- TypeScript: TS2304 alone; fixed (`keyof { a: 1 }`), no refusal.
- Ours: `[u]` refused as `(string | number | symbol)[]` beside TS2304:
  D-617's guards take a call that is the whole condition of an `if`, a
  conditional or an `&&`, in the branch it guards.
- Fix: the checker's flow narrowing (`getTypeOfExpression`'s flow nodes)
  asked of each narrowed read, its predicate's call found through it, in
  one place.
- Owner: INT-109 (D-618; split from INT-107, D-629).
- Done by INT-109 (D-635 (8)): a read the checker narrowed is guarded by
  a predicate where every path back of the checker's flow walk narrows it
  to the predicate's type (`GuardWalk::group_guards`, a must-analysis over
  one graph per reference and flow container): conditions by their
  polarity (`!`, `&&`, `||`, a comma, an assignment, a comparison with a
  boolean literal, `const` aliases of a constant reference), loops,
  `else`, early returns, assertions at their calls, `switch (true)`
  clauses, closures by the checker's flow container and member
  references, up to an assignment. The forms it leaves (a union of a
  predicate's way and another narrowing's, a `try`'s `finally` reduce
  label) are I-543's. Tests: `lowering_covering_links.rs`'
  `a_read_a_predicate_of_an_errors_type_narrows_is_the_errors` and the
  tests after it.

## I-531 — A left-out function's shapes stay in the tree

- Program (found by INT-105's rust review, round 1, 2026-12-01): `const f
  = (x) => x; function g() { const o = { q: 1, r: "a" }; return f(1); }`:
  the function is left out (its result is the error's), and the tree's
  `shapes` hold `{ q: number; r: string }` from its body, lowered after the
  covered result (D-617 (4)); at the base, a covered `[{ q: 1, r: "a"
  }].map((o) => f(o))` keeps its shapes too (`discard_since` takes no
  shape back).
- TypeScript: n/a (the tree's side tables); the validator accepts it.
- Fix: `kept_mark`/`discard_since` take the shapes collected since the
  mark back.
- Owner: INT-107 (D-618).
- Done by INT-107 (D-630 (5)): `discard_since` takes back the shapes the
  walk collected since the mark (`Kept::Shaped`), so a type met again
  later brings its shape. Tests: `lowering_covered_and_rooted_stops.rs`'
  `a_left_out_functions_shapes_are_taken_back`.

## I-532 — Parts of their own the covering walk does not link

- Programs (found by INT-105's behavior review, round 2, 2026-12-01; the
  base gives the same), each with `const f = (x) => x;` (TS7006) and `S`
  for `(1 as unknown as symbol)`: binding elements (`const { a } = { a: S,
  b: f(1) }; const o = { a };`, `const [a, b] = [S, f(1)]`); an `as const`
  operand (`const v = [f(1), S] as const; const o = { v };`); called
  closures (`const v = (() => [f(1), S])(); const o = { v };`, `((y) =>
  [y, S])(f(1))`); a generic call's argument (`id([f(1), S])` of an
  `id<T>(x: T): T`); a cast to `any` of an erroneous operand (`const v =
  f(1) as any; const o = { v };`); a body after a covered result outside a
  top-level function (`const g = () => { const a = []; a.push(1); return
  f(1); };`, a nested `function g`, an object literal's method); a
  directive's line behind an operand's taint (`const v = f(1);` then `//
  @ts-ignore` then `const w = v + nope2;`).
- TypeScript: TS7006 alone; the fixed programs refuse the literal and its
  use (`{ a }`, `{ v }`), the cast, `[]`, or the reference `nope2`.
- Ours: TS7006 and the part's own refusal alone (or a parameter's `any`):
  D-617's parts are a declaration's value, annotation and returns, and
  their branches; a pattern's elements, a called closure's result, a
  generic call's instance and a `const` assertion are none, and D-617 (4)
  walks a top-level function's body alone.
- Fix: parts through patterns (each element of the value's part at its
  key), through a called closure's and a generic call's result, a `const`
  assertion's operand, and the closures' bodies after a covered result.
- Owner: INT-109 (D-619; split from INT-107, D-629), but the bodies
  after a covered result outside a top-level function: INT-107 (D-629).
- Done by INT-107 (D-630 (1)) for the bodies after a covered result
  outside a top-level function (a closure's, a nested function's, an
  object literal's method's); the other forms are INT-109's. Tests:
  `lowering_covered_and_rooted_stops.rs`.
- Done by INT-109 (D-635 (1) to (7)) for the other forms: binding
  elements by key and index, `const` assertions, called closures, an
  immediately invoked closure's parameters, an inferring call's arguments,
  a cast's written type, a directive's hidden error type; the forms left
  are I-543's. Tests: `lowering_covering_links.rs`.

## I-533 — A callback's parameter of a derived `any` refused beside the error

- Programs (found by INT-105's behavior review, round 2, 2026-12-01; the
  base gives the same): `const f = (x) => x; const a = [f(1)];
  a.map((e) => 1);` and its kin (an element of `[f(1)]` given to a
  callback): `e` refused for "the type `any`" beside TS7006.
- TypeScript: TS7006 alone; fixed (`x: number`), no refusal.
- Ours: the callback's parameter, contextually typed by the array's
  element, is of the error's `any`, which no read of an error's taints:
  the walk links no contextual type to the value that gives it.
- Fix: a closure's contextual parameter typed from an argument's receiver
  or the call's other arguments, tainted where they are (the derived `any`s
  of I-525's area).
- Owner: INT-108 (D-619, D-625; split from INT-106).
- Done by INT-108 (D-644 (1)): the call's receiver, its other arguments
  and its earlier closures decide a context-sensitive closure's parameters
  of a type that holds `any` (through parentheses, a conditional's
  branches, object and array literals); the parameter is covered where
  one of them is of a type an error made.

## I-534 — What a use rooted at a refused alias stops before: its siblings, an interface's later members, a closure's body

- Programs (found by INT-106, 2026-12-01; the base gives the same), each
  with `type S = symbol;`: `function f(a: S, g: () => void): void {}
  f(1 as unknown as S, () => { const z = [1 as unknown as symbol]; });`
  (a sibling after the rooted argument); `interface P { k: S; j: symbol }`
  (a later member of a declaration whose build stops at the rooted one);
  `const g = () => { const z = [1 as unknown as symbol]; return 1 as
  unknown as S; };` (a closure's body after a rooted result).
- TypeScript: accepts them; the fixed programs (`type S = number`) refuse
  `[1 as unknown as symbol]` and `j`'s `symbol`.
- Ours: the alias's refusal alone: a use rooted at the alias is refused
  as rooted elsewhere (`Stop::Refused`), which stops its statement, a
  declaration's build and a closure's header; INT-106 searches what is
  under the rooted use itself and walks a top-level function's body after
  a rooted result (D-626), not what comes after it.
- More forms (INT-106's reviews, round 1, D-627; the base gives the
  same): a rooted callee hides every argument (`function k(f: () =>
  number, s?: S): number {…}` then `k(() => { const z = [1 as unknown as
  symbol]; return 1; })`); a rooted receiver does too (`const arr: S[] =
  []; arr.map((x) => [x, 1 as unknown as symbol]);`, `reduce`'s
  accumulator); a function's body after a rooted parameter (`function f(x:
  S): S { const z = [1 as unknown as symbol]; return x; }`); bodies after
  a rooted result beyond top-level functions (a nested function, a class
  method `m(): S {…}`, a class field's closure); an interface's member
  after a rooted one (`interface I { k: S; f: new () => void }`); an
  immediately invoked closure, whose callee the search takes for its
  syntax alone (`const v: S = (() => { const z = [1 as unknown as symbol];
  return 1 as unknown as S; })();`); a binding element's default (`const {
  a = (() => {…})() } = k;`); a closure typed by a refused alias's type
  (`type F = (x: S) => S; const f: F = (x) => { const z = [1 as unknown as
  symbol]; return x; };`, rooted at `F`'s declaration).
- Fix: a rooted stop that searches the rest of its statement, a
  declaration's build that asks its other members past a rooted one, and
  a closure's body walked after a rooted result, as D-617 (4) does for a
  covered header (I-529, I-532).
- More forms (INT-106's reviews, round 2, D-628; the base gives the
  same): a closure under a rooted use whose body holds a checker error
  (`[1 as unknown as S, (() => { const z: number = "a"; const w = [1 as
  unknown as symbol]; return 1; })()]`, TS2322 alone; the search takes a
  value an error is in for its syntax alone); a parameter's default under
  a rooted annotation (`function f(x: S[] = [1 as unknown as S, [1 as
  unknown as symbol].length as unknown as S]): void {}`: a default may read
  the parameters before it, which the search has no bindings of); a
  function's result after a rooted parameter (`function f(x: S): [S,
  symbol] {}`).
- Owner: INT-107 (the stops that hide refusals of their own, D-626; after
  INT-106, whose search it extends, D-627), but a class method's body
  after a rooted result and a class field's closure (the class refused
  for a rooted member): INT-110 (D-629).
- Done by INT-107 (D-630 (1), (3), (4)): a rooted use is noted at its
  node; a statement, an expression body, a default or a field's
  initializer stopped at one is searched past it; a read of a declaration
  refused for such a use alone (a top-level function's too, asked of its
  signature) is such a use; a header's rooted part is walked past as a
  covered one; an interface's build asks its other members; under a
  rooted use a closure is walked (a called one, one whose body holds an
  error) and a variable's value whole; a closure's parameter of no
  written type is of the type its context writes. Left: a class method's
  body after a rooted result and a class field's closure (the class
  refused), INT-110. Tests: `lowering_covered_and_rooted_stops.rs`.
- Done by INT-110 (D-640): a class refused for a member rooted at a
  refused alias alone has its members' bodies walked past its stop (a
  method's after a rooted result or parameter, a field's closure), a use
  of the class there its stop's, searched past. Tests:
  `lowering_refused_class_bodies.rs`.

## I-535 — The alias-root walk's fail-safe forms: parts that do not reach a value, an accessor's literal, an access into an application

- Programs (found by INT-106, 2026-12-01; the base gives the same or
  refuses at the literal), each with `type S = symbol;`: `function mk<T>(x:
  T, y: symbol): T { return x; } const v = [mk(1 as unknown as S, 1 as
  unknown as symbol)];` (an argument that does not reach the instance's
  result); `const o = { a: 1 as unknown as S, get g() { return 1; } };`
  (refused at the literal, where the fixed program refuses the accessor);
  `function f(x: Readonly<{ a: S; b: symbol }>["a"]): void {}` (an indexed
  access into an application); `type Ap<T> = T extends (...args: [infer A,
  ...any[]]) => any ? A : never;` of a rest element matched by a variadic
  tuple; a pattern of a catch clause; a literal of a shorthand's default
  (`{ a: 1 as unknown as S, t = 1 }`, the pin's TS1312).
- TypeScript: accepts them; the fixed programs refuse none of the uses
  (the accessor at its own place).
- Ours: the use refused beside the alias (fail-safe, no root hidden): the
  walk takes every argument of a generic call for a part of its result,
  a literal of an accessor for refused whatever its type, and an access
  into anything but a type literal or an interface for of all its parts.
- Fix: the instance's parameters a result is written of (an argument
  whose parameter's type parameter the return type does not write is no
  part), an accessor's literal by its members' types with the accessor's
  own refusal at its place, and an access into an application by the
  instance's member (its declaration, as `kept_members` reads it).
- More forms (INT-106's reviews, round 1, D-627). Cascades the base
  lacked: `S & symbol` (`never` once fixed), an untaken branch decided by
  the alias (`S extends number ? 1 : symbol`), `keyof` of a part of its
  own (`type U = S | keyof { a: symbol }`), an `infer` taken but not in the
  branch (`T extends (x: infer A) => infer R ? R : never` of `(x: symbol)
  => S`; `[T, U] extends [infer A, infer B] ? A : never` of `S, symbol`),
  `T extends [infer A, ...infer B] ? A : never` of `[S, symbol]`; the
  base's: a binding from a source that is no literal (`const o = { k: S,
  j: symbol }; const { k } = o;`), a tuple's element read (`t[0]` of `[S,
  symbol]`), a widened literal's member beside another of its own (`o.k`,
  `typeof o.k`, `mk().k`), an instance's member of a returned type
  literal, `new` of a generic class and its members, `typeof mk` of a
  function, a `let` narrowed by its initializer, evolving reads of every
  assignment rather than the flow's, composite literals in generic arrows
  (`[S, { k: 1 }]`); fail-safe places: an async or generator value in a
  literal, a literal method reading `this`, a binding default refused at
  the default. Hidden roots where no answer is kept, the base's rule (a
  part the checker's type does not tell is the alias's): `[S, Uppercase<T &
  string>]` in a generic arrow, a generic class's field, a generic
  interface's member and a generic alias's body (the fixed program refuses
  `[number, Uppercase<…>]`).
- More forms (INT-106's reviews, round 2, D-628). Cascades the base
  lacked: a conditional check reached through another alias (`type H<T> =
  T extends { a: infer A } ? A : never; type F<T> = H<T>;` of `{ a: S; b:
  symbol }`, the check taken whole), `type F<T, K extends keyof T> = T[K]`
  of `{ a: S; b: symbol }, "a"` (no object instance, the argument whole),
  a branch left out by an argument of no alias (`type F<T, U> = U extends
  symbol ? T : [U]` of `S, symbol`), `{ a: S } & { a: symbol }` through an
  `infer`; the base's: a pattern of an annotated declaration refused for a
  part of its own (`const { k }: { k: S | symbol } = { k: 1 as unknown as S
  }; const v = [k];`, and its array and `for…of` forms: TypeScript narrows
  the element by the initializer), a member a later property of a literal
  overrides beside a spread's of its own, a recursive function of no
  written return type (`function mk(n: number) { if (n === 0) return 1 as
  unknown as S; return mk(n - 1); }`, its result circular), an enum of
  computed members where no answer is kept.
- Owner: INT-111 (D-643; the alias-root walk's remaining precision, D-626 to
  D-628).
- Done by INT-111 (D-649 (1) to (5)): every form above but those D-650
  keeps fail-safe (`S & symbol`, an untaken branch of its own the alias
  decides, `{ a: S } & { a: symbol }` through an `infer`) or records in
  I-549. Tests: `lowering_alias_root_forms.rs`, and the fail-safe
  expectations of `lowering_alias_roots.rs` now as the fixed program.

## I-536 — A use whose type lowers beside the refused alias is never walked

- Programs (found by INT-106's behavior review, round 1, 2026-12-01; the
  base gives the same), each with `type S = symbol;`: `function f(x:
  Exclude<S | symbol, S>): void {}` (`never` here, `symbol` once `S` is
  `number`); `function f(x: S extends number ? any : 1): void {}`; `type F<T>
  = T extends number ? any : T` with `F<S>`.
- TypeScript: accepts them; the fixed programs refuse the uses (`symbol`,
  `any`).
- Ours: the alias's refusal alone: the walk weighs refused uses only, and
  these types lower while the alias is refused.
- Fix: a use whose type an operator decides by a refused alias asked of
  its type with the alias fixed (the alias-root walk's question of a use
  that lowers), where an operator's branch or result depends on it.
- Owner: INT-111 (D-643; D-627).
- Done by INT-111 (D-649 (6)): an annotation or a cast whose type lowers
  and writes a refused alias that decides it beside a part of its own is
  refused at the written type, through the aliases it names, and a
  top-level function's header so refused leaves the function out with
  its calls. A later read of a binding or a function so refused is
  I-549's. Tests: `lowering_alias_root_forms.rs`.

## I-537 — A cast literal's refusal hidden behind a binding of it

- Program (found by INT-106's behavior review, round 1, 2026-12-01; the
  base gives the same): `type S = symbol; const { k } = { k: 1 as unknown
  as S, k2: 1 } as { k: S | symbol, k2: number }; const v = [k];`
- TypeScript: accepts it; the fixed program (`type S = number`) refuses
  the cast's literal type (`{ k: number | symbol; k2: number; }`) and
  `[k]`.
- Ours: `[k]` alone beside the alias: the declaration's refusal is rooted
  at the alias through the cast's type, whose part of its own (`symbol` of
  `k`) the pattern's selection drops.
- Fix: a declaration of a pattern weighed by its source whole, not by the
  members its elements select.
- Owner: INT-111 (D-643; D-627).
- Done by INT-111 (D-649 (7)): a node gone through by the search past a
  rooted use is refused for its own type where nothing under it is, and
  the operands a construct lowers each are searched at once. Tests:
  `lowering_alias_root_forms.rs`.

## I-538 — A nesting limit the fixed program meets, hidden behind a rooted use

- Program (found by INT-106's rust review, round 1, 2026-12-01; the base
  refuses the outer array instead): `type S = symbol; const v = [1 as
  unknown as S, () => [1 as unknown as S, () => … 1]];` nested 200 levels.
- TypeScript: accepts it; the fixed program (`type S = number`) fails with
  "type nesting exceeds the compiler limit of 512 levels".
- Ours: the alias's refusal alone: the use is rooted at the alias and
  nothing under it reaches the type limit.
- Fix: a rooted use whose type is past the contract's limits reports the
  limit (the lowering's `TypeLimit` asked of it).
- Owner: HRD-002 (the lowering's limits and bounds, D-627).

## I-539 — An application of a generic declaration refused through the alias, beside an argument of its own

- Programs (found by INT-106's behavior review, round 2, 2026-12-01; the
  base gives the same), each with `type S = symbol;`: `interface I<T> { a:
  S; b: T } function f(x: I<symbol>): void {}`; `class B<T> { a: S =
  null!; b: T = null!; }` with `B<symbol>`; `type G<T> = [S, T]` with
  `G<symbol>`.
- TypeScript: accepts them; the fixed programs (`type S = number`) refuse
  `I<symbol>`, `B<symbol>` and `G<symbol>`.
- Ours: the alias's refusal alone: the generic declaration is refused
  through the alias, and its applications are rooted at that declaration
  (`Outside::ScriptDeclaration`), whatever their arguments are; the walk is
  never asked.
- Fix: an application of a declaration refused through a refused alias
  weighed by its arguments too (the alias-root walk asked of a use rooted
  at a declaration, its arguments' parts of their own refused beside it).
- Owner: INT-111 (D-643; D-628).
- Done by INT-111 (D-649 (8)): weighed by its arguments where the
  declaration writes the refused alias (`WalkMode::Applying`); a `new` of
  such a class is a rooted use; an `any` argument is one of its own. A
  declaration refused only through another declaration, an application
  inside a literal or a member read, and a later read of a binding so
  refused are I-549's. Tests: `lowering_alias_root_forms.rs`.

## I-540 — Stops INT-107 does not walk past

- Forms (INT-107 and its review, round 1, 2026-12-01; the base gives the
  same, the alias's or the error's refusal alone):
  - a generic closure whose type parameters its context gives (no `<T>` of
    its own), whose own type an error covers or a refused alias roots,
    hides its body (`const g: <T>(y: T, s: S) => T = (y, s) => { const z =
    [1 as unknown as symbol]; return y; };`);
  - a type parameter's bound an error covers or a refused alias roots stops
    its function before its header's rest and body (`function g<T extends
    S>(t: T): symbol {…}`, its `typeof f` form beside TS7006, a class's
    method's, `const g = <T extends S>(t: T) => { const z = [1 as unknown as
    symbol]; return 1; };`);
  - an interface whose heritage an error covers stops before its members
    (`interface I extends Array<typeof f> { b: symbol }`);
  - a top-level function with properties (O-84) whose signature is rooted
    at the alias is refused silently (`declare_functions` asks no own type
    of a signature of no lowering), where the fixed program refuses it at
    its name.
  - a method's type parameter bounded by a class refused for a covered or
    rooted member stops the method in that class's walked bodies (INT-110's
    review, round 1: `class C { a = f(1); b = 1; m<T extends C>(t: T) {
    return k(t.b, [1 as unknown as symbol].length); } }` refuses nothing
    past `f`, the fixed program the array; D-642);
- TypeScript: the fixed programs refuse what the body, the header or the
  members refuse, and the function with properties at its name.
- Fix: the generic closure's type parameters named from its contextual
  signature where it declares none; a bound, a heritage clause asked as a
  header's part past which the rest is walked (D-630 (1), (2)); the own
  type of a function whose signature is rooted asked.
- Owner: INT-112 (D-643; D-630, D-631).
- Done by INT-112 (D-652 (1)): a bound, an interface's base (and a
  class's base or implemented interface) covered or rooted is a stop the
  rest is walked past; a generic closure of contextual type parameters is
  named by its context's and walked past its rooted own type; a function
  with properties rooted at the alias is refused at its name; a method's
  `T extends C` bound in a walked class. Left: the generic closure's own
  type an error covers through its context's annotation (a contextual
  parameter's covering link), I-551 (owner INT-115, D-655). Tests:
  `lowering_stops_and_refused_declarations.rs`.

## I-541 — Covering forms INT-107's walks past a stop expose or keep

- Programs (found by INT-107's behavior review, round 2, 2026-12-02), each
  with `const f = (x) => x;` (TS7006) and its fixed form (`x: number`):
  - a closure's or an object literal method's result (or a generic
    closure's own type) an error covers, refused at the closure or the
    literal, which holds its body: a local of a type refused for itself in
    the body makes the error's `any` look like the construct's own (`const
    g = () => { const a = [1 as unknown as symbol]; return f(1); };` gives
    "the type `any`" at the closure, the fixed program `[1 as unknown as
    symbol]`; `const o = { m(y = f(1)) { … } };`, `<T,>(y = f(1)) => …`);
    the base gives the same;
  - a class's covered first overload hides the overloads' refusal (`class C
    { m(y: typeof f): void; m(): number; m(y?: any): any { return 1; } }`,
    nothing; the fixed program refuses the overloads at the first), and an
    own refusal of a later member is reported where the fixed program stops
    at the overloads first (`n(): symbol`); the base gives the first;
  - `typeof this.x` of a parameter property an error types is not linked
    to the error (`class E { b: typeof this.x; constructor(public x) {} }`
    refuses "the type `any`" at it; the fixed program nothing); the base
    gives the same, and a member before it covered (`a = this.x`) now
    reaches it.
- TypeScript: the fixed programs refuse what is named.
- Fix: a closure's result covered by its returned values alone (the
  covering walk's links of a body's returns, not its locals); a construct's
  syntax refusal (the overloads) told from its covered parts; `typeof
  this.x` linked to the parameter property's type.
- Owner: INT-109 (the covering walk's links, D-632).
- Done by INT-109 (D-635 (9) to (11)): a function's body inside a refused
  construct is a hole of it; a class's overloads are refused for their
  syntax; a type query's member is a read of its declaration. Tests:
  `lowering_covering_links.rs`' `a_body_inside_a_refused_construct_is_its_own`,
  `overloads_are_refused_for_their_syntax`, `a_type_querys_member_is_read`.

## I-542 — A read of a declaration refused for a rooted member is silent

- Program (found by INT-107's behavior review, round 2, 2026-12-02; the
  base gives the same): `type S = symbol; interface I { a: S } function
  g(i: I): number { return 1; } function m(a: number, b: number): number {
  return 1; } const w = m(g({ a: 1 as unknown as S }), [2 as unknown as
  symbol].length);` (also an interface of a call signature `(s: S): void`
  as a callback's context, a class `K` of a method `m2(s: S)` read as `new
  K().n()`).
- TypeScript: the fixed program (`type S = number`) refuses `[2 as unknown
  as symbol]`.
- Ours: the alias's refusal alone: the function or class refused through
  the declaration refused for its rooted member is no rooted declaration,
  so the statement is not searched past the read.
- More forms (INT-110's probes, 2026-12-02; the base gives the same): a
  class refused through such a declaration is no class refused for a
  rooted member, so its bodies are not walked (INT-110 walks only those,
  D-640): a member typed by an alias or an interface refused for a rooted
  member (`type A = { s: S }; class C { b: A | undefined = undefined; m()
  { const a = []; a.push(1); return 1; } }`, also with `A` and `C` in a
  cycle, `type A = { c: C; s: S }`); a subclass of a class refused for a
  covered or rooted member (`class D extends C { m() { const a = [];
  a.push(1); return 1; } }` beside `class C { a = f(1); }`): the fixed
  programs refuse `[]`.
- More forms (INT-110's review, round 1, 2026-12-02; D-642): two classes
  each refused for a covered member that use each other's members in their
  bodies (`class C { a = f(1); m() { return new D().b + R; } } class D { a
  = f(1); b = 1; n() { return new C().a + R; } }`, `R` for `[1 as unknown
  as symbol].length`) report nothing past `f`, where the fixed program
  reports both arrays: a use of the other class is no use of the walked
  one, and the other is refused, so its read stops silently; so a covered
  class's uses outside its own bodies (`function g(d: D) { return k(d.b,
  R); }`), as the rooted form above.
- Fix: a type declaration refused for rooted members alone taken as a
  rooted declaration (its uses rooted uses), as `is_rooted_function` takes
  a function; a class refused through one (or through its base so
  refused) walked as D-640 walks a class past its own stop.
- Owner: INT-112 (D-643; D-632, D-641).
- Done by INT-112 (D-652 (2)): a declaration refused for covered or
  rooted stops alone, or only through such declarations, is a root its
  uses are rooted at (an interface of a shape of no lowering whatever its
  parts are excepted); a class so refused has its bodies walked; a
  declaration of a component left to a root alias is built again past
  it; two walked classes using each other's members, and a covered
  class's uses outside its bodies, as the fixed program. Left: a generic
  declaration so refused (`G<number>`), I-551 (owner INT-114). Tests:
  `lowering_stops_and_refused_declarations.rs`.


## I-543 — Covering forms INT-109 leaves

- Programs (found by INT-109's probes and corpus sweep, 2026-12-02), each
  with `const f = (x) => x;` (TS7006) and `S` for `(1 as unknown as
  symbol)`, and its fixed form (`x: number`):
  - an error type lowered as `Error` in a program with errors hides an
    element's `any`: `const v = f(1);` then `// @ts-ignore` then `const w
    = [v, nope2];` refuses `nope2` alone, the fixed program `[v, nope2]`
    (`any[]`); so `const o = { a: 1 };` then `// @ts-ignore` then `const
    y = [o.nope, 1];` (or `{ k: o.nope }`) refuses `o.nope`, the fixed
    program the composite;
  - reads in a declared call's arguments mark the declaration: `function
    k(x: any): symbol { return S; } const v = k(f(1)); const o = { v };`
    hides `{ v }` (the fixed program refuses it);
  - a member access on a cast to `any` of the error's operand: `const v =
    (f(1) as any).x;` refuses nothing, the fixed program `(f(1) as any).x`;
  - an array spread before the index a pattern element reads: `const [a,
    b] = [...[S], f(1)]; const o = { a };` refuses `[S]`, the fixed
    program the literal and `{ a }`;
  - a key overwritten by a later spread of the error's part: `const w = {
    a: S, ...{ a: f(1) } };` refuses the literal for `{ a: any; }`, the
    fixed program `1 as unknown as symbol` (the base's);
  - from INT-109's first review round (the reviewer's probes, each held
    to the base and the fixed program; the base's unless named):
    - a read narrowed by the predicate on one way of a test only (`if
      (typeof u === 'string' || isK(u)) { const o = [u]; }`, `u:
      unknown`, of an `isK(u): u is keyof Nope`) keeps its refusal `[u]`,
      the fixed program none (the must-analysis of D-635 (8) takes no
      union of a predicate's way and another narrowing's; INT-109's own);
    - a predicate's call whose callee's type the error writes hides its
      argument: `if (typeof u === 'symbol') { isK(u); }` refuses nothing,
      the fixed program `u`;
    - a generic call's argument of a parameter of a type of its own beside
      the error's argument: `function k<T>(x: T, y: symbol[]): T { return
      x; } const v = k(f(1), [S]); const o = { v };` refuses `{ v }` too,
      and `[k(S, f(1))]` of a `k<T>(y: symbol, x: T): T` the array;
    - composites of a hidden root under a directive refuse the root, the
      fixed program the composite: `[...nope2]`, `[nope2]`, `{ k: nope2
      }`, `() => nope2`, `[o.nope]`, and `for (const z of nope2) {}`
      (the fixed program refuses `z` too);
    - a binding element's default (`const [a = S] = …` refuses `S`, the
      fixed program `a = S` and `{ a }`), a key before a spread (`{ a: S,
      ...{ b: f(1) } }`, the fixed program `{ a }` too), `for…of` and
      object patterns over an array literal, destructuring assignments
      and an element of a `const` tuple, each one refusal short of the
      fixed program's;
    - a closure called two deep (`(() => () => [f(1), S])()()`, the fixed
      program `{ v }` too);
    - a cast's operand literal (`[f(1), S] as unknown[]`) and a spread of
      a cast to `any` (`[...(f(1) as any)]` refuses `f(1) as any`, the
      fixed program the array);
    - `let w: typeof q.b;` of a `const q = { a: f(1), b: S }` then `[w!]`
      refuses `typeof q.b` (INT-109's) but not `[w!]`;
  - from INT-109's second review round:
    - a narrowing through a `try`'s `finally` (`try { if (!isK(u)) {
      throw 1; } } finally {} const o = [u];`) keeps the refusal `[u]`,
      the fixed program none: the checker's walk reads the `finally`'s
      reduce label (`REDUCE_LABEL`) by the way it came, which one graph
      per reference does not keep (it takes every antecedent: no hiding);
    - a generic method of a class's type parameter in its return type
      (`class B<T> { m<U>(x: U, y: T[]): T[] { return y; } } const v = new
      B<symbol>().m(f(1), [S]); const o = { v };`) refuses `new
      B<symbol>()` alone, the fixed program `{ v }` too;
    - a spread argument of a literal into a generic rest (`function
      id<T>(...xs: T[]): T[] { return xs; } const v = id(...[f(1), S]);`)
      refuses `S`, the fixed program the literal.
  - from INT-109's third review round:
    - an element access under a directive whose receiver's type holds the
      error in a part the access does not read refuses the key, the fixed
      program the access (the base nothing): `const o: { k: Nope } = …;`
      then `// @ts-ignore` then `const w = [o[nope2]];`, `m[nope2]` of a
      `Map<string, Nope>`, `a[nope2].x` of an `a: Nope[]` (INT-109's
      receiver test counts any error the receiver's type holds; the fix:
      whether the element the receiver gives for the key holds it);
    - two predicates of two classes joined (`if (isK(u) && isS(u)) {
      const o = [u]; }`, an `isS(u): u is symbol`) keep the refusal `[u]`
      (`symbol[]`), the fixed program none (the base's);
    - a predicate called as a member (`const r = { f: isK }; if (r.f(u) ===
      true) { const o = [u]; }`) keeps the refusal `[u]`, the fixed program none
      (the base's: a guard is of a call of a name).
  - from INT-109's fourth behavior fix check (the base's; over-reports,
    nothing hidden):
    - an element access read of a literal key after a test of the
      property access (`if (isK(o.a)) { const w = [o["a"]]; }`, `o["0"]`
      after `isK(o[0])`) keeps its refusal, the fixed program none;
    - `const g = () => { if (isK(u!)) { const w = [(u)]; } }` keeps the
      refusal `[(u)]`, the fixed program none.
- TypeScript: TS7006 alone; the fixed programs refuse what is named.
- Fix: the error type of an element asked as its fixed type would be; a
  call's arguments linked to its result only through type arguments or
  the signature's parameters it returns; a cast's member access read of
  its written type; array spreads of a literal expanded as the pattern
  reads them; a literal's parts taken by the keys its type keeps.
- Owner: INT-113 (D-643; D-636); the predicate forms INT-117 (D-656).
- Done by INT-113 (D-657), but the predicate forms: an error type a
  directive hides read as the `any` the fixed program reads where no
  error the fixed program fixes is within what decides it; a spread
  element of what it spreads; a member of a cast read of the type the
  cast writes; a declared call's arguments and a cast's operand no part
  of the declaration around them; a binding element's default a part of
  its type; an array spread of a literal of a tuple's type read at its
  indexes, an object literal's key a later member writes again no part of
  it; a `for…of` pattern over an array literal linked to each row; a
  closure called two deep; a generic call's argument that makes nothing
  of its type no part of what holds the call, a callee's read of a
  function of a written return type flowing through that type alone, and
  an inferring call that returns no type variable of its type of its own;
  a type query's receiver no read where the member's type holds no `any`;
  a predicate's argument through `!`. Left to INT-117 (D-656): a read
  narrowed on one way of a test only, two predicates of two classes
  joined, a narrowing through a `try`'s `finally`, a predicate called as
  a member, an element access of a literal key after a test of its
  property access, and a predicate's call whose callee's declaration an
  error covers (`if (typeof u === 'symbol') { isK(u); }`, which hides the
  argument's refusal). No form: `id(...[f(1), S])`, whose fixed program
  has an error of its own (TS2345, D-656).
- From INT-110's review, round 1 (2026-12-02; D-642): a cast whose
  operand is a rooted use of a walked class hides the cast's own refusal
  (`(this as unknown as symbol)` in a class refused for a rooted member
  refuses nothing at the cast, the fixed program the cast), as the
  covering walk's rooted operands elsewhere. Owner: INT-113 (D-643).
  Done by INT-112 (D-652 (3)): a cast of a rooted operand is refused for
  its written type (`refuse_cast_past_rooted`).

## I-544 — The guard analysis's budget past large functions

- Program (INT-109's third rust review, 2026-12-02): `function isK(u:
  unknown): u is keyof Nope` and an `isJ` of the same type, then
  `function g(w0: unknown, …, w999: unknown) { let z = 0;` and 8,000
  statements `z = 1;`, then for each parameter `if (isK(wI)) { const oI =
  [wI]; } else if (isJ(wI)) { const pI = [wI]; }` (about 157 KB): 1,624
  refusals of `[wI]`, the fixed program (`keyof { a: 1 }`) none; 500
  parameters past 16,000 statements 798, 200 past 40,000 318; a stray
  `isJ(wI);` before a lone `if (isK(wI))` the same (300 past 30,000: 208).
- And (INT-109's fourth rust review): one statement `const ok = isP0(u)
  && … && isP899(u);` of about 900 predicates of a `u is keyof Nope`
  (67 KB), then `if (ok) { const o = [u]; }`, refuses `[u]`, the fixed
  program nothing (800 predicates: guarded): each call's argument is a
  narrowed read of the reference, and no node narrows by all the classes,
  so the pass is charged about the classes squared and the share is
  spent.
- Cause: the graph of `GuardWalk::group_guards` stops at a node that
  narrows by every class testing the declaration (D-635 (8)); with two
  classes no node does, so each reference's graph runs back over the
  prefix to the function's start, and the references together spend
  `MAX_FLOW_STEPS`. Past it a read is guarded by nothing: its refusal
  beside the error (the base's; nothing hidden, the process bounded).
- TypeScript: the reads are narrowed; the fixed program refuses nothing.
- Fix: a cutoff per class (a node a class narrows at ends that class's
  way back), or the straight-line runs of no node of the reference's
  skipped, so that the graph is of the reference's own flow.
- Owner: HRD-005 (the lowering's work against real programs).

## I-545 — A pattern of many object rests takes memory beyond the source

- Program (INT-109's fourth rust review, 2026-12-02): `const { ...r0, …,
  ...r199 } = { a0: 1, …, a199: 1 };` (3.4 KB, TS2462 at each rest but
  the last): 0.65 s and 2.5 GB RSS; 400 rests past 6.9 GB (stopped by a
  watchdog), 2,000 about 30 GB. The same of a named value (`const o =
  {…}; const { ...r0, … } = o;`), so not INT-109's `pattern_links`. The
  time is in dropping the `TypedAst`'s `BTreeMap<String, ObjectField>`:
  each rest's type written out at its use (D-204's class). Not checked at
  the base; INT-109 does not touch the rest's lowering. The array form
  too (INT-109's fifth rust fix check): `const [...r0, …, ...r2999] =
  [f(1), …];` (TS2462) takes 7.05 s and 1.26 GB, and with `f` typed (no
  error, the covering walk not run) past 4.8 GB (stopped by a watchdog);
  over a named value (`= v`) 0.04 s.
- TypeScript: TS2462 at each rest but the last.
- Hazard: a probe of it exhausts the machine's memory (cap it with a
  watchdog).
- Fix: the lowering's types shared, not written out at each use (HRD-002's
  work and memory budget).
- Owner: HRD-002 (D-204).

## I-546 — Covering forms around a class refused for a covered or rooted member

- Programs (INT-110's probes, 2026-12-02; the base gives the same), each
  with `const f = (x) => x;` (TS7006), or `type S = symbol;` and `(1 as
  unknown as S)`, and its fixed form (`x: number`, `type S = number`):
  - a type that flattens the members of a class refused for a covered or
    rooted member is refused for the stopped member's type, as its own
    (`class C { a = f(1); b = 1; } function g(v: C & { z: number }) {
    return k(v.b, [1 as unknown as symbol].length); }` refuses `C & { z:
    number }`; in the class's walked bodies the same, `const v: C & { z:
    number } = …`); the fixed program refuses `[1 as unknown as symbol]`;
  - a setter before its getter whose result an error covers refuses its
    parameter's `any` at the class's build (`class C { set a(v) { const a
    = []; a.push(1); } get a() { return f(1); } }` refuses `v`, the fixed
    program `[]`);
  - a `for…of` whose iterable is stopped at a rooted use hides the reads
    of its pattern's bindings in the body (`for (const { b } of [{ b: 1,
    s: 1 as unknown as S }]) { return k(b, [1 as unknown as
    symbol].length); }` refuses nothing past the alias, the fixed program
    `[1 as unknown as symbol]`), in a class's walked bodies too (`for
    (const { b } of [this])`).
  - from INT-110's review, round 1 (D-642): a method under `// @ts-ignore`
    whose result is the `any` of an unknown member (`// @ts-ignore` then
    `m() { const z = [1 as unknown as symbol]; return this.q; }`) reports
    the array, the fixed program `m` (its `any` result) alone; so `//
    @ts-ignore` then `const q = this.zz;` in a walked body is the stop's,
    the fixed program refuses `this.zz` (its `any`); a method read as a
    value through a cast of `this` (`k((this as C).n.length, [1 as unknown
    as symbol].length)` in a walked body) is the stop's, the fixed program
    refuses `(this as C).n` (a cast is no link of a use's chain, so the read
    is taken as a use of the class through `past_receiver_stop`; fix: ask
    the method's own criterion there too, INT-110's fix check);
    `C.prototype.n`
    is refused at `C` (read as a value), the fixed program at the access;
    a `const { n } = this` pattern is the stop's, the fixed program refuses
    the method read as a value; a generator's `yield`, an async method's
    `await` and a `#p in o` in a class refused for one of them (so not
    walked) are reported by the class's syntax search, where the fixed
    program refuses the member whole.
- TypeScript: the fixed programs refuse what is named.
- Fix: an intersection's flattened member of a stopped one's type linked
  to its stop (the covering walk's composite, as I-528); an accessor's
  half typed by a later covered one asked after it, as the build leaves a
  later half to an earlier stopped one; a `for…of`'s pattern bindings set
  aside where its iterable is stopped at a rooted use, as a stopped
  parameter is.
- Owner: INT-112 (D-643; D-641).
- Done by INT-112 (D-652 (3)): every form above; the intersection
  through the class's stop (`names_only_rooted_declarations`, the class
  walk's receivers). Left: a later read of a binding of a refused cast in
  a walked body (`const v: C & { z: number } = this as any; k(v.b, R)`
  reports `R` too), I-549's later-read form (owner INT-114, D-653); a
  setter before a getter of an unwritten result rooted at the alias,
  I-551 (owner INT-114). Tests: `lowering_stops_and_refused_declarations.rs`.

## I-547 — Nested object-literal methods using `this` are superlinear

- Program (INT-110's rust review, round 1, 2026-12-02; the base gives the
  same, in both the fixed and the covered program): a class method holding
  object literals nested through a member, each with a method returning
  `this` (`m() { const o = { g() { return this; }, h: { g() { return this;
  }, h: … this.b } }; }`).
- Times at the base (release): 80 levels 0.11 s, 120 levels 0.59 s, 160
  levels 2.0 s; 800 levels had not finished after 9 minutes. The stage
  (checker or lowering) is not located.
- TypeScript: linear in the nesting.
- Fix: locate the stage (a doubling-ratio test of check and lowering
  apart), then the repeated work (a `this` type or a contextual type asked
  from the root at each level).
- Owner: HRD-005.

## I-548 — Derived `any`s and composite shapes INT-108 leaves

- Programs (found by INT-108's probes and corpus sweep, 2026-12-02), each
  with `const f = (x) => x;` (TS7006) and its fixed form (`x: number`), or
  `type S = symbol` and its fixed form (`type S = number`):
  - a closure covered at a derived parameter that makes the call's type:
    `const a = [f(1)]; const r = a.map((e) => 1 as unknown as symbol);`
    refuses the closure and `a.map(…)` (`symbol[]`); the fixed program the
    closure alone (the call's instance is the closure's result, refused at
    the closure). After the covered `e`, the closure's own refusal is past
    a stop (D-630), so the call is lowered on and refuses its type
    argument. The base refused `e`.
  - a cast to a callable intersection whose shape the lowering decides by
    its members, beside an error or a refused alias in a member: `1 as
    unknown as ((y: number) => void) & { p: ReturnType<typeof f> }`, `(<T>(x:
    T) => T) & { p: ReturnType<typeof f> }` and the `p: S` forms refuse
    nothing beside the error; the fixed programs refuse "a cast to …". The
    shape's refusal depends on the members once fixed (a callable beside a
    member lowers where both do), which is the fixed program's
    assignability, not a shape of the syntax.
  - a shape under a built type: `const v = 1 as unknown as
    Array<new () => ReturnType<typeof f>>;`, `readonly [number,
    ...ReturnType<typeof f>[]]`, `Readonly<[…]>`, `readonly (new () => …)[]`,
    a script interface's type argument (`Box<new () => …>`), a call's
    (`id<[number, ...ReturnType<typeof f>[]]>([1])`) and a type
    parameter's constraint (`<T extends [number, ...…[]]>`) refuse nothing
    beside the error; the fixed programs refuse the shape (the base gives
    the same). The walk marks what an operator or a reference builds as no
    part of its own (`built`).
  - a read of a mixed declaration that flows into a use taking only a
    clean part of it: `function g(v: new () => number): number { return
    1; }` then `function h(v: [ReturnType<typeof g>, ReturnType<typeof
    f>]) {}` refuses the tuple and the constructor type, the fixed program
    the constructor type alone (INT-108 adds this instance; the base gives
    the same for `g(v: any)`, and for `const c: [number, ...number[]] =
    [1]; const o = { n: c[0], a: f(1) };`, which refuses the literal).
  - contextual typing from outside a call: `const cb: (t:
    ReturnType<typeof f>) => void = (t) => { const z = [t]; };`, the same
    closure returned from a function of that written return type,
    assigned to a variable of that type, a literal's member of an
    annotated variable, and `id((t) => …)` inferred from the return type:
    each refuses `t` (or the literal) for `any`, the fixed program nothing
    (the base gives the same).
  - a closure after a spread argument: `function k<T>(a: T, b: T, cb:
    (t: T) => void): void {}` then `const v = f(1); k(...([v, v] as
    const), (t) => { const z = [t]; });` refuses `t` (the base gives the
    same); the fixed program refuses nothing. Past a spread the
    arguments' positions are not the declared parameters', and no closure
    there is taken (D-647).
  - `this` reads beside an error in a `this` parameter's type: `function
    g(this: { a: ReturnType<typeof f> }, y: number) { const q = [this.a,
    this]; return this; }` refuses three `this` reads ("`this` outside a
    class"), the fixed program the `this` parameter (the base gives the
    same).
  - a type parameter's default of `any` where an argument infers it:
    `function k<T = any>(x: T, cb: (t: T) => void)` with `k(f(1), (t) =>
    { const z = [t]; })` refuses `t`; the fixed program infers `number`
    (D-646 (1): a default's `any` is not taken, fail-safe, D-339).
- TypeScript: the errors alone; the fixed programs refuse what is named.
- Fix: the built shapes marked as the annotation's are; the mixed read's
  part taken by its use (an indexed access, `ReturnType`); contextual
  parameters linked to the declaration or return type that types them; a
  default told from an inference by the checker's inference context; the
  call's own refusal after a covered closure taken as the
  closure's (a stop through its result); the callable intersection's shape
  asked of the type with its members' errors as the fixed program has
  them; a refused shape under a reference's type arguments marked as the
  annotation's is.
- Owner: INT-115 (D-655; D-645, D-646, D-647).

## I-549 — The alias-root walk's cascades and hidden roots INT-111 leaves

- Programs (found by INT-111's probes and mutated corpus sweep,
  2026-12-02), each with `type S = symbol;` and its fixed form (`type S =
  number;`); `C` is `(1 as unknown as S)`, `Y` is `(1 as unknown as
  symbol)`:
  - the search past a rooted use reports a sibling the fixed program's
    walk stops before: `const o = { a: C, get g() { return 1; }, set g(x:
    number) {} }; const v = [o];` refuses the getter and the setter, the
    fixed program the getter; `g(C as S | symbol, Y)` refuses both
    arguments, the fixed program the first;
  - a later spread or a computed key is not taken as overriding a
    spread's member: `const o = { ...s, ...t }` of `s = { j: Y }`, `t = {
    j: C }`, and `{ ...s, [key]: C }` of `const key = "j"` refuse the
    literal, the fixed program `s`'s alone;
  - a call of no written return type, or of a `typeof` in it, keeps every
    argument: `function mk<T>(x: T, y: symbol) { return x; }` with `[mk(C,
    Y)]` refuses the call, the fixed program nothing of it; so does a type
    parameter constrained by another (`mk<T, U extends T>(x: T, y: U): U`,
    the base's, D-628);
  - a cast inside an expression an error of both programs covers:
    `(n ?? (C as S | symbol)) ?? Y` of a `number | undefined` `n`
    (TS2869) hides the cast's `number | symbol`, which the fixed program
    refuses;
  - an application of a declaration refused only through another one
    that writes the alias (`interface J<T> { i: I<T> }` of `interface I<T>
    { a: S; b: T }`, with `J<symbol>`): the base's one error, where the
    fixed program refuses `J<symbol>`;
  - the forms the guard audit measured (2026-12-02), each refused beside
    the alias where the fixed program refuses nothing of it: a
    conditional of a union argument (`F<S, symbol | number>` of `type F<T,
    U> = U extends string ? [U] : T`); an indexed access of no literal key
    of a parameter (`T["a"]`, `{ a: S; b: symbol }[K]`, a default key,
    `keyof { a: 1 }`), into a tuple (`F<[S, symbol], "0">`, `[S,
    symbol]["0"]`, `Readonly<[S, symbol]>["0"]`), or into an application
    beside a member of no written name (`Readonly<{ a: S; ["b"]: symbol
    }>["a"]`); `keyof` of a computed name (`S | keyof { ["a"]: symbol }`);
    a rest `infer` of another length (`F<[S, symbol, number]>` of `[infer
    A, ...infer B]`); where no answer is kept, a composite past the told
    depth, a literal of methods, a tuple of an optional element; a call
    inferring a type parameter of a bound or of a `typeof` bound, or of a
    parameter of no annotation (`mk<T>(x: T, y = Y)`); a spread of no
    written members (`{ ...mk(true), j: C }`); an evolving array's
    mutation (`x.push(C)`) and assignments of no written value (`x ||=
    C`, `[x] = [C]`, `for (x of [C])`);
  - the review's forms (round 1, 2026-12-02), each with the base's
    result: an application of a declaration refused through the alias
    that no written type applies, or that is no annotation or cast:
    `f<symbol>(null!)` of `function f<T>(x: I<T>)`, `class D extends
    B<symbol> {}`, `new (G<symbol>)()`, `G.make<symbol>()` of a `static
    make<U>(): G<U>`, a field's `m = new B<symbol>()`, `I` of an
    `interface I<T = symbol>`, each hidden where the fixed program
    refuses it; a type the alias decides refused at another place than
    the fixed program's: a generic closure's written result (`<T,>(x: T):
    (S extends number ? symbol : 1) => …`, the fixed program the
    closure), a decided cast inside a literal (`[null! as unknown as (S
    extends number ? symbol : 1)]`, the fixed program the literal), an
    object literal method's parameter; a `for…of` head variable after a
    decided cast (`for (const q of [] as (S extends number ? symbol :
    1)[])`, the fixed program refuses `q` too); fail-safe cascades of the
    walks' budget: the flow walks of thousands of variables of union
    annotations (each read's walk back over the whole flow, `[xI, C]` of
    `let xI: number | string`), a call of a hundred thousand arguments,
    and a `try`/`finally` flow (`let x: S | symbol = Y; try { x = C; }
    finally {} const v = [x];`);
  - the review's forms (round 2, 2026-12-02): an application of a
    declaration refused through the alias inside a literal or a member
    read (`[new B<symbol>()]`, `{ k: new B<symbol>() }`, `(new
    B<symbol>()).b`, `[null! as I<symbol>]`, `[null! as G<symbol>]` of
    `class B<T> { a: S = null!; b: T = null!; }`, `interface I<T> { a: S;
    b: T }`, `type G<T> = [S, T]`), hidden where the fixed program
    refuses the literal or the read; a later read of a binding whose
    `new`, cast or annotation is so refused (`const b = new B<symbol>();
    const c = [b];`, `const b: I<symbol> = null!;` with `[b]`, `let v; v =
    null! as Exclude<S | symbol, S>; const w = [v];`) or of a function
    whose header the I-536 gate refuses (`const g = [f]` of `function
    f(x?: Exclude<S | symbol, S>)`), hidden where the fixed program
    refuses the read too; a cast that is the receiver of a member read
    (`([C] as (S | symbol)[]).length + [Y].length`, the same in `if`,
    `while` and `switch` heads, and `v += ([C] as (S | symbol)[]).length`,
    which hides everything; the base's); a template literal's later span
    past a rooted use (`` `${[C] as (S | symbol)[]}${[Y]}` `` refuses both,
    the fixed program the first: a call's later argument's class), and an
    `&&`'s later operand (`(C as S | symbol) && Y` refuses both, in a
    declaration and in `if`, `while` and conditional heads, the fixed
    program the cast);
    fail-safe cascades: a conditional of a `never` or `any` argument
    (`F<S, never>` of `type F<T, U> = U extends string ? T : symbol`), a
    string mapping of the alias (`F<S>` of `type F<T> = Uppercase<T &
    string>`), and a check type that is a conditional or an application
    writing the alias only in a branch other types decide not to take
    (`(string extends number ? S : 2) extends 2 ? 1 : any`, `G<S, 2>
    extends 2 ? 1 : any` of `type G<A, B> = string extends number ? A :
    B`; round 2's fourth fix check), and an `infer` written inside a
    conditional of an extends type (`F<{ a: S; b: symbol }>` of `type F<T>
    = T extends (1 extends 1 ? { a: infer A } : never) ? A : never`,
    whose fixed program lowers it; round 2's fifth fix check), and, as a
    class, a part the walk takes as reaching the result where it only
    decides which branch a nested conditional takes (an outer `infer`
    named only in a nested conditional's check or extends type: `F<[S,
    symbol]>` of `type F<T> = T extends [infer A, infer B] ? (1 extends B ?
    A : A) : never`, of `… ? (1 extends [B] ? 1 : 2) : never`, and `F<[S,
    [symbol]]>` of `… ? (B extends [infer C] ? A : 1) : 1`, each lowered
    by the fixed program; round 2's sixth fix check); hidden: a
    check type of the alias's
    value written as a
    constructor type (`(new () => S) extends (new () => number) ? any :
    1`, whose parts the walk does not read) or as a function type an
    application's conditional checks (`F<() => S>` of `type F<T> = T
    extends (() => number) ? any : 1`, whose extends type the walk does
    not read for an `infer`), and an `infer` that takes a function type's
    result or parameter in a conditional whose branch checks it (`(() =>
    S) extends (() => infer R) ? (R extends number ? any : 1) : 1`, `((y:
    S) => void) extends ((y: infer P) => void) ? (P extends number ? any :
    1) : 1`; a type literal member's `infer` is followed), each refused by
    the fixed program (round 2's fix checks); past the walks' budget, the
    base's answer for annotations of nested conditional check types in
    very large programs (depth 10 × 8000 annotations refuses 1318, the
    fixed program 8000; round 3's fix check), and so for conditionals
    nested in true branches whose `infer`s are named only at the deepest
    level (each level's breadth-first read of its true branch); and an
    `any` argument of
    a declaration refused through the alias and through another
    declaration too (`KnockoutObservableArray<any>` of the mutated
    `genericClassPropertyInheritanceSpecialization.ts`, whose interface
    the fixed program refuses through `KnockoutObservableBase`'s
    overloads, covering the use); and the I-536 refusal's
    text, which names the written type with no note of the alias that
    decides it (a note naming the alias, and what the type is once it
    lowers, would give the fact and the fix);
  - (owner INT-112) a class field's initializer searched past a rooted
    read refuses `this` (`class Bar { num!: S; Value = (this as
    Bar).num; }`), where the fixed program refuses nothing; a method's
    cast of `this` behind the class's refusal (`class Bar<T> { num!: S;
    m(): void { const v = [(this as Bar<any>).num]; } }`) is hidden, where
    the fixed program refuses `this as Bar<any>` (the base gives the same
    for both).
    Done by INT-112 (D-652 (3)): both, as the fixed program.
- TypeScript: accepts them (or reports the same errors in both forms); the
  fixed programs refuse what is named.
- Ours: the first three forms, the guard audit's and round 2's
  cascades are fail-safe beside the alias's refusal; the others hide a root the fixed program reports (the program
  is still refused, at the alias).
- Fix: the search stops where the walk stops for a sibling; a later
  spread's written members override; a call's inferred return type read
  by its returned values; the covering of a cast under an error asked of
  its written type; the through-alias test followed through declarations
  (a bounded work list); the class context in a field's syntax search.
- Owner: INT-114 (D-650), the class forms INT-112.

## I-550 — A generic function value passed where a `symbol` index signature fails inside the lowering

- Program (found by INT-111's mutated corpus sweep, 2026-12-02; the base
  gives the same): the pin's `underscoreMapFirst.ts` with its `List<T>`'s
  `[index: number]: T` written `[index: symbol]: T` (no alias needed):
  `return _.map(allSeries, _.first);` in `MyView.getDataSeries`, of
  `allSeries: ISeries[][]`. A function of the same call outside the class,
  of `number[][]`, does not fail.
- TypeScript: TS2345 at `allSeries` ("not assignable to parameter of type
  'List<unknown>'").
- Ours: TS2345 and an internal failure, "the record of the expression at
  <the call> is of another check than its operand's", where INT-026 says
  none of the lowering's own.
- Owner: INT-113 (the covering of a call whose argument the error is at,
  D-343's fail-safe).
- Cause: the class is refused (its method's `ISeries[]` holds `any[]`)
  and left out of the tree, its bodies searched with no walk; the audit
  (D-230) reads every record outside the spans the lowering notes as
  unread, which held the placeholders and the functions left out but not
  the classes left out. The call's record, of the candidate the pin picks
  for the failure, is of another check than its operand's.
- Done by INT-113 (D-657): a class left out with none of its bodies
  walked notes its span as unread (`leave_out_class`).

## I-551 — Stops and roots INT-112 leaves

- Programs (found by INT-112's probes, 2026-12-03; the base gives the
  same), each with `const f = (x) => x;` (TS7006) or `type S = symbol;`,
  and its fixed form (`x: number`, `type S = number`); `R` is `[1 as
  unknown as symbol].length`:
  - (owner INT-115, D-655) a closure's parameter of no written type whose
    context's annotation an error covers is refused for its type as its
    own (`const h: (z: typeof f) => number = (z) => { const q = [1 as
    unknown as symbol]; return 1; };` refuses `z`, the fixed program the
    array; `(z) => 1` then a later `[1 as unknown as symbol]` refuses
    both), or hides its body as a call's callback (`function g(cb: (y:
    number, z: typeof f) => number)` with `g((y, z) => { … })`); so a
    generic closure's own type of contextual type parameters (`const h:
    <T>(y: T, z: typeof f) => T = (y, z) => …` refuses the closure): the
    covering walk links no contextual parameter to its context's written
    type (`alias_roots`' `contextual_source` is the rooted walk's);
  - (owner INT-114) a class member's result of no written type rooted at
    the alias (`get a() { return 1 as unknown as S; }`, a method's, a
    static getter's, `return this.s` of an `s!: S`) is refused at its name
    as its own while the script's types are declared, where the alias
    walk keeps no answer and asks nothing of a name (the base's rule);
    so a setter of no written type before such a getter (`set a(v) { … }
    get a() { return 1 as unknown as S; }` refuses `v`); the fixed
    program refuses what the class's bodies refuse;
  - (owner INT-114) a generic interface or class refused for a rooted
    member (`interface G<T> { a: S; t: T }` with `function g(x:
    G<number>): number { return k(x.t, R); }`) is no root: its uses hide
    the body, where the fixed program refuses `R`; an application is of
    its arguments too (`G<symbol>`), which the root's use must weigh;
  - (owner INT-116, D-655) forms the guard audit's probes found beside an error,
    each hidden or misplaced where the fixed
    program refuses: a method read in a pattern of `this` other than the
    plain declaration's (`const { n } = this as C`, `({ n } = this)`, a
    static method's `const { n } = this`, `const [x] = [this]; const { n }
    = x`), which the fixed program refuses at `n` (or `this`); an
    unknown element or static member through `this` under `@ts-ignore`
    (`this["zz"]`, a static method's `this.zz`); a function with
    properties of a covered default (`function g(x = f(1))` with `g.p =
    1`) and an enum member computed by a covered call (`enum E { A = f(1)
    }`), both hidden where the fixed program refuses `g` and `A = f(1)`;
    a generic closure whose covered bound precedes a bound refused for
    its own (`<T extends typeof f, U extends symbol>(t: T, u: U) => …`)
    refused at `symbol`, the fixed program at the closure's type; a
    setter before two getters of its name, the first covered (`set a(v)
    {} get a() { return f(1); } get a() { return 2; }`), refused at `v`
    where the fixed program refuses nothing of its own (TS2300); an
    interface of a covered member in a component with an alias rooted at
    `S` (`interface I { a: A; s: typeof f }` with `type A = { i: I; s: S
    }`), refused at the alias's body and `R` hidden, where the fixed
    program refuses `R`;
  - (owner INT-114) forms beside the alias: a nested generic function
    declaration of a rooted bound (`function o() { function g<T extends
    S>(t: T) { … } }`) refused at its name, where the fixed program walks
    its body; `[this satisfies C]` of a class walked past its rooted
    member refused at `this`, where the fixed program refuses nothing;
    a class component left to an alias that is refused for its own part
    too (`type X = { c: C; s: S; t: Q }` with `interface Q { s: symbol }`)
    reports the alias where the fixed program reports `symbol` alone;
  - (owner INT-116, D-655) the review's forms beside an error (round 1,
    2026-12-03; the base gives the same or hides more): a field or a
    parameter property over an abstract method of a base stopped by an
    error (`abstract class A { x = f(1); abstract m(): number; }`, `class
    B extends A { m = () => 1; … }`), whose redeclared kind
    (`refuse_redeclared_kinds`, which reads the base's entry) is not
    asked past the stopped base, so the walked bodies report instead of
    `m = () => 1` (its rooted form too, `abstract class A { x!: S;
    abstract m(): number; }`); a class's or an interface's type parameter
    whose bound an error covers (`class C<T extends typeof f> { m() { … }
    }`, and the rooted `class C<T extends S>`), not walked past
    (`declared_generics`), hiding the bodies; a static block's, a static
    field initializer's, a static method's and a static accessor's `this`
    in a walked class
    (`static { const q = this.zz; }` under `@ts-ignore`, `static { const {
    n } = this; }`), hidden where the fixed program refuses the `this`; a function with
    properties whose header an error covers (`function g(x: typeof f)`,
    `function g<T extends typeof f>(t: T)` with `g.p = 1`), hidden or
    walked where the fixed program refuses `g`; a call of a function of a
    covered bound (`g(f)` of `g<T extends typeof f>`) hiding a later
    argument; a write or call of an unknown member through `this` under
    `@ts-ignore` in a walked class (`this.zz = 1`, `this.zz()`), hidden;
    an error type a suppression directive hides inside a composite result
    (an object literal's method `n() { return this.zz; }`, `return
    [nope]`), refused at its part where the fixed program refuses the
    whole (`{ q: number; n(): any; }`, `any[]`), and `const v: number =
    this.zz` in an object-literal method of a walked class refused as
    `any`; an object literal's setter before its covered getter (`{ set
    a(v) {}, get a() { return f(1); } }`), the base's cascade;
    a function's unwritten result of the error type that flows from a
    call of a nested function whose error a directive hides (`function
    g() { const h = () => { /* @ts-ignore */ return nope; }; return h();
    }`, the same as a walked class's method `return h()` of a `this.zz`,
    and `return new D().x()` of a nested class), refused at the nested
    function (or class) where the fixed program refuses the outer one
    (`g`, `m`), and a walked class's other bodies cascade: INT-112's rule
    (`has_hidden_within`) asks the function's own body alone, so that a
    hidden expression of a nested closure beside an error type of an
    error elsewhere (`return super.m1()` of a missing base) is not the
    outer result's; the base, and INT-112's first candidate (the whole
    span), each misplace one of the two forms. Fix: the result's error
    type traced to the expression that makes it (the covering walk's
    link from a call to its callee's result), not by syntax;
  - (owner INT-116, D-655) a `this` pattern's read of a covered field makes the
    method's result `any`, refused at the method where the fixed program
    lowers it (`class B { b = f(1); m() { const { b } = this; return b;
    } }`, the base's too; `return this.b` and `const b = this.b` lower as
    there): the covering walk links no pattern element of `this` to the
    field it reads; INT-112's walk past a stopped base reaches the
    subclass form too (`class B { b = f(1); } class C extends B { m() {
    const { b } = this; return b; } }`, refused at `m`, which the base
    refused silently through `B`);
  - (owner INT-114) the review's forms beside the alias: a type naming a
    root inside a signature (`cb: (i: I) => number`, `cb: () => I`, `o: {
    m(i: I): void }` of an `interface I { a: S; … }`; the alias's own
    rule has it for `type A = { a: S }` too; and the covered roots, an
    `interface I { a: typeof f }` or a `class C { a = f(1); }` in `cb: (…)
    => number`), not walked into (`names_only_rooted_declarations` reads
    no signature), hiding the body; a value merged with a root interface
    (`interface I { s: S }` and `const I = { v: 1 }`), whose read `I.v` is
    a plain stop hiding a later argument the fixed program refuses;
    interfaces that name each other through a third's bases (`interface A
    { b: B; s: S }`, `interface B { a: A }`, `interface C extends A, B
    {}`), refused at `extends A, B` for `symbol`, where the fixed program
    refuses nothing (the base's too); a conditional on a rooted operand (`k(i ? 1 : 2, R)` of an `i?:
    S`, `isI(1) ? 1 : 2` of a predicate of a root) hiding a later
    argument; an alias of a rooted part and a part through a declaration
    refused for its own (`type A = { a: S; q: Q }` of `interface Q { s:
    symbol }`), refused at its body where the fixed program refuses
    `symbol` alone; I-539's `new` rule refusing a `new C(<symbol>)`'s
    argument of a class refused for its own constructor parameter, which
    the fixed program does not; circular interface bases (`interface I
    extends I2 { a: S }`, `interface I2 extends I {}`, TS2310), whose
    rebuild past the alias refuses `extends I` (the alias walk's answer
    for a circular base is its own; new with INT-112's rebuild, the base
    gives `symbol` alone); a search past a rooted use that reports a
    sibling the fixed walk stops before (D-650's class): `i.b + I.z + R`
    of a root merged with a namespace (`I.z` the namespace's refusal),
    `v.b + new c().b + R` after `const c = K` refused, `x.zz + R` under
    `@ts-ignore` (`x.zz` refused for its own); hidden roots of a `for (const
    x of [new B()])` of a root class, and of a static member's `const {
    n } = this` of a walked class.
- TypeScript: the fixed programs refuse what is named.
- Fix: a contextual parameter linked to the part of its context's written
  type it takes (the covering walk's link, as `contextual_source` finds
  it); a member's unwritten result read by its returned values where the
  walk keeps answers (asked again once the script is lowered, as
  `report_undecided_types`); a generic root's application rooted where
  its arguments lower; for the audit's forms, each read, pattern and
  declaration asked as the fixed program asks it (the pattern's other
  receivers, the static `this`, the covered default and enum member, the
  closure's whole type, a getter of a duplicate name, the component's
  alias of its own part).
- Owner: INT-115 (the first form), INT-116 (the forms beside an error)
  (D-655), INT-114
  (the others) (D-653).

## I-552 — A long chain of subclasses of a rooted base grows the lowering's memory

- Program (found by INT-112's rust review, 2026-12-03; the base gives the
  same): `type S = symbol;`, `class C0 { s: S | undefined = undefined; b =
  1; }`, then `class C1 extends C0 {}` … `class C2999 extends C2998 {}`.
- Observed: past 3.8 GB of resident memory within two minutes (stopped);
  600 classes take about 1.5 s, 300 about 0.22 s, at the base and on the
  candidate alike.
- TypeScript: checks it at once.
- More (round 3): 2,000 abstract subclasses of a rooted base with 200
  leaves took 219 s and 32 GB; at 200 and 400 classes the fixed form is
  as slow (0.32 s, 2.0 s against 0.22 s, 1.35 s).
- Fix: the lowering's work per class of a chain bounded by the chain once
  (a member or a base asked of each class once, not again per subclass).
- Owner: HRD-002 (the lowering's work and memory, D-204).

## I-553 — Covering forms INT-113's own probes leave

- Programs (INT-113's probes `/tmp/int113/d20`, 2026-12-03; each beside
  `const f = (x) => x;`, its fixed form `const f = (x: number) => x;`,
  `S` for `(1 as unknown as symbol)`):
  1. `const w = { a: S, get a() { return f(1); } };`: the fixed program
     refuses the getter alone; the candidate refuses the getter and `S`
     (the search under the covered literal reports every refusal within
     it, the overwritten property's included); the base refused the
     whole literal.
  2. `let a: unknown; let b: unknown; for ([a, b] of [[S, f(1)]]) {}`
     (a `for…of` of an assignment head): the fixed program refuses the
     rows' literal and `[a, b]`, the candidate (and the base) `S` and
     `[a, b]`.
  3. `const k3 = <T,>(x: T, y: symbol[]): T => x; const v = k3(f(1),
     [S]); const o = { v };`: the fixed program refuses `k3`'s arrow
     alone; the candidate (and the base) `{ v }` too (the callee's
     declaration is refused for its generic function type, not for the
     error, so its read mixes the call).
  4. `function k3<T>(x: T, y: symbol[]) { return x; }` called as in 3:
     the fixed program refuses `symbol[]` alone, the candidate (and the
     base) `{ v }` too (a callee of no written return type: its read
     decides the call by its body).
  5. `const rows = [[S, f(1)]]; for (const [a, b] of rows) { const o = {
     a }; }` (a `for…of` over a non-literal): the fixed program refuses
     `{ a }` too; the candidate (and the base) covers it.
  6. More of the issue's guard audit (`/tmp/int113/d22`, `d23`), each as
     at the base (a read default of a member, `const [a = p.s] =
     [f(1)]`, `[a = p[0]]`, first here, is done by the review's round 2):
     a destructured value of a declared error type
     (`declare const n: Nope; const { a = S } = n; const o = { a };`,
     the fixed program, `Nope` as `{ a?: number }`, refuses `{ a }` too);
     a default of a hidden error (`// @ts-ignore` over `const [a = nope2]
     = [f(1)]`: the fixed program refuses the element, not `nope2`); a
     later property over an earlier spread (`{ ...{ a: S }, a: f(1) }`:
     the fixed program refuses the inner literal, the candidate the
     whole); a `for…of` over a spread of rows or beside a row of a
     reference (`[...rows]`, `[[S, f(1)] as const, t]`: the fixed program
     refuses `{ a }` too); an annotated generic variable as the callee
     (`const k3: <T>(x: T, y: symbol[]) => T = (x) => x`, as 3); a
     default of an object pattern (`const [{ a } = { a: S }] = [{ a:
     f(1) }]`).
  7. From INT-113's behavior review, round 1 (each as at the base but the
     first of (e)): (a) a read of a declaration whose error type a
     directive hides (`// @ts-ignore` over `const w = nope2;` then `const
     o = [w];`: the fixed program refuses `[w]` too), a hidden annotation
     (`// @ts-ignore` over `let w: Nope2 = 1;` then `[w]`, or `const w:
     Nope2[] = []`: the candidate refuses nothing), a hidden element of
     an annotated declaration (`const w: number[] = [nope2]`: the fixed
     program refuses `[nope2]`); (b) a reported error's type beside a
     hidden one (`[z, nope2]` of a `z: Nope` parameter of an annotated
     closure, `[this.p, nope2]`, `[1 as A, nope2]` of a `type A = Nope`,
     `[o.k[nope2]]` of an `o: { k: { x: Nope } }`, `[g(), nope2]` and
     `[g(), 1 as any]` of a `g` returning `nope`): the fixed program
     refuses the composite; (c) a receiver of the error type (`declare
     const o: Nope;` then a hidden `[o[nope2]]`, `Nope` fixed as `{ [k:
     string]: number }`: the candidate refuses `nope2`, the fixed
     program nothing); (d) a cast's operand with a reported error (`[1 as
     Nope, S] as unknown[]`: the fixed program refuses the literal); (e)
     pattern defaults: a parameter's (`function g([a = S] = [f(1)])`: the
     candidate refuses the parameter's pattern, the base nothing, the
     fixed program `a = S` and `{ a }`), a nested one (`const [[a = S]] =
     [[f(1)]]`), an element read (`const [a = [S][0]] = [f(1)]`): the
     fixed program refuses the element.
  8. From INT-113's review, round 2 (each as at the base, but (c) extends
     a base form to generic calls): (a) a default of a name (`const s =
     S; const [a = s] = [f(1)]; const o = { a };`: the fixed program
     refuses `a = s`, kept out for `intraBindingPatternReferences.ts`'s
     `fn2 = fn1`); (b) a method or getter a later member writes again
     (`{ a() { return S; }, ...{ a: f(1) } }`: the fixed program refuses
     the method, the candidate, as the base, the whole literal); (c) an
     inferring call that returns no type variable, of a closure argument
     holding the error (`function kk<T>(cb: () => T): symbol`, `kk(() =>
     f(1))`: the fixed program refuses `{ v }` too; the base form is the
     non-generic `k4(cb: () => unknown): symbol`); (d) a written return
     type that reads an error or a mixed declaration (`(x: string):
     [symbol, ReturnType<typeof f>]`, `(): typeof q` of a `q = { a: f(1),
     b: S }`): the fixed program refuses the call's holder; (e) a spread
     of a string beside the error (`const [a, b] = [...'ab', f(1)]`): the
     fixed program refuses the literal; (f) a type query's member through
     an inferring generic call whose body declares it (`function g<T>(x:
     T) { return { x, b: S }; }`, `const q = g(f(1)); let w: typeof q.b;
     const o = [w!];`): the fixed program refuses `typeof q.b` and `[w!]`,
     the base `typeof q.b`, the candidate neither (the member read is
     dropped for every call whose arguments may pick its type; keeping it
     where the member's declared type holds no type variable the call
     infers is the fix); (g) a default beside a hole of a `for…of`
     pattern over an array row (`for (const [a = s,, b] of [[f(1), 1,
     2]])`): the fixed program refuses `a = s` and `{ a }`, the candidate
     the pattern and `{ a }`, the base `s` alone.
  9. From INT-113's rust review, round 4 (each as at the base but (a)):
     (a) a `__proto__` key a later spread writes again (`{ __proto__: S,
     ...{ __proto__: f(1) } }`): the fixed program refuses `__proto__: S`,
     the candidate that and `__proto__: f(1)`, the base the whole
     literal; (b) a generic arrow of a written return type as the callee
     (`const k5 = <T,>(x: T): [T, symbol] => [x, S]; const v = k5(f(1));`):
     the fixed program refuses `{ v }` too (a function expression's
     written return type routes no callee read, as 3); (c) a rest's
     nested default (`const [a, ...[b = S]] = [f(1)]`): the fixed program
     refuses `b = S`, the candidate `S`; (d) a nested pattern of a
     `for…of` over array rows (`for (const [[a], b] of [[[S], [f(1)]],
     [[S], [1], [2]]])`): the fixed program refuses `{ a }` too, the
     candidate (as the base) covers it; (e) a key of the error type a
     directive hides (`declare const n: Nope;`, a hidden `[o[n]]` of an
     `o: { k: number }`): the fixed program refuses `[o[n]]`, the
     candidate (as the base) `o[n]`.
  10. From INT-113's second guard audit (each as at the base, stated by
      `the_forms_left_to_int117_keep_the_bases_refusals`): (a) a closure
      called through a name (`const h = () => () => [f(1), S]; const v =
      h()(); const o = { v };`): the fixed program refuses `{ v }` too;
      (b) an element at a tuple spread's index (`const t: [symbol] = [S];
      const [a, b] = [...t, f(1)]; const o = { a };`): the fixed program
      refuses `{ a }` too; (c) a rest that is not the sole one (`const
      [...a, ...b] = [S, f(1)]; const o = { b };`, TS2462 in both): the
      candidate refuses `{ b }` too; (d) an alias callee (`const k = k3; const v = k(f(1), [S]); const o = {
      v };` of a generic `k3`): the candidate refuses `{ v }` too (as 3);
      (e) a type query through more than 64 aliases of a value an
      overloaded call the error picks gives (`const p0 = k2(f(1)); const
      p1 = p0; …; let w: typeof p65.b; const o = [w!];`, D-657 (12)): the
      member read stays past the limit, and the candidate refuses `[w!]`
      and `typeof p65.b` too.
- TypeScript: the fixed programs' diagnostics; the programs with an error
  give TS7006 alone.
- Fix: the search under a covered literal stops at what the literal's
  type keeps (1); the assignment head linked as the declaration head is
  (2); a refused callee's read flows through its return type's part as a
  written one does (3, 4: by the return type the checker infers); a
  `for…of` over a reference linked through the reference's declaration
  (5).
- Owner: INT-117 (D-658).

## I-554 — A deep binding pattern takes time quadratic in its depth

- Program (found by INT-118's rust review, 2026-12-03; the base gives the
  same, with or without a doc comment): `const [[…[a0, …, a399]…]] =
  […];`, nested `d` deep.
- Observed: 37 ms at `d` = 50, 95 ms at 100, 340 ms at 200 (with 400
  names; linear in the names: 375 ms at `d` = 100 with 1,600); at
  `d` = 2,000 with 4,000 names more than five minutes (stopped).
- TypeScript: checks it at once.
- Fix: the pattern's check and lowering bounded by the pattern's size
  (each level's element reads made once, not again per level below).
- Owner: HRD-002 (the lowering's work, D-204).

## I-555 — A wide array binding pattern takes time quadratic in its width

- Program (INT-118, 2026-12-03; the base gives the same, with or without a
  doc comment): `const xs: number[][] = [];`, then `const [[], [], …,
  p0, p1, …] = xs;` of `n` empty patterns and `n` names.
- Observed through `TscFrontEnd`: 1.2 s at `n` = 6,000, 4.5 s at 12,000,
  18 s at 24,000, 328 s at 100,000; `submilli-tsc check` (the checker
  alone) 9.1 s at 24,000, so about half is the checker's and half the
  lowering's.
- TypeScript: to measure against the pin's `tsc` (the checker's half may
  be the pin's own).
- Fix: the lowering's half linear in the pattern's width; the checker's
  half only if the pin is linear there.
- Memory too (INT-123, 2026-12-05, under its watchdog): the test
  `docs_of_many_declarations_lower_in_linear_time` (`lowering_docs.rs`,
  a pattern of 4,000 empty patterns and 4,000 names) peaks at 12.6 GB
  RSS at the review base `8d43902fe` and at INT-123's candidate alike
  (3.2 GB at a width of 2,000): the memory grows with the square of the
  width as the time does. Not INT-123's (unchanged by it); a reason to
  run the suite at few threads until the fix.
- Owner: HRD-002 (the lowering's work, D-204).

## I-556 — An abstract method's default is refused beside the pin's TS2371

- Program (INT-118's review, 2026-12-03): `abstract class A {\n  abstract
  m(a: number = 1): number;\n}\nfunction main(): number {\n  return 0;\n}`.
- Observed: the pin's TS2371 ("A parameter initializer is only allowed in
  a function or constructor implementation.") and STC0025 "a
  `NumericLiteral`" (the checker checks no default of a bodiless
  method). Before INT-118 an internal failure ("a defaulted or a
  pattern's parameter's member runs no prologue"), nothing published;
  INT-118 gives an abstract method's throwing body its parameters'
  prologue, which fixed the pattern forms (`m({ a }: …)`, `[a]`, `...[b]`)
  entirely.
- TypeScript: TS2371 alone (INT-026: the checker's diagnostics and none
  of the lowering's).
- Fix: the default of a bodiless method lowered as a placeholder with no
  refusal (the fixed program drops it); find the site that refuses the
  unchecked literal (not `parameters::default_value`'s `lower_default`).
- Owner: INT-098 (the audit that closes the full lowering).

## I-557 — An element of a union of a tuple or an array and an object literal is refused (done)

- Program (INT-119's rust review, 2026-12-03): `function g(t?: [number,
  string]): number | undefined {\n  return (t || {})[0];\n}` (and
  `(t || {})["0"]`, and a `number[]` in place of the tuple).
- Observed: STC0025 "the element `(t || {})[0]` of a union of types", at
  the base too (the keyed route's `element_groups_of`: the tuple reads its
  elements by index and the literal by name, two ways in one `typeof`
  group).
- TypeScript: accepted, `number | undefined` (the literal normalized,
  `createUnionOrIntersectionProperty`, as INT-119 reads a member by name:
  D-665 (2)). JavaScript: `undefined` for the literal, the element for the
  tuple.
- Fix: a run-time test that tells an array from the literal (`x
  instanceof Array`, the host's `Array.isArray`) splits the group: the
  array's values read by index, the literal's read `undefined` (the member
  route's `Reading::Absent`). Found by both reviewers of INT-119's round 1
  (`(t || {})[1]`: JavaScript `undefined`, then `"s"`).
- Owner: INT-120 (the elements of a union whose objects read elements in
  two ways `typeof` does not tell apart, told apart by `x instanceof
  Array`).
- Done by INT-120 (D-668 (5)): the tuple's group read by index after
  `Array.isArray`, the literal's read `undefined`; of a `number[]`,
  TypeScript gives TS7053 (`number[] | {}` has no element `0` it reads),
  the checker's error alone (test `an_element_an_object_literal_lacks_is_undefined`;
  parity 832).

## I-558 — A member read off a deep `||` chain of object literals is super-linear in the checker

- Program (INT-119's rust review, round 2, 2026-12-03): `function f(o?: {
  a: number }): number | undefined { return (((o || { a: 1 }) || { a: 1 })
  … || { a: 1 }).a; }` with the chain N deep.
- Observed: at the base and on INT-119's candidate alike, N = 600 takes
  6.1 s and N = 1,300 71 s (139 s with `{}` for `{ a: 1 }`, the read INT-119
  lowers); without the `.a` read 0.1 s. About 95% of the time is in
  `Checker::get_contextual_type_for_binary_operand` under the semantic
  diagnostics, the pin's `getContextualTypeForBinaryOperand`
  (`checker.go:30453`), which climbs the chain and calls an uncached
  `getTypeOfExpression(binary.Left)` at each level.
- TypeScript: the same algorithm (the checker stays the pin's).
- Fix: a budget that ends such a check within the limits (HRD-002's
  adversarial closure), or the shape listed as the pin's cost.
- Owner: HRD-002.

## I-559 — A member read straight off a package call's alias result gives a module that does not load

- Program (INT-120's fixture probe, 2026-12-03; upstream's fixture
  `llm_files_unsupported`, which INT-120 lowers now that its `(e as
  Error)` cast lowers; the base `e2a77e4ef` gives the same for the
  program without the cast): `import llm from "submilli:llm"; function
  main(): void { assert(llm.text("claude-haiku-4-5", "hi").ok, "runs"); }`.
- TypeScript: accepted; JavaScript reads `ok` of the call's result.
- Ours: the module does not load: "type mismatch: expected (ref $type),
  found (ref null $type)". Our tree types the `Call` `AliasRef
  submilli:llm#Completion [string]`, where `docs/runtime-contract.md`
  gives `AliasRef` to a recursion back-edge and a utility type over a
  type parameter only; upstream's own front end types it `Alias { ty:
  Failure | Success<string> }` and that module runs. The same read off a
  `const c = llm.text(…)` runs (the binding's type is the alias with its
  body).
- Fix: type a package call's result as the lowering types any alias
  (`Alias` with its body, `types`), where the package's signature names
  the alias; if the tree is the contract's after all, an upstream note
  (rule 3).
- Owner: INT-098 (the audit of every form the full lowering produces;
  the fixture is in its list).

## I-560 — Upstream note: `x instanceof Array` is TS2359 under the prelude

- Program (INT-120, 2026-12-03): `function f(x: unknown): boolean {
  return x instanceof Array; }`.
- TypeScript (with its `lib.d.ts`): accepted, `ArrayConstructor`
  declares `new (arrayLength?: number): any[]`; JavaScript: `true` for an
  array (a regex match array too), `false` otherwise.
- Ours: the pin's TS2359 ("The right-hand side of an 'instanceof'
  expression must be either of type 'any', a class, function, …"): the
  runtime's prelude declares `interface ArrayConstructor` with its static
  methods (`isArray` among them) and no construct signature, so the right
  operand is no constructor to the checker. The program has that error
  alone; the lowering lowers the test as `Array.isArray(x)` (D-666), so it
  runs once the prelude declares the signature (test
  `instanceof_array_is_the_preludes_is_array_and_its_error_the_checkers_alone`).
- Proposed fix (upstream): the prelude's `ArrayConstructor` declares
  TypeScript's construct signatures (`new (arrayLength?: number):
  any[]`, `new <T>(arrayLength: number): T[]`, `new <T>(...items: T[]):
  T[]`), which the back end builds as an array of the given length or
  elements; then `new Array(n)` checks too.
- Linear: SUB-2628 (filed 2026-12-04, with the operator's D-676: the back end runs the element form only; ts-rust rejects the length form, row `array-length-constructor`).
- Owner: the re-pin that brings the signature (INT-098 checks the test
  then lowers with no error).


## I-561 — Two forms left of the reads told apart by kind: a pattern's absent literal, a key-name write of match arrays

- Programs (INT-120's reviews, round 1, 2026-12-03; both refused at the
  base the same way): `function f(t?: [number, string]): number |
  undefined { const { 0: a } = t || {}; return a; }`, refused as "the
  read of `0` in a pattern, of a value of the type `{} | [number,
  string]`"; and `function w(x: string[] | RegExpMatchArray, k: "length" |
  0): void { x[k] = 0 as never; }` (and of a `RegExpMatchArray |
  RegExpExecArray`), refused as "the element `x[k]` of a union of types".
- TypeScript: accepts both (`a: number | undefined`, the literal
  normalized). JavaScript: `a` is `undefined` for the literal; the write
  sets `length` or the element.
- Fix: the pattern's read as the element read reads it (`Reading::Absent`
  for the literal, D-668 (5)), where the pattern's indexed access gives
  no type of the literal; the write by a key name through the match
  array's view (`write_by_key_name`, D-668 (6)).
- Owner: INT-098 (the audit of every form the full lowering produces).

## I-563 — Arrays of other elements beside a regex match array

- Programs (INT-120's behavior review, round 2, 2026-12-03; refused at the
  base the same way, as "the element `x[i]` of a union of types"):
  `function f(x: [number, boolean] | RegExpMatchArray, i: number): unknown
  { return x[i]; }`, and the `number[] | RegExpMatchArray`, `boolean[] |
  RegExpMatchArray` and `(string | number)[] | RegExpMatchArray` forms,
  read or written; and `string[] | RegExpExecArray` (the rust review,
  round 4: the exec array's view tests `index` and `input`, which a
  plain array lacks).
- TypeScript: accepts them (the element is the union of the elements).
  JavaScript: reads or writes the element of whichever array it is.
- Ours: refused (D-668 (9)): the arrays' view of a group that holds a match
  array is the match array, whose elements are strings, and these arrays'
  elements are not; viewing them as the match array threw a `TypeError`.
- Fix: a view of such a group that holds every array of it (the match array
  and the others read alike, as `unknown[]` at the union of the elements),
  or a run-time test that tells a match array from another array, which the
  contract at the pin has none of.
- Owner: INT-098 (the audit of every form the full lowering produces).

## I-564 — A record of an element's name past 64 beside arrays or byte arrays

- Program (INT-120's rust fix check, round 2, 2026-12-04; refused at the
  base the same way): `function w(x: Uint8Array | { 0: number; 64: number
  }): void { x[0] = 7; }`, refused as "the element `x[0]` of a union of
  types".
- TypeScript: accepts it. JavaScript: writes the element of the byte
  array, the tuple (a `[number, …]` of 65 elements is a value of the
  record) or the object.
- Ours: refused (D-668 (10)): whether a tuple may be the record is asked
  of a tuple of `any` as long as its greatest element's name, which the
  lowering builds only up to 64 elements, so that a numeral in the source
  costs no tuple of its length. Beside no array or byte array
  (`string | { 0: string; 64: string }`, also with a record an array may
  be, `| { [k: number]: number }`) nothing is joined and every record is
  read by name, as at the base: an array held at such a record is the
  base's I-299 class.
- Fix: decide the question without the tuple: TypeScript's assignability
  of `any[]` to the record without its element-named members, and of `any`
  to each of those members' types (a relation the checker would have to
  answer, not the lowering), or a cheaper criterion of the checker's.
- Owner: INT-098 (the audit of every form the full lowering produces).

## I-562 — A byte array held at a record type alone is read and written as the record

- Programs (INT-120's behavior review, round 1, 2026-12-03; the base the
  same, I-299's class for byte arrays, where no union calls for a test):
  `function f(o: { [n: number]: number }, i: number): number { const { [i]:
  c = 9 } = o; return c; }` of a `new Uint8Array([4])`, and `function w(x:
  { [k: number]: unknown }, i: number): void { x[i] = "a"; }` of a byte
  array.
- TypeScript: accepts both (a `Uint8Array` is a value of the record).
  JavaScript: `4`; the byte becomes `0` (ToNumber of `"a"`).
- Ours: the back end stops: "TypeError: property receiver must be an
  object" (the pattern's `in` test), and "Uint8Array element:
  boxed-number payload …".
- Fix: a value of a record type that a byte array or an array is, read
  or written alone, told apart as in a union (`keyed`'s families,
  `join_built_in_values`, D-668 (2)), not by name only.
- Owner: INT-098.
## I-565 — The differential fuzz counts the refusal of code no value reaches as a failure

- Program (found by INT-078's long seed, 2026-12-04, `CAUSES_FUZZ=6000
  CAUSES_FUZZ_SEED=79` in `crates/submilli-tsc-contract-parity`; the base
  `9a892e247` gives the same refusal): a generated function whose `catch`
  reads `if (typeof z === "string") { … z.length … }` of a `let z: string
  | number = 0` that nothing assigns again.
- TypeScript: accepts it, `z` narrowed to `never` there (no value reaches
  the read: JavaScript's `typeof z` is `"number"`).
- Ours: STC0025 "a member of a value of type `never`" (row `not-lowered`,
  whose note tells the author to remove code no value reaches); the fuzz
  test fails on any refusal ("1 refused"), so a long seed can fail where
  the lowering is right.
- Fix: the generator writes no test of a variable no assignment it made
  reaches at another type, or the harness counts a `never` refusal at a
  place no value reaches (node's run never reaches it) apart from the
  failures.
- Owner: HRD-001 (fuzzing).

## I-566 — An object rest of a mapped type over `this` keeps the class's methods

- Programs (found by INT-078's behavior review, round 1, 2026-12-04; the
  base `9a892e247` the same: pattern rests are no part of INT-078):
  `class P { v = 1; m(): number { return 2; } c(): number { const { v,
  ...rest }: Pick<this, "v" | "m"> = this; return rest.m(); } }`,
  `new P().c()`; and `const s: Readonly<this> = this; const { ...rest } =
  s; return rest.m();`.
- TypeScript: accepts both. JavaScript: `TypeError: rest.m is not a
  function` (the rest copies the instance's own fields only).
- Ours: lowered by the type's names; upstream's back end gives `2`.
- Row `this-mapped-rest` (`Proposed`): the rest's form of O-162's
  unsoundness, for the operator to decide.
- Owner: PRF-009 (spreads and rests of class instances). The operator
  decided the row on 2026-12-04: rejected (O-181, D-677).

## I-567 — O-161 rejects a read through `super` that a test after the write narrowed soundly

- Program (found by INT-078's behavior review, round 2, 2026-12-04):
  `class B { static s: number | string = "a"; } class C extends B {
  static f(): number { super.s = 5; if (typeof super.s === "number") {
  const v: number = super.s; return v; } return 0; } }`.
- TypeScript: accepts it, the inner read narrowed to `number` (by the
  write and the test). JavaScript: `0` (the base's `"a"` fails the test);
  where the base's `s` is a number, the inner read is one.
- Ours: two STC0037 errors of O-161, at the test's operand (right: it is
  narrowed by the write alone) and at the inner read. The second is a
  cascade of the one root: the inner read is sound where the test reads
  the base's value for every member the write left out. It is not where a
  test keeps more than the write's type (`typeof super.s !== "string"`
  over `number | string | boolean` keeps `boolean`, which the checker's
  narrowing to `number` drops), so the rule cannot stop at every test: it
  needs the type the tests alone give the read, a flow query of the
  reference that ignores the writes through `super`, which the checker
  has no form of.
- Owner: PRF-008 (the class rows): report only the first read a write
  narrows on each path, or compute the tests-alone type, when the class
  rules are revisited; the program is repaired by the first error's help
  either way.


## I-568 — Nested `try` … `finally` blocks cost the checker twice per level

- Program (found by INT-078's rust review, round 3, 2026-12-04; the base
  `9a892e247` the same): `function main(): number { let x = 0; try {
  try { … x = 1; … } finally { x++; } } finally { x++; } return x; }`,
  n levels deep.
- TypeScript: accepts it.
- Ours: `submilli-tsc check` (the checker alone) takes 0.05 s at 16
  levels, 0.11 s at 18, 0.46 s at 20 (about twice per level); 24 levels
  take 7.6 s through `TscFrontEnd`, and 500 do not end in 120 s. The cost
  is the flow analysis of the reads of `x` through the reduce labels of
  the `finally` blocks (each `finally`'s label is walked once per exit it
  joins); whether the pin's Go source shares it is to be measured.
- Owner: SAF-011 (flow analysis bounded): measure the pin's cost on the
  same input, then cache or bound the walk as the pin does.

## I-569 — The lowering's copies of `new this(…)` on a chain of generic classes cost the cube of its length

- Program (found by INT-078's rust review, round 4, 2026-12-04; the base
  `9a892e247` the same): `class C0<T> { constructor(x: T, y: string) {}
  static m0(): C0<number> { return new this(1, "a"); } }` and 599 classes
  `class Ci<T> extends C(i-1)<T> { static mi(): Ci<number> { return new
  this(1, "a"); } }`.
- TypeScript: accepts it.
- Ours: lowers, in 9.9 s at the base and 10.4 s with INT-078 (600
  classes): each class's copy of each static member above it walks the
  class's chain of bases to the member's class (`instance_of_class`), so
  n classes make about n³/6 steps and as many instantiations. INT-078's
  rule (O-160) walks each class's chain once (`this_construct::Instances`);
  the lowering's copies still walk per copy. Below a constructor of
  overloads (compared by its implementation since INT-078), each copy
  also instantiates the implementation through the chain's mappers
  (`this_construct::instantiated_as`) and searches the overloads' class's
  members for the implementation, which the rule records per signature
  and per class and the lowering's copies do not (its rust reviews,
  rounds 6 and 8).
- Owner: HRD-002 (D-204: work in the lowering that grows faster than the
  source but ends is no finding until then): share the per-class record
  with the lowering's copies.

## I-570 — A spread of a value of a type parameter whose constraint is a mapped type over `this` keeps the class's methods

- Program (found by INT-078's rust review, round 4, 2026-12-04; the base
  `9a892e247` the same): `class C { x = 1; m(): number { return 2; }
  f<T extends Pick<this, "m">>(t: T): number { const o = { ...t };
  return o.m(); } }`, `new C().f(new C())`.
- TypeScript: accepts it. JavaScript: `TypeError: o.m is not a function`
  (the spread copies the instance's own fields only).
- Ours: lowers; upstream's back end gives `2`. O-162's rule takes a
  spread of a mapped type over `this`, not of a type parameter whose
  constraint is one; row `generic-instance-spread` (`Proposed`) takes a
  type parameter whose constraint holds a class's instance, of which
  this is a form.
- Owner: PRF-009, with row `generic-instance-spread`'s decision (its
  rule should take a constraint that is a mapped type over `this` that
  keeps a method, by O-162's criterion). The operator extended O-168 so
  on 2026-12-04 (D-677).

## I-571 — A spread of an object type whose property the instance's method is assignable to keeps the method

- Program (found by INT-078's rust review, round 7, 2026-12-04; the base
  `9a892e247` the same): `interface Box<T> {}` and `class P { v = 1; m():
  number { return 2; } c(): number { const s: { [K in "m"]: Box<this> } =
  this; const r = { ...s }; const k = Object.keys(r).length; const u =
  (r.m as unknown) === undefined ? 10 : 20; return k + u; } }`, `new
  P().c()`.
- TypeScript: accepts it. JavaScript: `11` (the spread copies the
  instance's own fields only; `r.m` is `undefined`, typed `Box<this>`).
- Ours: lowers; upstream's back end gives `21`. O-162 takes a property
  that holds the member's own type (a mapping of it), and O-169 a value
  held at an interface that declares a method; a property of a type the
  member is merely assignable to (`Box<this>`, `{}`) is neither's. Row
  `object-instance-spread` (`Proposed`).
- Owner: PRF-009, with O-169's rule. The operator decided the row on
  2026-12-04: rejected (O-182, D-677).

## I-572 — A class extending the prelude's `Array` would reach the length form through `super(n)` and its inherited constructor

- Program (found by INT-122, 2026-12-04): `class A extends Array<number> {
  constructor(n: number) { super(n); } }`, and `class B extends
  Array<number> {}` with `new B(3)`.
- TypeScript (with its `lib.d.ts`): accepts both. JavaScript: `new A(3)`
  and `new B(3)` are arrays of 3 holes, as `new Array(3)` is.
- Ours: the pin's TS2507 at the base today (the prelude's
  `ArrayConstructor` has no construct signature, I-560), and the lowering
  refuses a class that extends a built-in the global scope declares as no
  class (the operator's decision on CD-025, owner EXT-001), so neither
  runs. Rule `array_rules` (STC0040, O-180) reads a `new` or a call whose
  callee the checker types as the `ArrayConstructor`: the checker records
  no type of a `super` callee, and `new B(3)`'s callee is `typeof B`, so
  neither is its finding once TypeScript checks them.
- Owner: EXT-001, when it takes a class that extends a built-in: the rule
  then reads `super(…)` of a class whose base constructor type is the
  `ArrayConstructor`, and a `new` of a class whose constructor is its
  base's (none of its own up the chain to the `Array` base).

## I-573 — The length form through a value of another type, and the uses of its `any[]`, once the prelude declares the signatures

- Found by INT-122's behavior review, round 1 (2026-12-04), with
  TypeScript's `ArrayConstructor` signatures merged into the prelude's
  (`new (arrayLength?: number): any[]`, `new <T>(arrayLength: number):
  T[]`, `new <T>(...items: T[]): T[]` and the call signatures, as
  SUB-2628 brings them; I-560).
- (a) Programs: `interface MyA extends ArrayConstructor { tag?: number }
  const B: MyA = Array; new B(n)`; `const C: new (n: number) => number[]
  = Array; new C(3)`; `function g(f: (n: number) => unknown) { return
  f(3); } g(Array)`; `each([3], Array)` of a `(x: number) => void`
  callback; `{ make: Array }` at a `make: (n: number) => unknown[]`.
  TypeScript accepts each; JavaScript makes an array of holes. Rule
  `array_rules` (STC0040, O-180) reads a callee the checker types as the
  `ArrayConstructor` itself (or a union's or intersection's member, a
  type variable's constraint), so none is its finding. Today each is the
  pin's TS2351, TS2322 or TS2345 (no signature); after the re-pin each is
  a planned refusal of the lowering: the construct signature an interface
  inherits (row `construct-signatures`, PRF-001), or "a value of the type
  `ArrayConstructor` used as `(n: number) => unknown`" (a value of
  generic call signatures at a slot of plain ones, INT-047's defence in
  `lowering::generic_values`). So nothing runs.
- Owner: EXT-001 (the construct signature's contract form with the
  feature `class-values`; PRF-001 gates the written forms, PRF-013 the
  forms only the checker tells) and INT-047, whichever lifts its refusal
  first: the
  length form is then rejected where an `ArrayConstructor` value reaches
  a construct or call signature that takes it (the conversion), or by the
  call's resolved signature when its declaration is one of the
  `ArrayConstructor`'s own.
- (b) Program: `function main(): number { const n: number = 3; const a =
  new Array(n); a.push(1); return a.length; }`. After the re-pin
  TypeScript types `new Array(n)` `any[]`; the rule's error is at the
  call, and the lowering adds "this compiler cannot lower the type
  `any[]` … yet" at `a.push(1)` (one root error is the target; the repair
  removes the `any`). Today the pin's TS2351 types the call as its error,
  which the lowering covers, so nothing shows.
- Owner: the re-pin that brings SUB-2628 (I-560's owner, INT-098): the
  rule's finding is then an error root of the covering walk (the call's
  result as the error's).

## I-574 — A field that narrows to an object type the back end has no structural test of is not checked by its members

- Programs (INT-121, D-681): a field a subclass redeclares at a narrower
  object type whose members name a type the back end does not test where a
  type holds it (an intersection, a mapped type, a template-literal type):
  `class B { v: { a: number & { brand: true } } | number = 0; } class N
  extends B { v: { a: number & { brand: true } } = { a: … }; }`.
- The operator's O-163: the read tests the value against the field's type
  and throws a `TypeError` naming the field where it is not one.
- Upstream's front end writes `FieldNarrowingTest::Interface` of the object
  type's members there (`interface_narrowing_test`, with its primitive and
  collection carriers); ours takes the steps after it (`Substituted` where
  the type names a type parameter, `NonNull` where only presence is
  removed, else no check: a value of another object shape reads
  unchecked).
- Owner: INT-131 (D-729, was INT-071; the run-time test of a value's interface): write the
  members' test as upstream does, once the interface test's carriers are
  the fork's, and the validator's `Interface` clause with it.

## I-575 — Upstream note: a static field written before its initializer throws at the back end's guard

- Programs (I-423, found by INT-074; INT-121): `class S { static a: number
  = S.put(); static b: number = 1; static put(): number { S.b = 5; return
  0; } }`, `S.b`; over a base's field, `class B { static k: number = 40; }
  class D extends B { static e: number = (D.put(), 0); static override k:
  number = 5; static put(): void { D.k = 3; } }`, `B.k + D.k`; the same
  through `super` (`static early(): void { super.k = 3; }`, JavaScript's
  write defines `D`'s own property over `B`'s field: `e|5|40` of the
  guard-to-test audit's program, INT-121 round 3).
- JavaScript: the write defines the class's property, the initializer then
  writes its value: `1`; `40 + 5`, `45` (and `D.k` is `3` between).
- The back end (at the contract pin): `ReferenceError: Cannot access 'S'
  before initialization`: the write is an `AssignGlobal` of the field's
  global before its declaring statement, which `codegen/init_guard.rs`
  guards as a read (every non-declaring `AssignGlobal` checks the flag).
  The tree is the program's.
- Proposed fix (a runtime change): a write of a static field's global (one
  a class's static field declares, `Class.field`) before its declaring
  statement sets the flag and stores the value, as JavaScript's `[[Set]]`
  defines the property; a `let`'s or a `const`'s write keeps the throw
  (JavaScript's TDZ).
- Upstream issue: SUB-2631 (filed 2026-12-05); row
  `static-field-early-write` (runtime); tree-level tests
  `crates/submilli-tsc/tests/lowering_field_checks.rs`
  (a_static_written_before_its_initializer_lowers). The parity script
  (`// result: 1` of the first program) and its ledger entry (the failure
  above) wait for the issue's id (D-219).

## I-576 — Upstream note: an instance field read before its initializer gives the slot's default

- Programs (row `instance-field-early-read`, O-165, I-323; INT-121): `class
  A { a: number = this.m(); m(): number { return 1; } } class B extends A {
  b: number = 10; m(): number { return 2 + (this.b ?? 100); } }`, `new
  B().a`; the same of a `b: string` (`String(this.b)`) and of a class's
  instance `b: P = new P()` (`this.b.p`).
- The operator's O-165 (D-450): the read throws; JavaScript reads
  `undefined` (`102`).
- The back end (at the contract pin): the slot's default: `NaN`,
  `<undefined>`, `TypeError: type mismatch: expected P, got undefined`.
  The tree is the program's (a `FieldAccess` of `this`).
- Proposed fix (a runtime change): an instance's field slot knows whether
  its initializer (or, of a field redeclared without one, its constructor's
  assignment) has run; a read before throws `ReferenceError` naming the
  field (as the static's guard names its class), and `"b" in this`,
  `Object.keys(this)` and spreads leave such a field out, JavaScript's
  answer in a base's constructor (I-323's variant).
- Upstream issue: SUB-2632 (filed 2026-12-05); row `instance-field-early-read-default`
  (runtime); tree-level tests `lowering_field_checks.rs`
  (an_instance_field_read_before_its_initializer_lowers). The parity
  scripts (`// throws: ReferenceError` of each program) and their ledger
  entries (the defaults above) wait for the issue's id (D-219).
- Private names (INT-130's guard audit and behavior review, round 1,
  2026-12-07): `class Late extends Base { #z: number = 2; accessor x = 3;
  #m(): number { return 7; } override probe(): boolean[] { … } }` whose
  `probe`, which the base's constructor calls, tests `#z in this`, reads
  and writes `this.#z`, calls `this.#m()` and reads and writes `this.x`.
  JavaScript installs `Late`'s private names after `super()` returns:
  `false`, then a `TypeError` for each. The back end gives `true` (the
  contract's `InstanceOf` of the declaring class, which the instance
  already passes) and reads, writes and calls the slots. The tree is the
  contract's form (`TypedClassDecl`'s brand check); the proposed fix
  extends to it: the slot's state decides the access (a `TypeError`,
  JavaScript's own here) and the brand check. Upstream issue SUB-2618 (a
  private field read early, filed with SUB-2503's review; comment
  2026-12-07 with these forms; SUB-2632 has one too); parity
  `939_private_names_before_their_class_installs_them.ts` with its ledger
  entry (checks 1 to 6 fail).
- The same class's own field (INT-130's behavior review, round 2,
  2026-12-07): `class A { early: boolean = #b in this; #b = 1; late:
  boolean = #b in this; }` (TypeScript reports nothing; TS2729 is of
  reads). JavaScript: `false true`; the back end `true true` (the
  contract's `InstanceOf`). The same fix: the slot's state decides the
  brand check. SUB-2618 (comment 2026-12-07); parity
  `944_brand_check_before_the_field_is_defined.ts` with its ledger entry.

## I-577 — A static copy's write of a value a narrower redeclared static excludes is refused

- Program (INT-069, D-435; recorded by INT-121): `class B { static s:
  string = "b"; static put(): void { this.s = "z"; } } class D extends B {
  static s: "d" = "d"; }`, `D.put()`, and the same through `super`.
- TypeScript: accepts it. The operator's O-163 keeps such a program,
  checking the read (D-450).
- Ours: STC0025 ("the static `s`, which the class `D` redeclares at a
  narrower type than `B.s`, written through `this` of a static member run
  on it"): the static's global holds the field's narrower type, where an
  instance's one slot holds the widest declaration's and its reads are
  checked (D-681).
- Owner: PRF-008 (the class rows): a static redeclared at a narrower type
  whose global holds the widest type, its reads through the class checked
  at the field's (the static form of O-163's check).

## I-578 — A field that narrows to a type the back end does not tell from the inherited one is read unchecked

- Programs (INT-121's behavior review, round 1): a field a subclass
  redeclares at a type the lowering writes as the inherited field's own
  (`class B { v: string = "b"; } class N extends B { v: \`a${string}\` =
  "ab"; }`; `v: bigint` over `v: 1n | 2n`'s inverse, `class B { v: bigint
  = 0n; } class N extends B { v: 1n | 2n = 1n; }`; a brand, `class B { v:
  string = "b"; } class N extends B { v: string & { readonly brand: true }
  = … }`), with code that sees the base's declaration writing a value the
  subclass's type excludes (`this.v = "zz"` in a method of `B`).
- The operator's O-163: the read tests the value against the subclass's
  type and throws a `TypeError` naming the field.
- Ours (INT-121, D-681): no check: the field's `Shape` would be the
  inherited field's lowered type (`String`, `BigInt`), which tells no
  value apart, so `field_checks` writes none and the read gives the value
  (JavaScript's result, typed at the narrower type). Upstream's front end
  writes no check there either (its `narrowing_test` reads the same lowered
  types).
- The same of a field narrowed to the non-primitive `object` (`class B {
  v: unknown = 0; put(x: unknown): void { this.v = x; } } class N extends
  B { v: object = {}; }`, `n.put(5); n.v` reads `5` typed `object`; over
  `object | number` no check either): no test tells a non-primitive apart
  (upstream's `field_runtime_type_is_testable` the same; INT-121's
  behavior review, round 2).
- Owner: INT-131 (D-729, was INT-071; the run-time tests of a value's type): a test of a
  template-literal type (its pattern), of a bigint literal (its value) and
  of the non-primitive type (`typeof` of an object or a function),
  by the instance form's criterion (upstream's `field_runtime_type_is_testable`,
  `runtime_tests::is_held_testable`, which takes neither). The static form
  (I-422's getter) judges by `casts::untested_part` instead, which takes a
  template-literal and a bigint-literal target: its check of a
  template-literal static runs as O-163 means; of a bigint literal the
  checked cast fails at the back end (I-305, parity 852). A brand is a part no run-time test tells (a type-only
  refinement): its check needs the operator's word on O-163 there (a
  refusal of such a redeclaration is a new rejection, rule 4), recorded
  for the operator with the INT-131 work (D-729).

## I-579 — Upstream note: an object spread of an instance copies a narrowed field without its check

- Program (INT-121's behavior review, round 1): `class B { v: string |
  null = "b"; clear(): void { this.v = null; } } class N extends B { v:
  string = "n"; }`, `const n = new N(); n.clear(); const o = { ...n };
  o.v === null`.
- The operator's O-163 (D-450): the read of the field tests the value and
  throws a `TypeError` naming the field; a spread reads each own
  enumerable property, so it throws there. JavaScript (no check): `true`.
- The back end (at the contract pin): `true` (the spread copies the slot;
  the field's `FieldNarrowingCheck` is tested at a `FieldAccess` alone).
  The tree is the program's: an `ObjectLiteral` of a `Spread` of `n`, the
  field carrying its check on the class (`lowering/field_checks.rs`).
- Proposed fix (a runtime change): a spread of a class's instance (and any
  other read of its fields by name, `Object.values`, `JSON.stringify`)
  tests each field's `FieldNarrowingCheck` as a `FieldAccess` does.
- Upstream issue: SUB-2633 (filed 2026-12-05); row
  `field-narrowing-spread` (runtime). The parity script (`// throws:
  TypeError` of the program) and its ledger entry (`true`) wait for the
  issue's id (D-219).

## I-580 — An early static write over a base's setter-only accessor writes the field's global

- Program (INT-121's rust review, round 1): `let log = ""; class B {
  static set s(v: number) { log += "s" + v; } } class D extends B { static
  first: number = (D.write(3), 1); static s: number = 5; static write(v:
  number): void { D.s = v; } }`, `log + ":" + D.s`.
- JavaScript: `D.s = 3` before `D`'s field is defined runs `B`'s setter
  (`s3`), then the initializer defines `D.s` (`5`): `s3:5`.
- Ours: the field keeps its global (the own property over an inherited
  accessor, I-423's form, D-683, needs the accessor's getter, which its
  reads before the field is present take, row `setter-only-read`), so the
  write is an `AssignGlobal` before its declaration, which the back end
  guards: `ReferenceError: Cannot access 'D' before initialization`. Even
  with I-575's fix (the flag set and the value stored) the setter would
  not run: the tree is not the program's.
- Owner: PRF-008 (the class rows): an own property over a setter-only
  accessor whose setter runs the inherited setter until present, and
  whose getter before that reads what row `setter-only-read` decides.

## I-581 — A narrowed static read before its initializer, of a type no cast tests, throws at the back end's guard

- Program (INT-121's behavior review, round 2): `class B { static s: (()
  => number) | number = () => 1; } class D extends B { static x: number =
  D.k(); static s: () => number = () => 2; static k(): number { const f =
  D.s; return f(); } }`, `D.x * 10 + D.s()`; the same of `static s:
  Runner` (an interface of a method) over `Runner | number`.
- JavaScript: `D.s` before `D`'s initializer reads `B`'s static (a value
  of the field's type here): `12`. The operator's O-163: the inherited
  value checked at the field's type, a `TypeError` naming the field where
  it is not one of it.
- Ours (INT-121, D-682): the own property whose getter checks the
  inherited value is made only where a cast tests the field's type
  (`static_shadows::reads_as_field`, `casts::untested_part`); a function
  type or an interface of methods is none, so the field keeps its global
  and the early read throws `ReferenceError: Cannot access 'D' before
  initialization` (as at the base).
- Owner: INT-131 (D-729, was INT-071; the run-time tests of a value's type): once a function
  or an interface value is tested, `reads_as_field` takes these fields
  and the getter checks them.

## I-582 — A field of a host call's result returned in a `try` gives a module that does not load

- Program (found by INT-091 while writing parity `860_*.ts`, 2026-12-04;
  the base at `a9c910fb` has it): `import { ask } from "submilli:human";
  function main(): string { try { return ask({ text: "q?", answer:
  "text" }).answeredBy; } catch (e) { return "c"; } }`, and `….answer`
  of the same call.
- JavaScript: the harness's host reaches no person, so `ask` throws
  `NoAnswerError` and `main` gives `"c"`.
- Ours: the back end's module does not load (`type mismatch: expected
  (ref $type), found (ref null $type)`). The call bound to a local first
  (`const a = ask(…); return a.answer;`) runs, and so does a field of a
  script function's result returned in a `try`.
- Not decided whose (the tree of a field read of an extern call's result
  in a `try`'s `return`, or the back end's codegen of it): the owner
  decides and records it as D-190 says (an upstream note, a Linear
  issue, a `runtime` row and a ledger entry where the tree is valid).
- Owner: INT-123 (the next re-pin, which re-runs the parity crate and
  the host packages' calls).
- Decided by INT-123 at `4df3e80e` (D-708): **upstream's defect**, and
  no `try` is needed. Any field read off the call itself fails so
  (`return ask(…).answer;`, a `const s: string = ask(…).answer`, an
  argument `console.log(ask(…).answer)`, in `f()` called from a `try`);
  bound to a local first it runs. `ask`'s declaration types its result
  by a bare reference to the alias `Answer` (`Type::AliasRef`, a union
  of `ChoiceAnswer` and `TextAnswer`), and the call keeps the
  declaration's form as its type (D-200, round 4): the back end keeps
  such a value as a reference of no shape. Writing the checker's form
  instead (`Type::Alias` with its body, upstream's own front end's)
  makes this program run but breaks `kit.aka` of an alias of `string`
  (`tests/callers.rs`, `a_declaration_by_an_alias_reference_compiles_and_loads`:
  "expected (ref null $type), found (ref $type)"), so the tree is right
  and the back end's `FieldAccess` of a receiver so typed is wrong: the
  field read of SUB-2273's class (fixed at `b13b1727` for a method call
  and an operator, not for a field).
- Proposed fix (a runtime change): codegen's `FieldAccess` casts a
  receiver of a bare alias reference's representation to the alias's
  body (as SUB-2273 did for a method's receiver and an operand).
- Upstream issue: SUB-2634 (filed 2026-12-05). Records: row
  `alias-reference-field` (§12); a tree-level test
  (`crates/submilli-tsc/tests/lowering_calls_and_chains.rs`,
  `a_field_of_a_host_calls_result_is_read_off_the_call`). The parity
  script and its ledger entry wait for the issue's id (D-219):
  `870_host_call_field_read.ts` with `// result: c` and the program
  above (`try { return ask({ text: "q?", answer: "text" }).answer; }
  catch (e) { return "c"; }`), entry `870_host_call_field_read.ts
  SUB-<n> load type mismatch: expected (ref $type), found (ref null
  $type)`.

## I-583 — An element of a union of a type parameter's value and a tuple fails internally

- Program (found by INT-091's behavior review, round 1, 2026-12-05; the
  base at `5b97fb42` has it): `function f<U extends string[]>(t: U |
  [number, string]): string { return String(t[1]); }` with `f<["a",
  "b"]>(["a", "b"])`, and the write `t[1] = "z"` of the same receiver.
- TypeScript: accepted. JavaScript: `"b"` (the write, `"z"`).
- Ours: an internal failure ("the typed AST is invalid: an element read
  of a value no element is read of"): the read is written by index of the
  union of the tuple and `U`, which the validator's `indexing` reads in
  neither way (a type parameter's value is read by name, the tuple by
  index). The union of two variadic tuples (`[number, ...U] | [string,
  ...V]`) and an intersection of one with an object lower since INT-091's
  fix (both generic through their tuples alone, read by index).
- Owner: INT-131 (D-729, was INT-071; the family of I-187: a view of such a union's type
  parameter as its bound, which reads by index, the validator admits, or
  the run-time test of a value's interface that tells the members apart);
  until then the read should be refused, not fail.

## I-584 — A call that leaves out a rest tuple's leading `void` elements is refused

- Program (found by INT-091's behavior review, round 1, 2026-12-05; the
  base has the fixed form): `function f<U extends unknown[]>(...args:
  [void, ...U]): number { return args.length; }` called `f()`, and `g()`
  of a `g(...args: [void, number?])`.
- TypeScript: accepted (`getMinArgumentCount` without
  `VOID_IS_NON_OPTIONAL` counts a parameter that accepts `void` at the
  end of the required ones as optional). JavaScript: `0`.
- Ours: STC0025 "a `CallExpression`" (the arity check, `spreads`'
  `rest_arity`, counts the tuple's required elements, `void` among them,
  as the contract's tuple does).
- Owner: INT-098 (the audit of the full lowering's refusals): the call
  packs only the written arguments (JavaScript's `args` is `[]`, not
  `[undefined]`), so the rest's tuple is read with its leading `void`
  elements optional, as TypeScript's arity reads them (`[void?, ...U]`,
  which the contract's tuple writes: an optional prefix before its
  variadic element); a decision of its own, recorded where it is built.

## I-585 — A caller's package declaration with a constrained `infer` publishes nothing

- Program (found by INT-091's behavior review, round 2, 2026-12-05): a
  caller's `PackageDeclaration` whose alias holds a `Conditional` with an
  `infer_constraints` entry (`type First<T> = T extends (infer N extends
  string)[] ? N : never`), imported by a script.
- TypeScript: the declaration means `infer N extends string`; the script
  compiles.
- Ours: the renderer's `CompilerFailure::Internal` "render: a constrained
  `infer` name (INT-079)" (test
  `a_constrained_infer_name_of_a_package_is_an_internal_failure_until_int_079`,
  `crates/submilli-tsc/tests/global_scope.rs`): nothing is published, the
  constraint is never dropped silently.
- Owner: INT-079, whose acceptance renders `infer N extends C` in a
  package's declaration (CD-031); it replaces the failure with the
  rendering.

## I-586 — A method's, a call signature's or a constructor's variadic rest at an array is refused

- Program (found by INT-091's behavior review, round 2, 2026-12-05):
  `class C { m<A extends unknown[]>(...a: [string, ...A]): number {
  return a.length; } }` called `new C().m("b", ...xs)` of an `xs:
  number[]`, or `new C().m<number[]>("a", 1)`; the same of an
  interface's method, of an interface's call signature `<A extends
  unknown[]>(...a: [string, ...A]): number`, and of a generic class's
  `constructor(...a: [string, ...U])` at `new K("a", ...xs)`.
- TypeScript: accepted. JavaScript: `3` (`42`, `3` for the others).
- Ours: STC0025 "the type `[string, ...number[]]`" with row
  `tuple-rest`'s note: these calls bind their arguments at the resolved
  signature (`bind_arguments` with no held arguments, `rest_packing` of
  the instance's rest, which is a tuple of a rest element), where a call
  of a function (or a static method) packs them as its own rest does
  (D-693's call rule: `f<number[]>("a", 1, 2)` runs).
- Owner: INT-126 (pack such a call's arguments by the declaration's
  variadic tuple, as a function's call does).

## I-587 — A spread of a variadic tuple into fixed parameters and a rest is refused

- Program (found by INT-091's behavior review, round 2, 2026-12-05):
  `function apply<A extends unknown[]>(fn: (s: string, ...rest: A) =>
  number, ...args: [string, ...A]): number { return fn(...args); }`.
- TypeScript: accepted (the tuple's fixed element fills `s`, its
  variadic element `rest`). JavaScript: `fn` gets the arguments one by
  one.
- Ours: STC0025 "a call that packs its arguments into `A`" (the defence
  of `bind_packing` for a rest parameter of a type parameter's type),
  with a note naming INT-126 since round 2.
- Owner: INT-126 (the split of the spread tuple: its fixed elements as
  the fixed arguments, the rest its `slice`).

## I-588 — An operator over an operand the checker's error made `any` is refused beside the error

- Program (found by INT-091's rust review, round 3, 2026-12-05; the base
  has it): `function f(b: number | boolean): number { const n = 1; return
  1 + b + n + n; }`.
- TypeScript: TS2365 at `1 + b` ("Operator '+' cannot be applied to
  types 'number' and 'number | boolean'").
- Ours: TS2365, and the lowering's own STC0025 "the operator `+` on
  `any` and `1`" at the outer `+`, which the error's cover should take
  (INT-026: a program with errors has the checker's diagnostics alone
  where they cause the refusal).
- Owner: INT-098 (the audit of the full lowering's refusals: an error
  root's cover over the operators it makes `any`).


## I-589 — A parameter passed inside a nested instance of a variadic alias is refused at a tuple of fixed elements

- Program (found by INT-091's rust review, round 4, 2026-12-05): `type
  W<U extends unknown[]> = [0, ...U]; function f<U extends unknown[]>(t:
  W<W<U>>): number { return t.length; }` called `f<[]>([0, 0])`.
- TypeScript: accepted. JavaScript: `2`.
- Ours: STC0025 "the type argument `[]` for `U`" with row `tuple-rest`'s
  part note: the outer `W` is passed `W<U>`, a reference that names `U`
  as a part, so `U`'s use counts whatever its argument (D-698, fail-safe).
  A tuple that spreads the parameter whole (`T1<[boolean, ...A]>`) passes
  it by shape since round 4; an instance of a declaration that does so is
  not read that way yet.
- Owner: INT-126 (read a pass of a declaration's instance by the
  parameter's shape where that declaration spreads its own parameter
  whole).

## I-590 — A class instance at a tuple that spreads a type parameter is refused by the generic-value rule

- Program (found by INT-091's rust review, round 5, 2026-12-05): `class
  Box<U extends unknown[]> { m(...a: [string, ...U]): number { return
  a.length; } } function g<V extends unknown[]>(b: Box<[number, ...V]>):
  number { return 1; }` called `g<[boolean]>(new Box<[number,
  boolean]>())`.
- TypeScript: accepted. JavaScript: `1`.
- Ours: STC0036 at the argument: "the generic function type `<U>(callback:
  (arg0: unknown, arg1: number, arg2: unknown[]) => U[]) => U[]` is used
  as the generic function type `<U>(callback: (arg0: number | boolean,
  …) => U[]) => U[]`, whose type parameters differ by position" (the
  tuple's `flatMap`, compared through the class's instance). The same
  flow lowers where `Box` holds the parameter as a field, or for a bare
  tuple.
- Owner: INT-126 (the variadic tuple's members compared through a class
  instance by the generic-value rule, `generic_conversions.rs`).

## I-591 — A spread of a union of tuples into a type parameter's rest fails internally

- Program (found by INT-091's rust review, round 5, 2026-12-05; the base
  has it): `function ap<A extends unknown[]>(...a: A): number { return
  a.length; } type U = [0] | [1]; function main(): string { const x = [0]
  as U; return String(ap<U>(...x)); }`, and the inferred `ap(...x)`.
- TypeScript: accepted. JavaScript: `1`.
- Ours: "internal compiler failure during Infer: lowering: the typed AST
  is invalid: a generic call's rest argument is no packed array" (the
  validator rejects the tree; nothing is published). Since INT-091 a call
  that also passes a `(...a: [string, ...A]) => number` callback reaches
  it too (the base refused that program for its variadic type).
- Owner: INT-126 (a spread into a rest of a type parameter's type: pack a
  union of tuples' spread as the rest's array, or refuse it).

## I-592 — Two `Temporal` objects of one value are `===`

- Program (found by INT-123's behavior review, round 1, 2026-12-05):
  `const a = Temporal.PlainDate.from("2020-01-01"); const b =
  Temporal.PlainDate.from("2020-01-01"); const c =
  Temporal.Duration.from({ hours: 1 }); const d =
  Temporal.Duration.from({ hours: 1 }); const u: unknown = a;` and
  `"" + (a === b) + (c === d) + (a !== b) + (u === b)`.
- JavaScript: `falsefalsetruefalse` (`===` of two objects is their
  identity; `equals` compares the values).
- Ours: `truetruefalsetrue`. The tree is TypeScript's meaning: the
  contract's `Eq` of the two values (`BinOp::Eq`, as of two instances of
  a script's class); the pinned back end compares a `Temporal` object by
  its value.
- Proposed fix (a runtime change): codegen's `Eq` and `NotEq` of two
  host-backed `Temporal` values compare the references (as of a class's
  instance), and `equals` stays the comparison by value.
- Upstream issue: SUB-2635 (filed 2026-12-05). Records: row
  `temporal-identity` (§12); a tree-level test
  (`crates/submilli-tsc/tests/lowering_global_scope.rs`,
  `an_identity_test_of_two_temporal_values_is_the_contracts_equality_of_the_objects`).
  The parity script and its ledger entry wait for the issue's id
  (D-219): `872_temporal_identity.ts` with `// result:
  falsefalsetruefalse` and the program above, entry
  `872_temporal_identity.ts SUB-<n> result truetruefalsetrue`.
- Found by probing the library beyond what INT-123 lowers (D-195): no
  sweep of the library.
- O-125 (D-198) keeps `===` on objects and class instances structural for
  now (SUB-2261), and the `Temporal` objects are classes since SUB-2581:
  SUB-2635 asks whether this is O-125's case, linked to SUB-2261.

## I-593 — Upstream note: `x instanceof Object` is TS2359 under the prelude

- Program (found by INT-123's behavior review, round 1, 2026-12-05; the
  base at `8d43902f` has it): `function f(x: unknown): boolean { return
  x instanceof Object; }`.
- TypeScript (with its `lib.es5.d.ts`): accepted, as `ObjectConstructor`
  has `new (value?: any): Object`. JavaScript: `true` of an object.
- Ours (`submilli` mode): TS2359 "The right-hand side of an 'instanceof'
  expression must be either of type 'any', a class, or a type that is
  assignable to the 'Function' interface type": the prelude's
  `ObjectConstructor` declares no construct signature.
- Lowered by INT-071 (D-731, 2026-12-06): the test is the value's
  `typeof` test, the value held once (`typeof v === "object" ? v !== null
  : typeof v === "function"`), which no contract form is needed for; the
  program has the checker's TS2359 alone (parity
  `890_instanceof_object.ts` ran it under a `// @ts-ignore`, which hides
  nothing since PRF-002: the script is removed until INT-098 declares
  the signature, and returns then;
  test `instanceof_object_is_the_values_typeof_test_and_its_error_the_checkers_alone`
  of `crates/submilli-tsc/tests/lowering_host_classes.rs`). A left
  operand of a primitive type (TS2358 as well) stays refused, as every
  `instanceof` of one. Under the prelude the test narrows nothing
  (`const o: object = x` in the branch of an `x: unknown` is TS2322),
  where TypeScript's library narrows the value to `Object`; the branch
  reads the value at its declared type.
- Proposed fix (upstream): the prelude's `ObjectConstructor` declares
  TypeScript's construct signature (`new (value?: any): Object`) or the
  class form the other built-ins have, so the test checks.
- Linear: SUB-2647 (filed 2026-12-06, the Submilli team's `interpreter`
  project). Row `object-constructor-signature` (§11).
- Owner: the re-pin that brings the signature (INT-098 checks the test
  then lowers with no error).

## I-594 — A static field of a caller's package class read fails internally

- Program (found by INT-123's rust review, round 1, 2026-12-05; the base
  at `8d43902f` has it): `import { Foo } from "pkg"; export function
  main(): number { return Foo.sf; }`, where the caller's package `pkg`
  declares the class `Foo` with `static_fields: { sf: number }`.
- TypeScript: accepted. JavaScript: the field's value.
- Ours: an internal failure ("lowering: the typed AST is invalid: a
  global reference names no global of the tree or of the global scope"),
  which publishes nothing: the read is the global of the static member
  (`mangle::static_member`), which the validator finds neither among the
  tree's globals nor in `externals.values`. A static method's call
  (`Foo.s()`) lowers. None of the runtime's own declarations has a
  static field, so no host package reaches it.
- Owner: INT-098 (the audit of the full lowering, which closes its
  internal failures): the read is the global the package's class
  declares (the validator's externals take it), or a planned refusal
  where the contract has no such global of a package.

## I-595 — An interface extending `ReadonlyMap` is rejected by the back end's codegen

- Program (found by INT-123's rust review, round 2, 2026-12-05; the base
  ran it): `interface RM extends ReadonlyMap<string, number> { extra?:
  number } function f(m: RM): number { return m.size + (m.extra ?? 0) +
  (m.get("a") ?? 0) - 1; } function main(): number { const m = new
  Map<string, number>(); m.set("a", 2); return f(m); }`.
- JavaScript: `2`.
- Ours: the tree is published, and the back end's codegen rejects it
  (`Limit { stage: Codegen, message: "type nesting exceeds the compiler
  limit of 512 levels" }`). The interface's base is TypeScript's, the
  prelude's alias `ReadonlyMap<K, V> = Readonly<Map<K, V>>` (written
  `Alias { ty: Readonly(ClassRef Map) }` since SUB-489; at the base
  `Readonly(InterfaceRef Map)`, which ran). `interface RM extends
  Map<string, number>` runs.
- Proposed fix (a runtime change): codegen resolves an interface base of
  a read-only class reference under an alias as it does the class
  reference itself (the loop over the alias's `Readonly` body ends).
- Upstream issue: SUB-2636 (filed 2026-12-05). Records: row
  `readonly-class-base` (§12); a tree-level test
  (`crates/submilli-tsc/tests/lowering_global_scope.rs`,
  `a_script_interface_extending_a_read_only_collection_extends_the_preludes_alias`).
  The parity script and its ledger entry wait for the issue's id
  (D-219): `874_interface_extending_a_read_only_class_view.ts` with `//
  result: 2` and the program above, entry
  `874_interface_extending_a_read_only_class_view.ts SUB-<n> compile
  type nesting exceeds the compiler limit of 512 levels`.

## I-596 — `JSON.stringify` of a `Set` throws

- Program (found by INT-123's behavior review, round 2, 2026-12-05, by
  probing the library beyond what the issue lowers, D-195; the back end
  at `465e9495` has it too): `JSON.stringify(new Set([1]))` and
  `JSON.stringify({ s: new Set([1]) })`.
- JavaScript: `{}` and `{"s":{}}` (a set has no enumerable property of
  its own).
- Ours: the back end throws `TypeError: a `Set` has no JSON
  representation — convert it first…` (upstream's `vtable.rs`). The tree
  is the call of `JSON.stringify` with the value.
- Proposed fix (a runtime change): write a `Set` as JavaScript does
  (`{}`), or decide it with SUB-2271's question of `Map` and
  `Uint8Array`.
- Upstream issue: SUB-2271 (a comment of 2026-12-05 adds the `Set` program; it follows SUB-2271's answer for `Map`). Records: row
  `json-stringify-collections`. The parity script and its ledger entry
  wait for the issue's id (D-219): `875_json_stringify_set.ts` with `//
  result: {}{"s":{}}` and the program above, entry
  `875_json_stringify_set.ts SUB-<n> run TypeError: a `Set` has no JSON
  representation`. No sweep of the library (D-195).

## I-597 — A write by a key of several names off a type parameter's value beside its bound's class is refused

- Program (found while fixing INT-123's behavior fix check, 2026-12-05;
  the base at `8d43902f` fails internally on it, "an element read of a
  value no element is read of"): `class D { size = 1; g = 2; } function
  w<T extends D>(m: T | D, k: "size" | "g"): number { m[k] = 7; return
  m.size + m.g; }` with `w(new D(), "g")`.
- TypeScript: accepted. JavaScript: `8`.
- Ours: STC0025 "the element `m[k]` of a union of types" (`keyed`'s
  `refuse_union_element`). The read by such a key lowers since INT-123
  (`generic_only_through_class_bounds`, parity 877), and so do the write
  off `D | E` and off a lone `T`; the write's route over the union's
  groups takes no class-bounded type parameter yet.
- Owner: INT-098 (the audit of the full lowering's refusals): the write
  by the key's names dispatched by the class, as the read is.

## I-598 — Generic forms over a class's instance beside it, and script interfaces extending a built-in class, are refused

- Programs (found by INT-123's rust review, round 4, 2026-12-05; each
  lowered at the base, where `Map`, `Set` and `RegExp` were interfaces,
  and the script-class form of each was refused at the base too, so a
  base defect the re-pin made reachable):
  - a deferred conditional type beside the class: `type El<X> = X
    extends Set<infer E> ? Set<E> : never; function a<X extends
    Set<number>>(m: El<X> | Set<string>): number { return m.size; }` (and
    over `Map`'s `has`, `RegExp`'s `lastIndex = 2`);
  - `NoInfer<T> | Set<string>` and `(T & {}) | Set<string>` of a `T
    extends Set<number>`, `m.size`;
  - a spread of a bounded value: `function a<T extends Set<number>>(m:
    T): object { return { ...m }; }` (and of `T | Set<string>`, `T |
    RegExp`): "the spread of a value of type `T`";
  - a script interface extending a built-in class: `interface M extends
    Map<string, number> { tag: string }` destructured (`const { size, tag
    } = m`), `M | Set<number>` read by `m.size` and `m["size"]`, an
    `interface I extends RegExp` beside `RegExp` written, and `T extends
    M` beside `Set<string>`;
  - a pattern's computed key of several names off a type parameter's
    value beside its bound's class (found by its fix check): `function
    g<T extends Set<number>>(m: T | Set<string>, k: "size" | "has") {
    const { [k]: v } = m; … }`: "a computed key of the type `"has" |
    "size"` in a pattern of a value of the type `T | Set<string>`"
    (the expression `m[k]` lowers, `generic_only_through_class_bounds`;
    the pattern's route reads no union's groups through a bound);
  - a spread of a generic intersection with a class (found by INT-123's
    rust review, round 5): `function f<T>(m: T & Set<number>) { const o
    = { ...m }; }`, "an object literal of type `T & Set<number>`" (the
    base ran it, `object`);
  - a member of an indexed access beside the class (found by INT-123's
    rust review, round 6): `m.clear()` of `m: O["s"] | Set<string>`, `O
    extends { s: Set<number> }`: "the member `m.clear` of a union of
    types" (`m.size` lowers);
  - a member of an intersection of a script class and a mapped type over
    a built-in class (found by INT-123's rust review, round 10): `class C
    { n = 1; } function f(x: C & Readonly<Set<number>>) { return
    [x.size, x.has(1)]; }` (and `Readonly<Map<…>>`, `Readonly<RegExp>`,
    `Partial<Set<number>>`, and a `const t = this` of a `this` narrowed
    by `x is Readonly<Set<number>>`): "the member `x.size` of an
    intersection with a class's instance" (the base lowered it; `C &
    Readonly<D>` of a script class is refused at the base too).
- TypeScript: accepted. JavaScript: each reads the value's member.
- Ours: STC0025 ("the member `m.size` of a union of types", "the read of
  `size` in a pattern", "the spread of a value of type `T`"). The type
  parameter itself beside its bound's class lowers since INT-123
  (`bound_instance`, D-709); a generic form over it is no type parameter,
  whose view through its constraint the validator does not take yet (a
  first try gave "a cast that is no view of a class's instance its test
  proved"), and a script interface extending a class is no class's
  instance to `class_of_symbol`.
- Owner: INT-098 (the audit of the full lowering's refusals): the
  constraint of a generic form, and an interface extending a class, read
  as the class's instance by the dispatch and the validator alike.

## I-599 — A type parameter of an unresolved bound beside a class is refused beside TS2304

- Program (found by INT-123's rust review, round 4; the base has it):
  `class D { size = 1; } function f<T extends Dd>(m: T | D): number {
  return m.size; }`, `Dd` undeclared (and `Sett<number>`).
- TypeScript: TS2304 "Cannot find name 'Dd'." alone.
- Ours: TS2304 and STC0025 "the member `m.size` of a union of types":
  the checker's error does not cover the read (INT-026's one root).
- Owner: INT-116 (the forms beside an error): a bound of the error type
  covers what reads through it.

## I-600 — An element by a key of several names off a type parameter of an object-type bound beside a built-in class is refused

- Program (found by INT-123's behavior fix check, 2026-12-05): `function
  g<T extends { size: number; has: number }>(m: T | Set<string>, k:
  "size" | "has"): string { return typeof m[k]; }` with `g(new
  Set<string>(), "size") + g({ size: 1, has: 2 }, "has")`.
- TypeScript: accepted. JavaScript: `numbernumber`.
- Ours: STC0025 "the element `m[k]` of a union of types"
  (`keyed`'s `lower_generic_receiver`, a planned refusal since INT-123).
  The base at `8d43902f` lowered a tree its back end failed on
  ("TypeError: type mismatch: expected unknown[], got object"), and
  the candidate before the planned refusal failed internally; the same
  read with `T extends Set<number>` lowers (parity 877).
- The write by such a key off a script class beside a type parameter of
  an object-type bound (`m[k] = 5`, `m[k] += 5`, `({ a: m[k] } = o)`,
  `[m[k]] = [1]` of `m: T | D`, `class D { a = 1; b = 2 }`, `T extends {
  a: number; b: number }`; INT-123's rust review, round 6) is the same
  planned refusal; the base failed internally on it.
- Owner: INT-098 (the audit of the full lowering's refusals): the read by
  the key's names dispatched over the union's groups, the class's by the
  class and the bounded type parameter's by its object type, as I-597's
  write.

## I-601 — An element by a key of several names off `T | I` of object types is lowered as an array element read

- Program (found by INT-123's behavior fix check, 2026-12-05; the base
  at `8d43902f` has it): `interface I { size: number; has: number }
  function g<T extends I>(m: T | I, k: "size" | "has"): number { return
  m[k]; }` with `g({ size: 1, has: 2 }, "has")`; also `T extends {
  size: number; has: number }` beside an interface, `T | J`, and `T | U`
  of two such type parameters (INT-123's rust fix check), by the
  expression and by a pattern's computed key (`const { [k]: v } = m`)
  alike.
- TypeScript: accepted. JavaScript: `2`.
- Ours: lowered; the back end fails, "TypeError: type mismatch: expected
  unknown[], got object". The fault is the lowering's, not the back
  end's: the tree reads `m[k]` as an `IndexAccess` of the receiver `T |
  I`, which `elements::indexing` reads by name (a union of objects and
  generic parts), while the contract's `Type::indexes_by_name` at the
  pin reads a union by name only where each member is a structural
  object (`is_structural_object`), so the back end reads it as an
  array's element. A lone `T` (an erased slot) is read by name by both
  and gives `2`. No built-in class is involved, and INT-123 leaves
  this route as the base had it.
- Owner: INT-098 (the audit of the full lowering's refusals): a key of
  several names off a union with a type parameter is read by the names
  (or refused, as I-600), never as an element.

## I-602 — `c.log` of a `C | Console` is rejected by the back end's codegen

- Program (found by INT-123's rust review, round 5, 2026-12-05):
  `function f<C extends Console>(c: C | Console): void { c.log("a"); }`
  with `f(console)`.
- JavaScript: prints `a`.
- Ours: the tree is the base's, a `MethodCall` of
  `submilli:prelude#Console.log` on the receiver `C | Console`, which
  the validator accepts; the pinned back end's codegen rejects it
  ("method dispatch was not registered for
  `submilli:prelude#Console.log`"), where the base's back end printed
  `a`. `Console` became an object of closures at the new pin (SUB-2582,
  D-705), and its codegen registers the interface's dispatch only for
  the receivers it reads as the object. A script interface's `log` of
  the same form (`C extends Lg`, `c: C | Lg`) runs.
- Proposed fix (a runtime change): codegen registers `Console`'s methods'
  dispatch for a receiver of a type parameter bounded by `Console` (and
  a union with one), as for `Console` itself.
- Upstream issue: SUB-2637 (filed 2026-12-05). Records: row
  `console-union-dispatch` (§12); a tree-level test
  (`crates/submilli-tsc/tests/lowering_global_scope.rs`,
  `console_log_off_a_type_parameters_value_beside_console_is_the_interfaces_method_call`).
  The parity script and its ledger entry wait for the issue's id
  (D-219): `879_console_log_through_a_type_parameter.ts` with `// result:
  0` and the program above, entry
  `879_console_log_through_a_type_parameter.ts SUB-<n> codegen method
  dispatch was not registered`.
- Owner: upstream; no refusal (D-190).

## I-603 — A built-in class's method written throws in the back end

- Program (found probing INT-123's rust review, round 7, 2026-12-05; the
  base has it, with the message "Cannot set property 'test' of a
  built-in value"): `const r = /a/; r.test = () => true;
  r.test("zzz")`, and `s.has = () => true` of a `Set<number>`, and the
  write by a key of a type parameter (`s[k] = h`, `K extends "has"`),
  which the base refused and lowers since INT-123 (the class-generic-key
  route, `is_class_value`).
- TypeScript: accepted (a method is no read-only member). JavaScript:
  the write makes the value's own property over the prototype's method,
  which the call then reads (`true`).
- Ours: the tree writes the field (`AssignField`, or the class-generic
  key's `IndexAssign`), as of a script class's method (CD-022 (2)); the
  pinned back end throws "TypeError: Cannot assign to the method 'test'
  of a RegExp" (and of a `Set`).
- Proposed fix (a runtime change): a write of a method's name on a
  host class's instance stores an own property, which a call by the name
  on that value reads first (as for a script class's instance, and as
  SUB-2342 proposes for an array's method, row `array-method-write`).
- Upstream issue: SUB-2638 (filed 2026-12-05). Records: row
  `builtin-class-method-write` (§12); a tree-level test
  (`crates/submilli-tsc/tests/lowering_global_scope.rs`,
  `a_write_of_a_built_in_classs_method_is_the_fields_write`). The parity
  script and its ledger entry wait for the issue's id (D-219):
  `881_built_in_class_method_write.ts` with `// result: 0`, entry
  `881_built_in_class_method_write.ts SUB-<n> throws Cannot assign to
  the method`.
- Found by probing the library beyond what INT-123 lowers (D-195): no
  sweep of the library.

## I-604 — A method kept as a value by a key of a type parameter off an intersection of two class views lowers

- Program (found by INT-123's rust review, round 8, 2026-12-05; the base
  has it, for script classes too): `function f<K extends "has", T
  extends Set<number>>(s: T & Set<number>, k: K): unknown { const g =
  s[k]; return g; }`; `T extends ReadonlyMap<string, number>` with `s: T
  & Map<string, number>` and `"get"`; `class D<X> { has(n: X): boolean
  {…} }` with `T extends D<number>` and `s: T & D<string>`; `class D {
  has(…) }` with `T extends { has(n: number): boolean }` and `s: T & D`.
- TypeScript: accepted. JavaScript: `g` is the unbound method.
- Ours: lowered as an `IndexAccess` of the class's instance by the
  method's name, a method kept as a value, which D-433 refuses (owner
  EXT-001): `method_a_generic_key_names` (generic_classes.rs) finds no
  method, as the checker's property of the key over the two parts is a
  synthetic `PROPERTY | TRANSIENT` symbol (no `METHOD`) where the parts
  give different symbols. Refused where the symbol is shared (`T &
  D<number>`, `T & Set<number>` of an unbounded `T`).
- Owner: INT-098 (the audit of the full lowering's refusals): the guard
  reads a synthetic property through its sources (each part's property),
  as `class_member` does.

## I-605 — An inherited member of a subclass's `this` narrowed to a union of classes fails internally

- Program (found by INT-123's rust review, round 10, 2026-12-05; the
  base has it): `class X { x = 1; } class Y { y = 2; } function is(x:
  unknown): x is X | Y { return false; } class B { n = 1; } class C
  extends B { m(): unknown { if (is(this)) { return this.n; } return 0;
  } }`; also in a `try { … } finally { this.n; }`, and with a guard of
  `ReadonlySet<number> | Map<string, number>`.
- TypeScript: accepted. JavaScript: `0` (the branch is never taken).
- Ours: "internal compiler failure during Infer: lowering: the typed AST
  is invalid: a cast that is no view through a bound", at the base and
  since. Not with one class as the guard's type, nor with the class's own
  member, nor without the subclass.
- Owner: INT-098 (the audit of the full lowering's refusals): the view of
  an inherited member through the unreached `this` of a union guard, or
  its planned refusal.

## I-606 — A class that redeclares a base's field as optional publishes no tree beside TS2415 (done)

- Program (upstream's engine fixture
  `classes/field_redeclared_without_initializer_cross_package/lib/lib.ts`,
  found by the operator's lowering probe, 2026-12-05): `class Animal {}
  class Dog extends Animal {} class Holder { v: Animal | null | undefined
  = new Animal(); } class LibReset extends Holder { v?: Dog; }`.
- TypeScript: TS2415 "Class 'LibReset' incorrectly extends base class
  'Holder'" (an optional property over a required one).
- Ours: at `83fd0dd67` (INT-078) the program came back with the checker's
  error (a program with errors lowers, INT-026, D-235); since INT-121 or
  INT-091 (`8d43902fe`, and at `3bac5d625`) `check` returns only a
  `CompileError` with that diagnostic and no tree. The diagnostic is
  right; the tree is missing. The internal failure is "the typed AST is
  invalid: a field's guard's test has no shape".
- Held: the parity crate's upstream fixture of that name is a `failure`
  line of `tests/packages/upstream-outcomes.tsv` (INT-007, D-723); the
  fix removes the line.
- Owner: INT-098 (the audit of the full lowering): a program with errors
  keeps its tree, or the missing tree's cause is recorded.
- Done (INT-071, its rust review, round 2, 2026-12-06): the cause was the
  test of an optional field's check, whose type is the field's read type
  with `undefined` (`number | undefined` of `x?: number`), a union no
  declaration or expression of the tree need hold, so its shape was not
  in the tree's `shapes` unless something else used the type. The same
  failed in programs TypeScript accepts where the class is not used
  (`class A { x?: number | string; } class D extends A { x?: number = 1;
  }`; `abstract class A { abstract x?: number | string; } class D extends
  A { x?: number; }`), and, with D-736, for an optional field over an
  abstract accessor. `classes`' class lowering collects the shapes of a
  check's test and minimal target where it puts the check on the field
  (test `an_optional_field_s_check_brings_its_shapes` of
  `crates/submilli-tsc/tests/lowering_field_checks.rs`); the fixture's
  line of `upstream-outcomes.tsv` states TypeScript's two errors.

## I-607 — A literal under `as const` is typed without `readonly`

- Program (found by INT-028's TypedAst conformance, 2026-12-05; e.g.
  `compiler/mapConstructorOnReadonlyTuple.ts`, 15 cases): `const pairs =
  [[{}, 1], [{}, 2]] as const;`.
- TypeScript: the literal `[[{}, 1], [{}, 2]]` is `readonly [readonly
  [{}, 1], readonly [{}, 2]]`, and each inner literal `readonly [{}, 1]`.
- Ours: the outer `TupleLiteral` is `[readonly [{}, 1], readonly [{},
  2]]` and the inner ones `[{}, 1]`, the cast `as const` alone readonly.
  The run is the same; the literal's type is not TypeScript's.
- Owner: INT-127.

## I-608 — (withdrawn) A template expression typed `string`

- Withdrawn in INT-028's review (round 2, behavior): no defect of the
  `TypedAst`. The tree writes `` `${b} 3` `` as `"" + (b + " 3")`, both at
  the template's span, and the outer `+` has TypeScript's type (`"1 2
  3"`, or `` `${number}px` `` under a template literal context). The
  runner compared the inner `+` (`string`) in its place; its pairing now
  takes the outer one (D-712).
- Owner: none.

## I-609 — An enum member of a NaN value, and an empty enum in a union with `number`

- Program (INT-028's conformance; `compiler/enumNaNValues.ts`,
  `conformance/expressions/typeGuards/typeGuardEnums.ts`): `enum E { A =
  NaN, B = NaN } const a: E.A = E.B;`; `enum E {} enum V {} let x: number |
  string | E | V;` narrowed by `typeof x === "number"`.
- TypeScript: a member of a NaN value is no literal member, so `E.A` and
  `E.B` are `E`; `x` is `string | number | E | V`, narrowed to `number | E |
  V` (an empty enum is not reduced into `number`; with members, `number |
  E` is `number` in TypeScript too).
- Ours: `E.A` stays `E.A`; `x` is `number | string` (the empty enums folded
  into `number`), narrowed to `number`.
- Owner: INT-127.

## I-610 — A read of a generic value TypeScript types at its constraint

- Program (INT-028's conformance; `compiler/narrowingDestructuring.ts`,
  `compiler/genericObjectSpreadResultInSwitch.ts`): `function f<T extends
  { kind: "a", a: string } | { kind: "b", b: number }>(t: T) { if (t.kind
  === "a") { const { kind, ...r1 } = t; } }`; `const { foo, ...rest } =
  params;` of a `params: P` with `P extends Params`.
- TypeScript: the destructured `t` is `{ kind: "a"; a: string; }` (the
  narrowed constraint), `params` is `Params`.
- Ours: `T` and `P`.
- Owner: INT-127.

## I-611 — The key of a `for…in` over a generic object is `string`

- Program (INT-028's conformance;
  `conformance/types/keyof/keyofAndForIn.ts`): `function f<K extends
  string, T>(obj: { [P in K]: T }) { for (let k2 in obj) {} }`; `function
  f2<T>(obj: { [P in keyof T]: T[P] }) { for (let k2 in obj) {} }` (the same
  case's line 20, and `conformance/controlFlow/typeGuardsTypeParameters.ts`).
- TypeScript: `k2` is `Extract<K, string>`, and `Extract<keyof T, string>`
  in `f2`.
- Ours: `string` in both.
- Owner: INT-127.

## I-612 — An optional call of a `super` method is typed without `| undefined`

- Program (INT-028's conformance;
  `conformance/expressions/optionalChaining/callChain/callChainWithSuper.ts`):
  `class Base { method?() {} } class Derived extends Base { method1() {
  return super.method?.(); } }`.
- TypeScript: `super.method?.()` is `void | undefined`.
- Ours: `void`.
- Owner: INT-127.

## I-613 — An intersection or a spread with a generic part loses the part

- Program (INT-028's conformance; `compiler/genericIsNeverEmptyObject.ts`,
  `compiler/homomorphicMappedTypeIntersectionAssignability.ts`): `function
  test<T extends { a: string }>(obj: T) { let { a, ...rest } = obj;
  return { ...rest, b: a }; }`; `function f<TType>(a: { weak?: string } &
  Readonly<TType> & { name: "ok" }) {}`.
- TypeScript: `Omit<T, "a"> & { b: string; }`; `{ weak?: string; } &
  Readonly<TType> & { name: "ok"; }`.
- Ours: `{ b: string }`; `{ name: "ok"; weak?: string }`, the generic
  part dropped.
- Owner: INT-127.

## I-614 — The parameters of a function whose declaration or class has an error get no `parameter_initializations`

- Program (INT-028's conformance; 13 cases, e.g.
  `conformance/es6/defaultParameters/emitDefaultParametersFunction.ts`):
  `function baz(x: string, y = 5, ...rest) { }`, whose `rest` TypeScript
  reports (TS7019).
- TypeScript: `y` is `number`.
- Ours: the tree has the parameters' `AssignLocal`s (`y`'s of `y ===
  undefined ? 5 : y`), but `parameter_initializations` lists none of
  them, where it lists those of the functions without an error; so the
  parameter is its incoming slot `number | undefined`.
- Where (corrected by PRF-001's behavior review, 2026-12-14): an error in
  the function's parameters, or in its class or a base class, loses them;
  one in its body alone does not (`function g(b: number = 2) { const s:
  string = 1; return b; }` keeps `b`'s). A method of no error loses them
  where its class has one: `class C1 { m(x: number) { return 1; } m(x:
  number) { return 2; } } class C2 extends C1 { constructor(v2: number =
  6) { super(); } }` (TS2393 in `C1`) lists none, `C2`'s constructor's
  included (`compiler/optionalParamArgsTest.ts`). Also (PRF-015's
  conformance, 2026-12-15) a default that reads a declaration the gate
  rejects (`constructor(id: string = ID)` of a `var ID`,
  `compiler/externalModuleQualification.ts`) or whose pattern's
  initializer an STC0065 error covers (`function c({ b, ...c } = a(), d =
  x)` of `a(): any`,
  `conformance/functions/parameterInitializersForwardReferencing.2.ts`).
- Owner: INT-127.

## I-615 — A `let` of a literal-typed `const` assigned by a compound-like assignment

- Program (INT-028's conformance;
  `compiler/literalWideningWithCompoundLikeAssignments.ts`): `const empty:
  "" = ""; let foo = empty; foo = foo + "bar"`.
- TypeScript: accepted; the target `foo` of the assignment is `string`.
- Ours: `""`.
- Owner: INT-127.

## I-616 — The harness type writer slows down sharply on nested object literals

- Found in INT-028's review (round 3, rust), outside the issue's code:
  `const o = { a: { a: … 1 … } };` nested 100, 200 and 400 levels takes
  1 s, 12 s and 265 s through the `typed_ast` runner (about n^4). A sample
  puts the time in `baseline::type_symbol::write_type_or_symbol_with_checker`
  calling `Checker::get_contextual_type` for each node.
- TypeScript: not measured; the pin's type writer asks the same question of
  each node, so the pin may scale alike.
- The corpus has no such case, so the gate is not slowed. The type writer is
  test harness; whether the checker's `get_contextual_type` does this work
  in the product (a check of the same program) is what decides the owner's
  work.
- Owner: HRD-005 (doubling-ratio scaling tests for check), which measures the
  check of this shape and compares it with the pin.

## I-617 — A call of a class's field of an interface of static dispatch is refused

- Program (found by INT-007's review, round 1, in upstream's fixture
  `function_at_constructor_interface_cross_package`; a script's own class
  gives the same): `class M { boolSlot: BooleanConstructor = Boolean; }
  function main(): boolean { return new M().boolSlot("yes"); }`.
- TypeScript: accepted; JavaScript returns `true`.
- Ours: STC0025 "a call of a value of type `BooleanConstructor`"
  (`callees.rs`, no note): a field's value of an interface of static
  dispatch (a call and a construct signature) has no function type the
  call can take. A local or a package's constant of the type lowers
  (`const b: BooleanConstructor = Boolean; b(1)`). The base has it.
- Owner: INT-098 (the audit that gives every refusal its owner).

## I-618 — A read through the index signature of a package's interface is refused

- Program (found by INT-007's review, round 1, in upstream's fixture
  `records/cross_package`): package `export interface Values<T> {
  [key: string]: T; } export function make(): Values<number> { return {
  count: 1 }; }`; script `const v = make(); return v.count;` (and
  `v["count"]`).
- TypeScript: accepted; JavaScript returns `1`.
- Ours: STC0025 "a `PropertyAccessExpression`" (an `ElementAccessExpression`
  for `v["count"]`), no note: a field is read by name off an object type
  or a script's interface (`elements`' `reads_by_name`), and a package's
  interface is neither. The same interface declared in the script, or an
  object type (`{ [key: string]: number }`, `Record<string, number>`) as
  the package's result, lowers. The base has it for any caller's
  declaration of such an interface.
- Owner: INT-135 (D-750; the package forms left of INT-007): a key read through a
  dependency's interface's index signature, read and written.
- **Closed by INT-135 (2026-12-08, D-757):** a package's interface is
  read by name as a script's is (`is_object_interface`, `is_own_field`),
  so `v.count` and `v["count"]` lower, read and written, and so does a
  declared member or a field the interface inherits from a class read by
  its key (parity `dependency_index_signatures`, `11 5 1 3 7 x|1 9 7 o
  8`).

## I-619 — Upstream: a module path holding `#` gives two declarations one mangled name

- Program (found by INT-007's rust review, round 2, 2026-12-06): a
  package of modules `a` (`export class C { static s: number = 1; }`) and
  `a#C#static` (`export let s: number = 2;`), whose root reads both.
- TypeScript: accepted (`a#C#static.ts` is a valid file name); JavaScript
  reads `1` and `2`.
- Upstream (at `4df3e80e`): `mangle::package_module_symbol` and
  `mangle::static_member` join with `#` and no escape, so both are
  `mod:<package>#a#C#static#s`: one name for two declarations, in
  upstream's own front end too. Proposed fix: CD-040 (escape `#` in a
  module path's part of a mangled name, or refuse such a path where a
  package is installed). Linear: SUB-2639 (filed 2026-12-06).
- Ours: STC0025 "the module `a#C#static`, whose path holds `#`" at the
  module, nothing lowered (D-725); before, an internal failure (the
  validator's "two globals or two functions share a mangled name").
- Owner: none to build: CD-040 `Rejected` for now (D-727), the refusal
  stays until upstream decides SUB-2639; its note names the decision
  (INT-128). Since INT-134 (D-754) INT-137 owns the refusal: it lowers
  such a path once SUB-2639 is decided. Test:
  `crates/submilli-tsc/tests/lowering_packages.rs`
  (`a_module_whose_path_holds_the_names_separator_is_a_planned_refusal`).

## I-620 — A star chain of interfaces makes `internal_modules` grow faster than the package

- Program (found by INT-007's rust review, round 3, 2026-12-06): a chain
  of N modules, `m_i` doing `export * from "./m_{i+1}"` and declaring
  `interface I_i extends I_{i-1}` with one property.
- TypeScript: accepts it; JavaScript loads nothing of the interfaces.
- Ours: each module's surface in `internal_modules` carries every
  interface its stars export, each a flattened `TypeSymbol` holding its
  bases' members: N = 200 takes 4.7 GB resident (78 MB at the base, which
  lowers no package), N = 400 more than 6 GB. Work that grows faster than
  the source but ends: no finding until HRD-002 (D-204). A probe of it
  needs a memory watchdog (macOS has no RSS limit).
- Owner: HRD-002 (budgets): share a module's surface types by mangled
  name instead of copying them per module, or bound the declaration's
  size.

## I-621 — Upstream: `exported_signature_types` takes a synthesized utility alias for a private type

- Program (found by INT-007's rust review, round 6, 2026-12-06, probe
  `cases14/synth`): a package of modules `b` (`export interface Node {
  name: string; kids: Partial<Node>[] }`, `export function make(): Node {
  return { name: "r", kids: [{ name: "k" }] }; }`, `export function
  count(n: Partial<Node>): number { return n.kids === undefined ? 1 :
  n.kids.length + 1; }`) and `lib` (`export { make, count } from "./b";
  export type { Node } from "./b";`); a script `const n: Node = make();
  const k: Partial<Node> = n.kids[0] ?? {};` that returns the template of
  `n.name`, `count(n)`, `count(k)` and `k.name`, spaced.
- TypeScript: accepted, every type of the signatures is the global
  `Partial` or an exported type; JavaScript gives `r 2 1 k`.
- Ours: the package lowers with no diagnostic; `Partial<Node>` met inside
  `Node`'s own definition is the alias the lowering synthesizes
  (`Partial%u1`, SUB-2154's form, `declarations.rs`'s
  `synthesized_reference`), which `runtime_types` holds.
- Upstream (at `4df3e80e`, and at `19268bf9`, INT-128): the engine's
  Submilli rule `exported_signature_types` (row
  `exported-signature-types`, D-125)
  reads the `%` name as a type declared in a block and rejects the package:
  "exported function `count` uses private type `Partial` in its signature
  … `Partial` is declared in a block". The program names no private type.
  Proposed fix: the rule takes a synthesized alias (a `%u` key) for the
  utility it applies, public as the global scope's type is. Linear:
  SUB-2640 (filed 2026-12-06).
- Test: `crates/submilli-tsc/tests/lowering_packages.rs`
  (`a_utility_applied_inside_its_own_argument_lowers_in_a_package`); the
  parity case (`packages/modules/synthesized_alias_export`, the program
  above, stating `r 2 1 k`) and its ledger entry (stage `codegen`,
  failure "uses private type `Partial`", SUB-2640), added by INT-128
  (D-219).
  Row `synthesized-alias-private-type`.

## I-622 — A package's declaration spells three forms unlike upstream's front end

- Programs (found by INT-007's rust review, round 7, 2026-12-06, with the
  parity crate's `declaration_differences`): a package `@t/p` whose root
  module exports (1) `export interface I { m?(): number }`; (2) `export
  type T = \`a-${string}\`; export function t(x: T): number { return 1; }`;
  (3) `interface P { a: number; b: string }` and `export type Pk =
  Pick<P, "a">`.
- TypeScript: accepted. A dependent package and a script that call
  `i.m?.()`, implement `I`, pass `"a-x"` to `t` and read a `Pk` give
  JavaScript's result (`17 12 7 -1 5 4 9 1 1` in the reviewer's probe).
- Ours: (1) `m` is in the interface's `methods` with `optional: true` (a
  form of the contract's `MethodSig`); (2) `t`'s parameter is the
  `TemplateLiteral` written in place; (3) `Pk`'s entry is the object
  `Pick` gives. Each runs with JavaScript's result.
- Upstream's front end (at `4df3e80e`): (1) an optional property of a
  function type; (2) `AliasRef` of `@t/p#T`; (3) the object under the
  `Alias` label of the prelude's `Pick`. Each pair is one TypeScript type,
  so no finding (D-167); but the parity harness fails a case whose
  declaration differs, so a case of these forms waits for either a
  normalization of the spelling (as D-717's) or the lowering writing
  upstream's.
- Owner: INT-135 (D-750; the package forms left of INT-007), when a package case
  of one of these forms is added.
- **Closed by INT-135 (2026-12-08, D-757):** the parity comparison
  normalizes the three pairs, and `packages/modules/declaration_spellings`
  runs them (`17 -1 3 9`).

## I-623 — Upstream note: `JSON.stringify` of a subclass of a host class leaves out its fields

- Program (INT-071, 2026-12-06): `class Counter extends Map<string,
  number> { bumps = 2; } function main(): number { const c = new
  Counter(); c.set("a", 1); console.log(JSON.stringify(c)); return 1; }`;
  the same of a subclass of `Set` and of `RegExp`.
- TypeScript: accepted. JavaScript: `{"bumps":2}` (the instance's own
  enumerable fields; a map's entries are no properties).
- Ours: the contract's class with the prelude's `Map` as its base, the
  field a `TypedClassField`, the call the `JSON.stringify` intrinsic.
- Upstream (at `4df3e80e`): `{"a":1}`, the base's JSON (row
  `json-stringify-collections`) with the subclass's fields left out
  (`{}` of a `RegExp` subclass), though `Object.keys`, `in` and a spread
  hold them.
- Proposed fix (a runtime change): the serializer writes a subclass
  instance's own fields, as it does for a script's base class.
- Linear: SUB-2599 (upstream's own issue, which names the case). Row
  `host-subclass-json` (§12); parity
  `893_json_of_a_host_class_subclass.ts`, in the ledger.

## I-624 — Upstream note: the prelude's `Map#set` and `Set#add` return the base class, not `this`

- Program (INT-071, 2026-12-06): `class Counter extends Map<string,
  number> { bump(): number { return this.size; } } function main():
  number { return new Counter().set("a", 1).bump(); }`; and an override
  written as TypeScript's library has it, `set(k: string, v: number):
  this { return super.set(k, v); }`.
- TypeScript (with its `lib.es2015.collection.d.ts`): accepted, `set`
  and `add` return `this`. JavaScript: `1`.
- Ours (`submilli` mode): the pin's TS2339 ("Property 'bump' does not
  exist on type 'Map<string, number>'") and, for the override, TS2322:
  the prelude declares `set(key: K, value: V): Map<K, V>` and
  `add(value: T): Set<T>`. The checker's error alone; the lowering adds
  none (test `a_chained_call_on_a_subclass_of_map_is_the_checkers_error_alone`
  of `crates/submilli-tsc/tests/lowering_host_classes.rs`).
- Proposed fix (upstream): the prelude's `Map#set`, `Set#add` (and
  `WeakMap`'s and `WeakSet`'s where they exist) return `this`.
- Linear: SUB-2648 (filed 2026-12-06, the Submilli team's `interpreter`
  project). Row `map-set-this-result` (§11).
- Owner: the re-pin that brings the signatures (INT-098 checks the test
  then lowers with no error).

## I-625 — Upstream note: a subclass's field over a host class's method is skipped through the base's type

- Program (INT-071, 2026-12-06): `class C extends Map<string, number> {
  has = (k: string): boolean => k === "x"; } function main(): number {
  const c = new C(); const m: Map<string, number> = c; return (c.has("x")
  ? 1 : 0) + (m.has("x") ? 1 : 0); }`.
- TypeScript: accepted. JavaScript: `2` (the instance's own property
  shadows the prototype's method for every call by the name).
- Ours: the field flagged `over_prototype` (CD-023) in a class whose
  base is the prelude's `Map`; `c.has("x")` the field's call, `m.has("x")`
  a `MethodCall` of `Map`'s `has`: the forms that run as JavaScript where
  the base is a script's class.
- Upstream (at `4df3e80e`): `1`: the call through the base's type runs
  the built-in's method and never reads the own property.
- Proposed fix (a runtime change): a host class's method call on an
  instance of a script's subclass reads the instance's own property
  first, as the script classes' dispatch does (CD-023).
- The same of a field or a parameter property over an abstract accessor
  that redeclares a host class's accessor (INT-071's guard audit,
  2026-12-06; TypeScript takes the field over the abstract accessor,
  CD-030): `abstract class Named extends Map<string, number> { abstract
  get size(): number; } class F extends Named { size = 7; }`, `f.size`
  of an `F` holding one entry: JavaScript `7`; the back end `1`, the
  host's accessor, through the subclass's own type too, though
  `Object.keys(f)` is `size`. With a script's base class in `Map`'s place
  the same tree gives `7`.
- Linear: SUB-2649 (filed 2026-12-06, the Submilli team's `interpreter`
  project). Row `host-method-own-property` (§12); parity
  `892_field_over_a_host_class_method.ts` and
  `894_field_over_a_host_class_accessor.ts`, in the ledger.

## I-626 — `super.toString()` in a subclass of a host class is refused

- Program (INT-071, 2026-12-06): `class R extends RegExp { toString():
  string { return "R:" + super.toString(); } }`; the same in a subclass
  of `Map` (`"[object Map]"` in JavaScript).
- TypeScript: accepted. JavaScript: `R:/a/` of `new R("a")`.
- Ours: STC0025 "the call of `super.toString`, a method no class of the
  chain declares", the planned refusal every chain had that is not the
  script's alone or an `Error`'s: the contract calls the prototype's
  `toString` of an `Error` and of `Object` alone (CD-021 (c)), and
  `Object`'s form is `"[object Object]"`, not a host class's (D-732).
  The members the prelude's class declares go through `super` as a
  script base's do.
- Owner: EXT-001 (a contract form of a host base's prototype
  `toString`, with CD-021 (c)); tests
  `what_a_subclass_of_a_host_made_class_leaves_is_refused_with_its_owner`
  of `crates/submilli-tsc/tests/lowering_host_classes.rs`.

## I-627 — A class value in the operators that fail for a function value

- Programs (INT-071's guard audit, 2026-12-06; D-195): a class of the
  global scope read as a value (`const m: unknown = Map`, the contract's
  `ClassValue`, D-730) is one more value that reaches defects of the back
  end already recorded for a value that may hold an object or a function:
  `m + ""` and a `+=` of it (JavaScript `"function Map() { [native code]
  }"`; the module does not load, row `plus-object-operand`, SUB-2376),
  `Map < Set` under a suppression directive (the module does not load,
  row `mixed-comparisons`, SUB-2374), `"prototype" in Map` under one
  (JavaScript `true`; `TypeError: property receiver must be an object`,
  row `in-function-value`, SUB-2435), `throw Map` (JavaScript's catch
  holds the class; a `cast failure` trap, as of a thrown closure, I-286),
  and a cast to a type of a member the constructor has (`interface
  HasProto { prototype: unknown }`, `Map as unknown as HasProto`:
  JavaScript holds the class, `typeof h.prototype` `"object"`; O-40's
  checked cast throws `TypeError: type mismatch: expected HasProto, got
  function`, a function value having no property to the back end, as
  `in`'s, SUB-2435; found by INT-071's review, round 1, D-737).
- Ours: the contract's forms (`Binary`, `Throw`) over the `ClassValue`.
- Owner: the upstream issues named (no new one: the defects are the
  operators', not the class value's); the rows hold them.

## I-628 — The statics a subclass inherits from a host class rendered beside a value are refused

- Programs (INT-071's behavior review, round 1, 2026-12-06): `class Day
  extends Temporal.PlainDate {} function main(): number { return
  Day.from("2020-01-02").year; }`; `class R extends RegExp {} function
  main(): string { return R.escape("a.b"); }`; `this.from(s)` and
  `super.from(s)` in a static method of `Day`.
- TypeScript: accepted (the base constructor's statics are the
  subclass's). JavaScript: `2020`, and `RegExp.escape`'s text.
- Ours: STC0025 "the class `Day` read as a value" (the receiver of a
  member no class of the chain declares as a static: the prelude renders
  the class as an interface beside a value of its name, D-703, whose
  statics are that value's members), and for `super.from(s)` "the call
  of `super.from`, a method no class of the chain declares". A subclass
  of a class the prelude declares on its own inherits its statics
  (`C.groupBy` of a `C extends Map<string, number>` runs).
- Upstream: SUB-2602 ("A subclass of a Temporal class has no statics"),
  the back end's own gap for the same form.
- Owner: INT-132 (D-738): the static of the base's value, called as the
  base's (`Temporal.PlainDate.from`), which no `this` of the subclass
  changes for the prelude's statics; with its run tests, or its ledger
  entry under SUB-2602.

## I-629 — Upstream note: `lastIndex` of a `RegExp` is an accessor pair in the prelude

- Program (INT-071's reviews, round 1, 2026-12-06; D-195): `class R
  extends RegExp { viaSuper(): unknown { return super.lastIndex; } }`,
  `const r = new R("a", "g"); r.test("aa");`, then `r.viaSuper()`; and
  `class G extends RegExp { get lastIndex(): number { return 42; } set
  lastIndex(n: number) {} }`, `g.test("aa"); g.lastIndex`.
- TypeScript: accepted. JavaScript: `undefined` (`lastIndex` is the
  instance's own data property, and `RegExp.prototype` has none) and `1`
  (the own property hides the subclass's getter).
- The back end at `4df3e80e`: `1` and `42`. The prelude declares
  `lastIndex` as a getter and a setter of the class, so `super.lastIndex`
  is its getter's call (the tree's `SuperGet` of `submilli:prelude#RegExp`,
  which is what the declaration says) and a subclass's accessor replaces
  the property.
- Proposed fix (upstream): `lastIndex` as the instance's own data field.
- Linear: SUB-2650 (filed 2026-12-06, the Submilli team's `interpreter`
  project). Row `regexp-last-index-accessor` (§12); parity
  `896_last_index_of_a_regexp_subclass.ts` with its ledger entry.

## I-630 — Upstream note: a `RegExp` subclass's `exec` is not called by `test` or `replace`

- Program (INT-071's behavior review, round 1, 2026-12-06; D-195):
  `class Never extends RegExp { exec(s: string): RegExpExecArray | null {
  return null; } }`, `const e = new Never("a")`, then `e.test("a")` and
  `"a".replace(e, "b")`.
- TypeScript: accepted. JavaScript: `false` and `"a"` (`test` and the
  string methods call the instance's `exec`, `RegExpExec`).
- The back end at `4df3e80e`: `true` and `"b"` (the built-in matcher).
  The `Map` and `Set` constructors do call an overridden `set` and `add`.
- Proposed fix (upstream): `test` and the string methods call a script
  subclass's `exec`.
- Linear: SUB-2651 (filed 2026-12-06). Row `regexp-exec-override` (§12);
  parity `897_exec_of_a_regexp_subclass.ts` with its ledger entry.

## I-631 — Upstream note: JavaScript's objects of a null prototype are plain objects

- Program (INT-071's behavior review, round 1, 2026-12-06; D-195): under
  a `// @ts-ignore` each (I-593), `"abc".match(/(?<n>b)/)!.groups
  instanceof Object` and `Object.groupBy([1, 2, 3], (x: number): string
  => (x % 2 ? "o" : "e")) instanceof Object`; `String(groups)`.
- JavaScript: `false`, `false`, a `TypeError` (the objects have no
  prototype).
- The back end at `4df3e80e`: `true`, `true`, `"[object Object]"`: the
  runtime makes both plain objects. The lowering's test of `instanceof
  Object` is the value's `typeof` test (D-731), right for every other
  value.
- Proposed fix (upstream): a mark of an object of no prototype that a
  test reads, or a recorded difference of the runtime.
- Linear: SUB-2652 (filed 2026-12-06). Row `null-prototype-objects`
  (§12); parity `898_instanceof_object_of_a_null_prototype_object.ts`
  and its ledger entry are removed by PRF-002 (the script needs
  `instanceof Object`, TS2359 under the prelude, which a directive no
  longer hides) and return when INT-098 declares `ObjectConstructor`'s
  construct signature (row `object-constructor-signature`).

## I-632 — Upstream note: `class C extends Map {}` is TS2314 under the prelude

- Program (INT-071's behavior review, round 1, 2026-12-06; the base
  `74b150793` reports the same): `class C extends Map {} class D extends
  Set {}`.
- TypeScript (with its library): accepted, the base given by
  `MapConstructor`'s `new (): Map<any, any>` (the pin's case
  `tests/cases/compiler/extendingCollectionsWithCheckJs.ts`).
- Ours (`submilli` mode): the pin's TS2314 ("Generic type 'Map<K, V>'
  requires 2 type argument(s)."): the prelude declares `declare class
  Map<K, V>` and `Set<T>` with no defaults. The checker's error alone
  (test `a_subclass_of_map_with_no_type_arguments_is_the_checkers_error_alone`
  of `crates/submilli-tsc/tests/lowering_host_classes.rs`).
- Proposed fix (upstream): defaults of the type parameters, or another
  declaration of what the bare name constructs.
- Linear: SUB-2653 (filed 2026-12-06). Row
  `map-set-type-argument-defaults` (§11).
- Owner: the re-pin that brings the declaration (INT-098 checks the test
  then).

## I-633 — The generic-conversions walk spends its budget on a dense cycle of types (the `Temporal` types)

- Programs (INT-071's behavior review, round 1, 2026-12-06): `class Sub
  extends Temporal.PlainDate {} function main(): number { const p:
  Temporal.PlainDate = new Sub(2020, 1, 2); return p.year; }` (an
  argument, a result and an array element the same; `Instant`,
  `Duration` and the other `Temporal` types too); and, with no class of
  INT-071's (the walk's code is the base's, unchanged by the issue),
  `interface HasYear { year: number; add(d: string): Temporal.PlainDate;
  } function f(h: HasYear): number { return h.add("P1Y").year; }` called
  with a `Temporal.PlainDate`, and `interface Mine extends
  Temporal.PlainDate { tag?: string }` passed to a `Temporal.PlainDate`
  parameter.
- TypeScript: accepted. JavaScript: `2020`, `2021`, the year.
- Ours: STC0025 "a value of the type `Sub` used as `PlainDate`" (and
  "`PlainDate` used as `HasYear`", "`Mine` used as `PlainDate`"): the
  fail-safe default of row `generic-value-conversions` (D-339), whose
  walk was cut short. Measured: `generic_conversions`' `Rule::holds`
  spends the whole of `PROGRAM_BUDGET` (and then of the lowering's
  `FLOW_BUDGET`) on the first such type. It keeps what a type holds only
  once the type is explored in full; a type that reaches back to one
  still on the path waits for that one, and until then every other path
  to it explores it again. The `Temporal` types are one dense cycle
  (each one's methods take and return the others), so the walk is
  exponential in it, where a subclass of `RegExp` or `Map`, or a script's
  interface that only holds a `Temporal` value, never asks it.
- Proposed fix: one exploration per type, by the cycle's strongly
  connected component (Tarjan's low link by discovery number in place of
  the path index: a type met again while its component is open gives its
  number and what it held so far, and the component's types are kept
  together when its first type is done), with the depth bound re-checked
  against the longest path of the `Temporal` types.
- Owner: INT-132 (D-738).

## I-634 — O-159's rule does not see a getter of a base rendered as an interface

- Program (INT-071's behavior review, round 1, 2026-12-06): `class R
  extends RegExp { set source(v: string) {} }`; `class D extends
  Temporal.PlainDate { set year(v: number) {} }`.
- TypeScript: accepted. The operator's O-159 (row `setter-over-getter`)
  rejects a setter alone over an inherited getter.
- Ours: rejected, but as the lowering's planned refusal (STC0025 "the
  accessor `source` of the class `R` with no getter, over `RegExp`'s,
  which has one"), where the same over `Map`'s `size` is the rule's own
  error ("the setter `size` hides the getter `size` of `Map`"):
  `class_rules`' `hidden_by_setter` reads a getter by its declaration in
  a class, and the global scope renders `RegExp` and the `Temporal`
  types as an interface beside a value (D-703), an accessor's property
  as a property signature.
- Owner: INT-132 (D-738): the rule reads the getter of such a base from
  the global scope's entry, as the lowering does.

## I-635 — Upstream note: a write to a field that implements an abstract setter throws in a subclass of a host class

- Program (INT-071, the implementer's probes before round 2, 2026-12-06):
  `abstract class A extends Map<string, number> { abstract get tag():
  string; abstract set tag(x: string); } class N extends A { tag: string
  = "n"; } function main(): string { const n = new N(); n.tag = "x";
  return n.tag; }`.
- TypeScript: accepted (a property implements an abstract accessor).
  JavaScript: `"x"` (the field is the instance's own property).
- Ours: the contract's form (CD-030, D-733): the halves of `A`'s accessor
  flagged `abstract_member`, `N`'s field flagged `over_prototype`, the
  write an `AssignField`; the same tree as with a script's class at the
  root in `Map`'s place, which runs.
- The back end at `4df3e80e`: the write throws `TypeError: cannot assign
  to a property backed by a getter with no setter`. The same of a setter
  alone, a parameter property, a write inside a method of `N` or of `A`,
  a compound write and an update, a base of `Set`, `RegExp` or
  `TextEncoder`, and a script's class between `A` and the host's. An
  abstract getter alone, an abstract property, a concrete pair in `N`
  and a root of `Error` or of a script's class run as JavaScript.
- Proposed fix (a runtime change): a write by name on an instance whose
  chain reaches a host class stores into the instance's own
  `over_prototype` field where one is declared, before it looks for a
  setter, as it does for a chain of script classes.
- Linear: SUB-2656 (filed 2026-12-06, the Submilli team's `interpreter`
  project; related to SUB-2649, I-625's reads). Row
  `host-subclass-abstract-setter-write` (§12); parity
  `900_field_over_an_abstract_setter_of_a_host_subclass.ts` with its
  ledger entry.

## I-636 — Upstream note: a subclass's member named as a host class's internal slot is rejected by codegen

- Program (INT-071's rust review, round 2, 2026-12-06): `class M extends
  Map<string, number> { "[[MapData]]" = 5; } function main(): number {
  const m = new M(); m.set("a", 1); return m.size + m["[[MapData]]"]; }`.
- TypeScript: accepted (`Map` declares no member of that name).
  JavaScript: `6` (a specification's internal slot is no property; the
  name is an ordinary string key).
- Ours: the class lowered as any other, the field a field of `M`. The
  contract's entry of `Map` holds the slot as a field (`[[MapData]]`,
  `package_declaration::is_internal_slot`), which is no member of the
  class: `inheritance`'s `SlotKind::of` does not count it, so the
  subclass's member is no redeclaration of one (the round's fix; before
  it an accessor of that name was refused as "over the field
  `[[MapData]]`").
- The back end at `4df3e80e`: `Limit { stage: Codegen, "the member
  `[[MapData]]` of the class `M` has the name a private name's slot or
  an internal slot is stored under", help: ["rename the member"] }`. The
  same of a method of the name, of `"[[SetData]]"` in a subclass of
  `Set` and of `"[[RegExpMatcher]]"` in one of `RegExp`. An accessor of
  the name compiles and runs as JavaScript (parity
  `902_accessor_named_as_a_host_class_internal_slot.ts`).
- Proposed fix (a runtime change): an internal slot is stored under a
  key no source name can spell, so a subclass's member of the same text
  is another property.
- Linear: SUB-2657 (filed 2026-12-06, the Submilli team's `interpreter`
  project). Row `host-subclass-internal-slot-name` (§12); parity
  `901_member_named_as_a_host_class_internal_slot.ts` with its ledger
  entry (stage `codegen`).

## I-637 — A field over an accessor of a base rendered as an interface is refused

- Program (INT-071's behavior review, round 2, 2026-12-06): `class R
  extends RegExp { source = "x"; }`; `class D extends Temporal.PlainDate
  { year = 5; }`; `class G extends RegExp { constructor(public global:
  boolean) { super("a"); } }`.
- TypeScript: accepted (the library declares `source`, `year` and
  `global` as properties of an interface, which a field redeclares; the
  global scope renders `RegExp` and the `Temporal` types as an interface
  beside a value, D-703, so the checker here accepts them too).
  JavaScript: `"x"`, `5`, `true` (the field is the instance's own
  property, over the prototype's getter).
- Ours: STC0025 "the field `source` of the class `R` over the accessor
  `source` of `RegExp`" (PRF-002's text, `inheritance`'s
  `refuse_redeclared_kind`): the contract's entry of the base has the
  member as an accessor, and a field over an accessor of a class is the
  pin's TS2610, which the refusal stands for where the checker reports
  it. Here the checker reports nothing, so the program is one TypeScript
  accepts and the lowering does not reach.
- The form it needs: the field flagged `over_prototype` (D-733's, as a
  field over an abstract accessor), the base's accessor left on the
  prototype. Not tried against the back end; SUB-2649 (a field over a
  host class's method) and SUB-2656 (I-635, a write to a field over a
  host class's setter) are its neighbours there.
- Owner: INT-132 (form (d), D-739).

## I-638 — Upstream note: a field `size` in a subclass of `Map` or `Set` is TS2610 under the prelude

- Program (INT-071's behavior review, round 2, 2026-12-06): `class M
  extends Map<string, number> { size = 5; }`; `class S extends
  Set<string> { size = 5; }`; `class P extends Map<string, number> {
  constructor(public size: number) { super(); } }`.
- TypeScript (with its library): accepted, as `Map` and `Set` are
  interfaces with `readonly size: number`, a property. JavaScript: `5`,
  `5`, `3` (the own property shadows the prototype's getter).
- Ours (`submilli` mode): the pin's TS2610 "'size' is defined as an
  accessor in class 'Map<string, number>', but is overridden here in 'M'
  as an instance property.": the prelude declares `declare class Map<K,
  V>` with `get size(): number`. The checker's error alone, none of the
  lowering's (the lowering's refusal of the form, PRF-002's, is covered
  by the error). The base at `74b150793` has it.
- Proposed fix (upstream): the prelude declares `size` of `Map` and
  `Set` as a property (`readonly size: number`), as TypeScript's library
  does, or the two as interfaces beside a constructor value; the runtime
  then lets a subclass's own field shadow the getter (SUB-2649's area).
- Linear: SUB-2658 (filed 2026-12-06, the Submilli team's `interpreter`
  project; related to SUB-2653, SUB-2649). Row `map-set-size-accessor`
  (§11).

## I-639 — A package's abstract class with no abstract member of its own is constructible by a consumer

- Program (INT-071's behavior review, round 2, 2026-12-06; the base at
  `74b150793` has it): a package exports `export abstract class Base {
  abstract m(): number; }`, `export abstract class Mid extends Base {
  m(): number { return 1; } }` and `export abstract class Plain { x = 1;
  }`; a consumer writes `new Mid()` and `new Plain()`.
- TypeScript: TS2511 "Cannot create an instance of an abstract class."
  at each `new`.
- Ours: accepted. The consumer's global scope renders a class of a
  `PackageDeclaration` as `abstract` only where the entry has an
  abstract member of its own (`global_scope/render.rs`, the class's
  head), and the contract has no flag for an abstract class with none
  (`ClassEntry` holds `abstract_member` flags on members alone, CD-030).
- Not INT-071's: CD-030 gave the member flag the render reads; the
  class's own modifier needs a field of the entry (a contract row, the
  operator's) or a rule the consumer can read off the entry.
- Owner: INT-135 (D-750; the package forms left of INT-007): propose the
  contract's flag (a `Proposed` row) or derive the modifier, with the
  consumer's TS2511 as its test.
- **Re-owned by INT-135 (2026-12-08, D-755) to INT-139:** no entry tells
  the class from a concrete one, so the flag is proposed (CD-043,
  `Proposed`); until it is decided the consumer accepts the `new`, which
  JavaScript runs.
- **Recorded by INT-135's review, round 1 (D-760):** the relaxation is
  row `package-abstract-class` of `docs/divergences.md` (`relax`, owner
  INT-139), test
  `a_packages_abstract_class_of_no_abstract_member_is_constructible_until_cd_043`.
- **INT-135's review, round 2:** a class that inherits an abstract member
  it does not implement (`export abstract class Mid extends Base { name():
  string { return "m"; } }` over an abstract `Base.area()`; a consumer's
  `new Mid()`, TS2511 in TypeScript, `m.area()` a `TypeError` in ours)
  needs no row: the renderer marks it `abstract` from the chain since
  INT-135 (D-761 (8), `render.rs` `find_unimplemented_abstract`), so its `new` is TS2511.

## I-640 — The refusal of the type `typeof C` stands beside the checker's error of the flow

- Program (INT-071's rust review, round 3's fix check, 2026-12-07; the
  base at `74b150793` has it): `function main(): number { const n:
  number = 0 || Map; return n; }`; the same of `u ?? Map`, `Map!`, `c ?
  Map : 1` and `[n] = [Map]` at a place of another type.
- TypeScript: TS2322 "Type 'typeof Map' is not assignable to type
  'number'." alone.
- Ours: that error, and beside it STC0025 "the type `typeof Map`": the
  composite expression's own type is the constructor's, which the
  lowering does not write (row `construct-signatures`, O-64), and its
  refusal is of the type, not of the place, so the error at the
  declaration's name is no root of it (`covering`). A class value alone
  at such a place is the checker's error alone since INT-071 (D-737,
  `classes::is_place_rejected`).
- Owner: PRF-013 (the constructor's type, feature `class-values`, a form
  only the checker tells; EXT-001 its contract form): with the type
  written, the
  refusal is gone; until then the program has an error either way, and
  the refusal names a type the repair of the error removes.

## I-641 — Upstream note: a private static read before its initializer throws `ReferenceError`

- Program (INT-130's behavior review, round 1, 2026-12-07): `class Counted
  { static first: string = attempt(() => Counted.peek()); static #s = 1;
  static peek(): number { return Counted.#s; } }` and `class Stored {
  static first: string = attempt(() => Stored.s); static accessor s = 1;
  }`, where `attempt` names the error class it catches.
- TypeScript: accepted (TS2729 reports a direct read only). JavaScript:
  `TypeError` for both (no such private name on the class yet).
- The back end at `4df3e80e`: `ReferenceError: Cannot access 'Counted'
  before initialization`, the guard of the static's global (O-164's
  throw, decided for a public static, where JavaScript reads `undefined`).
  The tree is the program's (a `GlobalRef` of the static's global).
- Proposed fix (a runtime change): the guard of a private static's global
  throws `TypeError` with JavaScript's message.
- Upstream issue SUB-2659 (filed 2026-12-07); row
  `private-static-early-read` (runtime); parity
  `940_private_static_read_before_its_initializer.ts` with its ledger
  entry.
- The brand check (INT-130's behavior review, round 2, 2026-12-07):
  `class A { static early: boolean = A.probe(); static #s = 1; static
  late: boolean = A.probe(); static probe(): boolean { return #s in this;
  } }`. JavaScript: `false true`; ours `true true`: the contract's test
  (`o === C`, or the constant D-746 folds `#s in this` of a known class
  to) has no state of a private static not yet defined, the same gap.
  The fix extends to it: the static's state decides the brand check (a
  `TypedAst` form or an operand that reads it). SUB-2659 (comment
  2026-12-07); parity
  `943_private_static_brand_check_before_its_initializer.ts` with its
  ledger entry.

## I-642 — A private name read on a union one of whose members is an intersection is refused

- Program (INT-130's behavior review, round 1, 2026-12-07): `class A { #x
  = 1; static g(o: (A & { k: number }) | A): number { return o.#x; } }`.
- TypeScript: accepted; JavaScript `1`.
- Ours: STC0025 "a `PropertyAccessExpression`": the private route views a
  union whose every member is an instance of the declaring class (the
  dispatch's class view) and an intersection by its instance part (a
  checked cast), not a union holding an intersection. The public `o.x` of
  the same receiver lowers.
- Owner: INT-131 (the members a value reaches in two ways): the union's
  view with each intersection member viewed by its instance part.

## I-643 — A read narrowed by a brand check in a static member of a generic class is refused

- Program (INT-130's behavior review, round 1, 2026-12-07): `class Box<T> {
  #v: T; constructor(v: T) { this.#v = v; } static peek(o: object):
  unknown { return #v in o ? o.#v : "none"; } }`.
- TypeScript: accepted; JavaScript `q none` of `Box.peek(new Box("q"))`
  and `Box.peek({})`.
- Ours: STC0025 "the type `Box<T>`" (D-748): the pin narrows `o` to the
  class's declared type, whose `T` no static member has; the tree cannot
  name it there (before D-748 an internal failure, "a type names a type
  parameter outside its scope"). The bare test (`if (#v in o)`) lowers.
- Owner: INT-098 (the refusal "the type `…`", as the typed-AST stage's
  `owners.tsv` has it; behavior review round 2 moved it from PRF-008,
  whose rows are §2 divergences): the narrowed read at the class's
  instance whose own type parameters are each its constraint, as a static
  member sees any instance.

## I-644 — A package class whose only private member is an auto-accessor's storage renders `#private;`

- Program (INT-130's behavior review, round 2, 2026-12-07): a package's
  `export class P { accessor x = 1; }`, and a consumer's `const p: P = {
  x: 2 };`.
- TypeScript: its declaration emit is `accessor x: number;` with no
  `#private`, and the consumer's literal is accepted with no error (tsc
  6.0.3 against that declaration). In `submilli` mode O-30
  (`nominal-classes`) rejects the consumer's program anyway: the
  diagnostic differs, not the outcome.
- Ours: the rendered surface (`global_scope/render.rs`, upstream's
  `TypeKind::has_private_names`) counts the storage field
  `#x_accessor_storage`, so it writes `#private;` and the checker reports
  TS2741 naming `#private` (where TypeScript accepts).
- Why not fixed in INT-130: the declaration has no mark of a storage (a
  field of a private name the class did not write); its name alone
  (`#x_accessor_storage`) is also one a class may declare beside a
  getter `x`, which TypeScript renders `#private` for.
- Owner: INT-135 (D-750; the package forms left of INT-007): render `#private;`
  only for the private names the source declares, by the class's
  declaration where the package's source is at hand, or a storage mark
  proposed for `FieldSig` (a contract row).
- **Closed by INT-135 (2026-12-08, D-758):** the storage is named
  `#x accessor storage` (a name no identifier holds), and the renderer
  writes `#private;` only for a private name other than such a storage
  (`has_declared_private_names`; test
  `the_class_forms_of_the_repin_render_as_typescript_declares_them`).

## I-645 — A package's class named by its import, written in error, is reported as a reference

- Program (INT-128, 2026-12-07): a package's `export class R { static f:
  number = 1; static get g(): number { return 1; } }`, and a consumer's
  `R.nope = 2;` (TS2339 at `nope`) or `R.g = 2;` (TS2540 at `g`).
- TypeScript: the one error.
- Ours before: the error, and STC0025 "the reference to `R`": the search
  under the write's placeholder (`expressions`' `search_under`) walked the
  receiver as a value, since `names_class` reads the import's alias
  symbol, no class's; a package's class is read as no value, so the walk
  refused it, beside the error. A script's own class (`L.s = 2`) gave the
  error alone.
- Fixed in INT-128 (D-751 (6)): `names_class_searched` takes a package's
  class by its import, for the search and for a write of a static no
  class declares. Test: `crates/submilli-tsc/tests/lowering_packages.rs`
  (`a_packages_class_written_in_error_is_searched_by_its_import_not_read_as_a_value`).

## I-646 — A consumer's value use of a type-only class under `@ts-ignore` runs

- Program (the INT-128 review, round 1): a package's `class C { v = 1;
  static s = 2; }` and `export type { C };`; a consumer's `import { C }
  from "@acme/p"; // @ts-ignore` then `console.log(new C());` (or `class
  M extends C {}` under the directive, or a dependent package's `new
  C()`).
- TypeScript: TS1362, which the directive hides; JavaScript fails at the
  module's link, as the package's module exports no value `C`.
- Ours: the program lowers with no diagnostic and constructs through the
  class's own function, which the package exports; `// @ts-ignore C.s`
  is refused ("the reference to `C`"), so two value uses of one name
  disagree.
- Owner: INT-135 (a dependency's classes read by a consumer): a value use
  of a `type_only` class or enum is the planned refusal of the use, as a
  hidden class's is. Condition: with INT-135's static forms.
- **Closed by INT-135 (2026-12-08, D-759) as a planned refusal:** each
  value use of a type-only name under a directive is refused at the name
  ("the value of `C`, which a type-only import or export names,", owner
  PRF-002), its place's one error (test
  `a_type_only_values_use_under_a_directive_is_a_planned_refusal`).

## I-647 — A consumer's use of a package class's private static under `@ts-ignore` compiles

- Program (the INT-128 review, round 1; the base has it for static
  methods and fields): a package's `export class Box { private static
  pm(): number { return 1; } private static pf: number = 2; private
  static get priv(): number { return 3; } }`; a consumer's `//
  @ts-ignore` then `console.log(Box.pm());`, `Box.pf` or `Box.priv` (or a
  write of a setter whose half is private).
- TypeScript: TS2341, which the directive hides; JavaScript reads the
  value (privacy is the checker's alone).
- Ours: the program lowers with no diagnostic and calls the private
  member's function, which the package does not export (upstream's
  `static_export_entries` exports public and protected statics alone), so
  linking fails.
- Owner: INT-135: refuse the use as a planned refusal (the function is
  not on the package's surface), or export what a use may reach.
  Condition: with INT-135's static forms.
- **Closed by INT-135 (2026-12-08, D-759) as a planned refusal, owner
  INT-138 (CD-045):** each access of another package's `private` static is
  refused ("the private static `Box.pm` of another package's class"), with
  the element accesses TypeScript accepts (I-658); exporting the package's
  entries alone does not link, as a consumer's codegen imports no private
  static (test
  `a_private_static_of_another_packages_class_is_a_planned_refusal`).

## I-648 — A predicate whose type intersects its own class is refused in the class's method

- Program (the INT-128 review, round 1): `class Opt { v: number |
  undefined = 1; isSome(): this is Opt & { v: number } { return this.v
  !== undefined; } }` with a call `o.isSome() ? o.v + 1 : 0`; the
  parameter form `isSome(x: unknown): x is Opt & { v: number }` and a
  result `m(): Opt & { v: number }` in the same class.
- TypeScript: accepted; JavaScript gives `2` for `new Opt()`.
- Ours: STC0025 "the type `Opt & { v: number; }`" at the predicate (or
  the result): an intersection of a class with an object type does not
  lower inside that class's own body, though it lowers outside it (`function
  isSome(o: Opt): o is Opt & { v: number }` runs). Before INT-128 the `this`
  form lowered, as the tree wrote no predicate of `this` (D-357), and the
  parameter and result forms were refused already (the method's predicate
  as "a `MethodDeclaration`", which INT-128 makes the type's own refusal
  at the predicate, D-751 (9)).
- Also (the INT-128 fix check): a call's predicate of `this` instantiated
  at a narrowed receiver, outside the class: `class Node1 { next: Node1 |
  undefined = undefined; hasNext(): this is { next: Node1 } { … }
  isSelf(): this is this { return true; } }` and, in `main`, `if
  (n.hasNext()) { c = `${n.isSelf()}`; }`: the call's predicate is `this`
  at the receiver's narrowed type, `Node1 & { next: Node1; }`, refused as
  that intersection (STC0025 "the type `Node1 & { next: Node1; }`"). The
  base wrote no predicate of `this` and ran it (`true`).
- Owner: INT-098 (the type `…` refusals): the class's intersection in its
  own body, and a class's intersection with an object type at a call.
  Condition: none beyond INT-098's order.

## I-650 — An export name holding `#` takes a class static's or a closure cache's mangled name

- Program (found by INT-133's behavior review, round 2, 2026-12-07): a
  package `@t/lib` of the module `lib`: `export class C { static s():
  number { return 1; } } function f(): string { return "x"; } export { f
  as "C#static#s" };`, and a consumer `import { C, "C#static#s" as g }
  from "@t/lib"; function main(): string { return \`${C.s()} ${g()}\`; }`.
  The same with `export { f as "a#<closure>" }` beside an exported
  `function a`.
- TypeScript: both accepted (an arbitrary module namespace name);
  JavaScript gives `"1 x"`.
- Ours: the package compiles, its declaration holds the value
  `C#static#s` under `@t/lib#C#static#s`, the name of `C.s`'s function;
  the consumer's `C.s()` and `g()` are both `Call { mangled:
  "@t/lib#C#static#s" }`. Since INT-133 a caller's declaration of that
  shape is rejected before the scope is built (D-752: a value under a
  class static's or a closure cache's name), so the consumer fails with
  the malformed-declaration failure instead of binding both calls to one
  function; the package's own compile still writes it.
- Upstream: the same cause as I-619 (`mangle` joins names with `#`
  unescaped; SUB-2639); an export name is a second path to it (added to
  SUB-2639 as a comment, 2026-12-07).
- Owner: INT-134 (a package's modules and entries): refuse an export name
  that holds `#` as D-725 refuses such a module path (STC0025, planned
  until SUB-2639 decides an escape), or escape it if CD-040 is revived.
- **Closed by INT-134 (2026-12-07, D-754) as a planned refusal:** an
  export name holding `#` of a script or of a package's root module (whose
  names are mangled `<package>#<name>`) is `not-lowered` (STC0025 "the
  export name `C#static#m`, which holds `#`", each name its own), until
  upstream decides an escape (SUB-2639, to which this second path was
  added as a comment; owner INT-137, which lifts it then); a non-entry
  module's export names are its surface's keys and lower. Tests: `tests/lowering_package_modules.rs`
  (`an_export_name_of_the_packages_that_holds_the_separator_is_a_planned_refusal`,
  `a_modules_export_name_that_holds_the_separator_is_its_own_surfaces`),
  `tests/lowering_modules.rs`
  (`a_class_exported_under_several_names_has_each_entry_once`).

## I-651 — Upstream note: the type-limit preflight does not measure index keys

- Program (found by INT-133's rust review, round 2, 2026-12-07): a
  caller's `@acme/kit` declares the interface `I` with an index
  signature whose key is `Array` nested 4,000,000 deep; the script
  `import type { I } from "@acme/kit"; console.log(1);`.
- TypeScript: no such declaration is written (a key is `string`,
  `number`, `symbol` or a template); a package's limits reject it.
- Upstream (at `19268bf9`): `PackageDeclaration::check_type_limits`
  (`package_declaration.rs:279`) visits an interface's and a narrowing
  test's index values, not their keys, so a key past the type limits
  passes the preflight and reaches walks that assume the limits.
  Proposed fix: visit `index.key` beside `index.value` in
  `type_symbol_types` and `narrowing_check_types`. Linear: SUB-2678 (filed 2026-12-08).
- Ours: the renderer stops at its depth (`Limit`, "a declaration nests
  deeper than 1024 levels"); since INT-133 two declarations of one name
  are compared only after their keys are measured
  (`well_formed::check_measured`, the preflight's limit failure), as
  their comparison recurses (D-752). Test: `well_formed/tests.rs`
  (`twins_whose_index_keys_are_beyond_the_type_limits_meet_the_limit_on_a_small_stack`).
- Owner: none to build here; the upstream fix makes `check_measured`
  redundant (remove it at the re-pin that brings it).

## I-652 — Upstream note: a package's re-export of another package's value fails codegen

- Program (found by INT-134, 2026-12-07): `@t/base` exports `function
  double(n: number): number { return n * 2; }` and `let counter = 0`;
  `@t/mid` is `export { double, counter } from "@t/base";`; a script
  `import { double, counter } from "@t/mid"; function main(): number {
  return double(4) + counter; }`.
- TypeScript and JavaScript: accepted; `8` (the re-exported names are
  `@t/base`'s bindings).
- Upstream (at `19268bf9`): its own front end drops the re-export (I-055,
  SUB-1167). This compiler writes it: `@t/mid`'s `exports` holds
  `@t/mid#double` targeting `@t/base#double` (and `@t/mid#counter`
  targeting `@t/base#counter`), and its declaration the values as
  `@t/base` declares them. Codegen imports a dependency's function or
  global only where `DependencyUsage` notes a use in an expression or a
  statement; an export entry is none, so the compile of `@t/mid` fails
  with "checked package export function target exists" (and its global
  analogue). Proposed fix: note each export entry's target as a use of
  its dependency (`DependencyUsage` over `ta.exports`), so the import is
  emitted and the export re-exports it.
- A second cause (found by INT-134's behavior review, round 1): where
  `@t/mid` also calls the function it re-exports (`import { double } from
  "@t/base"; export { double }; export function quad(n: number): number
  { return double(double(n)); }`, a script printing `` `${double(4)}
  ${quad(1)}` ``, JavaScript `8 4`), `@t/mid` compiles, and the consumer's
  link fails with "imported function signature mismatch": `@t/mid`'s
  `runtime_functions` (codegen's `runtime_values::signatures`) list only
  its own functions, so the consumer imports `@t/mid#double` under
  another function type than the one `@t/mid` exports (`@t/base`'s).
  Proposed fix, beside the first: give a re-exported function's entry the
  signature its target declares in `runtime_values::signatures`. Parity
  case `packages/modules/reexport_used_across_packages` (`8 4`, removed
  with the refusal; INT-136 restores it), added to SUB-2672 as a
  comment, 2026-12-07.
- Ours: such a re-export is a planned refusal (STC0025 "the export of
  `double`, a function of another package, from a package"): INT-134's
  first build wrote the entry `@t/mid#double -> @t/base#double`, which
  its behavior review (round 2) found a contract divergence (the
  contract's entry names an internal symbol, so this fix alone is not
  upstream's; CD-041 proposes the form, a consumer reading
  `@t/base#double` itself, imported from the package its name names).
  The fixes below are part of what CD-041's build needs (INT-136).
- Linear: SUB-2672; CD-041's form is SUB-2675 (filed 2026-12-08), which
  replaces SUB-2672's proposed fix (commented there).
- Owner: INT-136 (builds CD-041 once approved, with the parity cases
  `reexports_across_packages`, `8 1 2 base 2 3 6`, and
  `reexport_used_across_packages`, `8 4`).

## I-653 — Upstream note: a package test's surface drops the values a module re-exports from another package

- Program (found by INT-134's behavior review, round 1, 2026-12-07): `@t/base`
  exports `function double(n: number): number { return n * 2; }` and
  `const three: number = 3`; `@t/geo`'s module `more` is `export {
  double, three } from "@t/base"; export function own(): number { return
  1; }`; a test of `@t/geo`, `import { double, three, own } from
  "../src/more"; function main(): string { return \`${double(4)} ${three}
  ${own()} ...\`; }`.
- TypeScript and JavaScript: accepted; `8 3 1 4` (with the package's
  `start()`, 4).
- Upstream (at `19268bf9`): `compile.rs` `own_test_surface` keeps of each
  module's surface only the values of the package's own tree
  (`ta.functions`, `ta.globals`), so `more`'s `double` and `three`, which
  name `@t/base`'s declarations, are missing from the test surface; the
  test then fails with TS2305 ("Module '"../src/more"' has no exported
  member 'double'"). Its own front end writes no such surface (I-055).
  Proposed fix: keep a module's re-exported values in the test surface
  as the module's surface holds them (the test imports them from the
  dependency, which the test links). Linear: SUB-2673.
- Ours: `more`'s re-export of `@t/base`'s values is a planned refusal
  under CD-041 (D-754 (4), since INT-134's behavior review, round 2),
  so no test reaches it; with CD-041 the test reads `@t/base#double`
  itself, and the surface needs it.
- Owner: INT-136 (builds CD-041 once approved, with the parity case
  `package_test_reexports`, `8 3 1 4`).

## I-654 — `imported_packages` holds what JavaScript evaluates, not every package whose code the Wasm imports

- Program (found by INT-134's behavior review, round 1, 2026-12-07):
  `@t/base` is `console.log("loaded"); export class C { v: number = 1;
  }`; a script `import { C } from "@t/base"; function main(u: unknown):
  string { const c = u as C; return \`${c.v}\`; }`.
- TypeScript: `C` is read only as a type, so the emit elides the import
  and JavaScript does not evaluate `@t/base` (no `loaded`).
- Ours since INT-134 (D-754 (1)): `imported_packages` is `{}` (the load
  is where TypeScript's emit keeps the statement), yet the script's Wasm,
  as upstream's codegen writes it, imports `@t/base#C#vtable`,
  `#constructor`, `#constructor_init` and `#get` from `@t/base` (the cast
  tests the class). At the base `import type { C }` already gave the same.
  The contract documents the field as what "embedders use … to install
  only the package modules the typed program imports"; at the pin only
  `check_discipline` reads it, and the parity crate links every package of
  the manifest, so nothing fails.
- Decision: the field keeps JavaScript's evaluation (a package whose code
  only a cast or a type test reaches is linked by its embedder from the
  dependency set, not evaluated); if an embedder installs packages from
  `imported_packages` alone, the field's meaning needs a contract row
  (what the Wasm links beside what JavaScript evaluates).
- Closed by INT-009 (the runtime integration proof ran upstream's
  embedders, its server, CLI and builder suites, with this compiler): no
  run fails to link. Reopened if an embedder installs from
  `imported_packages` alone and fails to link.

## I-655 — A package's export of a name the checker does not resolve, its error hidden by a directive, is dropped

- Program (found by INT-134's rust review, round 3, 2026-12-07): a
  package `@acme/p` whose root `lib` is
  `// @ts-ignore\nexport { zz } from "./a";\nexport const n: number = 1;`
  with `a` = `export const y: number = 1;`; likewise `// @ts-ignore` over
  `export { finalizer } from "./nope";`, `import { x } from "./nope";
  export { x };`, `export * from "./nope";` and `export { zz };`.
- TypeScript: each is an error (TS2305, TS2307 or TS2304) that the
  directive hides; JavaScript fails at link or load time (the module or
  the name does not exist).
- Ours (the base too, `exports.rs` `own_export_target`'s early return on
  `unknown_symbol`, and `star_exports` with no module): the package lowers
  with no diagnostic and the name is missing from its declaration. Since
  INT-134 a name that resolves to a symbol of no declaration
  (`export { undefined }`) is a planned refusal ("… a name no module
  declares, …"); a name the checker resolves to `unknown_symbol`, and a
  star of no module, are not.
- Owner: PRF-002 (row `suppression-directives`: a suppressed error stays
  reported in Submilli mode, the operator's O-10), which reports the
  hidden error; picked up with it. Until then the drop gives a consumer
  TypeScript's own error for the missing name.


## I-656 — A script reading a package class's static field does not load when the class's static setter writes the field (upstream)

- Program (found by INT-135, 2026-12-07): package `@test/lib` with
  `export class Settings { static level: number = 1; static set named(v: string) { Settings.level = v.length; } }`;
  a script ``import { Settings } from "@test/lib"; function main(): string { const before = Settings.level; Settings.named = "abc"; return `${before} ${Settings.level}`; }``.
- JavaScript (`tsc`, then node): `1 3`.
- Back end at the contract pin `19268bf9`: the script's module does not
  load, `type mismatch: expected (ref null $type), found f64` in `main`.
  The script's tree is a plain `GlobalRef` of
  `@test/lib#Settings#static#level` at `number`; codegen gives `main` the
  result type `(ref null 2)`. With an empty setter the script loads and
  runs. The package's declaration is the same from upstream's own front
  end and from this compiler's, and the defect is there without INT-135's
  listing (checked with the listing off).
- A second symptom (INT-135's behavior review, round 2): of a `string`
  field (`export class Base { static t: string = "bt"; static set
  shown(v: string) { Base.t = v; } }`, a script reading `Base.t`), the
  script does not link: "imported global type mismatch"; an empty setter
  makes it run. The same cause: the setter's write retypes the field's
  global for a consumer.
- Proposed fix (runtime): codegen types a script's functions by their own
  `return_type` whatever a dependency's static setter writes, and imports
  the field's global at its declared type.
- Upstream issue SUB-2676; runtime row `static-setter-field-load`
  (`docs/divergences.md` §12); parity case
  `packages/modules/static_setter_writes_its_field` with its ledger entry
  (stage `load`). Picked up at the re-pin that brings the fix.

## I-657 — A package test's view of a module's class has no statics

- Program (found by INT-135, 2026-12-07; the base has it): a package
  whose module `geo` (not the root) exports `export class Base { static
  count: number = 1; }`, and a test of the package
  (`PackageSurface::WithTestModules`) that imports `Base` from
  `../src/geo` and reads `Base.count`.
- TypeScript: accepts it; JavaScript reads the static.
- Ours (base): the test's global scope renders the module's class at the
  hidden place it shares with the owner's `runtime_types` entry (its
  layout, statics cleared, as upstream's), so the test's checker finds
  no static `count`.
- **Closed by INT-135 (2026-12-08, D-756):** a hidden place the test's
  module shares is re-hidden from the full declaration
  (`global_scope/render.rs` `rehide`); test
  `a_test_reads_the_statics_of_its_owners_modules_classes`
  (`lowering_package_modules.rs`), parity `test_module_listed_statics`.

## I-658 — A consumer's element access of a package class's `private` static would not link

- Program (found by INT-135, 2026-12-08): a package's `export class Box {
  private static pm(): number { return 1; } private static pf: number =
  2; }`; a consumer's `Box["pm"]()`, `Box["pf"] = 5`, `Sub["pf"]` of a
  `class Sub extends Box` of the package, `this["pm"]()` in a static of a
  `class Mine extends Box`.
- TypeScript: accepted with no error (an element access of a `private`
  member is no TS2341); JavaScript reads, writes and calls each.
- Ours (base): lowered, and the program does not link (codegen: `Call
  references unknown top-level fn @test/lib#Box#static#pm`): a package
  exports no `private` static (upstream's `static_export_entries`) and a
  consumer's codegen imports none (`imported_classes.rs`
  `public_statics`). INT-135 built the package's entries and ran the case
  through upstream's back end: the consumer's import is still missing.
- **Closed by INT-135 (2026-12-08, D-759) as a planned refusal, owner
  INT-138:** each access is refused ("the private static `Box["pm"]` of
  another package's class"), its one error; CD-045 (`Proposed`) proposes
  that a package export its `private` statics and a consumer's codegen
  import them. Test
  `a_private_static_of_another_packages_class_is_a_planned_refusal`.

## I-659 — A package's declaration lists every static a class's chain declares

- Program (INT-135's rust review, round 1, 2026-12-08): a package of a
  chain of `n` exported classes, each declaring `static s<i>: number`
  (`class C1 extends C0 { static s1 … }`, …), or of `n` exported
  subclasses of a class of `n` writable static fields.
- TypeScript: the declaration emit writes each static once, on its
  declaring class.
- Ours: each class lists every static it inherits as its own (D-756), a
  writable field as two own-property functions of the class
  (`static_shadows`): `n²` listed statics, and as many functions in the
  tree (`deep` of 400 classes: 159,600 functions, a 28 MB declaration,
  2.2 GB at peak; 800: 15 s, 8.5 GB). It ends, so it is D-204's work
  that grows faster than the source. Since D-760 a class no module
  exports gets no such own property (300 hidden subclasses of 300
  fields: none).
- Owner: HRD-002 (bounded work and memory): an own property made on the
  first write through a class (the back end's), or a listing the
  declaration resolves up the chain (CD-046's mark), would make it
  linear; until then a budget on the listing's size, measured, is the
  bound.

## I-660 — An element access of another package's `private` static by a key of several literals is not refused

- Program (INT-135's behavior review, round 2, 2026-12-08; the base has
  it): a package's `export class Box { private static pm: number = 1;
  static pub: number = 2; }`; a consumer's `function pick(k: "pm" |
  "pub"): number { return Box[k]; }`, `main` returning `pick("pm")`.
- TypeScript: accepted (an element access is no TS2341); JavaScript
  gives `1`.
- Ours: lowered, and upstream's codegen fails (Internal "top-level
  let/const recorded during codegen"): the package exports no `private`
  static (CD-045). D-759's refusal finds an access of a `private` static
  by the checker's symbol, which an element access by a key of several
  literals has none of. With `pm` public the program runs.
- Owner: INT-138 (CD-045): once a package exports its `private` statics
  the access lowers; until then the refusal should find each literal of
  the key's type along the receiver's class (`class_keys`), picked up
  with INT-138 or earlier if a consumer meets it.

## I-661 — A class's own `name` and `length` are read as a base's static of the name

- Program (INT-135's behavior review, round 2, 2026-12-08; the base has
  it in a script): `class Base { static name: string = "b"; static
  tag(): string { return this.name; } } class Sub extends Base {}`, and
  `` `${Base.name} ${Sub.name} ${Sub.tag()} ${Base.tag()}` ``.
- TypeScript: accepted (`static name` under `useDefineForClassFields`);
  JavaScript gives `b Sub Sub b`: each class has its own `name` (and
  `length`, its constructor's parameter count), which a base's static of
  the name does not reach through the subclass.
- Ours: `b b b b` in a script and in a package's own code (the lowering
  reads `Sub.name` as `Base`'s global). Since D-761 a package does not
  list an inherited `name` or `length`, and a consumer's use through a
  package's subclass is a planned refusal naming this issue.
- Owner: INT-098 (the audit that closes the full lowering): model a
  class's own `name` and `length` (the class's name and its
  constructor's parameter count) where a static of the name is read
  through a class that does not declare it, or refuse that read; then
  list them (D-761 (7)).

## I-662 — The engine's authority analysis reads a member of an `AliasRef` as no structural property

- Program (INT-008, D-763; upstream's authority test
  `typed_call_and_text_record_the_same_llm_call_capability_effect`):
  `import llm from "submilli:llm"; export function untyped(): boolean {
  return llm.text("m", "p").ok; }`.
- Ours: `llm.text`'s result is the `AliasRef` of the prelude's
  `Completion`, as the declaration names it. The engine's `accessor_for_type`
  (`authority.rs`) tests `is_structural_object()`, which is false for an
  `AliasRef` (it does not resolve the alias). So the route of `untyped`
  lacks the unresolved effect "structural property may invoke an
  accessor" that the engine gives on its own front end's tree, where the
  type is the alias with its body (`Alias`). The map on our tree is less
  conservative than on upstream's.
- Upstream's own front end writes `AliasRef` too (`infer/lookup.rs`, for
  recursive and generic aliases), so the gap is upstream's analysis, not
  our tree's form.
- Proposed fix (upstream): `accessor_for_type` resolves an `AliasRef`
  through the declarations before it tests the receiver, as the
  analysis's other type walks do. Linear: SUB-2679 (filed 2026-12-08).
- Listed on INT-009's adoption list (`docs/integration-proof.md`); owner
  upstream (SUB-2679). The parity test states the difference under the
  cause `ALIAS_REFERENCE` and fails once a re-pin brings the fix.

## I-663 — A `let` of no type or initializer in unreachable code is typed `unknown`

- Program (the pin's `compiler/exhaustiveSwitchImplicitReturn.ts`, found
  by INT-008's `typed` stage): `function foo2(bar: "a"): number {
  switch (bar) { case "a": return 1; } let unusedVariable; }`.
- TypeScript: `unusedVariable` is `any` in the `.types` baseline (an
  evolving `let` whose declaration no flow reaches).
- Ours: `unknown` in the tree. The divergence was in the case's
  `.divergences` file and no triage rule or issue named it. Since INT-008,
  submilli mode reports the statement as TS7027 (`allowUnreachableCode:
  false`), so the `typed` stage no longer compares it: this entry keeps it
  recorded.
- Owner: INT-127 (the `TypedAst` types the conformance finds differing
  from TypeScript's): type such a declaration as the checker does, or
  record why the tree's `unknown` means the same.

## I-664 — The engine's authority analysis gives an element read no accessor effect

- Program (INT-008's behavior review, round 1): `/** F. @param r R.
  @returns V. */ export function f(r: Record<string, unknown>): unknown {
  return r["x"]; }` (and `{ [k: string]: unknown }`).
- Upstream's tree: a `FieldAccess` or chain part, to which `authority.rs`
  gives the unresolved effect "structural property may invoke an
  accessor". Ours: the element read TypeScript means (an index read),
  which the analysis passes by (`_ => {}`), so route `f` has no effect.
  A record object may hold a getter in TypeScript, so the map on our
  tree is less conservative. Seen in upstream's curated packages
  (google-slides, fathom) by the reviewer's sweep.
- Proposed fix (upstream): the analysis treats an element read of a
  structural object as it treats a property read. Linear: SUB-2679 (filed 2026-12-08).
- Listed on INT-009's adoption list (`docs/integration-proof.md`); the
  curated comparison records each line (cause `I-664`). Since PRF-025
  (D-962) `fathom` and `google-slides` stop at row
  `path-narrowing-across-calls`'s errors, so only the lines of the
  packages that still compile on our tree are compared. Owner: upstream.

## I-665 — The engine's authority analysis gives an interface read no accessor effect outside a chain

- Program (INT-008's behavior review, round 1): `export interface
  Options { unfurl: boolean; notify: string[] } /** S. @param options O.
  @returns N. */ export function send(options: Options | null): number {
  return options?.notify.length ?? 0; }`.
- Upstream's tree: an `OptionalChain` whose `InterfaceProperty` part gets
  "interface property may invoke an accessor". Ours: held parts (D-403),
  a plain `InterfacePropertyAccess`, which `accessor_for_type` passes by
  for an interface receiver. The analysis treats one read two ways; on
  our tree the map is less conservative. The harness's cause
  `HELD_CHAIN` names it.
- Proposed fix (upstream): `accessor_for_type` gives an interface
  receiver the effect it gives the chain part. Linear: SUB-2679 (filed 2026-12-08).
- The mirror case (INT-009, upstream's curated packages `slack-bot`,
  `slack-user`, `x`, `xai`, `linear`): `metadata?.next_cursor` of
  `metadata: Metadata | undefined`, `Metadata` an interface of no method
  (our tree's structural object). Our held parts read a structural object
  and get "structural property may invoke an accessor"; the engine's
  chain part `Field` tests its receiver type `Metadata | undefined`,
  which `strip_null` leaves a union with `undefined`, so no effect. Here
  the map on the engine's own tree is the less conservative one.
  Proposed fix (upstream, the same issue): the chain part's receiver
  drops `undefined` too (`strip_nullish`), as a chain reads it only
  where it is present.
- Listed on INT-009's adoption list (`docs/integration-proof.md`); owner
  upstream. The curated comparison records them
  (`tests/rules/curated-outcomes.tsv`, cause `I-665`), and the fix's
  re-pin moves those lines.

## I-666 — A template of a value is named `String` on our tree, `toString` on the engine's

- Program (INT-008's behavior review, round 1): in a package that calls
  `check()`, `` post("a", `b${input}`) `` of `input: Input` (an
  interface) after `check("x/send", { reached: input.text })`.
- The engine's `check_discipline` finds the escape on both trees, worded
  "caller-supplied `input` is passed to `String`" on ours, which writes
  the template's ToString as JavaScript runs it, and "`input` has
  `toString` called on it" on its own front end's. Only the wording
  differs; no ported test states it.
- Listed on INT-009's adoption list (`docs/integration-proof.md`); owner
  upstream. Upstream's curated packages reach no such template (the
  curated comparison has no line of it).

## I-667 — An object literal at a class's type traps at run time

- Program (found by INT-010's guard audit, 2026-12-08; the base gives
  the same, no missing read involved): `class K { a?: number; } function
  f(): K { return { a: 1 }; }` and `String(f().a)` in `main`.
- TypeScript: accepted (a class's instance type is structural).
  JavaScript: `"1"`.
- Ours: the back end traps `cast failure`: the literal is no instance of
  the class the tree's type names.
- Owner: INT-098 (the audit that closes the full lowering): lower such a
  literal as TypeScript's value means it, or refuse it as a planned
  `not-lowered` with its owner.

## I-668 — A narrowed read of a tuple past its length is an internal failure

- Program (INT-010's rust review, round 3; the base gives the same):
  `function f(t: [number, number]): unknown { do { } while (!t[2]);
  return t[2] ?? 1; }`.
- TypeScript: TS2493 ("Tuple type '[number, number]' of length '2' has
  no element at index '2'") at both reads; the program has errors, which
  the lowering still lowers (D-235).
- Ours: besides the diagnostics, an internal failure "a narrowed read's
  path is not the reference its source reads", so nothing is published.
  INT-010 reaches it in one more form, where a `??` now keeps its right
  operand on a read that may miss (`u8[9] ?? t[2]` after the loop), whose
  right operand the base dropped unlowered.
- Owner: INT-098 (the audit that closes the full lowering): the narrowed
  read of an element TypeScript rejects is lowered as its own read, or
  covered by the error's root.

## I-669 — A read TypeScript narrows to `never` at a check throws

- Program (INT-010's rust review, round 3): `function main(): number {
  const xs: number[] = []; return xs[0] ?? (xs[0] ?? 1); }`; likewise
  `if (xs[0] === undefined && xs[0] === undefined) return 1;`.
- TypeScript: accepted; the inner `xs[0]` (a reference it narrows) is
  `never` there. JavaScript: `1`.
- Ours: `MissingValueError: index 0 is out of range for \`xs\``: a read
  typed `never` is no read row `missing-value` decides
  (`decided_type`), so its check keeps no missing path, while
  `sole_left_operand` keeps both operands of a `never` left side (D-665).
- Owner: INT-141 (with D-768's places TypeScript narrows by flow): a read
  TypeScript narrowed to `never` by a check of the same reference takes
  the missing path of its own check.
- INT-140 (2026-12-08): the chain form, `v?.x === undefined && (v?.x ??
  7) === 7` of a `const v = xs[i]` with `i` out of range, throws alike: TypeScript narrows `v` to `never`
  in the right operand, so that chain's type is `never` and it stays the
  plain access (a lowering test holds the form). Same owner.
- Done by INT-141 (D-781): a `Narrowed` read typed `never` whose plain
  read may miss is a missing read at its own check, read there as the
  plain read (`missing_reads`' `Pass::unnarrow`); a chain TypeScript
  narrowed to `never` at a check of its own is lowered at `undefined`
  (`chains::chain_type`). Tests: `tests/lowering_stored_reads.rs`
  (`a_read_narrowed_to_never_at_a_check_takes_its_missing_path`).

## I-670 — The engine's authority analysis notes a built-in's construction as an unresolved call on its own tree

- Program (INT-009, upstream's curated packages `fathom` and
  `salesforce`): `export function noteContent(body: string): string {
  return new TextEncoder().encode(body).toBase64(); }`.
- The engine's front end's tree calls the class constructor by its
  mangled name, which the analysis's `direct_call` finds neither among
  the package's callables nor its known functions, so `noteContent` and
  its callers get the unresolved effect "unresolved direct call target".
  Ours constructs the built-in through the constructor interface the
  prelude declares (D-763's cause "a built-in constructed through its
  constructor interface"), a call of a runtime's value the analysis
  resolves, so no such effect.
- Neither map misses an authority: a `TextEncoder` has none. The
  engine's own tree is the more conservative one, spuriously.
- Proposed fix (upstream): the analysis's known functions hold the
  prelude's class constructors. An item of INT-009's adoption list
  (`docs/integration-proof.md`); no upstream issue is needed for the
  switch to this compiler, which does not give the effect.
- Owner: upstream, by INT-009's adoption list (`docs/integration-proof.md`
  § "The engine's analyses"); the curated comparison listed the lines
  (cause `I-670`) until PRF-025 (D-962), since which `fathom` stops at row
  `path-narrowing-across-calls`'s errors and `salesforce` at I-801's; the
  rules test `check_discipline` keeps the cause
  (`harness::BUILT_IN_CONSTRUCTED`).

## I-671 — Upstream's curated packages use forms TypeScript rejects

- Programs (INT-009, the curated comparison):
  - a reserved word bound by an import, `import { get, delete } from
    "submilli:http";` (`github`, `gmail`, `google-calendar`,
    `google-drive`; TS1003 "Identifier expected." and, at the call
    `delete(…)`, TS1109 "Expression expected.");
  - `in` of a value typed `unknown` (`"type" in value` with `value:
    unknown`, `notion`'s `discovery.ts` and `views.ts`; TS18046 "'value'
    is of type 'unknown'.").
- TypeScript rejects both: a reserved word is no binding name (import it
  renamed, `import { delete as del }`, or read it off a namespace import,
  `http.delete(…)`), and `in`'s right operand must be an object type
  (`typeof value === "object" && value !== null && "type" in value`).
  Upstream's own parser and checker accept them (its dialect).
- Ours: TypeScript's errors (D-173), so the four packages and `notion`
  do not compile through this compiler. The other curated packages that
  TypeScript rejects used forms of Submilli rows PRF-012 built
  (`catch-binding-error`: `posthog`, `browserbase-stagehand`;
  `typed-multi-catch`: `browserbase-stagehand`; `named-iterator-protocol`:
  `google-docs`'s `for … of map.values()`), which those rows accept since
  (D-791, PRF-012).
- Owner: upstream (rule 3 does not apply: no back end is involved; the
  packages are upstream's sources): an item of INT-009's adoption list,
  the packages rewritten in TypeScript before the switch to this
  compiler. The curated comparison records each error (cause `I-671`).

## I-672 — A generic `main`'s entry type arguments had no runtime test

- Program (INT-009, upstream's fixture `generic_main_bound.ts`):
  `function main<Y extends { tags: Set<{ tagName: string }> }>(): number
  { return 0; }`, or a bound that is a recursive alias (`type Tree = {
  label: string, kids: Tree[] }`, `main<W extends Tree>`).
- JavaScript: runs (`0`).
- Was: the engine's codegen failed with an internal failure ("per-name
  string global recorded for cast-target field", "recursive runtime
  validator pre-allocated during discovery"): its entry call passes each
  type parameter of a script's `main` its bound (or `unknown`,
  `entry_type_arguments`) and builds the argument's descriptor from the
  bound's runtime test, which upstream's front end records where it adds
  `main` (`infer/mod.rs`, `add_typed_function`) and the lowering did not.
- Fixed in INT-009: `record_entry_type_arguments` (`lowering/
  runtime_entries.rs`) records them, a package's `main` excepted, as
  upstream's. Tests: `lowering_runtime_tests.rs`
  (`the_type_arguments_the_entry_passes_a_generic_main_are_tested`,
  `only_mains_type_parameters_are_the_entrys`), `lowering_packages.rs`
  (`a_packages_main_is_no_entry_whose_type_arguments_are_tested`),
  `a_large_generic_main_bound_is_decided_within_the_type_limits`, parity
  script `963_generic_main_bounds_the_program_names_nowhere_else.ts`.

## I-673 — An object type's runtime test admits no primitive and no collection

- Program (INT-009, upstream's fixture `builtin_object_slots.ts`; the
  cast case of I-229): `const t: unknown = "abc"; (t as { length: number
  }).length`, and an array or a `RegExp` cast so.
- JavaScript: `3`; TypeScript relates `string` to `{ length: number }`,
  and the checked cast passes what TypeScript's assignability admits
  (O-40).
- Ours: `TypeError: type mismatch: expected { length: number }, got
  string`. Upstream's front end records an object type's runtime test as
  an `InterfaceNarrowingTest` of its fields whose carriers are the
  primitives and collections assignable to it (`interface_narrowing_test`'s
  `Type::Object` branch, `infer/classes.rs`); the lowering's
  `interface_test` has no such branch and records the type's `Shape`,
  which the back end tests as an object alone. Through the engine's own
  front end the same program runs (`3`); its function case (`(f as {
  length: number }).length` of a closure) fails there too ("got
  function"): upstream's object branch adds no function carrier.
- I-229 named SUB-2433 as the cast case's root: the first failure is
  ours. The ledger's entry of `553_casts_of_values_at_object_types.ts`
  stays under SUB-2433 until INT-142 builds the branch, which then
  re-reads what the script's remaining failure is.
- Owner: INT-142 (the object branch: members, index signatures, the
  carriers by TypeScript's assignability over the object type's
  instance, as `interfaces`' families do for an interface).
- Fixed in INT-142 (D-784, D-789): `interfaces::object_test` gives an
  object type the lowering writes an `Interface` test of its fields and
  index signatures, with the carriers TypeScript's assignability relates
  to it (strings, arrays, functions, maps, sets, …), where a carrier or a
  waived member sets it apart from its `Shape` test. SUB-2433 was ours.
  Tests: `lowering_runtime_tests.rs` (`an_object_type_the_script_writes_
  carries_the_values_assignable_to_it`), parity `976_object_type_tests_by_
  assignability.ts`, `981_closure_of_an_object_type_given_an_array.ts`;
  `553` now in the ledger under SUB-2466 (I-307).

## I-674 — A property name holding a lone surrogate is lowered as U+FFFD

- Program (INT-009, upstream's test `stdlib::cost::tests::
  a_bad_report_is_a_catchable_type_error`): `const o: { [k: string]:
  number } = { "\ud800": 1 }; Object.keys(o)[0].charCodeAt(0)`.
- JavaScript: `55296`. Ours: `65533`: a string literal's value is
  written in upstream's literal encoding (`literal_text`), but a property
  name is the checker's name read by `text_of`, which decodes the port
  form lossily. Through the engine's own front end: `55296`.
- Owner: INT-142 (every name the lowering writes of a property, key or
  member read through `literal_text`'s encoding, with a run test per
  route).
- Fixed in INT-142 (D-786): the lowering keeps every name in upstream's
  literal encoding (`sources::literal_text`), and each checker lookup by
  such a name converts it back (`sources::port_text`). Tests:
  `lowering_keys.rs` (`a_name_holding_a_lone_surrogate_is_written_in_the_
  contracts_encoding`), `literal_text.rs` (`port_text_inverts_literal_
  text`), parity `978_lone_surrogate_names.ts`.

## I-675 — A wrapper interface's test requires a member every object has

- Program (INT-009, a variant of upstream's fixture
  `wrapper_interface_methods.ts`): a class `CustomBool` with `valueOf` and
  `toString` but no `toJson`, written through a `Holder.val: Boolean |
  { flag: boolean }` that `BoolHolder` narrows to `Boolean`.
- TypeScript accepts the write: the prelude's `Object` declares `toJson`,
  which every object type has. JavaScript: runs.
- Ours: the field's guard throws: `Boolean`'s test lists `toJson` among
  the members a structural value must hold. (Upstream's own checker
  rejects the write, its relation not counting `Object`'s members.)
- Owner: INT-142 (a member of the prelude's `Object` is no required
  member of an interface's structural test, as `has_member` already
  reads it for carriers).
- Fixed in INT-142 (D-784): `interfaces::waive_object_members` makes a
  member the prelude `Object` declares, at a type TypeScript relates to
  the interface's, optional in the test and not among its `methods`.
  Tests: `lowering_runtime_tests.rs` (`a_member_every_object_has_from_
  object_is_no_member_a_test_requires`), parity `977_prelude_object_
  members_in_interface_tests.ts`.

## I-676 — A generic function type's own type parameters are renamed in a declaration

- Program (INT-009, upstream's tests `docs_view::tests::selected_docs_
  preserve_generic_function_types_in_predicates` and `packages::tests::
  editor_predicates_preserve_enum_members_and_callable_binders`):
  `export function isIdentity(value: unknown): value is <T>(item: T) =>
  T`.
- Upstream renders `value is <T>(arg0: T) => T`; ours, `<T_1>(arg0: T_1)
  => T_1`: the lowering names a generic function type's type parameters
  afresh (`own_type_parameter_name`, INT-049), so that no name binds one
  in scope; in a declaration, which a model reads, the source's name is
  the clearer.
- Owner: INT-142 (keep the source's name where no type parameter of
  that name is bound around the type).
- Fixed in INT-142 (D-787): `generic_values::kept_type_parameter_name`
  keeps the source's name where the script declares that type parameter
  and no other of the name, and no name given before is it. Tests:
  `lowering_generic_values.rs` (`a_generic_function_types_own_type_
  parameter_keeps_its_source_name`), parity `980_generic_function_types_
  by_source_names.ts`.

## I-677 — A checked host call that upstream's gate refuses fails in codegen

- Programs (INT-009, upstream's tests `stdlib::optional_tests::
  an_unknown_type_argument_is_refused_in_agents_words` and
  `finalizers::a_finalizer_value_type_the_runtime_cannot_check_does_not_
  compile`): `agents.run<unknown>(…)`; a `finalizer(key: string, value:
  Map<string, number>)`.
- Upstream's front end refuses them (`checked_call_gate`: a written
  `<unknown>` "would not verify anything"; the finalizer's "value type
  … cannot be verified at runtime"). TypeScript accepts both.
- Ours: the first lowers, and the engine's codegen fails with an
  internal failure ("a type the schema gate admitted has a descriptor
  schema"); the second compiles (the back end tests a `Map` by its
  carriers).
- Owner: PRF-009, row `host-generics` (O-98: a host function that
  deserializes needs a checkable type argument; `agents.run<unknown>`,
  `agents.run("r", "go")` with none, `llm.call<unknown>` and
  `llm.call("m", "p")`), as an error of the layer after the check. Until
  then such a program publishes nothing. The finalizer's value type is
  not a host generic: TypeScript accepts it, ours compiles and runs it,
  and upstream's refusal is its `finalizers` rule (row `finalizers`, not
  in this compiler, D-125).

## I-678 — Two runtime tests of a class's fields read the wrong type

- Programs (INT-009, upstream's fixtures `classes/field_narrowing_guard_
  ancestor_view.ts` and `wrapper_interface_methods.ts`): a field
  redeclared at a narrower type down a chain (`Root.value: unknown`,
  `Middle.value: Animal | null`, `Child.value: Dog | null`), and a
  `Boolean` field holding a class instance with `Boolean`'s members.
- JavaScript: `child.read() instanceof Animal` is `true`; the instance's
  `toString()` runs.
- Was: each guard threw `TypeError: field … holds a value its declaration
  does not admit`: an ancestor's guard read its field's type from the
  most-derived instance (`Dog | null`), and `Boolean`'s test admitted no
  structural value (upstream's `is_wrapper_interface` sets
  `shape_allowed`).
- Fixed in INT-009 (`runtime_tests.rs`: a field a subclass redeclares
  is read from its declaration; `interfaces.rs`: a prelude wrapper's test
  allows a shape). Tests: `lowering_field_checks.rs`
  (`an_ancestor_s_guard_tests_the_type_it_declares_the_field_at`),
  `lowering_runtime_tests.rs` (`a_prelude_wrapper_s_test_admits_a_shape`),
  parity scripts `964_an_ancestors_field_guard_at_its_own_type.ts`,
  `965_a_wrapper_interface_holds_a_class_instance.ts` and
  `966_a_generic_ancestors_field_guard_at_its_bindings.ts`.

## I-679 — An interface whose members a function has admits no function

- Program (INT-009's behavior review, round 1; upstream's fixture
  `interface_primitive_truthiness.ts`): `interface Sized { length?:
  number; label?: string }`, `const f: unknown = (n: number): number =>
  n; const s = f as Sized; `${s.label} ${s.length}``; the same with
  `interface Len { length: number }`.
- JavaScript: `undefined 1` and `1`. TypeScript relates a function type
  to both (a function has `length`; the global `Function` interface's
  members), and the checked cast passes what TypeScript's assignability
  admits (O-40).
- Ours: `TypeError: type mismatch: expected Sized, got function`. The
  lowering's interface test holds a function carrier only for an
  interface with a call signature (`interfaces::function_satisfies`,
  I-131); an interface without one, whose members a function value has,
  gets none. Upstream's front end passes the fixture. The base gives the
  same.
- Owner: INT-142 (beside I-673: the carriers by TypeScript's
  assignability, here a function's).
- Fixed in INT-142 (D-784, D-785): an interface or object type without a
  call signature holds `FunctionAny` where the checker relates `(...args:
  any) => any` to it (`function_satisfies_instance`): `Len` admits a
  function. The `Sized` program is not one: `Sized` is a weak type, a
  function type shares no property with it (TS2559), so TypeScript does
  not relate them and the checked cast throws, as O-40 says (D-785; the
  fixture is class `checked-as`). Tests: `lowering_runtime_tests.rs`,
  `lowering_bounds.rs`, parity `976_object_type_tests_by_assignability.ts`.

## I-680 — A narrowed element read keyed by a narrowed module-level binding is an internal failure

- Program (INT-009's behavior review, round 1; upstream's fixture
  `narrowing/dropped_index_path_hint.ts`):
  `class Leaf { z: number | null = 3; } const key: string | null = "k";
  function main(): number { const leaves: Record<string, Leaf> = { k: new
  Leaf() }; if (key !== null && leaves[key] !== undefined &&
  leaves[key].z !== null) { const n: number = leaves[key].z; return n; }
  return 0; }`.
- TypeScript: accepted; JavaScript gives `3`.
- Ours: an internal failure "the typed AST is invalid: a narrowed read's
  path is not the reference its source reads", so nothing is published.
  I-668 gives the same message for a program with errors (TS2493); this
  one has none. The base gives the same.
- Owner: INT-142 (the narrowed read's path for an element read whose key
  is a narrowed module-level binding, as the validator reads it).
- Fixed in INT-142 (D-784): `validate::is_named_constant` takes a
  binding's narrowed read with no chain as the binding's read. Tests:
  `lowering_narrowing.rs` (`an_element_read_keyed_by_a_narrowed_binding_
  is_narrowed_by_it`), parity `979_narrowed_key_of_a_module_binding.ts`.
  Upstream's fixture now compiles and returns `3`; it expects upstream's
  own refusal, which TypeScript does not make (class `upstream-rejects`).

## I-681 — The pin reports a destructuring hole past its default's length as an implicit `any`

- Program (INT-009's behavior review, round 1; upstream's fixture
  `parameter_pattern_default_padding.ts`): `function skipped([a, , c = 5]
  = [1]): number { return a + c; }`.
- TypeScript at the pin (and ours, its port): TS7031 "Binding element
  '(Missing)' implicitly has an 'any' type" at the hole. TypeScript 5
  reports nothing there: its `padTupleType` skips an omitted element. The
  pin's `padTupleType` (`checker/checker.go:17278`, `:17283`) tests
  `ast.IsOmittedExpression`, but the pin parses a hole in a binding
  pattern as a BindingElement with no name, so the hole is reported.
- A defect of TypeScript at the pin. The pin is the target (D-173), so
  the diagnostic stays; row `binding-hole-implicit-any`
  (`docs/divergences.md` §4). Never reported to microsoft/TypeScript or
  typescript-go (the operator, 2026-11-15).
- Owner: none while the pin has it; a re-pin onto a TypeScript that fixes
  it brings the fix.

## I-682 — Upstream's `expect-error` fixtures that TypeScript accepts, not yet attributed to a row

- Found by INT-009 (behavior review, rounds 1 and 2): 123 of upstream's
  fixtures and 1 workspace test expect an error that TypeScript at the
  pin does not give (class `upstream-rejects`, rows of
  `docs/integration-proof-failures.tsv`). 49 others and 2 tests are
  attributed to a `Planned` row of ours whose PRF row builds the error
  (class `planned:<row>`, `docs/integration-proof.md`).
- TypeScript is the target (D-173): none of these is a rule here without
  an operator-approved row. Each is either upstream's dialect, or the
  rule of a row of ours the attribution has not matched.
- Owner: PRF-010 (its row lists the runtime suite's by-design rejections
  for the operator): match each fixture to a row of
  `docs/divergences.md` or list it for the operator.

## I-683 — Type lines of upstream's TypeScript conformance that no rule attributes

- Found by INT-009: 194 distinct type lines of upstream's TypeScript
  conformance through our front end (`typescript` rows of class I-683 in
  `docs/integration-proof-failures.tsv`; 31 of them upstream's front end
  gives too; 18 of them where the `typescript-narrowed` pass still
  differs) fall under none of the rules of `docs/integration-proof.md`
  § "The TypeScript conformance".
- What they hold, by the samples read:
  - the runner pairing a text with a same-span node of our tree: a
    template's conversion (`asOperator3`, `` `${123 + 456 as number}` ``
    paired with the `string`), a `case` comparison
    (`templateStringInSwitchAndCase`), a spread's key (`objectSpread`,
    `a` paired with `"a"`);
  - the contract's `Type`, which keeps no alias and writes a key set by
    its keys (`Record<K, V>` printed as its mapped type,
    `T[keyof S2]` as `T["a" | "b"]`);
  - differences of the baselines' `tsc` 5.9.3 or options;
  - possibly a lowering type that differs from the pin's:
    `function genericSpread<T, U>(t: T, u: U, v: T | U, w: T | { s:
    string }, obj: { x: number }): void { let x16 = { ...t, ...w }; }`
    lowers `x16` at `T`, where the pin types it `T | (T & { s: string;
    })` (`objectSpread(target=es2015).types`). The two are mutually
    assignable, but the tree's type is not the checker's.
- Owner: INT-142. Attribute each line against the pin's `.types` and the
  `typed` stage (INT-028); fix a lowering type that differs from the pin's,
  or record it.
- Attributed in INT-142 (D-788): none is a lowering type that means
  otherwise; every line has a class in `docs/integration-proof-failures.
  tsv` (65 `type-rendering`, among them `x16`, written `T` by the
  contract's `Type::union`, which drops a member another holds; 46
  `runner-same-span`; 32 `global-scope`; 16 `runner-held-chain`; 14
  `case-options`; 9 `error-line`; 4 `uninitialized-slot`; 4 I-614; 2
  `baseline-version`; 2 `any-unknown`).

## I-684 — A `?.` of a read that may find no value, of a type parameter's type, throws at a check

- Program (INT-140, 2026-12-08): `function f<T>(vs: { v: T }[], i:
  number): T | undefined { return vs[i]?.v; }` with `f<number>([], 0)`;
  likewise `vs[i]?.v === undefined` and `vs[i]?.v ?? d` of a `T extends
  number`.
- TypeScript: accepted (`vs[i]` is `{ v: T }`, so the `?.` tests nothing
  in its eyes). JavaScript: `undefined`, `true`, `d`.
- Ours: `MissingValueError: index 0 is out of range for \`vs\``: the
  chain's type has a type parameter member, so INT-140 keeps the plain
  access (D-775). INT-140's form would hold its missing value in a local
  typed `T | undefined` with a present flag (`has_present_flag`), which
  upstream's codegen marks present for an `undefined` initializer not
  listed in `widened_missing_reads`; a read of it at `T` (`function g<T
  extends number>(vs: { v: T }[]): T { return vs[3]?.v; }`) then gives
  `undefined` instead of throwing. Listing the initializer runs every
  form (the probe of INT-140: checks, places and the throw at `T`), a
  content divergence of the table: CD-047, `Proposed` (D-776).
- Owner: INT-143, once the operator approves CD-047. Parity `969`'s
  check "a type parameter's chain" states the throw until then; INT-143
  restates it.

## I-685 — A missing read's message names a conditional's first branch

- Program (INT-140's behavior review, round 1; the base has it for a
  local): `const v = c ? xs[i] : ys[i]; return v + 1;` with `c` false
  and `ys` empty, and the chain form `(c ? xs[i] : ys[i])?.x + 1`.
- JavaScript: no throw (`NaN`, `undefined + 1`); row `missing-value`
  throws `MissingValueError` naming the read that found no value.
- Ours (base): "`v` is missing: `xs[i]` on line 2 found no value", the
  first branch's read, though `ys[i]` missed (`origin_of` took the first
  part with an origin).
- Done by INT-140: a conditional whose branches may be missing by
  different reads is named whole ("`c ? xs[i] : ys[i]` on line 2"); one
  whose one branch may, by that branch's read
  (`the_messages_of_a_held_read_name_where_it_came_from`, parity `969`).

## I-686 — A read that is a `??`'s right operand under another `??` throws

- Program (INT-140's behavior review, round 1; the base has it):
  `ys[i] ?? ys[i + 1] ?? 8` of an empty `ys: number[]`, and the chain form
  `xs[i]?.x ?? xs[i + 1]?.x ?? 8`.
- JavaScript: `8`.
- Ours (base): `MissingValueError` at `ys[i + 1]`: the lowering dropped
  the outer `??`'s right operand (TypeScript types `ys[i] ?? ys[i + 1]`
  `number`, and `value_sources` did not follow a `??`'s right operand),
  and the post-pass took no `??` as a carrier of its right operand's
  missing value; `a ?? (b ?? 8)` and `||` ran.
- Done by INT-140 (D-777, superseding D-767's `??` clause): a `??`
  carries its right operand as a conditional its branches (`note_carrier`, `widen_parts`, `origin_of`; `value_sources`
  follows it), so `8` (`a_nullish_coalescings_right_operand_reaches_the_check_it_reaches`,
  parity `969`). A `??` whose value is stored into a local holding reads
  (`n = a ?? xs[5]`) now holds its right operand as `n = xs[5]` does
  (INT-010's test restated: JavaScript `1`).

## I-687 — A reference after many calls costs the checker a walk through each

- Program (INT-140's rust review, round 1; the base has it): a function
  with `const v0 = xs[0];` and a chain of 8,000 locals `const v{i} =
  v{i-1};`, then 8,000 statements `g(v7999 ?? "");`.
- The pin's checker: each reference's flow walk (`getTypeAtFlowCall` →
  `getEffectsSignature`) passes each earlier call's flow node, so the
  check grows about quadratically (2,000 locals 43–74 ms, 8,000 about
  385 ms, 16,000 about 1.37 s; the base and INT-140 alike). It is the
  pin's algorithm, not the lowering's.
- `lowering_missing_reads`' `a_chain_of_locals_is_decided_once_for_all_its_uses`
  timed that shape and flaked (2 of 5 runs past its bound); INT-140 put
  its uses in one array literal, which measures the lowering's
  once-per-local decision without the checker's cost (0.12 s, stable).
- Owner: HRD-005 (doubling-ratio scaling of the check), which judges the
  pin's own growth on such shapes.

## I-688 — Conditionals nested in `??` left operands grow about cubically in the check

- Program (INT-140's rust review, round 2; the base has it, with `.` as
  with `?.`): a `??` nested 200, 400 and 600 levels deep in the shape
  `((c ? E : xs[i]) ?? xs[i].p)`, each level's `E` the level below.
- Measured: 0.12, 0.86 and 3.07 s; the same with plain reads, so not
  the lowering's chain or missing-read work. It looks like the pin's flow
  walk (compare I-006, I-024). Round 3 of the review profiled it at 500
  levels: the time is the pin's checker (`check_expression_ex`,
  `get_type_at_flow_node`, `get_type_at_flow_condition`, `narrow_type`),
  the lowering's frames only callers; 300 levels 2.44 s with `.x` and
  2.43 s with `?.x`.
- Owner: HRD-005 (doubling-ratio scaling of the check and the lowering),
  which attributes it to the checker or the lowering and bounds it.

## I-689 — A check of an annotated local written only by an assignment throws through `?.` and `??`

- Program (INT-140's rust review, round 3; the `??` form is the base's):
  `interface P { x: number } function f(xs: P[]): string { let a: P; a =
  xs[5]; return String(a?.x === undefined); }` with `f([])`; likewise
  `(a ?? d).x`.
- JavaScript: `"true"`.
- Ours: "MissingValueError: `a` is missing: a read assigned to it found
  no value". The post-pass holds `a` (the assigned read), but the
  lowering's walk (`declaration_values`) takes a local's assigned values
  only where its written type names `undefined`, so the `?.` is the plain
  access and the `??` drops its right operand. `a === undefined` runs.
- Owner: INT-141 (stores of missing reads into places): the walk's
  criterion of a local's values made the pass's.
- Done by INT-141 (D-781): `declaration_values` takes the assigned values
  of a `let` with a written type and no initializer too, whose slot is the
  type with `undefined` (`uninitialized_slot`), as the post-pass holds the
  read. Tests: `tests/lowering_stored_reads.rs`
  (`an_annotated_local_written_only_by_assignment_keeps_its_check`).

## I-690 — A widening cast of a read that may miss throws before a check

- Program (INT-140's rust review, round 3; the base has it): `interface P
  { x: number } interface Q extends P { y: number }` with `(xs[3] as P)
  === undefined` and `(xs[3] as P)?.x === undefined` of an empty `xs:
  Q[]`.
- JavaScript: `true`.
- Ours: "index 3 is out of range for `xs`": the cast's operand is read
  at its type before the cast, which carries no missing read (only a cast
  whose target names `undefined` absorbs it, D-767). Identity casts,
  `satisfies` and `<P>` of the read's own type work.
- Owner: INT-141: a cast to a supertype carries its operand's missing
  value to the check, as a conditional does.
- Done by INT-141 (D-781): a cast with no run-time check (an upcast)
  whose operand may be missing is a carrier (`note_carrier`); widened at a
  check, its operand is typed with `undefined` and its target too
  (`widen_parts`). A downcast keeps its check and the read throws. Tests:
  `tests/lowering_stored_reads.rs`
  (`a_widening_cast_carries_the_missing_value_to_its_check`). A cast to
  `unknown` carries nothing yet: I-695 (INT-144).

## I-691 — A destructuring store of a read that may find no value into a place TypeScript narrows throws at the store

- Program (INT-141's own probe): `let G: number | undefined = 0;
  function f(xs: number[]): number { [G] = xs; return G === undefined ?
  1 : G; }` with `f([])`; likewise `({ k: G } = r)` of an empty
  `r: Record<string, number>`.
- TypeScript: accepted (`G` narrowed to `number` by the pattern's
  element). JavaScript: `1`.
- Ours: "MissingValueError: index 0 is out of range (length 0); use `??
  …` at the read, or `.at(0)`" at the store: sound (no later read at
  `T` reads `undefined`), but JavaScript stores `undefined`.
- Owner: INT-144 (D-782): the pattern's element reads recorded as row
  `missing-read-storage`'s stores, taken as `undefined`, and the rule
  deciding the reads they reach.
- Fixed in INT-144 (D-804): an assignment pattern's element that may find no value (TypeScript's property lookup over the source's union members) is a store of the rule into a place whose declared type names `undefined` (`stored_reads::note_pattern`, `is_pattern_store`); the lowering stores `undefined` there (`assignment_patterns::note_pattern_store`) and the rule decides the reads it reaches (`tests/lowering_stored_reads.rs`, `a_patterns_element_into_each_place_kind_is_a_store`; parity script `996_*`).

## I-692 — A stored read under `void`, as a comma's operand or tested by `instanceof` is the rule's error

- Program (INT-141's audit): `let G: number | undefined = 0; function
  f(xs: number[]): number { G = xs[5]; void G; return 1; }` with `f([])`;
  likewise `(0, G) ?? 1` (which TypeScript reports, TS2695, too), and
  `O instanceof K ? O.v : 70` after `O = ks[5]` (INT-141's review, round 2;
  JavaScript `70`); and (round 7) `G! ?? 18` (`value_use` climbs no `!`;
  JavaScript `18`) and a bare expression statement `G;`; and (round 8) a
  right operand of `??` or `||` whose value goes to an outer check:
  `G ?? G ?? 19`, `(G || G) ?? 20`, `(c ? G : 5) ?? (c ? 6 : G) ?? 7`
  (JavaScript `19`, `20`, `6`; `value_use` does not climb from a right
  operand).
- TypeScript: accepted (`G` narrowed to `number`, its value discarded or
  carried to `??`). JavaScript: `1`.
- Ours: STC0041 at `G` (row `missing-read-storage`, D-780): `void`'s
  operand and a comma's right operand are no check of
  `stored_reads::is_at_check`, so the read is a use at `T`. An
  over-rejection (no unsound acceptance): rare in written programs.
- Owner: INT-144 (row `missing-read-storage`'s next step): `void`'s
  operand as a use that discards the value, and a comma's right operand
  checked where the comma's value is, each with the post-pass taking the
  read as `undefined` there.
- Fixed in INT-144 (D-803): a discarded stored read (a statement, `void`, a comma's left operand), `instanceof`'s left operand and `!` (whose run-time test throws `TypeError`, O-42) are accepted; `(0, G) ?? 1` keeps only the pin's TS2695 (no rule error), `(0, G) + 1` is STC0041. `G ?? G ?? 19` stays STC0025: its right `G` is narrowed to `never` (I-704, INT-145). Tests: `discarding_testing_and_carrying_uses_accept_the_read`, `a_comma_operand_is_decided_where_its_value_goes`; parity script `997_*`.

## I-693 — A stored read where TypeScript takes it as `T | undefined` is not lowered yet

- Program (INT-141's review, round 1): `let G: number | undefined = 0;
  function main(): number { const xs: number[] = []; G = xs[5];
  console.log(G); return ("v=" + G).length; }`; likewise `show(G)` of a
  `v: unknown`, `String(G)`, `` `${G}` ``, `H = G` of another global `H:
  number | undefined` then `H ?? 3`, `o.v = G` then `o.v ?? 6`; also `let
  v; v = G; return v ?? 4` (an unannotated `let` with no initializer,
  round 2); and (round 3) a generic `id(G) ?? 2` of `id<T>(x: T): T`, a
  spread literal `{ ...{ a: G } }`, an array spread `[...[G]]` or a rest
  argument `f(...[G])`, and `case G:` of a `switch` (STC0041 or STC0025
  where TypeScript takes the value at `T | undefined` or compares it).
- TypeScript: accepted. JavaScript: prints `undefined`, gives `11` (`3`,
  `6`). Row `missing-read-storage` (O-137) types the place `number |
  undefined` here, which each of these uses takes.
- Ours: STC0025 at `G`, "this compiler cannot lower `G`, which may hold the
  missing value of a read stored into it, where it is taken as `number |
  undefined` to the runtime's typed AST yet" (`stored_reads::
  takes_undefined_where_used`, D-780): the post-pass retypes a stored read
  only at row `missing-value`'s checks and places, and an `unknown` slot, a
  string conversion or a store into another narrowed place would need the
  consumer lowered at `T | undefined` (and, for a store, its reads decided
  in turn).
- Owner: INT-145 (split from INT-144, D-801): lower these uses at `T | undefined` (the read as the
  place's plain read, the consumer at the union), and decide the reads of a
  place stored from such a read.
- Fixed in INT-145 (D-810, D-811): each use that takes the read as `T |
  undefined` takes it as it is (`console.log(G)` and `"v=" + G` give
  `undefined` and `11`, `show(G)`, `String(G)`, `` `${G}` ``, `H = G; H ??
  3`, `o.v = G; o.v ?? 6`, `let v; v = G; v ?? 4`, `case G:`), a store into
  another narrowed place decides that place's reads in turn (`H = G; H +
  1` is STC0041 at `H`); parity `1000_*`. The uses whose own type the pin
  infers from the read (`id(G) ?? 2`, `{ ...{ a: G } }`, `[...[G]]`,
  `f(...[G])` of an unannotated spread) keep the rule's error: I-724,
  owner INT-147 (D-809).

## I-694 — A function's own local that holds a read, stored into a place TypeScript narrows, throws at the store

- Program (INT-141's review, round 1): `let G: number | undefined = 0;
  function main(): number { const xs: number[] = []; const a = xs[5]; G =
  a; return G ?? 4; }`.
- TypeScript: accepted. JavaScript: `4`.
- Ours: "MissingValueError: `a` is missing: `xs[5]` on line 4 found no
  value" at the store: sound, but the rule (decided before the lowering)
  does not see that `a` may hold a missing read, as `may_hold_missing_read`
  follows a local by the binding the lowering declares later; so the store
  is no store of the rule, and `a` is read at `T` into it (row
  `missing-value`'s throw). With `return G + 1` it throws too, where
  STC0041 would be the rule's error.
- Owner: INT-144: follow a function's own local by its declaration (its
  initializer and assignments, as `declaration_values` does) when the rule
  asks before the lowering.
- Fixed in INT-144 (D-803): `value_sources` follows a function's own local by its declaration before the lowering declares it (`stored_reads::is_function_local`), a pattern's element where its read may miss. Tests: `a_holding_local_and_logical_operands_carry_the_read_to_the_store`; parity script `998_*`. INT-144's review (round 2) found the by-declaration answer flow-blind: a local checked (`if (v === undefined) return 0;`, `v ??= 0`) or overwritten (`v = 3`) before the store was taken as holding a missing read, and the store's later read at `T` was the rule's error (the base accepted these). Fixed (D-806): the rule walks a local's reads by their flow when it first asks of one (`stored_reads::local_read_reached`, `reached_reads`' local mode, a budget and a depth of its own), and `value_sources` takes the answer. Tests: `a_holding_local_checked_or_overwritten_before_a_store_is_present`; parity script `999_*`.

## I-695 — A cast to `unknown` of a read that may find no value does not carry it to a check

- Program (INT-141's review, round 1): `function main(): number { const xs:
  number[] = []; return (xs[3] as unknown) === undefined ? 5 : 6; }`;
  likewise `(xs[3] as unknown) ?? 5`.
- TypeScript: accepted. JavaScript: `5`.
- Ours: "MissingValueError: index 3 is out of range for `xs` (length 0);
  …" at the read: row `missing-value` takes no type with `unknown` as a
  place (D-768), and a cast to it is no carrier (I-690's fix carries casts
  to types with no `undefined` only). Also at the review base.
- Owner: INT-144: a cast to `unknown` of a read that may miss takes it as
  `undefined` where the cast's value reaches a check (the read widened, the
  cast from the union).
- Fixed in INT-144 (D-803): a cast to `unknown` is a check (the post-pass's `Cast` arm absorbs where the target holds `undefined` without naming it; the rule's `is_at_check` takes a cast to `unknown` or `any`). Tests: `checks_and_carriers_widen_the_read_they_take`; parity script `998_*`.

## I-696 — A store's value of `||` or `&&` whose operand may find no value throws at the read

- Program (INT-141's review, round 1): `let G: number | undefined = 0;
  function f(xs: number[], c: boolean): number { G = (c && xs[5]) ||
  xs[7]; return G ?? 3; }` with `f([], true)`; likewise a parameter's
  default `p: number | undefined = (c && xs[5]) || xs[7]`, and a local
  `const v = a || xs[7]`.
- TypeScript: accepted. JavaScript: `3`.
- Ours: "MissingValueError: index 7 is out of range for `xs` (length 0);
  …" at `xs[7]`: sound, but row `missing-value`'s `value_sources` follows
  no operand of `||` or `&&` (a `??`'s right operand, a conditional's
  branches, a cast's operand and an assignment's value only), so the value
  is no missing read to it, and the store no store of row
  `missing-read-storage`. Also at the review base.
- Owner: INT-144: follow `||`'s right operand and `&&`'s right operand (and
  the left, whose falsy value either gives) as values, with the post-pass
  taking them as `undefined` at the store.
- Fixed in INT-144 (D-803): `value_sources` follows `\|\|`'s right operand and `&&`'s operands; the post-pass carries them where the operator's value goes (`carried_parts`). Parity script `998_*`.

## I-697 — A closure's read of a parameter with a default is typed without `undefined` whatever the parameter holds

- Decided (D-995): approved as O-194 (row `closure-parameter-default`); PRF-030 builds it.
- Program and results: row `closure-parameter-default` of
  `docs/divergences.md` (`Proposed`, INT-141's review): `p ?? 7` in a
  closure after `p = undefined` gives `undefined` at `number` where
  JavaScript gives `7`. TypeScript's own unsoundness; the compiler keeps
  TypeScript's type until the operator decides. Where the value stored is
  a read that may find no value, row `missing-read-storage` decides the
  closure's read (INT-141, `outer_parameter_store`).
- Owner: PRF-030 (D-988; was PRF-027, PRF-005) (an intervention in `checkIdentifier` beside O-127's), if approved.

## I-698 — A store of a read that may find no value into a binding element TypeScript narrows throws at the store

- Program (INT-141's review, round 2): `function f({ a }: { a?: number },
  xs: number[]): number { a = xs[5]; return a ?? 4; }` with `f({}, [])`;
  likewise a destructured `let { a } = o` a closure captures, then `a =
  xs[5]; return a ?? 4`. And a destructured parameter whose default is a
  literal holding a read: `function f(xs: number[], { a }: { a: number |
  undefined } = { a: xs[5] }) { return a ?? 111; }`.
- TypeScript: accepted (narrowed by the store). JavaScript: `4` (`111`).
- Ours: `MissingValueError` at `xs[5]`, at the store: sound. A binding
  element is no place of row `missing-read-storage`
  (`stored_reads::is_storage_variable` takes a `Parameter` or a
  `VariableDeclaration`), and the literal default is held at no
  contextual type (D-769). Also at the review base.
- Owner: INT-144, with I-691's destructuring stores: a binding element of
  a parameter or a captured local as a place of the rule.
- Fixed in INT-144 (D-804): a binding element is its declarator's or parameter's kind of place (`stored_reads::binding_root`); a parameter's default written as a literal is held at the parameter's written type (`outer_literal_held_as_contextual`). Tests: `a_binding_element_is_its_declarations_kind_of_place`; parity script `996_*`.

## I-699 — A function's own local that holds a read is taken by name, so a closure's read of another local of that name rejects it

- Program (INT-141's review, round 3): `let G: number | undefined = 0;
  const XS: number[] = [1]; function a(): number { G = XS[5]; let v = G;
  return v ?? 1; } function b(): number { let v = 0; const g = () => v;
  return g(); }`; likewise a holding local named as a library value a
  closure reads (`let Math = G` beside a closure reading `Math`).
- TypeScript: accepted. JavaScript: `a()` gives `1`.
- Ours: STC0041 at `G` in `let v = G`: the post-pass takes a local by name
  (`free_names`, the names any closure reads), so a holding local whose
  name a closure elsewhere reads is no holding local, and the read is the
  rule's error. Sound (an over-rejection). Without `b`, accepted
  (`a_holding_local_is_one_no_closure_reads_by_name`).
- Owner: INT-144: take a captured local by its symbol (the binding the
  closure reads), in the rule and the post-pass alike.
- Fixed in INT-144 (D-805): the rule gives the post-pass each captured declaration's name span (`MissingFacts::captured`, from `note_capture` by symbol), replacing the by-name `free_names` and `captured_names`. Tests: `a_holding_local_is_one_no_closure_reads_by_its_symbol`, `a_local_holds_a_read_unless_a_closure_reads_it_by_its_symbol`; parity script `999_*`.

## I-700 — A store a `finally` block's path passes through is reached by the read after it

- Program (INT-141's review, round 3): `let G: number | undefined = 0;
  const XS: number[] = [1]; function f(): number { G = XS[5]; try { G = 1;
  } finally { XS.length; } return G + 1; }`.
- TypeScript: accepted (`G` narrowed to `number` by `G = 1`). JavaScript:
  `2`.
- Ours: STC0041 at `G` in `G + 1`: the flow walk (`reached_reads`) follows
  a `finally` block's reduce label to every antecedent of its `try`, the
  paths that end at the `try`'s exceptions included, so `G = XS[5]` reaches
  the read. Sound (an over-rejection).
- Owner: INT-144: follow a reduce label's antecedents as the checker's
  `getTypeAtFlowReduceLabel` does (the normal completion's only).
- Fixed in INT-144 (D-805): the rule's flow walk keeps the stack of reduce labels it is below (`ReduceStacks`, as `class_rules` does), so a `finally` block's start label takes the `try`'s normal completions only. Tests: `a_finally_blocks_normal_completion_reaches_only_its_normal_paths`, `patterns_and_finally_blocks_are_decided_in_linear_time`; parity script `999_*`.

## I-701 — A store of a read that may find no value as a comma's operand or under `void` throws at the store

- Program (INT-141's review, round 4): `let G: number | undefined = 0;
  function f(xs: number[]): number { G = xs[5], 0; return G ?? 1; }`;
  likewise `return (G = xs[5], G ?? 1)`, `const r = (G = xs[5], 2); return
  r + (G ?? 1)`, `void (G = xs[5]); return G ?? 1`, `G = xs[5], H = xs[6]`
  and a field's `c.v = xs[5], 0`.
- TypeScript: accepted. JavaScript: `1` (`1`, `3`, `1`; `5` for the
  field's).
- Ours: "MissingValueError" at `xs[5]`, at the store: sound. The rule
  decides the store (`is_storage_store`), but the post-pass's
  `storage_store` is not reached on the route a store under a comma or
  `void` is lowered by (an assignment whose value an expression holds),
  so row `missing-value` throws at the read (D-768). Also at the review
  base.
- Owner: INT-144: take a store under a comma or `void` as a statement's
  store (its value unused), in the post-pass as the rule does.
- Fixed in INT-144 (D-803): an effect-then-value's effect is discarded and its result carried where its value goes. Parity script `997_*`.

## I-702 — A stored read under `delete` or a widening cast at a check is the rule's error

- Program (INT-141's review, round 4): `let G: number | undefined = 0;
  function f(xs: number[]): number { G = xs[5]; return (G as number |
  string) ?? 1; }`; likewise `const v = G as number | string; return v ??
  4`, and a member `o.a = xs[5]; delete o.a; return 4` of an `o: { a?:
  number }`.
- TypeScript: accepted. JavaScript: `1` (`4`, `4`).
- Ours: STC0041 at the read (sound, an over-rejection): `value_use`
  climbs no cast whose target has no `undefined` (the post-pass carries a
  missing value through a widening cast to its check, I-690, but the rule
  before the lowering does not know which cast widens), and `delete`'s
  operand is no check or place of the rule.
- Owner: INT-144: follow a widening cast in the rule by the checker's
  relation of the operand's type to the target's, and take `delete`'s
  operand as no read.
- Fixed in INT-144 (D-803): the rule climbs a cast TypeScript's assignability proves, to a type with no `undefined` (`is_widening_cast`, the lowering's criterion), and takes `delete`'s operand as no read. Parity scripts `997_*`, `998_*`.

## I-703 — A literal's member under `satisfies` whose type names `undefined` throws at a read that may find no value

- Program (INT-141, round 4's fix probes): `function main(): number {
  const xs: number[] = [1]; const o = { v: xs[5] } satisfies { v: number
  | undefined }; return o.v ?? 4; }`; likewise with an annotated `o` or a
  cast after the `satisfies`.
- TypeScript: accepted (`o.v` is `number | undefined`). JavaScript: `4`.
- Ours: "MissingValueError: index 5 is out of range for `xs` (length 1)"
  at the read: sound. Row `missing-value` (D-768) takes a literal's member
  as a place whose type names `undefined` by the literal's contextual type
  where it goes, and a `satisfies` gives the literal one the lowering does
  not record as such a place. A cast in its place (`{ v: xs[5] } as { v:
  number | undefined }`) runs (INT-141's round 4).
- Owner: INT-144: record a literal member under `satisfies` as going into
  the `satisfies` type's member.
- Fixed in INT-144 (D-805): a literal under a `satisfies` whose named type is identical to the type where its value goes is held there (`satisfies_its_place`). Note: TypeScript types `o.v` of the unannotated `const o = { v: xs[5] } satisfies { v: number \| undefined }` as `number` (the literal's own type), so that form keeps the row's throw at the read (the place's type has no `undefined`, D-768); the annotated form and the cast after the `satisfies` take the read. Tests: `a_literal_under_satisfies_of_its_places_type_takes_the_read`; parity script `998_*`.

## I-704 — A stored read TypeScript narrows to `never` at a check, or where `T | undefined` is taken, is not lowered yet

- Program (INT-141's review, round 5): `let G: number | undefined = 0;
  function f(xs: number[]): number { G = xs[5]; if (G === undefined) {
  return G ?? 3; } return 0; }`; likewise `console.log(G)` in that branch,
  and `G ?? (G ?? 1)`.
- TypeScript: accepted (`G` is `number` by the store, `never` in the
  branch). JavaScript: `3` (prints `undefined`).
- Ours: STC0025 at `G`, "this compiler cannot lower `G`, which may hold
  the missing value of a read stored into it, where it is taken as
  `number | undefined` to the runtime's typed AST yet" (D-780): under
  O-137 the read is `undefined` there, and the post-pass retypes no read
  of type `never` (`decided_type`). Before round 5 such reads were
  accepted and read `undefined` at `T` (unsound: `const n: number = G`
  returned `undefined`), now STC0041 at `T`.
- Owner: INT-145 (split from INT-144, D-801): retype a stored read narrowed to `never` as `undefined`
  (its type under the row) at a check and where `T | undefined` is taken.
- Fixed in INT-145 (D-812): such a read is the place's plain read at its
  declared type, and a carrier TypeScript typed `never` around it (a comma,
  a conditional) is typed as its parts: each program runs as JavaScript
  (`3`, `undefined`, `1`; parity `1000_*`). Held by a function's own local
  (`const v = G` in the branch, typed `never`), STC0025, owner INT-147
  (I-724).

## I-705 — A shorthand member's default in a destructuring assignment that may find no value loses its value

- Program (INT-141's review, round 5): `function f(xs: number[], o: { G?:
  number }): number { let G: number | undefined = 0; ({ G = xs[5] } = o);
  return G ?? 4; }` with `f([1], {})`; likewise a module-level `G`.
- TypeScript: accepted. JavaScript: `4`.
- Ours: the function returns no value (`undefined` at `number`; `NaN`
  after `+ 1`): unsound. The shorthand's `objectAssignmentInitializer`
  form is not lowered as the other destructuring defaults are (`({ k: G =
  xs[5] } = o)`, `[G = xs[5]] = arr` and `const { G = xs[5] } = o` give
  `4`). Also at the review base (`bf83dcb36`).
- Owner: INT-144 (destructuring stores of a read that may find no
  value): lower the shorthand's default as `{ G: G = xs[5] }`'s.
- Fixed in INT-144 (D-804): a shorthand member's default is a store of the rule (`store_target`, `decide_storage_store`), and the post-pass's `values_assigned_to` and `note_destructured` take the shorthand's variable by `getShorthandAssignmentValueSymbol`. Parity script `996_*`. INT-144's review (round 1) found the unsound half still open for a function's own local typed with `undefined` (`let q: number | undefined = 1; ({ q = xs[5] } = o); const n: number = q;` returned `undefined` at `number`; likewise `{ k: q = xs[5] }`, `[q = xs[5]] = a` and a `let` with no initializer): the default's choice was typed at the local's declared type, so the post-pass took the missing read as going into a place with `undefined` and held nothing. Fixed: where the target's type names `undefined` and neither the present read nor the default can be `undefined`, an assignment pattern's defaulted choice is typed at the target's type less `undefined`, the type TypeScript narrows the target to (`getAssignedType`'s `getTypeWithDefault`, reduced), so the local holds the read and a read at `number` throws "`q` is missing" (`narrowed_by_default`; test `a_pattern_defaults_missing_read_into_a_local_with_undefined_holds_it`). The same round found a nested pattern under a default (`({ a: [G] = xs } = o)`, `[[G] = xs] = a`) and a `for…of` head's assignment pattern (`for ([G] of xss)`, `for ({ k: q } of rs)`) still threw at the store: the rule now notes the nested pattern at the union of the read less `undefined` and the default (`with_default`, as `write_nested` holds it) and the head's pattern at the iterated type (`iterated_checked`), and the post-pass's `note_destructured` takes the head's pattern. Parity script `996_*` (ids 36–48). Round 2 found the narrowing applied to every target whose type names `undefined`: a property or an element TypeScript narrows nothing of (`({ v: get().v = xs[5] } = o)`, `[a[i] = xs[5]] = ys` of a `let i`) then threw at the default where the base stored `undefined`. Fixed: only a function's own local the post-pass holds is narrowed (`is_holding_local_target`); and an element with no default into such a reference takes the missing value as `undefined`, as a plain store does (`is_unnarrowed_pattern_store`; the base threw at `[a[i]] = xs`). Tests: `a_destructuring_store_into_an_unnarrowed_reference_takes_undefined`; parity script `996_*` (ids 49–53).

## I-706 — A `?.` call or member read whose value is discarded does not test a read that may find no value

- Program (INT-141's review, round 7): `let G: number[] | undefined = [];
  function f(xss: number[][]): number { G = xss[5]; G?.indexOf(1); return
  2; }` with `f([])`; likewise `G?.push(1);`, `c.a?.push(1);` of a field,
  and a function's own local `const v = xss[5]; v?.indexOf(1);`.
- TypeScript: accepted. JavaScript: `2`.
- Ours: "MissingValueError: `G` on line 4 found no value" at the chain's
  base: sound. A chain as an expression statement, whose value nothing
  uses, is lowered on a route where the chain's base is read at `T`, not
  tested (the base form throws the same way for a local at the review
  base, `bf83dcb36`; the places threw at the store there).
- Owner: INT-144: test a chain's base that may miss on the statement
  route as on the value route (INT-140's `?.` of a read that may miss).
- Fixed in INT-144 (D-803): a discarded chain's held missing value (`#missing_n`) reads `undefined`, as its `?.` gives it (`discard_of`). Parity script `997_*`.

## I-707 — A contextually typed parameter's default that may find no value throws at the store

- Program (INT-141's review, round 8): `const arr: number[] = [1]; const g:
  (p?: number) => number = (p = arr[5]) => p ?? 2;` then `g()`; likewise
  `function h(cb: (p?: number) => number) { return cb(); } h((p = arr[5])
  => (p === undefined ? 4 : p))`.
- TypeScript: accepted. JavaScript: `2` (`4`).
- Ours: "MissingValueError" at `arr[5]`, at the default: sound. Row
  `missing-read-storage` takes a parameter's default as a store only
  where the parameter is written with a type (`decide_storage_store`), so
  a contextually typed parameter, whose declared type names `undefined`
  from the context, keeps row `missing-value`'s throw (D-768).
- Owner: INT-144: decide a parameter's declared type from its symbol,
  written or contextual.
- Fixed in INT-144 (D-804): a parameter's default is a store whatever types the parameter (`decide_storage_store`). Tests: `a_contextually_typed_parameters_default_is_a_store`; parity script `998_*`.

## I-708 — Upstream note: a checked cast to an alias of an object type skips the type's interface test

- Program (found by INT-142's rust review, round 1, 2026-12-09):
  `type L = { length: number }; function f(x: unknown): number { return
  (x as L).length; } function main(): number { return f("abc"); }`; the
  same with `Readonly<{ length: number }>` and `type L = { length: number
  } & { a?: number }`.
- JavaScript `3`; TypeScript relates `string` to `{ length: number }`
  under any name, and O-40's check passes what TypeScript's assignability
  admits.
- Our tree: the object type's `Interface` test, keyed by the peeled type
  as both front ends key every test (upstream's
  `record_runtime_type_test_inner` keys by `ty.peel()`), names the
  `String` carrier (I-673, D-784); the cast's `check` is the `Alias` of
  that object type. Written inline (`x as { length: number }`) it runs.
- The back end: `TypeError: type mismatch: expected L, got string`:
  `emit_structural_test_inner`'s `Type::Object` arm (`cast_check.rs` at
  the pin) matches on `ty.lowered()` but looks the test up with
  `runtime_type_tests.get(ty)`, the alias, misses it and tests the shape
  alone.
- Proposed fix (a runtime change): look the test up by `ty.lowered()` in
  that arm, as the file's other lookups do.
- Upstream issue: SUB-2688 (filed 2026-12-09, the Submilli team's
  `interpreter` project). Records: row `aliased-object-test` (§12); parity
  `982_aliased_object_type_tests.ts`, in the ledger (checks 1 to 3 fail at
  the pin).

## I-709 — A computed key joined from two lone surrogate halves names no property the lowering finds

- Program (found by INT-142's rust review, round 1): `function main():
  number { const k = `${"\ud83d"}${"\ude00"}` as const; const o = { [k]: 1,
  b: 2 }; const { [k]: v } = o; return v - 1; }`.
- TypeScript: accepted (the type prints `{ "😀": number }`); JavaScript
  `0`: the two halves are one string `"😀"`.
- Ours: STC0025 "cannot lower the read of `😀` in a pattern": the checker
  names the property by the two halves, each a lone surrogate in the port
  form, where the lowering's name (`literal_text`, which joins a pair into
  its character, D-786) converts back (`port_text`) to the character's
  own form, which the checker's lookup does not find. The base refuses it
  too (pre-existing; the checker's property-name strings are the port's
  WTF-8-like bytes, in which a joined pair and its halves differ).
- Owner: INT-098 (the audit that closes the lowering): a name whose
  halves the checker holds apart, looked up by the checker's own name.

## I-710 — Upstream note: a checked cast of a `RegExp` to `{ global: true }` passes

- Program (found by INT-142's behavior review, round 1, 2026-12-09):
  `function isGlobal(t: unknown): boolean { return (t as { global: true
  }).global; }` with `isGlobal(/b/)`.
- TypeScript relates no `RegExp` to `{ global: true }` (its `global` is
  `boolean`), so O-40's checked cast throws; JavaScript runs the cast as
  nothing.
- Our tree: the cast's test is `Shape({ global: true })`, no carrier (the
  base gives the same).
- The back end (at `19268bf9`): the cast passes, and `/b/.global` is
  `false`.
- Proposed fix (a runtime change): an object type's shape test admits a
  host `RegExp` only where the type's members, literal fields included,
  fit it.
- Upstream issue: SUB-2689 (filed 2026-12-09, the Submilli team's
  `interpreter` project). Records: row `literal-field-host-value` (§12);
  parity `985_literal_field_test_of_a_host_value.ts`, in the ledger.

## I-711 — A checked cast to an object type naming a type parameter has no carriers per instantiation

- Program (found by INT-142's behavior review, round 1): `function
  lenOf<T>(t: unknown): T { return (t as { length: T }).length; }` with
  `lenOf<number>("abc")`.
- TypeScript: accepted; with `T = number` TypeScript relates `string` to
  `{ length: number }`, so O-40's check passes it; JavaScript `3`.
- Ours: `TypeError: type mismatch`: an object type of a type parameter's
  member has no instance-wise test, where an interface's has its generic
  form (I-116). The base gives the same (only a shape test then).
- Owner: INT-098 (the audit that closes the lowering): an object type's
  carriers per instantiation, as an interface's.

## I-713 — The lowering of a long chain of derived classes grows faster than the chain

- Program (found by PRF-012, 2026-12-09, a time probe of STC0042):
  `class C0 extends Error { }` then `class C<i> extends C<i-1> { }` for
  `i` up to 1,499, and `function main(): number { return 0; }`.
- TypeScript at the pin: accepted; the checker alone (the command line's
  `check`) takes 0.9 s at 1,500 classes, 3.8 s at 3,000.
- Ours (through the API, the lowering included): 5.2 s at 750 classes,
  45 s at 1,500 (about cubic); 0.1 s at 200. Not PRF-012's: the program
  has no `try`, `throw`, iteration or pattern, so none of its code runs
  there but the rules' walk of the nodes, which is linear.
- The checker's memory grows too (found by PRF-012's fifth rust review,
  on the review base's binary, which has none of PRF-012's rules): a
  chain of empty classes `class C<i> extends C<i-1> {}` takes 1.4 GB and
  1.9 s at 2,500 classes, 5.6 GB and 8.9 s at 5,000 (quadratic), and was
  stopped at 8 GB at 10,000. Where it goes is part of the same measure.
- Owner: HRD-002 (D-204: work that grows faster than the source but ends
  is no finding until then), with the measure of where the lowering
  spends it (each class's members, inherited views, per-class tables).

## I-714 — A `?.` read stored at a declared type narrower than the chain's fails the validator

- Program (found by PRF-012's integration proof re-run, upstream's fixture
  `missing_value/optional_chains.ts`, which stopped on a typed catch
  clause before): `type Side = "left" | "right"; function main(): void {
  const arr: { tag: Side }[] = [{ tag: "left" }]; const tag: Side =
  arr[1]?.tag; console.log(tag); }`.
- TypeScript at the pin: accepted (`arr[1]?.tag` is `Side`); JavaScript
  logs `undefined`.
- Ours, at the review base `c021b7154` and since: "internal compiler
  failure during Infer: lowering: the typed AST is invalid: a temporary is
  read at another type than its own"; the program publishes nothing. A
  local of no annotation (`const t = arr[5]?.tag`) lowers and runs.
- Owner: INT-144 (stores of a read that may find no value into places of
  a declared type), with INT-140's held chain: the chain's temporary is
  read at the place's type.
- Fixed in INT-144 (D-805): the validator compares a held value's read with its written type modulo alias labels (a union's alias is rebuilt from the storage without its name, which the back end does not read). The program now lowers and runs as row `missing-value` says (the annotated `Side` local's type has no `undefined`: `MissingValueError` at the store). Tests: `a_chains_missing_value_at_an_alias_of_a_union_lowers`; parity script `999_*`.

## I-715 — A missing element read on a `?.` chain's held receiver names no receiver in its run-time error

- Program (found by PRF-012's integration proof re-run, upstream's fixture
  `index_bounds_diagnostics.ts`, which stopped on a typed catch clause
  before): `const xs: number[] = [1]; const maybe: number[] | undefined =
  xs.length > 0 ? xs : undefined; try { maybe?.[4].toFixed(0); } catch
  (e: MissingValueError) { console.log(e.message); }`.
- TypeScript at the pin: accepted. JavaScript: a `TypeError` (`.toFixed`
  of `undefined`); row `missing-value` (INT-010) throws the
  `MissingValueError` of the read instead.
- Ours: "index 4 is out of range (length 1); use `?? …` at the read, or
  `.at(4)`"; upstream's front end, and ours for `xs[4]`, write "index 4 is
  out of range for `maybe` (length 1); use `maybe[4] ?? …` or
  `maybe.at(4)`": the chain's receiver is a held temporary (D-403), which
  the back end names by no source text. Only the message differs.
- Owner: INT-146 (D-802, re-planned from INT-144): the element read of a
  held receiver names the receiver's source.
- Fixed in INT-146 (D-816): a `?.` of a variable that is a constant
  reference reads the variable again, so the back end names it (I-715's
  `maybe` is a `const`); tests `a_question_dot_of_a_constant_reference_reads_the_variable_again`
  and the others of `tests/lowering_chains.rs`, parity
  `1002_chain_receivers_read_as_themselves_name_them.ts` (the program
  itself, at the top level, and each receiver form, missing and present).
  The held receivers left (a member chain, an assigned `let`, a narrowed
  variable) are upstream's: I-732, SUB-2702 (D-817).

## I-716 — `class_rules`' O-161 walk may enter a flow node below each subset of the reduce labels around it

- Found by INT-144's rust review (round 2), by reading: `class_rules`'
  `reaches_super_write` keys its states by flow node and stack of reduce
  labels (`reduce_stacks`, `push_reduce`), the walk `stored_reads`' copy
  shared. Labeled jumps out of `k` nested `finally` blocks let a node be
  entered below each subset of the labels around it (2^k states), which
  made `stored_reads`' walk take 14.5 s for 40 functions of depth 17 and a
  limit failure at depth 18 (fixed in INT-144 by at most four stacks per
  flow node, D-805). The O-161 walk runs only for a read through `super`
  of a static field the checker narrowed after a write through `super`;
  a program that reaches it with such jumps was not built (TypeScript's
  own narrowing gave the declared type back across the loops tried), so
  the cost is unmeasured. Its checker queries have a budget
  (`FLOW_QUERY_BUDGET`); its states do not.
- Pin: no such walk (O-161 is Submilli's rule).
- Owner: HRD-002 (budgets and adversarial closure): bound the states per
  flow node as `stored_reads::ReduceStacks`' callers do, ideally by one
  shared type for both walks (the review's clean-code note), with a
  timing test of the shape once a program reaching it is found.

## I-717 — A holding local decided past its flow walk is refused where TypeScript narrows it present

- Found by INT-144's rust review (round 4), by probing. The rule's walks of
  a function's own local (row `missing-read-storage`, D-806) fall back to
  the local's values, fail-safe, where the walk is not taken: a local
  asked while its own walk runs (a cycle of copies), past eight walks
  inside one another, or past the local walks' step budget. Each fallback
  gives STC0041 at a store's later read where TypeScript narrowed the
  local present and the base accepted the program (it threw at the store,
  which the program never reaches with no value):
  - a cycle: `let a = xs[0]; let b = xs[1]; if (a === undefined || b ===
    undefined) { return 0; } for (let i = 0; i < n; i++) { const t = a; a
    = b; b = t; } G = a; return G + 1;` (and `a = b; b = a` in a loop);
  - a chain of eight copies of a checked local, `const a1 = a0; … const
    a8 = a7; G = a8; return G + 1;`
    (`the_local_walks_nest_at_most_eight_deep`);
  - past the budget: a thousand locals each overwritten (`a{i} = 1`),
    then a loop of 5,000 statements, then `G = a0; s += G + 1;`
    (`the_local_walks_past_their_budget_decide_by_the_values`).
  An over-refusal: no unsound tree, the error names the read and the
  repair (check it).
- Pin: accepts each, and JavaScript runs each to a number.
- Owner: INT-145 (the uses of stored reads, which follow a store into
  another narrowed place in turn): decide a cycle of locals as one part,
  as `missing_reads::declaration_holds` decides its strongly connected
  parts (a group's answer while its walk runs is the part's, kept when the
  part's walk ends), and measure whether the depth and budget need to be
  larger for a generated program's chains. Pick up with INT-145.
- Fixed in INT-145 (D-813): the local walks are a least fixed point (a
  read of a running walk is assumed reached by none, and the walk runs
  again where its answer differs, forgetting the walks that ended inside
  it), so both cycles are accepted and run (parity `1001_*`); the depth is
  1,024 walks inside one another, measured (64,000 nested walks fit the
  compile thread's 1 GiB stack at some 17 KB each), so a chain of 1,023
  copies is followed. The step budget's fallback (a thousand locals and a
  loop of 5,000 statements) stays: an adversarial program, fail-safe.
  So does the re-walk budget's: each walk walked again is charged the
  program's nodes (the bound of the answers it forgets and may ask
  again), so a program of `N` nodes walks again some 4,194,304 / `N`
  times in all, and past them a cycle of copies falls back to its
  locals' values, an over-refusal that depends on the rest of the
  program (found by INT-145's rust review, round 4; D-813).

## I-718 — A destructuring pattern nested under a rest is no stored read's store

- Found by INT-144's rust review (round 5), by probing. Row
  `missing-read-storage`'s destructuring stores (INT-144, I-691) note each
  element of an assignment pattern but a rest's (`note_pattern` skips
  rests), so a pattern nested under a rest is not noted:
  `let G: number | undefined = 0; function f(xs: number[]): number {
  [...[G]] = xs; return G ?? 9; }` throws `MissingValueError` at the
  store for `f([])` (the base's behavior: sound), where JavaScript stores
  `undefined` and returns 9. (A shorthand member's default there, `[...[{
  G = xs[5] }]] = os`, was widened as a store but no walk found it, an
  unsound acceptance of `G + 1`, found by review round 8: fixed in
  INT-144, the walk takes such a default in any pattern,
  `a_shorthand_default_under_a_rest_is_a_store`, `996_*` 54 to 56.)
- Pin: accepts it; JavaScript gives 9.
- Owner: INT-145 (row `missing-read-storage`'s next forms): note a rest's
  nested pattern with the rest's type as its source (an array's own
  type, a tuple's slice past the elements before it, as the checker's
  rest type of a destructuring), and a parity script, missing and
  present. Pick up with INT-145.
- Fixed in INT-145 (D-814): a rest's nested pattern is noted with the
  rest's type (a tuple's slice, or an array of the iterated type), so
  `[...[G]] = xs; G ?? 9` runs to 9 and `G + 1` is STC0041; parity
  `1001_*`.

## I-719 — A store past the reduce stacks a flow node keeps is refused where TypeScript narrows it

- Found by INT-144's rust review (round 7), by probing. Row
  `missing-read-storage`'s flow walk keeps at most four stacks of reduce
  labels per flow node (`MAX_STACKS_PER_FLOW_NODE`, D-805), past which the
  node is walked below none, whose antecedents are a superset: paths a
  `finally` block's reduce label would rule out are walked too, so a
  check or a store on the way may be passed by. Program (STC0041 at `G`
  from three levels up; nesting without the breaks is accepted):
  `let G: number | undefined = 0; const XS: number[] = [1]; function
  f(c: boolean): number { G = XS[5]; try { G = 1; } finally { L1: for
  (;;) { try { XS.length; } finally { L2: for (;;) { try { XS.length; }
  finally { L3: for (;;) { try { XS.length; } finally { if (c) { break L1;
  } if (c) { break L2; } if (c) { break L3; } } } } } } } } return G + 1; }`
  TypeScript narrows `G` to `1` after the `try`, and JavaScript returns
  2. An over-refusal (fail-safe: no unsound tree).
- Pin: accepts it.
- Owner: HRD-002 (budgets and adversarial closure): keep the stacks per
  node by a bound no ordinary program reaches (measured), or merge stacks
  by the labels they share, with a test at the edge. Pick up with
  HRD-002.

## I-720 — A `for…of` declaration's pattern is no holding local's source

- Found by INT-144's rust review (round 9). Row `missing-read-storage`'s
  rule notes a declarator's binding pattern by its written type or its
  initializer's (`note_pattern`), so a `for…of` declaration's pattern
  (no initializer) has no source, and an element that may find no value
  is no missing element: `for (const [v] of xss) { G = v; return G + 1; }`
  (and `{ k: v }` of records) throws "`v` is missing" at run time where
  JavaScript stores `undefined` (and returns `NaN`). Sound, and as at the
  base.
- Pin: accepts it; JavaScript returns `NaN`.
- Owner: INT-145: take the iterated type (`loops`' `iterated_checked`)
  as the source, as the head's assignment pattern does, so the local
  holds the element and the rule decides the store (STC0041 at `G + 1`,
  `G ?? 0` accepted), with a parity script. Pick up with INT-145.
- Fixed in INT-145 (D-814): a `for…of` declaration's pattern takes the
  iterated type as its source; `G ?? 10` runs to 10 and `G + 1` is
  STC0041; parity `1001_*`.

## I-721 — A widening cast of a stored read returned at a type with `undefined` throws `TypeError`

- Found by INT-144's rust review (round 9), by probing. `let G: number |
  undefined = 0; function f(xs: number[]): number { G = xs[5]; const h =
  (): number | string | undefined => G as number | string; return h() ===
  undefined ? 1 : 2; }` throws `TypeError: type mismatch` through
  upstream's back end where JavaScript returns 1: the arrow's returned
  cast carries the stored read into a result that names `undefined`, and
  the tree's cast keeps its target without `undefined`. The base gives the
  same result.
- Pin: accepts it; JavaScript returns 1.
- Owner: INT-145 (uses of a stored read where TypeScript takes it as `T
  | undefined`): retype the cast where its value goes into such a place
  (the post-pass's `widen_parts`), or refuse it as I-693's uses are, with
  a parity script. Pick up with INT-145.
- Closed in INT-145 as row `checked-as` (O-40) says, no defect of this
  row: the closure reads `G` at its declared type `number | undefined`
  (TypeScript narrows no module-level binding into a closure), so the cast
  to `number | string` narrows and has O-40's run-time check, which throws
  `TypeError` for `undefined` whatever stored it (`G = undefined` gives the
  same). The rule takes no part: the read is no stored read.

## I-722 — A nested array pattern over a non-array iterable has no source

- Found by INT-144's rust review (round 11), by probing. Row
  `missing-read-storage`'s rule types a nested pattern's value as
  `getIndexedAccessType(source, index)` (`element_read_type`), which has
  no type for an iterable that is no array (`Set<number[]>`), where
  TypeScript types it by iteration
  (`checkArrayLiteralDestructuringElementAssignment`). So the inner
  element that may find no value is not noted: `let G: number | undefined
  = 0; function f(ss: Set<number[]>): number { [[G]] = ss; return G + 1;
  }` throws `MissingValueError` at the store for `f(new Set([[]]))`
  (sound, as at the base), where JavaScript stores `undefined` and returns
  `NaN`; its array twin over `number[][]` gives STC0041.
- Pin: accepts it; JavaScript returns `NaN`.
- Owner: INT-145: take an array pattern element's value over an iterable
  by the iterated type (as `iterated_checked` does for a `for…of` head),
  with a parity script, missing and present. Pick up with INT-145.
- Fixed in INT-145 (D-814): an array pattern's element over a source
  that is no array takes the iterated type (`getIteratedTypeOrElementType`
  for destructuring), so `[[G]] = ss; G ?? 12` runs to 12 and `G + 1` is
  STC0041; parity `1001_*`.

## I-723 — A narrowing cast of a stored read, as a statement, is refused

- Found by INT-144's rust review (round 15), by probing. Row
  `missing-read-storage`'s rule follows a stored read's value through a
  cast only where the cast widens (`value_use`, `is_widening_cast`) and
  takes as discarded only an expression statement's own expression
  (`is_discarded`), so a narrowing cast whose value is thrown away is a
  use: `let G: number | undefined = 0; function f(xs: number[]): number {
  G = xs[5]; (G as never); return 1; }` gives STC0041, where JavaScript
  evaluates the read, discards it and returns `1` (the base,
  c6ea7892d, gives the same refusal).
- Pin: accepts it; JavaScript returns `1`.
- Owner: INT-145: take a cast (any form: `as`, angle-bracket,
  `satisfies`, parentheses) whose own value is discarded as a discard of
  its operand, with a test and a parity script, missing and present.
  Pick up with INT-145.
- Fixed in INT-145 (D-811), otherwise than the owner line says: a cast
  with a run-time check (row `checked-as`, O-40) tests the value, a
  missing one included, as `!` does (O-42, D-803), so the read is checked
  there and the program throws O-40's `TypeError` (`expected never, got
  undefined`), as it does for any value (`G = 5; (G as never);` throws
  `expected never, got number`). No STC0041. A cast proved by
  assignability (no run-time check) was already followed (I-702).

## I-724 — A stored read whose consumer's type the pin infers from it is read at `T`

- Found by INT-145 (D-809), from I-693's and I-704's programs. Row
  `missing-read-storage` takes a stored read as `T | undefined` where the
  use's own type has room for `undefined` (D-810). Where the use's type is
  the pin's inference from the read's narrowed type, it has none, and
  every later use of the value follows it: `let G: number | undefined = 0;
  function id<T>(x: T): T { return x; } function f(xs: number[]): number {
  G = xs[5]; return id(G) ?? 2; }` (`T` inferred `number`), `const o = {
  ...{ a: G } }; return o.a ?? 5;`, `const a = [...[G]]; return a[0] ??
  7;`, `rest(...[G])` of `...a: (number | undefined)[]` (the spread's
  literal is `number[]`), `let c: number | undefined = G; const g = () =>
  c;` (the arrow's result inferred `number`), each STC0041; and a read
  TypeScript narrows to `never` held by a function's own local (`if (G
  === undefined) { const v = G; return v ?? 1; }`, `v: never`), STC0025;
  and a store into a variable of the checker's auto type that holds no
  read (a module-level `let v;`, a `let v = undefined;` or `let v =
  null;`), which TypeScript narrows to the read's type by the store
  (`v = G; return v ?? 8;`), STC0025 (found by INT-145's guard audit: taken
  as `undefined` at the store, its later `??` was left out as the pin's
  `number` says, returning `undefined`); and a literal not held at its
  contextual type, which TypeScript types by the read (a destructuring's
  source, `const [a] = [G]; a.toFixed(1)`, `({ v: H } = { v: G })`; a
  literal under `satisfies` of another type, `{ a: G } satisfies { a:
  unknown }`), or an arrow's body of no written type, STC0025 (found by
  INT-145's behavior review, round 1: taken there, the literal held
  `undefined` at the pin's `number`, so the tree was ill-typed); and,
  found by INT-145's round-2 reviews, each STC0025 now: a template
  TypeScript types as a template literal type (`const t: \`${number}\` =
  \`${G}\``, `k(\`${G}\`)` of a template-literal parameter, `` `${G}` as
  const ``), an assignment whose own value is used beyond a check
  (`show(H = G)`, a chain `H = K = G`; `(H = G) ?? 4` takes it), a binding's default (`const {
  a = G } = o` of `o: { a?: unknown }`, `const [a = G] = ys` of `ys:
  unknown[]`; TypeScript types the binding by its default where the
  property's type is not `unknown`), and a store into a `for…of` or
  `for…in` head's own variable (`for (let v of us) { v = G; return v ??
  4; }`, which TypeScript narrows to `number` by the store; a pattern's
  element there is a held local and takes it, and so does a head of
  `unknown`, which TypeScript does not narrow); and a `case` clause's
  `let v;` (`case 0: let v; v = G; return v ?? 21;`, which the lowering
  may declare around the `switch`), STC0025 as at the base (found by
  INT-145's rust review, round 3: held in the post-pass, an internal
  failure; JavaScript 21).
- Pin: accepts each; JavaScript gives `2`, `5`, `7`, `13`, the closure's
  `undefined`, `1`, `8`; the destructured `a` holds `undefined`; the
  template forms `"undefined"`, `show(H = G)` 3, the defaults 1 and 5,
  the loop head 4.
- Owner: INT-147: run TypeScript's inference again with the read at the
  union (a checker query the checker does not offer), or make the row a
  change of the type the checker computes there (a `SUBMILLI
  INTERVENTION`), with a parity script of each, missing and present.
  Pick up after INT-145.

## I-725 — A check's missing path whose value the pin's type of the check leaves out reaches a narrowed place

- Found by INT-145's guard audit, by probing (row `missing-value`, at the
  review base too). `function main(): number { const xs: number[] = [];
  let k: number | null = 0; k = xs[5] ?? null; return k ?? 5; }` returns
  `null`, where JavaScript returns 5; likewise a module-level `K`, a
  `const k: number | null = xs[5] ?? null`, and a stored read's `G ??
  null` (row `missing-read-storage`). TypeScript types `xs[5] ?? null` as
  `number` (its left operand is never nullish), so it narrows `k` to
  `number` by the store, and the lowering writes `k ?? 5` as its left
  operand alone (INT-006's `sole_left_operand`); the `??`'s missing path
  gives `null`, a value the pin's type of the check leaves out, which
  the narrowed reads then carry.
- Pin: accepts it; JavaScript returns 5.
- Owner: INT-148: where a check's missing path gives a value the pin's
  type of the check leaves out (`?? null`, `|| ""`), type the check's
  value at the union in the tree and decide the reads of a place it is
  stored into by the row's flow (as `missing-read-storage` decides a
  stored read), or refuse the store as planned; with a parity script,
  missing and present. Pick up after INT-147.

## I-726 — A conditional of reads TypeScript narrows to `never` at a check throws

- Found by INT-145's rust review (round 1), at the review base too (row
  `missing-value`, I-669's class). `function main(): number { const xs:
  number[] = []; const c = xs.length === 0; if (xs[0] === undefined) {
  return (c ? xs[0] : xs[0]) ?? 5; } return 0; }`; likewise `(xs.length ?
  k : k) ?? 5` of a `const k = xs[1]` checked `=== undefined`, `(c ?
  xs[0] : fail()) ?? 5`, and with a stored read of row
  `missing-read-storage` in the other branch (`(c ? xs[0] : G) ?? 5`,
  which INT-145 accepts: the throw is the `xs[0]` read's).
- Pin: accepts it; JavaScript returns 5.
- Ours: `MissingValueError: index 0 is out of range for \`xs\``. INT-141
  (D-781) makes a `Narrowed` read typed `never` a missing read at its own
  check, but a conditional TypeScript types `never` around it is no
  carrier the post-pass follows (`note_carrier` needs a decided type), so
  the `??` keeps no missing path for it. A cast with no check around it
  is fixed (INT-145: `(xs[0] as number) ?? 5`).
- Owner: INT-148: a `never` carrier of such reads typed as its widened
  parts (as `note_carrier` types one around a place's plain read, I-704),
  its written type recorded so that the validator's widened-read rule
  holds; with a parity script, missing and present.

## I-727 — A `switch` with no `default` on a stored read narrowed to `never` is the rule's error

- Found by INT-145's behavior review (round 2), at the review base too
  (row `missing-read-storage`). `let G: number | undefined = 0; function
  f(xs: number[]): number { G = xs[5]; if (G === undefined) { switch (G)
  { case 1: return 1; } } return 7; }` gives STC0041 at the discriminant.
- Pin: accepts it; JavaScript returns 7 (the missing value matches no
  case and falls through).
- Ours: the rule takes a `switch` discriminant as a check only with a
  `default` (`is_at_check`), so the read narrowed to `never` is at no
  check and no use that takes `undefined`: an over-refusal, no unsound
  tree.
- Owner: INT-148 (a check's missing path): a `switch` with no `default`
  whose discriminant is a stored read takes the missing value as a
  comparison does, its cases' `===` deciding it; with a test.

## I-728 — A read that may find no value assigned to a `case` clause's `let v;` throws

- Found by INT-145's rust review (round 3), at the review base too (row
  `missing-value`). `const xs: number[] = []; function main(): number {
  switch (xs.length) { case 0: let v; v = xs[5]; return v ?? 22; case 1:
  v = 2; return v; } return 0; }`.
- Pin: accepts it; JavaScript returns 22.
- Ours: `MissingValueError` at the assignment: a `case` clause's `let`
  of no type and no initializer is no local that holds a read
  (`missing_reads::is_auto_typed`, D-811), as the lowering may declare it
  around the `switch` (`guarded`), where holding it built a tree the back
  end did not load ("type mismatch: expected anyref, found i32"). A `let`
  outside a clause holds it (INT-145). Sound (it throws), not
  JavaScript's result.
- Owner: INT-148: hold the read in a clause's guarded slot (the slot,
  its ready flag and the `maybe_missing_locals` entry the back end
  loads), with the rule's stored-read form (I-724's clause `let v;`) in
  turn; with a parity script, missing and present.

## I-729 — A function's own local that holds a stored read throws where its use takes `undefined`

- Found by INT-145's rust review (round 4), by probing; at the review
  base too for a local with a type (row `missing-value`). `let G: number
  | undefined = 1; const xs: number[] = []; function show(v: unknown):
  number { return v === undefined ? 41 : 0; } export function main():
  number { G = xs[5]; let v; v = G; return show(v); }`, and the same with
  `let v: number | undefined;`.
- Pin: accepts both (`v` narrowed to `number` by the store); JavaScript
  returns 41.
- Ours: `MissingValueError` ("`v` is missing: a read assigned to it found
  no value") at `show(v)`: a local that holds a read is read at the type
  TypeScript narrows it to, and a holding local's read is checked there
  (row `missing-value`) whatever its use's own type, where a read of a
  place of the rule is taken at a use with room for `undefined` (D-810).
  A local of `unknown` (`let v: unknown;`), which TypeScript does not
  narrow, returns 41. Sound (it throws), not JavaScript's result. So
  does a template's span, `let v; v = G; return \`${v}\`.length;`
  (JavaScript 9; INT-145's rust review, round 5).
- Owner: INT-147: take a holding local's read at a use whose own type has
  room for `undefined`, as D-810 takes a stored read's; with a parity
  script, missing and present.

## I-731 — A read that may find no value held as a `switch`'s discriminant throws where the `switch` takes `undefined`

- Found by INT-145's rust review (round 7) and its fix check; at the
  review base too (row `missing-value`). `const xs: number[] = []; function
  f(k: number): number { const v = xs[5]; switch (v) { case k: return 1;
  default: return 2; } }` (a label that is no literal, so the lowering
  holds the discriminant in `#switch_n`), and `switch (xs[5]) { case k: …
  default: … }`.
- Pin: accepts both; JavaScript returns 2 (no label is `undefined`, the
  `default` runs).
- Ours: `MissingValueError` at the hold: the read is held in `#switch_n`
  at its type with no `undefined`, and a hold of a missing value is
  checked there (row `missing-value`), where a `switch` with a `default`
  compares the value as JavaScript does. A stored read there is taken
  (INT-145: the rule checks it, the hold and the `switch` typed with
  `undefined`); taking a `missing-value` read the same way needs the
  post-pass to know at the hold that its `switch` has a `default` and is
  not exhaustive (absorbing it without that built a tree the validator
  rejected for a `switch` with no `default`, INT-145's fix check). Sound
  (it throws), not JavaScript's result.
- Owner: INT-148 (a check's missing path): take a held discriminant of a
  `switch` with a `default` as the `switch` arm takes a plain one, with a
  test of each form with and without a `default` and a parity script,
  missing and present.

## I-730 — A stored read as a shorthand member's default in an assignment pattern is never taken

- Found by INT-145's rust review (round 5), by probing; at the review base
  too. `let G: number | undefined = 1; let H: number | undefined = 1;
  const xs: number[] = []; export function main(o: { G?: number }):
  number { H = xs[5]; ({ G = H } = o); return G ?? 3; }`.
- Pin: accepts it; JavaScript returns 3 (`o.G` is `undefined`, so `G`
  takes the default, `undefined`).
- Ours: STC0041 at `H`: the default's value goes into the place `G`,
  whose declared type names `undefined`, but `taken_use` finds no slot
  type of a shorthand member's default (`is_held_at_slot` judges it as a
  literal's member), so the read is not taken (D-810). An over-rejection,
  no unsound tree.
- Owner: INT-147: take the read at a shorthand default whose target's
  declared type has room for `undefined` (its store into a place of the
  rule then found in turn), with a parity script, missing and present.

## I-732 — A missing element read on a front end's held temporary names no receiver (upstream)

- Upstream note (D-190, D-817). Program: `interface Box { maybe?:
  number[] } const xs: number[] = [1]; const b: Box = { maybe: xs };
  b.maybe?.[4].toFixed(0);` (and a `let` assigned after its declaration,
  or a variable the checker narrowed at the `?.`, each tested by a `?.`).
- JavaScript: a `TypeError` (`.toFixed` of `undefined`); row
  `missing-value` throws the read's `MissingValueError`, whose message
  names the receiver as the plain read's does: "index 4 is out of range
  for `b.maybe` (length 1); use `b.maybe[4] ?? …` or `b.maybe.at(4)`"
  (upstream's own front end writes the same through its `OptionalChain`'s
  `chain_receiver_name`).
- The back end at `19268bf9`: "index 4 is out of range (length 1); use
  `?? …` at the read, or `.at(4)`": the `?.` holds the member's value in
  `#chain_0` (D-403), and `receiver_name` (`codegen/bounds.rs`) follows the
  rest's `Narrowed` to a `LocalNarrowRef` whose path root `#chain_0` is no
  identifier.
- Proposed fix: `receiver_name` follows a `LocalRef` or `LocalNarrowRef`
  root of a front end's temporary (a name starting with `#`) to the value
  of the `Const` that declares it, within its bound of 8 steps. No
  contract change.
- Upstream issue: SUB-2702 (filed 2026-12-10, the Submilli team's
  `interpreter` project). Row `held-receiver-names`; parity
  `1003_held_chain_receivers_name_their_receiver.ts` in the ledger.

## I-733 — A `?.` of a defaulted parameter that holds a read that may find no value throws

- Found by INT-146's probes; at the review base too (the held form is
  unchanged). `const arrs: number[][] = [[1]]; function f(p: number[] |
  undefined = arrs[5]): string { return String(p?.[0]); }` with `f()`.
- Pin: accepts it; JavaScript returns `"undefined"` (the default's
  element is missing, so `p` is `undefined` and the chain gives
  `undefined`).
- Ours: `MissingValueError: `p` on line 3 found no value`: the default is
  a store of row `missing-read-storage` (I-707), the rule checks the read
  `p` (`?.` is a check), but the chain's held value of the widened slot is
  then read as the missing value rather than taken as `undefined`. Sound
  (it throws), not JavaScript's result.
- Owner: INT-148 (a check's missing path): take the held value of a `?.`
  that tests a checked stored read as `undefined`, with a test and a parity
  script, missing and present.

## I-734 — A `?.` of a local that holds a read that may find no value throws inside a conversion

- Found by INT-146's probes; at the review base too. `const xs: number[]
  = [1]; function f(i: number): string { const a = xs[i]; return
  String(a?.toFixed(1)); }` with `f(5)`.
- Pin: accepts it; JavaScript returns `"undefined"`.
- Ours: `MissingValueError: `xs[i]` on line 3 found no value`: the `?.`
  tests the read `a` holds (INT-140, D-775) and gives `undefined` there,
  but the local's own read into the chain's held value is decided as a
  read at `number`. Sound, not JavaScript's result.
- Owner: INT-148 (a check's missing path), with a test and a parity
  script, missing and present.

## I-735 — The `path-narrowing-across-calls` detector fires on a call in another branch

- Found by INT-146 (parity `1004_*`'s first form, 2026-12-10): `function
  f(o: O | undefined): string { if (o?.inner?.s === undefined) return "u"
  + String(o?.inner?.s); return "s" + o?.inner?.s; }`.
- TypeScript: accepted; JavaScript runs it as the lowering does (no call
  runs between the test and the last read: `String(…)` is in the other
  branch).
- The detector (`causes::narrowing`, row `path-narrowing-across-calls`)
  takes a call as between a test and a read by position alone (after the
  test, ending before the read, in the same flow container), so the
  `then` branch's call counts for the read after the `if`. An over-firing
  detector may explain a fuzz run whose difference has another cause
  (D-295: a detector's precision is minor). The script was written with
  the present branch first.
- Owner: PRF-025 (D-953; was PRF-005) (the row's rule, whose criterion the detector follows:
  a call on the flow path between the test and the read).
- Closed by PRF-025 (D-962, D-967): the detector is deleted; the row's
  rule decides by the flow graph, and the program above type checks in
  `submilli` mode (`String(…)` is on the other branch).

## I-737 — A lowering refusal that quotes source text holding the literal encoding's marker reads it as an encoded name

- Program (found by DIA-001's behavior review, round 2): `const o: {
  [k: string]: number } = {};\ndelete o["<U+10FFFE><U+100000>"];\nfunction
  main(): number { return 0; }`, the two characters written raw.
- TypeScript: accepted; nothing to report there (the refusal is the
  lowering's).
- Ours: the refusal reads "…the `delete` of `o["\uD800"]`…": D-826's
  `lowering::readable` decodes the whole message, note and related texts,
  so the source text the message quotes (`o["…"]`, not in the literal
  encoding, whose real markers are doubled) is read as an encoded lone
  surrogate. The base printed the characters as written. Only a source
  that writes the private-use noncharacter U+10FFFE before a
  supplementary-plane character meets it.
- Owner: DIA-004 (every STC diagnostic's text and repair): decode each
  name where a refusal writes it (D-786's literal-form names), not the
  whole message, so quoted source text stays as written.

## I-738 — The pin's check of a defaulted parameter pattern is quadratic in its names

- Found by DIA-002's rust review, round 3 (2026-12-11): `function f({a0,
  a1, …, aK} = { x: 1 }) {}`. With K = 4,000 the check takes 30 s and
  3.45 GB, the same with `// @ts-ignore` on the line (the hints are not
  its cause); K = 20,000 passes 4 GB.
- TypeScript at the pin: the same algorithm (each binding element's
  default type is checked against the initializer's, the work is the
  pin's own, so `pin` mode keeps it); a base cost, not a defect of
  DIA-002.
- Owner: HRD-002 (budgets and adversarial closure: a source of this
  shape must end within the program's work and memory budgets).


## I-740 — A destructuring assignment's pattern inside an array or a `for…of` head lists no members

- Found by DIA-006's rust review, round 4 (2026-12-13):
  `let zz = 0; [{ zz }] = [{ alpha: 1 }]; for ({ zz } of [{ alpha: 1 }]) {}
  ({ a: [{ zz }] } = { a: [{ alpha: 1 }] });`. The pin reports
  TS2339 "Property 'zz' does not exist on type '{ alpha: number; }'" at
  each `zz`, as it does for `({ zz } = { alpha: 1 })`. DIA-006's member
  hint (I-739) lists `alpha` only there, because its walk
  (`members::assigned_types`) reads `=` assignments and the properties
  of outer object patterns, not an array literal's elements or a
  `for…of` head.
- TypeScript at the pin gives no help; the gap is only a missing hint.
- The fix: read an array pattern's element as the check does
  (`checkArrayLiteralDestructuringElementAssignment`: a tuple's element
  by index, else the iterated type) and a `for…of` head's iterated type.
- Owner: DIA-005 (its check that every error carries an actionable
  help).

## I-741 — The specifiers `.` and `..` get the package list, not a relative import's hint

- Found by DIA-006's rust review, round 6 (2026-12-13): `import { a6 }
  from "."; import { a7 } from "..";`. The pin reports TS2307. The hint
  lists the loaded packages and the catalog note, because it uses
  upstream's `is_relative_specifier`, which accepts only `./` and `../`,
  where TypeScript's `pathIsRelative` also reads `.` and `..` as relative.
- TypeScript at the pin gives no help; the gap is only a hint that names
  packages instead of the relative import's reason (no sibling modules
  in a script, a package's modules, `..` past the root).
- The fix: give `.` and `..` the relative branch of
  `hints::packages`, by TypeScript's criterion.
- Owner: DIA-005 (its check that every error carries an actionable
  help).

## I-742 — An import type's qualifier through a class names no namespace and gets no help

- Found by DIA-006's rust review, round 6 (2026-12-13): `m3.ts` holds
  `export class C { ix = 1; }`, and `export type T8 =
  import("./m3").C.zz;` gives TS2694 "Namespace … has no exported
  member 'C'". `C` is exported, but as a class, not a namespace, which
  is the meaning the check looks an earlier name up with. The
  namespace-meaning list of `./m3` is empty, so the diagnostic has no
  help.
- The fix: where the missing name is an export of another meaning, a
  note that it is exported but is no namespace (for a class's member
  type, `InstanceType<typeof import("./m3").C>["ix"]` or
  `import("./m3").C["ix"]`).
- Owner: DIA-005.

## I-743 — A lifted declaration leaves out its symbol-keyed members

- Found by DIA-003's round-1 fixes (2026-12-13): `declare const k:
  unique symbol; interface I { [k]: number; a: string } const x: I = {
  a: "s" };`. The pin reports TS2741 "Property '[k]' is missing". The
  field difference names `[k]: number`, but the lifted declaration of `I`
  is `interface I { a: string; }`, as `hints::lift` skips every member of
  an internal name, including a symbol key the program declares.
- TypeScript at the pin gives no help; the gap is a lift that omits the
  very member the diagnostic names.
- The fix: in the lift's member lines, write a symbol key as the pin
  names it (`symbol_to_string`, `[k]`) and skip only the checker's own
  names.
- Owner: DIA-005 (its check that every help is actionable).

## I-744 — The hints' enclosing walk is linear in the depth for each diagnostic of no node

- Found by DIA-003's rust review, round 3 (2026-12-13): a file of 4,000
  nested blocks around 50,000 calls `f(1, 2, 3);` of `function f(a:
  number)` (each TS2554 over its two excess arguments, a span no node
  has). `locate`'s second walk visits every ancestor of each such
  diagnostic and, at each, the diagnostics it holds: 1.85 s against
  1.34 s with the errors suppressed. The fix of round 3 limits the walk
  to the families that read the node (calls, `return`) and skips the
  subtrees that hold no such diagnostic's start, so flat files cost no
  more than the check; nesting still costs depth × diagnostics, bounded
  by the parser's nesting limit (D-842: no finding until HRD-002).
- The fix: walk each diagnostic down from the deepest holder of its
  start (a search by position through the children), not every holder
  of every diagnostic.
- Owner: HRD-002.

## I-745 — A hint's contextual-type query walks up the expressions around its node

- Found by DIA-003's rust review, round 4 (2026-12-13): `declare const
  u: { n: number } | undefined; type A = (number | undefined | A)[];
  const x: A = [u.n, [u.n, …]]` nested d deep. Each TS18048 asks
  `getContextualType` (whether the `?.` rewrite's use takes
  `undefined`, `hints::nullable::takes_undefined`; the assignment
  hints' `against_contextual` too). After the check the contextual
  stack is empty, so each query walks up the nesting: hints cost +0.15 s
  at depth 900 and +0.57 s at 1,800 against the same file with the
  errors suppressed. Each query is charged a constant (round 4), not its
  walk; finite, bounded by the parser's nesting limit (D-842: no finding
  until HRD-002).
- The fix: charge the query by the depth it walks, or record the
  contextual type the check computed for the node (the typed facts'
  `contextual` covers only nodes the check recorded it for).
- Owner: HRD-002.

## I-746 — A help's code span breaks on a type that contains a backtick

- Found by DIA-007's guard audit (2026-12-14): every hint family quotes a
  printed type as `` `{type}` ``, so a template literal type renders as
  ``` ``data-${string}`` ``` (`declare const a: { [k: `data-${string}`]:
  string }; declare const n: string; a[n]` gives "its index signatures
  take keys of type ``data-${string}``"). As Markdown the double backticks
  open a code span that swallows the type's own backticks. The text is
  exact; only a Markdown reader shows it wrong. DIA-002's and DIA-003's
  notes quote types the same way.
- The fix: one quoting helper for every help's code span, which picks a
  fence longer than the longest backtick run in the text and pads it
  with spaces (`` `` `data-${string}` `` ``), then the goldens again.
- Owner: DIA-005 (its LLM evaluation set renders the helps).

## I-747 — The syntax gate's recovery drops by position, not by cause

- Found by PRF-001's behavior review, round 1 (2026-12-14). D-859 drops
  each STC0025 refusal that lies within a rejected construct or holds a
  gate error, and notes the runtime on each that holds a lifted token.
- Program, no feature on: `export default function () { var x = 1;
  return x; }`. TypeScript: accepted. Ours: STC0007 alone; the refusal of
  the default export (O-74, PRF-008), an independent root, holds the
  `var`'s error and is dropped, so the user meets it only after fixing the
  `var`.
- Program, every feature on: `export default function () { const g =
  async () => 1; return g; }`. Ours: the default export's refusal notes
  that the runtime does not run async functions, though its cause is the
  default export.
- The fix: relate a refusal to the gate's construct by cause (the node the
  lowering refused, against the construct the gate keeps), as DIA-001's
  nested-span cause relation does for the pin's errors, and keep or note
  only by that.
- Owner: DIA-005 (its evaluation set counts the turns a mistake costs;
  take it up when a case there meets a dropped root).

## I-748 — A `var` gets no rewrite to `let`

- Found by PRF-001's behavior review, round 1 (2026-12-14): a rewrite of
  the keyword to `let` does not compile where the name is read after its
  block (`for (var i = 0; …) {} return i;`, `if (c) { var x = 1; } else {
  x = 2; }`) or declared twice (`var a = 1; var a = 2;`): TS2304, TS2451.
  PRF-001 gives the row's repair ("use `let` or `const`") as a note and no
  `Rewrite`.
- The fix: offer the `Rewrite` where the `let` binds every use as the
  `var` did (every reference inside the declaring block and after the
  declaration, one declaration of the name in its function), else the
  note; a golden per case.
- Owner: DIA-004 (a concrete `Rewrite` per STC code).

## I-749 — Many references to an undeclared global name take quadratic time in the name hints

- Found by PRF-001's rust review, round 1 (2026-12-14): 20,000 references
  to `eval`, `require` or `Symbol` (or to an undeclared `foo`) take 10.7
  s, 13.4 s and 1.0 s, against 0.74 s, 0.80 s and 0.08 s at 5,000. The
  time is the TS2304 hint's "names: …" list built for each diagnostic
  (DIA-002) and the STC0027 path of `unavailable`, not the gate (linear:
  5,000 to 20,000 rejected constructs scale 4×).
- The fix: build each scope's candidate list once per program and share
  it across the diagnostics of one name.
- Owner: HRD-002 (D-842: no finding until then).

## I-750 — A global function declared in many modules of a package costs the lowering quadratic time

- Found by PRF-001's rust review, round 3 (2026-12-14): a package of N
  modules, each `declare global { function gf(x: "k<i>"): void; }`, takes
  6.8 s at 32,000 modules against 4.0 s for the same signatures in one
  module and 1.4 s for distinct names; the profile puts the time in
  `lowering::declarations::ScriptTypes::find` (3,467 of the samples),
  with the gate at 7 since PRF-001's fix. The same signatures in one
  module also grow faster than the source (1.26 s at 16,000, 4.0 s at
  32,000). PRF-001 does not change `ScriptTypes::find`.
- The fix: find the declarations of each scope once, by symbol, not by a
  search over the program's declarations per declaration.
- Owner: HRD-002 (D-204: no finding until then).

## I-751 — The pin's check of deep array literals with holes is quadratic

- Found by PRF-001's own audit of the gate's per-node work (2026-12-14):
  `const v = [[[…[1, , , …, 1]…]]];`, 100,000 holes in the innermost of
  1,800 nested literals, takes 45 s in `submilli` mode against 0.7 s for
  the same holes in a flat literal beside the same nesting; the profile
  is the pin's `check_array_literal` (each level's
  `check_expression_for_mutable_location` re-walks the inner elements).
  The gate asks whether a literal is an assignment pattern once per chain
  of nested literals (PRF-001), so it adds no such cost.
- The fix: none in the pin's algorithm (refactor rules); a work budget
  for the check (HRD-002).
- Owner: HRD-002.

## I-752 — The gate's overload-set time bound fails now and then on a loaded machine

- Seen in PRF-014's first full gate (2026-12-14, load about 30): the
  `test` stage's `an_overload_set_over_many_modules_is_decided_once`
  (`crates/submilli-tsc/tests/gate.rs`, PRF-001) failed with "3.443287041s
  against 1.554794959s" (the spread set past its bound of 9/5 of the
  control plus 300 ms). It checks with an explicit feature set
  (`NONE.with(Feature::Namespaces)`), so PRF-014's defaults do not reach
  it; three reruns of the test alone at once passed, and the stage's
  rerun passed. The control and the measured run are timed one after the
  other, once each, so a burst of other sessions' builds between them
  moves the ratio.
- The fix: time each side several times and compare the fastest of each
  (as other time bounds of the gate could too), keeping the bound.
- Owner: HRD-004 (determinism and isolation: bounds that hold under load).

## I-753 — A type literal of a call signature and fields is no error of row `function-expando`

- Repro: `type F = { (x: number): number; p: number };` in `submilli` mode
  (found by PRF-013, 2026-12-14).
- Observed: no error of the row; the lowering refuses the type (STC0025
  "the type `F`", at the literal, as before PRF-013: the contract's form
  of a call signature beside fields is an interface's, which a type
  literal has no declaration of), so no program of it compiles either
  way. A value of it is made only through a cast or `Object.assign`, the
  pin's.
- The row (O-84) names "an interface with a call signature plus fields";
  `function_rules.rs` reports interfaces alone (D-868). Whether the
  operator's row means every object type of a call signature and fields
  is the operator's to say.
- Pin behavior: accepted (`tsc --strict`).
- Owner: PRF-008 (classes, interfaces and modules, whose interface rows
  decide the reach of the row's other forms with it).

## I-754 — A class value's refusal far from the read has no runtime note with `class-values` on

- Repro: with every feature on (`Features::ALL`), `class C { static s =
  1; }\nfunction f() { return C; }\nconsole.log(f());` (found by PRF-013,
  2026-12-14).
- Observed: STC0025 "the type `typeof C`" at `f` (and at a call of `f`)
  with no note that the feature lets the construct through and this
  compiler does not lower it yet; a refusal that holds the read `C` (at
  the read, at `[C]`, at `{ C }`) has the note. With the feature off the
  rule's error at the read covers it (D-867).
- The note is the gate's, given to a refusal that holds a lifted token
  (`Gate::recover`); a function's inferred result holds no token of the
  read. A note by the refused type (one that holds a class's constructor
  type) would need the lowering to know the features, which it does not
  (D-859).
- Pin behavior: accepted.
- Owner: EXT-001 (which lowers class values, so the refusal goes).

## I-755 — Many `delete`s of distinct index-signature keys cost the lowering quadratic time

- Repro: `let o: { [k: string]: number } = {};` followed by `delete o.k0;
  … delete o.kN;` in `submilli` mode (found by PRF-013's review, round 2,
  2026-12-14): 45 ms at 1,000, 422 ms at 4,000, 7.2 s at 16,000 deletes.
- Observed: almost all of the time is in the lowering's
  `declarations::ScriptTypes::find`, whose `get_symbol_at_location`
  re-checks each property access and walks the flow chain back through
  every earlier `delete` (`get_type_at_flow_assignment`,
  `contains_matching_reference`). Since PRF-013 each `delete` is row
  `delete`'s error (STC0008), and the lowering still walks the program.
- Pin behavior: the pin's own check of the same program is linear per
  `delete` (it caches the flow types the lowering asks again).
- Owner: HRD-002 (the lowering's work, D-204).

## I-756 — The covering by what a reported form makes is by type and class identity

- Repro (`submilli` mode, features off): `class C { static self() {
  return this; } }\nconst k = C.self();\nconst K2 = C;\nconsole.log(k,
  K2);` gives STC0058 at `C` alone; once the repair is applied (`const K2
  = () => new C();`), STC0025 "the type `typeof C`" appears at `self`.
  Likewise `function f(a: string, ...r: number[]) {}` with `const q =
  args(f);` of a generic `args<A extends unknown[]>(fn: (...a: A) =>
  void): A | undefined` beside `let p: Parameters<typeof f> | undefined;`
  gives STC0059 at `Parameters<typeof f>` alone; once `p` is fixed, the
  refusal at `args(f)` appears (found by PRF-013's review, round 2,
  2026-12-14).
- Cause: the lowering covers a refusal of a type that holds a class's
  constructor type whose read or type query the rule reported, and a
  rest tuple a reported reference is (`feature_rules::Made`, D-867), by
  the class's symbol and the interned tuple type, not by the form that
  made the refused type. A form of no error (`this` in a static method,
  an inference that interns the same tuple) is covered while the other
  error stands.
- Pin behavior: accepted.
- Owner: PRF-010 (profile closure: one root diagnostic per cause), or
  EXT-001 once it lowers class values and rest tuples and the covering
  goes.

## I-757 — `new C!()` of a class is refused by the lowering

- Repro: `class C {}\nconsole.log(new C!());` in `submilli` mode, any
  features (found by PRF-013's review, round 2, 2026-12-14; the base has
  it too).
- Observed: STC0025 "a `new` of a value of type `typeof C`" at the
  `new`; `new C()` and `new (C)()` lower. Row `class-values`' rule takes
  `C!` as a use by name (`feature_rules::is_by_name`), so no error of the
  row and, with the feature on, no note of it.
- Pin behavior: accepted.
- Owner: EXT-001 (the `new` of a class value, `conformance/typed-ast/owners.tsv`).

## I-758 — A refusal in an annotated variable's initializer stands beside the TS2322 at its name

- Program (found by PRF-002, whose directives no longer hide the error):
  `function g<T>(x: T): T { return x; } function h(x: number): number {
  return x + 1; } function main(): string { const f: typeof g | string =
  [g, h]; return "x"; }`.
- TypeScript: TS2322 at `f` ("Type '((x: number) => number)[]' is not
  assignable to type 'string | (<T>(x: T) => T)'.").
- Ours: that error, and beside it the lowering's STC0025 "this compiler
  cannot lower an array literal of type `((arg0: number) => number)[]`"
  at `[g, h]` (a defence: no member of the contextual type holds the
  elements). The covering counts no error at an annotated declaration's
  name for its initializer (I-487), so the initializer's refusal is not
  covered: a cascade of the one root. The same at the base without a
  directive.
- Owner: INT-116 (the forms beside an error): an error of the
  initializer's check at the name covers the refusals of the initializer
  it is about. Test: `crates/submilli-tsc/tests/lowering_value_calls.rs`
  (`an_array_literal_of_a_generic_and_a_plain_function_where_a_reference_narrows_is_refused`,
  its last case, which states the cascade until then).


## I-759 — The command line shows an error a directive no longer hides with no row

- Program (found by PRF-002's review): `submilli-tsc check` of
  `function main(): number {\n  // @ts-ignore\n  const s: number = "a";\n  return s;\n}`.
- TypeScript: no error (the directive hides TS2322).
- Ours, through the API: TS2322 naming row `suppression-directives`, with
  the directive as a related location, and the STC0022 warning at the
  directive. Through the command line: TS2322 alone (`"rule":null`,
  `"related":[]`), no warning: the command line runs the check, whose
  intervention keeps the error (O-10), and none of the layer's rules
  (`front_end::submilli_checks`), so neither the warning nor STC0062 to
  STC0064 nor the other rows' errors.
- Owner: INT-098, with I-052 (the command line runs what the API runs:
  the layer's rules and the lowering).

## I-760 — A field over an accessor of a base the pin rejects is refused with a false note

- Program (found by PRF-002's review; the base gives the same):
  `abstract class A { abstract get x(): number { return 1; } } class B
  extends A { x = 2; } function main(): number { return 0; }`, and the
  same with an abstract getter beside a concrete setter.
- TypeScript: TS1318 at `A`'s accessor (TS2676 at each half for the
  second).
- Ours: that error, and STC0025 "the field `x` of the class `B` over the
  accessor `x` of `A`" at `x = 2;`, whose help says "even once the
  program's errors are fixed, it cannot be compiled". Both fixes make it
  false: a concrete accessor gives the pin's TS2610 at `B.x`, which covers
  the refusal; a bodiless abstract accessor makes the field lowerable
  (D-733). The error at `A` covers nothing of `B`'s field.
- Owner: INT-116 (the forms beside an error): a field over a base's
  accessor that the pin rejects is covered by that error. Test:
  `crates/submilli-tsc/tests/lowering_class_overrides.rs` (`PINS_ERRORS`,
  the TS2676 and TS1318 cases, which state it until then).

## I-761 — Refusals of an `any` that row `any-ban`'s error does not cover

- Program (found by PRF-015, 2026-12-15): `let h = undefined as (() =>
  any) | undefined; const x = h ?? (() => 1); const o = { x };` (also `h
  ?? h`, `h ?? g`).
- TypeScript: accepts it. Row `any-ban` (PRF-015): STC0065 at the cast's
  `any`.
- Ours: that error, and STC0025 "the type `() => any`" at `h ?? (() =>
  1)`, whose help says "even once the program's errors are fixed, …":
  false, as the ban's repair removes the `any`. With an annotation (`let
  h: (() => any) | undefined = undefined;`), a plain read (`const x = h`)
  or an alias, the error covers it: the operator's route does not take a
  read of a variable whose initializer's cast writes the error as of a
  type the error made.
- The same cascade, found by PRF-015's restating of the lowering's tests:
  - a closure's parameter whose contextual type a written `any` gives
    through an alias (`type A = any; … cb: (t: A) => void`, `type CB = (t:
    any) => void`), a variable's declared type (`const cb: CB = (t) => …`)
    or a method's type parameter default (`each<U = any>(cb: (t: T, u: U)
    => void)`): STC0025 "the type `any`" at the parameter beside the
    keyword's STC0065 (`k<any>(…)`, a function's `<T = any>` and a
    parameter of an object type are covered);
  - an object rest target (`let v; ({ ...v } = { a: 1 }); const o = { v
    };`): STC0065 at `{ ...v }`, which TypeScript types `any`
    (`getAssignedType` has no case for it), and STC0025 "the type `any`"
    at the read `v`;
  - an element read of a caller's index signature of `any` through a
    type parameter's constraint (`interface R { [k: string]: any }
    function f<T extends R>(r: T): number { const v: number = r["a"];
    return v; }`): STC0025 "the type `any`" at `r["a"]` beside the
    keyword's STC0065, where the member form `r.p` is covered (the guard
    audit, 2026-12-15);
  - the other way, an argument's refusal of its own hidden: `function
    k(o: any): number { return 1; } k({ m() { return 1 as unknown as
    symbol; }, b: 1 });` gives the STC0065 alone, where with `o: unknown`
    the literal is refused for its `symbol` method: once the `any` is
    fixed, the refusal shows (a program with an error publishes nothing);
  - a construction's written type argument (`const m = new Map<string,
    any>(); m.set("a", 1); console.log(m.get("a"));`, PRF-015's rust
    review, round 6): STC0025 "the type `Map<string, any>`" at `m.set("a",
    1)` and "the type `any`" at `m.get("a")` beside the keyword's STC0065
    (a call's `k<any>(…)` and an annotation `const m: Map<string, any>`
    are covered);
  - a rest parameter whose contextual type a variable's declared type
    gives (`const fn: (...a: any[]) => any = (...a) => a;`, the same
    round): STC0025 "the type `any[]`" at `...a`, the declared type's
    form above;
  - a call or a tag of an interface's call signature that returns `any`
    (`interface F { (): any } const f: F = () => 1; const n: number =
    f();`, also ``tag`a` `` of `interface T { (s: readonly string[]): any
    }`; PRF-015's rust review, round 14): STC0025 "the type `any`" at
    `f()` beside the keyword's STC0065 (a method's `r.m()` of `interface R
    { m(): any }` is covered).
- Owner: INT-116 (the forms beside an error). Tests, which state it until
  then: `an_operand_of_a_type_of_any_with_no_error_inside_keeps_its_refusal`
  (`crates/submilli-tsc/tests/lowering_derived_anys.rs`),
  `a_parameter_whose_any_the_instance_does_not_make_is_refused`
  (`lowering_contextual_anys_and_shapes.rs`),
  `an_object_rest_targets_error_type_is_no_errors`
  (`lowering_part_wise_covering.rs`).

## I-762 — A member read through a comma's value is typed by the declared type where TypeScript narrows it

- Program (PRF-015's TypedAst conformance;
  `compiler/narrowCommaOperatorNestedWithinLHS.ts`, a case PRF-015 no
  longer refuses for its `any`): `const value: { inner: number | string }
  = …; if (typeof (otherValue(), value).inner === "number") { const b:
  number = (otherValue(), value).inner; }` (also under a type guard
  `isNumber((otherValue(), value).inner)`).
- TypeScript: accepted; the read `(otherValue(), value).inner` is `number`
  (the reference `value.inner` narrowed through the comma's value).
- Ours: the checker narrows it (`b`'s initializer is accepted), but the
  tree types the read `number | string`, the declared type, into the
  `number` slot.
- Owner: INT-127.

## I-763 — A `switch` on an evolving array read later panics in `resolveStructuredTypeMembers`

- Program (PRF-015's guard audit, 2026-12-15): `let kept: number[] = [];
  function main(): number { const xs = []; xs.push(1); switch (xs) { case
  kept: console.log(1); } xs.push(2); const n: number = xs[0]; return n;
  }`.
- Observed: the flow walk of the later read `xs` narrows the evolving
  array's type by the `switch` (`getTypeAtSwitchClause` →
  `narrowTypeBySwitchOnDiscriminant`, which does not finalize it as
  `getTypeAtFlowCondition` does), the relation resolves its members, and
  `resolve_structured_type_members_slow` panics ("Unhandled case in
  resolveStructuredTypeMembers"); the front end's backstop reports
  "compiler unavailable". Not PRF-015's: the array is no held one, so the
  checker is the pin's (`pin` mode the same).
- Pin behavior: the same panic (`flow.go` `getTypeAtSwitchClause`,
  `checker.go` `resolveStructuredTypeMembers`); TypeScript's
  `Debug.fail`.
- Owner: SAF-011 (flow analysis free of panics), with the type accessors
  of SAF-007.


## I-764 — A read of an object pattern's name in a later default of the same pattern is refused as the type `any`

- Program (found by PRF-015's rust review, round 7, 2026-12-15; the base
  gives the same): `const { a, b = a } = { a: 1 }; console.log(a, b);`
  (also inside a function, `return a + b;`).
- TypeScript: accepts it; `b` is `number`. JavaScript logs `1 1`.
- Ours: STC0025 "this compiler cannot lower the type `any` to the
  runtime's typed AST yet" at the read `a` in `b`'s default, alone: the
  circular read (TypeScript reads `a` as `any` while its type waits for
  the pattern's initializer, I-301) whose place, the default, takes the
  resolved `number`, is not read as the slot's plain read for an object
  pattern. The array form `const [a, b = a] = [1]` and an annotated
  source lower. So for an operand of the read (`const { a, b = a + 1 }
  = { a: 1 }`, PRF-015's behavior fix check of round 7): STC0065 at `a +
  1` (TypeScript types it `any`) and STC0025 at `a` inside it, not
  covered by the error, where the array form is accepted.
- Fix: the object pattern's default as the place of a circular read,
  read at the resolved type as the array pattern's is
  (`pattern_rules::circular_read_place`, the lowering's
  `narrowing.rs`).
- Owner: INT-104 (the places of a circular pattern read).

## I-766 — An empty array literal's `never[]` value aliased by a variable that then writes it

- Program (found by PRF-015's rust review, round 10, 2026-12-15): `let a:
  unknown[] = [1]; const b: number[] = (a = []); a.push("s"); const v =
  b[0];` (also `let xs = []; const ys: number[] = (xs = []);
  xs.push("s");`, where row `no-evolving-any` holds `xs`, `unknown[]`).
- TypeScript: accepts it; `b[0]` is `number | undefined`, read as
  `number` after a test. JavaScript: `b[0]` is `"s"`.
- Cause: the literal `[]` is `never[]`, assignable both to `number[]` and
  to `unknown[]` (array covariance), and both names hold the one array.
- Row `array-invariance` (O-20) makes mutable arrays invariant.
- Owner: PRF-020 (row `array-invariance`).

- Fixed by PRF-020 (2026-12-18, D-933): a site whose value is an
  assignment's relates the assignment's target type to its own, and any
  other value an assignment's value is part of relates with no literal
  exempt; the program is TS2322 naming `array-invariance` at `b`
  (`member_variance_hooks.rs`,
  `an_empty_array_an_assignment_also_holds_is_related_by_its_elements`).

## I-767 — An `unknown[]` fallback array joined with another array's type absorbs it

- Program (found by PRF-015's behavior fix check, round 11, 2026-12-15),
  in `submilli` mode: `function main(c: boolean): boolean { const b:
  boolean[] = [true]; const xs = []; const y = c ? xs : b; y.push(99);
  return b[b.length - 1]; } const r: boolean = main(false);` (also with
  `xs` held by row `no-evolving-any`, `xs.push(5); keep(xs); xs.push(6);`
  before the join, and `let x; if (c) { x = []; x.push(5); } else { x = b;
  } x.push(99);`).
- TypeScript (tsc 6.0.3 `--strict`, the pin's semantics): the first
  program is TS7034 and TS7005 (`xs` read where its type is undetermined,
  implicit `any[]`); the others are TS2345 at `y.push(99)` (`number[] |
  boolean[]`, whose `push` takes `never`). `submilli`: `xs` is O-05's
  `unknown[]` (an undetermined read, or held by O-177), `unknown[] |
  boolean[]` reduces to `unknown[]`, and `y.push(99)` is accepted.
  JavaScript: `b[b.length - 1]` is `99`, read as a `boolean`.
- Cause: array covariance, `boolean[]` assignable to `unknown[]`; the same
  hole with no evolving array, which tsc accepts too: `function
  main(c: boolean, u: unknown[]): boolean { const b: boolean[] = [true];
  const y = c ? u : b; y.push(99); return b[b.length - 1]; }`.
- Row `array-invariance` (O-20) makes mutable arrays invariant: `boolean[]`
  then reduces with `unknown[]` to the union, and the write is an error.
  Row `no-evolving-any`'s fallback is the operator's (O-05, O-177); its
  over-approximation states the hole.
- Owner: PRF-020 (row `array-invariance`), with I-766.

- Fixed by PRF-020 (2026-12-18, D-933): the conditional's absorbed
  `boolean[]` (PRF-019's absorbed site) is TS2322 naming
  `array-invariance` (`member_variance_hooks.rs`,
  `a_joined_array_is_related_where_the_join_absorbs_it`).

## I-768 — Row `any-ban`'s finding beside, or in place of, another diagnostic

Found by PRF-015's guard audit of `any_rules` (round 14, 2026-12-15). Each
program is rejected in `submilli` mode, as row `any-ban` (O-04) requires,
but not with the one STC0065 the row describes. TypeScript (tsc 6.0.3
`--strict`) accepts each.

- A refusal beside the finding (the lowering's STC0025, whose help says
  "even once the program's errors are fixed", false once the `any` is
  removed):
  - a closure whose parameter a variable's declared type gives an `any`
    (`const g: (a: any[]) => number = (a) => a.length;`, also `([x]) =>
    1`, `([]) => 1`): STC0025 "the type `any[]`" at the parameter, beside
    the keyword's STC0065 (a callback argument's context is covered);
  - an untyped call whose operand holds a narrowed read's finding
    (`if (typeof fn === "function" && v instanceof Map) { fn(v.size); }`):
    STC0025 "the type `Function`" at `fn`, beside `v`'s Narrowed finding
    (the call is not the innermost, `v` is).
- Two findings for one `any` (the keyword's, and a Made one of the
  expression it flows to):
  - an element read of a mapped type's index signature, which has no
    declaration (`type A = any; function f<T extends Record<string, A>>(r:
    T): number { const v: number = r["a"]; return v; }`, also
    `Record<string, any>`): STC0065 at `r["a"]` beside the keyword's (an
    interface's index signature `[k: string]: any` is covered);
  - a construction of a prelude class whose written type argument is an
    alias of `any` (`type A = any; const m = new Map<A, number>();`), and a
    package's generic function the same way: STC0065 at the construction
    beside the keyword's (`new Map<string, any>()` and a caller's `id<A>(1)`
    are covered);
  - a read in a constraint position of a type parameter whose union
    constraint holds a written `any` (`function f<K extends string, T
    extends Record<K, any[] | string>>(o: T, k: K): number { return
    o[k].length; }`, also `T extends { a: any[]; b: string }`; a name the
    same way, `function f<T extends any[] | string>(o: T) { return
    o.length; }`): "TypeScript narrows 'o[k]' here to 'string | any[]'"
    beside the keyword's (the declared type `T[K]` holds no `any`, and
    `getNarrowableTypeForReference` puts in the constraint; PRF-015's
    behavior fix check, round 15);
  - a `new` of a class of no written constructor whose type parameter's
    default is `any` (`export class Box<T = any> { v: T[] = []; } export
    const b = new Box();`): STC0065 "TypeScript types this call 'any', as
    its callee's type 'typeof Box' has no call signature" at `new Box()`,
    false (the default construct signature has no declaration,
    `getDefaultConstructSignatures`), beside the keyword's (a written
    `constructor() {}` gives the keyword's alone; PRF-015's rust review,
    round 15).
- A refusal in place of the finding (STC0025, where the row says STC0065):
  - a nested parameter pattern TypeScript types with an `any` (`function
    f({ a: [] }): number { return 1; }`, also `{ a: [, ] }`): STC0025 "the
    type `{ a: Iterable<any, void, undefined>; }`" (the rule takes only a
    parameter's own array pattern);
  - a circular read's place contextually `Iterable<any>` (`const [s, t =
    new Set([s])] = id(["x"]);`): STC0025 "the type `any[]`" at `[s]`;
  - a package's generic function of an `any` default read as a value (`const
    f = make;` of `make<T = any>(): T`): STC0025 "the type `<T = any>() =>
    T`" (`holds_any` does not walk a type parameter's default).
- Owner: INT-116 (the forms beside an error), with I-761. Tests that state
  the duplicate until then:
  `any_rules::a_read_through_an_index_signature_narrowed_is_rejected_where_it_is_narrowed`
  (its last program), `a_parameters_pattern_of_a_written_type_or_context_is_the_written_anys`
  (the rule's findings; the refusal beside is this entry's).

## I-769 — An array is not an `Iterable<T>` in `submilli` mode

- Program (found by PRF-015's guard audit, 2026-12-15): `function f(xs:
  Iterable<number>): number { return 1; } console.log(f([1]));`
- TypeScript (tsc 6.0.3 `--strict`): accepts it. `submilli`: TS2741
  "Property 'iterator' is missing in type 'number[]' but required in type
  'Iterable<number>'" at `[1]` (the prelude's `Iterable`
  of the named iterator protocol, row `named-iterator-protocol`, which the
  prelude's array does not declare; a parameter's empty array pattern,
  `Iterable<any>`, shows the same at its argument).
- A rejection TypeScript does not make, with no row: the prelude's array
  (and the other built-in iterables) should satisfy the prelude's
  `Iterable<T>`.
- Owner: PRF-009 (the prelude rules).


## I-770 — An arrow whose type predicate TypeScript infers is written with a `boolean` result

- Program (found by PRF-003's typed-AST re-record, 2026-12-15; the case
  `compiler/inferTypePredicates.ts`, compared since its `==` lowers):
  `declare const foobar: { type: "foo"; foo: number } | { type: "bar";
  bar: string }; const foobarPred = (fb: typeof foobar) => fb.type ===
  "foo";`
- TypeScript (5.5's inferred type predicates): `foobarPred` is `(fb:
  typeof foobar) => fb is { type: "foo"; foo: number; }`, and a call
  narrows its argument (`if (foobarPred(foobar)) foobar.foo;`).
- Ours: the tree writes the arrow and `foobarPred` at `(arg0: …) =>
  boolean`, its predicate dropped (the call's narrowing is the checker's,
  recorded, so the read is typed right); a written predicate lowers with
  the function type (INT-005).
- Owner: INT-127 (the `TypedAst` types the conformance finds differing).

## I-771 — A union of thousands of object types compared thousands of times takes minutes and gigabytes

- Program (found by PRF-003's round-2 rust review, 2026-12-15, on the
  base: no rule of PRF-003's is involved, the control uses `===` only):
  `type Big = { m0: 0 } | { m1: 1 } | … | { m3999: 3999 };` and a function
  taking `b: Big` that runs `r.push(b === b);` 4,000 times.
- Observed (`TscFrontEnd`, `submilli` mode): 1,000 members and lines 1.3 s
  and 4 GB resident; 4,000 members and lines 67 s and 17.8 GB, killed.
  Each comparison's work grows with the union's size, and the memory with
  their product.
- TypeScript at the pin: not measured (the reference checkout is not run
  from this repository); the shape is one HRD-002 closes by budgets.
- Owner: HRD-002 (budgets and adversarial closure). Pick up with HRD-002's
  adversarial shapes; run the repro only under a memory cap.

## I-772 — The rows' errors (TS2698 on a spread of `n && { … }`, TS2322 of an `&&`) say nothing of why the type is wider

- Program (found by PRF-016's round-1 behavior review, 2026-12-15):
  `function f(n: number) { return { ...n && { x: n } }; }`.
- TypeScript at the pin: no error (the `&&` is `0 | { x: number }`, and a
  spread of `0` copies nothing). Ours in `submilli` mode (row
  `and-falsy-operand`, O-129, D-888): the `&&` is `number | { x: number }`,
  as upstream types it, and the spread is TS2698 "Spread types may only be
  created from object types.", which does not say why a `number` is there
  (`NaN` is falsy too) nor give the repair `...(n ? { x: n } : {})`, which
  checks clean.
- The same holds for the rows' other consequences (PRF-016's round-2
  behavior review): `function g(n: Number, y: string): string { return n
  && y; }` is TS2322 "Type 'string | Number' is not assignable to type
  'string'." with no note that `n` may hold a falsy primitive (row
  `object-type-truthiness`, O-131) nor the repair (`n ? y : …`, or `n:
  number`); TypeScript accepts it.
- Owner: DIA-005 (its evaluation set holds the mistakes an LLM makes and
  the turns each costs; a hint for these is a checker hint of the
  DIA-007 kind). Pick up when DIA-005 builds its set.

## I-773 — A `NaN` enum member is typed as always truthy

- Program (found by PRF-016's round-1 behavior review, 2026-12-15):
  `enum E { A = 0 / 0, B = 1 } function g(e: E, y: string): string {
  return String(e && y); }` at `g(E.A, "y")`.
- JavaScript: `"NaN"`; TypeScript types `e && y` as `string` (a number
  literal is falsy only at `0`), and the back end stops with `cast
  failure`. `!E.A` is of type `false`; JavaScript gives `true`.
- Ours: TypeScript's, in both modes; row `nan-literal-truthiness`,
  `Proposed` (D-891).
- Closed by PRF-027 (O-191, D-985): `submilli` mode gives such a literal
  `number`'s facts (parity 1055). What an equality with it narrows is
  I-849.

## I-774 — A falsy primitive at an object type literal or a mapped type tests truthy (upstream)

- Upstream note (D-190). Program (found by PRF-016's round-2 behavior
  review, 2026-12-15): `function cond(o: { toFixed(d?: number): string }):
  string { if (o) { return "t"; } return "f"; }` at `cond(0)`; the same
  with `o ? … : …`, `String(!o)`, a type alias of the literal type,
  `{ length: number }` in `String(o || d)` at `""` and `String(o && 7)`,
  and `Readonly<Number>` or `Partial<Number>` holding `0`.
- JavaScript: `"f"`, `"true"`, `"d"`, `""` (the value is falsy). The back
  end at `19268bf9`: `"t"`, `"false"`, `""`, `"7"`, as if the value were
  truthy, though it holds the primitive (`typeof o` is `"number"`) and the
  tree is the plain condition and both operands (row
  `object-type-truthiness`, O-131, D-892).
- Cause: `emit_ref_truthiness` (`codegen/function_emitter/cast.rs`) tests
  the value's own truth for `Type::InterfaceRef` and `Void` only
  (SUB-1848's fix); every other object type is `AlwaysTruthy`.
- Proposed fix: the value's own truth (`Dynamic`) for every object type
  that may hold a primitive, not only `InterfaceRef`. No contract change.
- Upstream issue: SUB-2762 (filed 2026-12-15, the Submilli team's
  `interpreter` project). Row `structural-object-truthiness`; parity
  `1015_falsy_primitive_at_a_structural_object_type.ts` in the ledger.

## I-775 — Lowering a large object type at each of thousands of declarations runs out of memory

- Program (found by PRF-016's round-2 rust review, 2026-12-15; not rerun
  here): `interface Big { a0?: number; … a39999?: number; zz: number }` and
  8,000 lines `declare const vJ: Big & { kJ?: 1 }; const rJ = !vJ;`
  (1.26 MB of source).
- Observed: the check alone takes 90 MB (the CLI); the check and the
  lowering together were killed for memory (exit 137). The lowering
  likely writes the 40,000-field type out at each declaration, work that
  grows faster than the source but ends: no finding until HRD-002
  (D-204, D-842). Whether the base does the same is not measured (no
  rule of PRF-016's writes types).
- Owner: HRD-002 (budgets and adversarial closure). Run the repro only
  under a memory cap.

## I-776 — Row `object-type-truthiness` makes a class whose members narrow its own values circular

- Program (PRF-016's round-4 rust review, 2026-12-15): `class Chain {
  next?: Chain; valueOf() { return this.next ? 1 : 0; } }`.
- TypeScript at the pin: no error. `submilli` mode: TS7023 at `valueOf`.
  `Chain`'s facts relate `number` to `Chain` (O-131, TypeScript's
  relation), which reads `valueOf`'s return type, whose inference asks
  for `Chain`'s facts again: TypeScript's circularity (D-893, D-894),
  recorded in the row with its repair (write `valueOf`'s return type).
  The same holds where the relation then fails (`class D { toString() {
  return h(); } length = true; }` with `h` narrowing a `D` before its
  `return`: TS7023 and TS7022, and `D`'s facts end the pin's).
- Only a class whose required members a primitive's apparent type all has
  (`toString`, `valueOf`, `length`, …) is related at all; a required
  member a primitive lacks ends the relation before any member's type.
- The wider answer kept (D-894, D-895; PRF-016's round-5 rust review):
  where a value of the type is narrowed by a computation the resolution
  stack does not hold while the answer is pending or a member resolution
  is in progress, the narrowing keeps "possibly falsy": `export function
  f(): void { let v: W = { length: 1 } as W; if (v) { return; } interface
  W { [k: string]: unknown; [k: number]: typeof v; length: number } let w:
  W = { length: 1 } as W; const z: never = w[0]; }` is TS2322 at `z`
  (TypeScript: no error, `typeof v` is `never`); likewise a loop's flow
  cache inside a cycle (`while (…) { x; }` after `if (x) return`, TS2322
  beside the cycle's TS7023). At a target the same wider type accepts
  what TypeScript rejects (`interface W { [k: number]: typeof v; … }`
  after `if (v) return`: `W`'s number index is `W`, not `never`), so the
  residue is both ways (D-896), confined to a type whose own member
  resolution or relation asks, through a narrowing the stack does not
  hold, for its own facts. For the operator with row
  `object-type-truthiness`: keep this residue, or have O-131 decided
  where no such cycle can arise.
- Owner: PRF-010 (owner of the `Proposed` truthiness row
  `empty-object-route-truthiness`, passed from PRF-004 by D-907): bring
  the consequence to the operator with that row; a criterion that avoids the cycle must still be
  TypeScript's relation (D-892).

## I-777 — A chain of relations nested through row `object-type-truthiness` meets the pin's per-push stack scan

- Program (PRF-016's round-4 rust review, 2026-12-15): N classes, each
  `valueOf() { return h{i+1}(); }`, with `function h{i}() { return c{i} ?
  1 : 2; }`: each `c{i}`'s facts relate class `i`, whose `valueOf`
  infers `h{i+1}`, so the relations nest N deep.
- Observed: `submilli` mode 7.0 s at N = 10,000, 16.9 s at 20,000, 58 s at
  40,000 (no overflow), the pin 0.8 s at 20,000 (flat). The time is the
  pin's `findResolutionCycleStartIndex`, linear per push in the stack's
  depth, newly reached at depth (the pin's own 10,000/20,000-deep chain of
  inferred functions: 0.94 s/3.7 s, the same slope).
- Owner: HRD-002 (budgets and adversarial closure): a depth budget or an
  indexed cycle search for the resolution stack.

## I-778 — A member or an element narrowed twice to `Function` is `never` in `submilli` mode

- Program (PRF-017, 2026-12-15): `function f(o: { p: unknown }): number {
  if (typeof o["p"] === "function") { const n: number = o["p"]; return n; }
  return 0; }` (and `t[0]` of `t: [unknown]`, `o.p` read through a
  literal element access).
- TypeScript (`tsc --strict`, lib `esnext`): TS2322 at `n`, `o["p"]` of
  type `Function`. `submilli` mode: no error, `o["p"]` of type `never`, so
  the program is accepted and the lowering refuses nothing it reports
  (unsound: a function held at `number`).
- Cause: such a read is narrowed twice (the reference's flow, then the
  element access's `getNarrowedTypeOfSymbol` path), and the second
  narrowing of `Function` by `typeof … === "function"` asks
  `isFunctionObjectType(Function)`, which needs a `bind` member. The
  runtime's internal file declares `interface Function { readonly length:
  number; readonly [__submilli_function]: never; }`, with no `bind`
  (O-112), so `Function` is not a function object type and the narrowing
  gives `never`. The pin's lib declares `bind`.
- Closed as an acceptance by PRF-017 (D-898, review round 1): row
  `no-function-type` judges such a read by its first narrowing
  (`ExpressionFacts::narrowed_inside`), so each program above is STC0072.
  What remains is the typing: the read is `never` where the pin's is
  `Function`, inside programs the rule rejects.
- Note for the fix: once `Function` counts as a function object type,
  TypeScript infers `x is Function` for `(x: unknown) => typeof x ===
  "function"`, so `xs.filter((x) => typeof x === "function")` gives
  `Function[]` with no narrowed read; today no predicate is inferred
  (`(x: unknown) => boolean`). Row `no-function-type` then needs a check of
  such inferred predicates.
- Closed by PRF-028 (D-989): the second narrowing keeps `Function`
  (`hook_function_again`, an intervention of O-18; `type_row_hook_tests`).
  `Function` stays outside the function object types, so no `x is Function`
  is inferred and the note above needs no check.

## I-779 — A local recursive alias of a generic signature in a generic function is an internal failure

- Program (PRF-017's round-1 rust review, 2026-12-15): `function
  outer<X>(xv: X): X { type R = <P0>(x: X) => R; let r0: R | 0 = 0; return
  xv; } console.log(outer(1));`.
- TypeScript: no error; JavaScript: `1`. Ours (`submilli` mode): the
  internal failure "the typed AST is invalid: a type names a type of the
  tree's package it does not declare". The same alias at the top level,
  or of a signature of no type parameters, lowers. No PRF-017 code is on
  its path (no closure, no narrowing to `Function`); likely at the base
  too.
- Owner: INT-098 (the audit that closes the full lowering).

## I-780 — A destructured binding of a reference narrowed to `Function` is refused, not row `no-function-type`'s error

- Program (PRF-017's round-2 behavior review, 2026-12-16): `function f(o: {
  p: unknown }): number { if (typeof o.p === "function") { const { p } = o;
  const q = [p]; return q.length; } return 0; }` (and `const [a] = t`
  after `typeof t[0] === "function"`).
- TypeScript: no error (the binding is narrowed to `Function`,
  `getFlowTypeOfDestructuring`). Ours: the lowering's refusals STC0025
  "the type `Function`" at `p` and `[p]`, owned by INT-098's class of
  types; no STC0072, which reports reads only (D-898).
- Not an acceptance: the program is refused. Fix: row `no-function-type`
  also reports a binding element whose type holds `Function` where the
  destructured value's member before narrowing holds none, which then
  covers the refusal.
- Closed by PRF-028 (D-989): row `no-function-type` judges a pattern's
  element as the read of the member it takes (`pattern_reads`;
  `tests/function_type_rules.rs`,
  `an_element_of_a_pattern_narrowed_to_function_is_rejected`).

## I-781 — A declared non-generic function holding a generic function's `T` assigned to its generic type

- Program (PRF-017's round-2 behavior review, 2026-12-16): `function
  id<T>(x: T): T { const f = (y: T): T => x; const b: typeof id = f; const
  s: string = b("s"); console.log(s.length); return x; } id(3);` (and
  `function g(y: T): T { return x; } const b: typeof id = g;`).
- TypeScript (`tsc --strict`): no error; JavaScript: `undefined` logged
  where `s.length` is typed `number` (`s` holds `3`). TypeScript relates
  the non-generic `(y: T) => T` to `<T>(x: T) => T` with the generic
  signature's `T` itself (an unsoundness of TypeScript, I-231's cause).
- Ours: the same acceptance, in both modes. The literal written at the
  generic type is row `shared-contextual-type-parameters`' (STC0073,
  D-899); the declared value is beyond O-143's words.
- Record: row `shared-type-parameter-assignment` (`Proposed`, rule 4,
  D-902).
- Owner: the operator's decision on the row, then PRF-021 (relation
  hooks; moved from PRF-018, which ended with the row `Proposed`, D-918).
- Fixed by PRF-021 (2026-12-19, D-935): the operator approved O-185
  (D-920); the strict assignability relates the source to the target's
  instance at fresh type parameters, so both programs are TS2322 naming
  row `shared-type-parameter-assignment` in `submilli` mode
  (`tests/signature_hooks.rs`); `pin` mode keeps TypeScript's acceptance.


## I-782 — STC0073 at a value of a local generic type instantiated with no shared type parameter

- Program (PRF-017's round-3 rust review, 2026-12-16): `function
  id<T>(x: T): T { type Box<V> = { v: V }; const r: Box<number> = { v: 1
  }; const b: typeof id = (y) => { const c = r.v; return y; }; return
  b(x); } console.log(id(3));` (and `type M = { [K in 'a' | 'b']: { k: K }
  }; const r = {} as M;` declared inside `id`).
- TypeScript (`tsc --strict`): no error; JavaScript logs `3`.
- Ours (`submilli` mode): STC0073 at `r` ("holds a value of the enclosing
  function's type parameter 'T'"), an over-refusal of row
  `shared-contextual-type-parameters`. Declared at the top level, the same
  types are accepted.
- Cause: the rule's walk never expands an instantiated type (D-899); it
  takes the types its mapper gives the declaration's outer type
  parameters. For a declaration inside a function body the checker keeps
  every outer type parameter (`isTypeParameterPossiblyReferenced`), and
  the mapper maps `id`'s `T` to itself, so the value is taken to hold it.
- Fix: of an outer type parameter the mapper maps to itself, count it
  only where the declared, uninstantiated target holds it free (the
  target has no mapper, so its walk makes no type); the walk of the
  target is a nested walk, which needs its own depth bound and must not
  share the open parts of the outer walk.
- Owner: PRF-010 (profile closure: no unexplained `submilli` failure).
  Pick up with PRF-010, or earlier if a corpus or fixture case shows it.

## I-783 — The strict check's error is not elaborated where the pin elaborates

- Program (PRF-004's round-1 behavior review, 2026-12-16): `declare const
  e: {}; const o: { a: object } = { a: e };` in `submilli` mode.
- TypeScript (`tsc --strict`): no error (`{}` is assignable to `object`).
- Ours (`submilli` mode): row `empty-object-type`'s TS2322 is reported at
  `o` with the relation's chain; where the pin itself reports such a
  relation (`checkTypeRelatedToAndOptionallyElaborate`), `elaborateError`
  would point at the property `a` of the literal. The error is right; its
  place is coarser.
- Cause: site 1 of the strict check (D-906) runs the reported relation
  only, not the pin's elaboration of an expression's parts.
- Fix: at an elaborating site, run `elaborate_error` with the strict
  relation before the reported run, as the pin does with its own.
- A second form (PRF-004's round-2 behavior review): `enum E { A = 1 }
  declare const src: { k: "a" | "b"; e: number }; const v: { k: "a"; e: E }
  | { k: "b"; e: E } = src;` gets TS2322 naming `nominal-enums` whose chain
  ends at the last union member's elaboration ("Type '"a"' is not
  assignable to type '"b"'"), not at the enum: the pin accepts by
  discriminant decomposition, and the reported strict run's chain is the
  last member's. The chain should end at the hook's reason.
- A third form (PRF-004's round-9 rust review): `enum E { A = 1 }
  interface S { f: { (x: string): E; (x: number): number } }
  interface T { f: (x: number) => E } const s = null as unknown as S;
  const w: T = s;` gets TS2322 naming `nominal-enums` whose chain is the
  first overload's ("Types of parameters 'x' and 'x' are incompatible."):
  the pin elaborates only a source's first signature, and the hook fired
  in the second, unreported, so no hook fired on the reported path and
  the row is the unreported run's (D-907 (26)). The chain should show the
  hook's reason (the second overload's `number` at `E`).
- Owner: PRF-018 (relation rows after PRF-004). Pick up with PRF-018.
- Moved to PRF-021 by PRF-018 (2026-12-16, D-918): the error is right and
  only its place is coarser; the elaboration is one change to PRF-004's
  site 1 under every row's hooks, built once with the last of the
  relation rows (PRF-021), which adds the layer's relation rows, rather
  than with each row. Pick up with PRF-021.
- Moved to PRF-023 by PRF-021's split (2026-12-19, D-934). Pick up with
  PRF-023.

- Fixed by PRF-023 (2026-12-19, D-937): at a site the pin elaborates (a
  value of `checkTypeRelatedToAndOptionallyElaborate`, a call's argument),
  the pin's `elaborate_error` runs with the strict relation; its error is
  at the literal's member, element or arrow result (`{ a: e }` at `a`).
  Where the reported run's path met no hook (forms 2 and 3), the error is
  its head and the hook's reason ("Type 'number' is not assignable to type
  'E'"). Tests: `strict_check_sites.rs`.
## I-784 — Rows `nominal-enums` and `empty-object-type` give their TS2322 no repair

- Program (PRF-004's round-1 behavior review, 2026-12-16): `enum E { A, B
  } let n = 1; const e: E = n;` and `declare const v: {}; const o: object
  = v;` in `submilli` mode.
- TypeScript: no error.
- Ours: TS2322 naming the row, with the row's text and no `Help` (a cast
  `n as E` for O-31; a narrowing or `object` for O-26). A cast's TS2352
  under row `cast-call-missing-argument` has its note (D-907 (17)).
- Fix: a hint per row, from its repair column, in `hints.rs`.
- Owner: DIA-004 (diagnostic repairs). Pick up with DIA-004.
- So too PRF-018's three rows (its behavior review, round 1): their
  TS2322, TS2345, TS2416, TS2411 and TS2413 carry no `Help`: a method's
  narrower parameter (widen it to the target's, or take a callback),
  a callback's result (return the target's type), a function of fixed
  parameters at a rest type (declare the rest parameter, `(...args:
  number[]) => …`). The O-35(b) error of `wrap(add)` reads `Argument of
  type '(x: number, y: number) => number' is not assignable to parameter
  of type '(x: number, y: number) => number'` (the target printed at the
  instance) with only the pin's "Source provides no match for variadic
  element at position 0": the hint should say the row's reason. Same
  owner.
- So too PRF-019's two rows: their TS2322, TS2345 and TS2720 carry no
  `Help`: construct the class, or extend it (`nominal-classes`, O-30);
  implement the interface with a class, or write the object literal at
  the interface's type (`nominal-method-interfaces`, O-32). Same owner.
  At a value a union absorbed (D-924) the error names the union's other
  member (`Type '{ x: number; }' is not assignable to type 'K'` at the
  literal of `[new K(), { x: 3 }]`) with no note of why the literal is
  held at `K`: the hint should say the array's (or the conditional's, the
  return's) type is the other value's class, and offer a written element
  type (`const a: (K | { x: number })[]`) or a cast (PRF-019's round-1
  behavior review). Same owner.
- So too the place of that error where a function's return type is a
  union that absorbs a returned literal (PRF-019's round-2 behavior
  review): `export const v = g(); function g() { if (c) { return new
  K(); } return { x: 1 }; }` reports the literal at `v`, where `g`'s
  return type is first resolved, and a method's `this.make()` before
  `make()` at the call; the hint should name the `return { x: 1 }` that
  gave the value. So too where it is first resolved inside an evolving
  array's final type (a class's method compared there): the read of the
  array (PRF-019's round-3 fix check). Same owner.

## I-785 — The pin resolves a call in a flow loop again at each walk, exponential in its nesting

- Program (PRF-004's round-1 performance review, 2026-12-16): `function
  id<T>(v: T): T { return v; } let x: number | string = 0; for (let i =
  0; i < 3; i++) { x = id(id(id(... x ...))); }` with the call nested 18
  deep.
- TypeScript: no error; the pin's own check takes time that grows
  exponentially with the nesting (each loop walk resolves the inner calls
  again under a new flow type), in `pin` mode too.
- Ours: the same cost (the strict check adds no walk of its own:
  `nested_generic_calls_in_a_loop_cost_what_the_pins_cost`).
- Owner: HRD-002 (budgets on source input). Pick up with HRD-002's
  per-program check budget.

## I-786 — The strict check's nested runs reach the instantiation depth the pin does not

- Program (PRF-004's round-2 rust review, 2026-12-16): a chain of
  functions `f_k` returning `t_k(n) ? "a" : "b"`, with `t_k(e: E | {
  toString: (radix?: number) => ReturnType<typeof f_{k+1}> | string })`
  and `n: number`, 150 links.
- TypeScript (`tsc --strict`): no error.
- Ours (`submilli` mode): TS5114 "Instantiations of type 'ReturnType'
  appear infinitely circular." with no row (besides row `nominal-enums`'s
  errors at each call).
- Cause: the pin relates `n` to `E`, the union's first member, and stops;
  the strict check's hook turns that false, so it relates `n` to the
  second member, which resolves `f_{k+1}`'s return type, whose body's
  call runs the next strict check inside this one: the strict runs nest
  until the instantiation depth (100).
- Fix: a site reached while a strict run is in progress is queued and
  run when the outermost run ends (iteration, not nesting), so each
  link's lazy resolution starts at depth zero as in the pin.
- Owner: PRF-018 (relation rows after PRF-004). Pick up with PRF-018.
- Fixed by PRF-018 (2026-12-16, D-918): a site met while a run of the
  strict check is in progress is deferred to the source file's end
  (`defers_nested`), so the runs follow one another and do not nest;
  while deferred sites are checked again, a site met inside a run is
  deferred once more at most. 150 links check with no error
  (`relation_hooks.rs`,
  `a_site_a_strict_run_meets_is_checked_after_the_run_not_inside_it`,
  which also holds a nested site's own error reported once).

## I-787 — An index signature's constraint on a property is no site of the strict check

- Program (PRF-004's round-2 behavior review, 2026-12-16): `enum E { A =
  1 } interface I { [k: string]: E; x: number }`.
- TypeScript: no error (`number` is assignable to `E`).
- Ours (`submilli` mode): no error; row `nominal-enums` would give the
  pin's TS2411. `checkIndexConstraintForProperty` relates with
  `isTypeAssignableTo` and reports with `error`, which the strict check's
  sites do not see. No run-time hole is known (an object literal built
  for `I` is checked; a class's index signature is refused).
- Fix: a site at `checkIndexConstraintForProperty` (and the other
  `isTypeAssignableTo` + `error` reporting sites), as D-907's heritage
  site does for `issueMemberSpecificError`.
- Owner: PRF-018. Pick up with PRF-018.
- Fixed by PRF-018 (2026-12-16, D-918): a site after the pin's relation
  holds in `checkIndexConstraintForProperty` (marker I-787), giving the
  pin's TS2411 naming the row: `x` above is TS2411 naming
  `nominal-enums` (`signature_hooks.rs`,
  `a_property_at_an_index_signatures_type_is_checked`). So too
  `checkIndexConstraintForIndexSignature` (TS2413), which relates one
  index signature's type to another's, any types (PRF-018's behavior
  review, round 1: a `[k: number]: (x: number) => number` under a
  `[k: string]: (...xs: number[]) => number`, read through a string key
  and called with two arguments, was accepted and ran otherwise than
  JavaScript; a method's narrower parameter and an enum the same):
  TS2413 naming the row (`an_index_signature_at_another_index_signatures_type_is_checked`).
  The pin's other sites that relate by `isTypeAssignableTo` and then
  report (a dynamic
  import's specifier at `string`, a rest parameter's type at an array's,
  `undefined` at a function's return type, a `for … in` variable at
  `string`, an arithmetic operand at `number | bigint`, a computed
  property name at `string | number | symbol`) relate to a primitive or
  `readonly any[]` target that no row built so far turns false (no enum,
  `{}` or signature at the target); each later relation row reads them
  again for its own hooks.

## I-788 — O-26's emptiness resolves a class's members where the pin does not, in a program with errors

- Program (PRF-004's round-7 rust review, 2026-12-16):
  `function mk(x: unknown) { return class { k = 1; }; }`
  `const c = null as unknown as C; const o: object = c;`
  `const x = new C().k; class C extends mk(x) {}`.
- TypeScript: TS7022, TS2449, TS2339, TS2506.
- Ours (`submilli` mode): the same four, the row's TS2322 at `o`, and a
  rowless TS2310 ("Type 'C' recursively references itself as a base
  type") the pin does not report: with no resolution in progress, the
  hook resolves `C`'s members (and so its base) at `o`, before the
  statement where the pin first resolves them, which moves the
  circularity the pin reports. No program free of the pin's errors was
  found whose result changes (the undecided rule of D-907 (22) covers a
  resolution in progress).
- Fix: also leave a type whose members are unresolved undecided outside
  a resolution, and decide it when the file's check ends (every O-26
  site over an unresolved class deferred), if a program with no pin
  error is found.
- Owner: PRF-018. Pick up with PRF-018.
- Moved to PRF-019 by PRF-018 (2026-12-16, D-918): PRF-018's hooks read
  signatures, not a class's members; row `nominal-classes` (O-30,
  PRF-019) resolves a class's instance side in its hook too, so the rule
  for a hook over an unresolved class is decided there, once for both
  rows. Pick up with PRF-019.
- Decided for O-30 and O-32 by PRF-019 (2026-12-17, D-924): their hook
  runs where the structural comparison of the two object types would,
  and reads only what that comparison resolves (the source's members,
  and so its chain of base classes; the target's declared type and its
  properties), so it needs no undecided rule. O-26's question stays:
  moved to PRF-020, whose member and container hooks read members where
  no structural comparison may have resolved them, so the rule for a
  hook over unresolved members is decided there for O-26 and them. Pick
  up with PRF-020.

- Decided by PRF-020 (2026-12-18, D-933): O-26's emptiness over a
  source whose members are unresolved, and a relation a hook relates
  back over unresolved members, outside a deferred site's check, are
  undecided whether or not a resolution is in progress, and checked
  again as the file's check ends. The program has the pin's four errors
  and no TS2310 (`member_variance_hooks.rs`,
  `a_class_whose_members_no_resolution_reached_has_the_pin_s_errors`).

## I-789 — A cast's strict check assumes a pair related across cast orientations

- Program (PRF-004's round-10 rust review, 2026-12-16):
  `interface P { f: (x?: number) => number; h: HP }`
  `interface Q { f: (x: number) => number; h: HQ }`
  `interface HP { m(x: P): void } interface HQ { m(x: Q): void }`
  `function mk(q: Q, hq: HQ) { const c1 = hq as HP; }`.
- TypeScript: no error.
- Ours (`submilli` mode): no error. Row `cast-call-missing-argument`
  (O-172) would reject it: `hq.m` is given a `P` as a `Q`, and its `h.m`
  then calls `f()` of a `Q` with no argument, whose `x: number` gets
  `undefined`.
- Cause: inside `m`'s flipped parameter, `(HP, HQ)` is met again with the
  value at the source; the relater's maybe stack holds it from the cast's
  start, with the value at the target, and answers it as assumed related.
  A key on the maybe stack does not carry its cast orientation (D-907
  (13) records it with each key, but membership ignores it).
- Fix: look a key up on the stack together with its orientation (an
  orientation-tagged key), so a pair assumed in one orientation is related
  in the other.
- Fixed in PRF-004 (D-916, D-907 (28)), not PRF-018 as first recorded: a
  strict relater's keys carry the cast's orientation (`oriented_key`), in
  the maybe stack, the caches and the overflow record; `c1` is TS2352
  naming row `cast-call-missing-argument`
  (`a_cast_assumed_related_under_a_flipped_method_is_recorded_in_its_own_orientation`).

## I-790 — Lowering a deep interface chain's signature costs a step of seconds past about 170 levels

- Program (found by PRF-004's round-12 rust review, 2026-12-16):
  `interface T{k} { m(x: T{k-1} | null): T{k-1} & { z?: 1 } }` for
  k = 1..171 (with `interface T0 {}`), and
  `export function g(t: T171): T171 { return t; }`.
- Observed (`check_submilli`): about 0.15 to 0.19 s at 170 levels, 2.1
  to 2.6 s at 171 (peak RSS about 0.43 GB by `/usr/bin/time -l` in
  PRF-004's round-13 performance check; the round-12 reviewer saw about
  1 GB); one more such function at 180 levels added about 1 s (not
  reproduced). The pin's check takes about 5 ms at either size.
- Cause, as far as measured: the lowering, not the strict check. The same
  step appears where the strict check has nothing to relate
  (`T171 → T171`); the lowering writes the expanded type out at each use
  (D-204, D-842: work that grows faster than the source but ends, no
  finding until HRD-002). The base (b3568c572, before PRF-004) has the
  same step: 0.162 s at 170 levels, 2.06 s at 171, against the
  candidate's 0.155 s and 2.17 s.
- Owner: HRD-002 (budgets and adversarial closure). Run the repro only
  under a memory cap.

## I-791 — O-172 does not read a generic rest constrained by a tuple

- Program (found by PRF-004's round-13 rust review, 2026-12-16):
  `function h<T extends [number, string]>(...args: T): number { return 1; }`
  `export const c6 = h as (...x: number[]) => number;`
- TypeScript: no error. A call `h()` is TS2555 (the constraint's tuple
  requires its elements), so the cast lets a call leave out arguments the
  value requires: within O-172's words.
- Ours (`submilli` mode): no TS2352. The lowering refuses the cast's value
  (STC0025, "a value of the type `<T extends [number, string]>(...args:
  T) => number` used as `(...x: number[]) => number`"), so nothing
  unsound runs.
- Cause: `hook_cast_call_missing_argument` counts the value's required
  arguments by `get_min_argument_count` of its signature; a rest of a type
  parameter is no tuple there (0 required), though its constraint's tuple
  requires two.
- Fix: read a type-parameter rest's constraint (its tuple's required
  elements) in the hook.
- Owner: PRF-018 (signature relation hooks), with row
  `cast-call-absent-argument`. Pick up with PRF-018.
- Fixed by PRF-018 (2026-12-16, D-918): the hook reads a rest of a type
  parameter by its constraint's tuple (`tuple_constrained_rest`), its
  required elements and their types; `c6` is TS2352 naming row
  `cast-call-missing-argument` (`signature_hooks.rs`,
  `a_cast_of_a_rest_constrained_by_a_tuple_counts_its_elements`).

## I-792 — The back end rejects `(e ?? xs[0]) || true` of a numeric enum

- Program (found by PRF-018's differential fuzz, `CAUSES_FUZZ=6000
  CAUSES_FUZZ_SEED=1218`, 2026-12-16; reduced):
  `enum E { A = 1, B }`,
  `function f(b: E, xs: (number | null)[]): string { return String((b ?? xs[0]) || true); }`,
  `function main(): string { return f(E.A, [null]); }`.
- JavaScript: `"1"`. TypeScript accepts it.
- Ours: the front end lowers it with no diagnostic; the back end at the
  pin stops the load: `type mismatch: expected (ref $type), found (ref
  $type)`. The same at the base (`517082852`, before PRF-018, judged with
  `CAUSES_FUZZ_DIR` on a build of its own): not PRF-018's. With `b:
  number` it runs; `b ?? xs[0]` alone runs, and `(b ?? c) || !c` of a
  `c: number | null` too: the `||` over the `??` of an enum and an
  element read that may be `null` is the form.
- Not yet triaged: whether the tree (the `??` carrier's type at the `||`)
  or the back end is wrong decides between a lowering fix and an upstream
  note (D-190).
- Owner: INT-098 (the audit that closes the lowering). Pick up there, or
  sooner if a fuzz seed of the gate meets it.

## I-793 — An overload's compatibility with its implementation is no site of the strict check

- Program (PRF-018's behavior review, round 1, 2026-12-16):
  `class C { m(x: string | number): string; m(x: string): string { return
  x.toUpperCase(); } }` and `new C().m(5)`; and
  `function f(cb: (x: number) => number): number; function f(cb: (...xs:
  number[]) => number) { return cb(1, 2); }`.
- TypeScript: no error (the overload is assignable to the implementation
  with a method's parameters compared both ways; a fixed callback at a
  rest one).
- Ours (`submilli` mode): no row's error. `checkFunctionOrConstructorSymbol`'s
  TS2394 relates by `isImplementationCompatibleWithOverload` →
  `isSignatureAssignableTo`, which runs with `SignatureHooks::Pin`, so
  rows `method-parameter-variance` and `rest-and-overrides` do not read
  it. Nothing runs today: the lowering refuses a class method's overloads
  and a function declaration's (STC0025).
- Fix: a site of the strict check after the pin's compatibility holds,
  its error the pin's TS2394 naming the row (as I-787's sites).
- Owner: PRF-023 (the strict check's remaining sites, split from PRF-021
  by D-934). Pick up there, and before overloads are lowered.

- Fixed by PRF-023 (2026-12-19, D-936): where the pin finds every
  overload compatible, the strict check relates each overload's base
  signature (at its constraints, D-946) from the implementation's (a
  generic one at the type arguments the overload infers for it) with the strict assignability's
  signature hooks (`profile::overloads`); both programs get the pin's
  TS2394 naming `method-parameter-variance` and `rest-and-overrides`, with
  the hook's reason. Tests: `strict_check_sites.rs`.
## I-794 — The lowering's checked view of `this` at a class no candidate is has no error-free program since O-30

- Program (PRF-019's round-2 rust review, 2026-12-18):
  `class Other { k = 1; z = 3; } class Y { k = 1; j = 2; } function
  take(y: Y): number { return y.k; } class C { j = 2; m(): number { if
  (this instanceof Other) { return take(this); } return 5; } }`.
- TypeScript: no error. Ours since PRF-019: row `nominal-classes`' TS2345
  at `this` (`this & Other` is no instance of `Y`, O-30), and the
  call lowers as a placeholder (D-235). Before PRF-019 the lowering
  viewed the use as `Y`, cast and checked by its `instanceof` (I-471,
  D-662, `lowering_unreached_this_forms.rs`).
- A type predicate does not reach it either (`isY(this)` of a `v is Y`
  keeps `this & Other`, the same error): no error-free program views an
  unreached `this` as a class no candidate is, so that branch of the
  lowering's views (`receivers.rs`, `ThisNarrowing::Unreached`) may be
  dead in `submilli` mode.
- Fix: decide whether the branch is reachable (a cast's proof, a
  generic place) and remove it if not, with its test.
- Owner: INT-098 (the audit that closes the lowering). Pick up there.

## I-795 — A diagnostic that renders an object type keeps its printer nodes

- Program (PRF-019's round-2 performance review, 2026-12-18): 16,000
  lines `const v{i}: number = { x: {i} };` in `pin` mode.
- TypeScript: 16,000 TS2322.
- Ours: the same errors, 772 MB at the base (343bf4e82): each diagnostic
  that renders an object type keeps about 44 KB of the printer's
  synthetic nodes. Rows whose errors render object types (O-30's,
  O-32's) grow alike: 16,000 such errors, 778 MB. Not PRF-019's.
- Fix: free the printer's synthetic nodes once a message is rendered, or
  render into a scratch arena per diagnostic.
- Owner: HRD-002 (budgets and adversarial closure: memory). Pick up there.

## I-796 — An absorbed site passes the members of its own literal key again at each site

- Program (PRF-019's round-9 rust review, 2026-12-18): `type U = {} | 1
  | 2 | ... | 900;` and 64,000 sites `const r = c ? 1 : u;` in
  `submilli` mode.
- TypeScript: no error. Ours: none either, 0.56 s against the pin's
  0.43 s (50 members: 0.31 s against 0.28 s).
- Cause: the number literals `{}` absorbs share one key (`number`, their
  base). A site with an operand of that key checks them at it and passes
  them in its union key's chain. A member passed and not held stays in
  the chain, so each site of the reduction passes it again. Only literals
  of one base share a key, and the pin's limit (TS2590, about 4,000
  members) bounds them.
- Fix: keep a reduction's members of one key in a chain of their own,
  passed whole, or cut a passed member once its key's own check met it.
- Owner: HRD-002 (budgets and adversarial closure). Pick up there.

## I-797 — A fresh literal with a spread holds members its type does not list

- Program (PRF-020, 2026-12-18): `const wide = { x: 1, y: 5 }; const c:
  { x: number } = wide; const o: { x: number; y?: string } = { ...c };`
  in `submilli` mode.
- TypeScript: accepts it; `o.y` is `string | undefined`. JavaScript:
  `typeof o.y` is `"number"`.
- Ours: accepted too. Row `optional-member-width` (O-33) exempts a fresh
  literal (as the row words it), and a spread copies every member the
  value holds at run time, not only those its type lists.
- Proposed row `optional-width-of-spread-literals` (`docs/divergences.md`
  §6, D-933): no exemption for a fresh literal with a spread. The
  operator's to decide; TypeScript's behavior holds until then.
- Owner: PRF-020 recorded it; the row's owner builds it once approved
  (a hook condition in `hook_optional_member_width`).

## I-798 — A prelude interface keeps TypeScript's variances in the member hooks' runs

- Program (PRF-020's guard audit, 2026-12-18): `const r:
  IteratorYieldResult<Dog> = { done: false, value: new Dog() }; const it:
  Iterator<Dog> = { next: () => r }; const ia: Iterator<Animal> = it;`
  then `step.value = new Animal()` through `ia.next()`, in `submilli` mode.
- TypeScript: accepts it. JavaScript: `r.value.bark()` then throws a
  `TypeError` (an `Animal` has no `bark`).
- Ours: accepted too. D-933 keeps the pin's measured variances for a
  generic interface the prelude declares (`Iterator<T>` is covariant),
  so `IteratorYieldResult<T>`'s writable `value` is not related back
  through it; `IteratorYieldResult<Dog>` at `IteratorYieldResult<Animal>`
  itself is rejected.
- Proposed row `prelude-interface-variances` (`docs/divergences.md` §6,
  D-933 (8)): relate a prelude interface's references structurally in the
  member hooks' runs. The operator's to decide; TypeScript's behavior
  holds until then.
- Owner: PRF-020 recorded it; the row's owner builds it once approved
  (`hook_variances`'s prelude branch).

## I-799 — A function expression inside an object literal is not held at the site

- Program (PRF-020, 2026-12-18): `function field<F extends (x: number) =>
  number>(o: { m: F & { tag?: 1 } }): number` called as `field({ m: (x:
  number): number => x * 2 })`, in `submilli` mode.
- TypeScript: accepts it. Ours: row `optional-member-width` (O-33):
  the arrow's type lacks `tag`. The arrow written as the site's value
  itself is held there (D-933 (8)); one written as a property of a fresh
  literal is related by its type alone, which a variable may hold too.
  Sound, but stricter than it needs to be (a literal's property written
  there is held by the literal alone).
- Fix: hold a member's function expression where the member's source is
  a held fresh literal whose property's initializer it is
  (`enter_member_hooks`).
- Owner: PRF-023 (the strict check's over-refusals, split from PRF-021
  by D-934); pick up when a program of an LLM user meets it.

- Fixed by PRF-023 (2026-12-19, D-941): a function expression or arrow
  written as a member of a literal held at its site alone is held there
  too (`MemberHooks::HeldFunction`); `field({ m: (x) => x * 2 })` is
  accepted, `field({ m: fn })` of a bound `fn` still rejected. Tests:
  `strict_check_sites.rs`.
## I-800 — An assigned value's pair names the assignment's target type as the source

- Program (PRF-020's guard audit, 2026-12-18): `let a: unknown[] = [];
  function f(xs: number[]): void {} f((a = []));` in `submilli` mode.
- Ours: `Argument of type 'number[]' is not assignable to parameter of
  type 'unknown[]'` (row `array-invariance`): `decided_hold` relates the
  pair the pin relates (the parameter's type at the assigned type), and
  the message names that pair, which reads backwards at the argument.
- A second form (PRF-020's review round 6, 2026-12-19): `function f(s:
  { p: number | string }): void { let v: unknown; v = (s = { p: 1 });
  const w: { p: number } = (s = { p: 1 }); }`. Each error is placed at
  `v` and at `w` (right: the value's own type is held at the assignment's
  target, D-933 (13)) but reads `Type '{ p: number; }' is not assignable
  to type '{ p: string | number; }'`, `s`'s type and not the site's, and
  the first carries the hint `help: extra: \`p\``, which is wrong (`p`
  is no extra member).
- Fix: a head message of the assigned place (`Type of the assigned value
  ...`) or a note naming the assignment's target; the member hints
  computed for the pair the message names.
- Owner: DIA-004 (profile repair hints: the strict check's rows say what
  to write instead); pick up there.

## I-801 — Upstream note: the runtime's declarations type read-only inputs as mutable arrays

- Program (PRF-020, 2026-12-18, upstream's own fixture
  `packages/upstream/imports/llm_package_typed_caller_generic`):
  `function each<T>(model: string, tickets: string[]) { return
  llm.batch<T>(model, tickets); }`, in `submilli` mode.
- TypeScript: accepts it. Ours since PRF-020: row `array-invariance`
  (O-20): `Argument of type 'string[]' is not assignable to parameter of
  type '(string | Prompt)[]'`, as `submilli:llm`'s declaration types
  `batch`'s and `texts`' `prompts` as a mutable `(string | Prompt)[]`. The
  host reads the array and writes nothing into it, so a read-only array
  type (`Type::Readonly`, which the contract has) states it, and every
  caller's `string[]` relates.
- Proposed fix (a declaration change upstream): declare each array the
  host only reads as `readonly T[]` (`submilli:llm`'s `batch` and
  `texts`, and any other host parameter of an array of a union or of a
  wider element than callers hold).
- Upstream issue: SUB-2773.
- The curated packages (`rules/curated-outcomes.tsv`) meet the rows too,
  in programs of their own: an options object built in a variable and
  passed at a type of more optional members (`optional-member-width`,
  O-33: `browserbase-stagehand`'s `exchange(..., options)`, the Slack
  packages' `HistoryRequest` at `PageRequest`), a `Record<string,
  unknown>` parameter given a typed object (`index-variance`, O-47:
  `salesforce`), a host class at a type of a writable member (`URL` in
  `google-docs`). Each is the row's rejection as the operator approved
  it; recorded so the rows' cost to LLM-written code is visible.
- Owner: PRF-020 recorded it; the upstream filing routine files it.

## I-802 — Upstream note: a write through an object view to a getter alone writes a field

- Program (PRF-020, 2026-12-18, found restating parity
  `616_class_getter_over_a_pair.ts`): `class A { _g = 0; get g(): number {
  return this._g; } } class R extends A { get g(): number { return 7; } }`
  and `try { (new R() as { g: number }).g = 1; return "wrote"; } catch (e)
  { return e instanceof TypeError ? e.message : "other"; }`.
- JavaScript (strict, as a module): `Cannot set property g of #<R> which
  has only a getter`.
- The back end (at `19268bf9`): `"wrote"`: a write through the cast's
  object type writes the field `g` on the instance, where the class's
  getter alone is the property.
- Proposed fix (a runtime change): a structural write of a member that an
  instance's class declares as a getter alone throws JavaScript's
  `TypeError`.
- Upstream issue: SUB-2774.
  The script was restated to write through a class's pair only (row
  `readonly-member-view` rejects the base-typed write since PRF-020), so
  no parity script holds the program yet; its script and ledger entry
  (D-219) are left to a later row.
- Owner: PRF-020 recorded it; the upstream filing routine files it.

## I-803 — A corpus case the rows reject now refuses its object-literal getters

- Program (PRF-020, 2026-12-18): the corpus's
  `compiler/recursiveTypeInference.ts`,
  `compiler/recursiveTypeInference2.ts` and (after review round 1)
  `compiler/recursiveTypeInferenceReturnTypeConstraint.ts` (zod-like schemas: `interface
  $ZodTypeInternals<out O, out I> { output: O; input: I }`, interfaces
  that narrow the writable `def: unknown`, and `z.object({ name:
  z.string(), get children() { return z.array(Node); } })`).
- TypeScript: accepted. Ours (`submilli` mode, PRF-020): rejected by
  `writable-member-invariance` (O-21): TS2636 at the `out` annotations of
  writable members, TS2430 at the interfaces that narrow `def`. The pin's
  run is unchanged.
- The TypedAst runner counted both cases `compared` at the base (no
  diagnostic); with the rows' errors the lowering now refuses the object
  literals' getters (STC0025, `a GetAccessor`, EXT-001), so both count
  `refused` (`conformance/typed-ast/counts.tsv`: compared 2495 → 2493,
  refused 2480 → 2482, `a GetAccessor` 47 → 49).
- Nothing is wrong in the rejection (a writable member under `out` is the
  unsoundness O-21 closes). Whether an erroneous program should refuse a
  getter it lowered without the error is the covering's question.
- Owner: EXT-001 (object-literal accessors). Pick it up when that row
  lowers them.

## I-804 — The pin's expanding-type assumption hides an invariant pair 3 levels deep

- Program (PRF-020's performance review, round 1, 2026-12-19):
  `interface Box<T> { v: T } type A1 = Box<number>; type A2 = Box<A1>;
  type A3 = Box<A2>;` and the same `B`s of `number | string`; `declare
  const v: A3; const w: B3 = v; w.v.v.v = "s";`, in `submilli` mode.
- TypeScript: accepts it, and accepts `{ v: T; f: (x: T) => void }` (a
  generic the pin measures invariant) the same way: its relation assumes
  the pair related where both sides are 3 levels deep in expanding
  instantiations of `Box` (`isDeeplyNestedType`). The inline
  `Box<Box<Box<number>>>` and the 2-level alias are rejected.
- Ours: accepted too: the strict check relates by the pin's relater and
  its heuristic. JavaScript: `v.v.v.v` then holds a `string`.
- Proposed row `expanding-relation-assumption` (`docs/divergences.md`
  §6): fail the assumption in the strict check. The operator's to decide;
  TypeScript's behavior holds until then.
- Owner: PRF-020 recorded it; the row's owner builds it once approved
  (`recursive_type_related_to`'s deeply-nested branch, a strict hook).

## I-805 — A subclass of a prelude container at its readonly view relates by its members

- Programs (PRF-020's behavior review, round 1, 2026-12-19): `class MyMap
  extends Map<string, number> {} const r: ReadonlyMap<string, number |
  string> = new MyMap();` and `const m = new Map<string, number>(); const
  i: Iterable<[string, number | string]> = m;`, in `submilli` mode.
- TypeScript: accepts both. Ours: TS2322 naming `array-invariance`: the
  subclass is no reference to `Map`, so `hook_readonly_container_view`
  does not relate it by its type arguments and the structural comparison
  relates the entries' tuples invariantly, which the runtime makes fresh
  at each step; `Map<string, number>` at the view itself is accepted. The
  `Iterable` case relates the iterator's results the same way.
- The rejection is over-strict (no place holds the entries' tuples), not
  unsound. Fix: relate a class whose base chain reaches a prelude
  container, and an iterable's fresh entry tuples, as the view hook does.
- Owner: PRF-023 (the strict check's over-refusals, split from PRF-021
  by D-934), whose member hooks over the prelude's iterators it shares.

- Fixed by PRF-023 (2026-12-19, D-938): a class whose base chain
  reaches `Map` or `Set` is viewed at the container through the chain's
  type arguments, and a map's fresh entry tuples relate covariantly at
  `Iterable<[K, V]>`. Left, recorded as I-818: an `entries()` iterator,
  an aliased run's views, an `Array` subclass at `ReadonlyArray`. Tests:
  `strict_check_sites.rs`.
## I-806 — A binding default in a contextually typed function is reported twice

- Program (PRF-020's behavior review, round 2, 2026-12-19): `const nums:
  number[] = [1]; const f: (o: { xs?: (number | string)[] }) => void =
  ({ xs = nums }) => { xs.push("s"); };` in `submilli` mode (and the
  function expression form `function ({ xs = nums }) { ... }`).
- TypeScript: accepts it. Ours: two TS2322 errors naming `array-invariance`.
  The right one is at `xs`, the binding element's site. The second, `Type
  'number[]' is not assignable to type '(string | number)[]'`, is at the
  arrow (or at `f`). It is PRF-019's absorbed-member report (D-929): the
  union of the element's declared type and its initializer's type absorbs
  `number[]`, and the declaration's site reports that member's strict
  relation. One cause gives two diagnostics, the second at a place that
  names neither declared type.
- The program is rightly rejected; only the second report is wrong.
- Fix: an absorbed member whose value is a binding element's initializer is
  that element's site's, not reported again where the union is related.
- Owner: DIA-004 (profile diagnostics: one cause, one diagnostic at its
  place); pick it up there.

## I-807 — A call held at the constraint's instance names neither the type argument nor the constraint

- Program (PRF-020's behavior review, round 2, 2026-12-19): the corpus case
  `typePredicateFreshLiteralWidening`, `satisfies<Item>()({ value: "1" })`,
  in `submilli` mode.
- Ours: TS2345 `Argument of type '{ value: "1"; }' is not assignable to
  parameter of type '{ value: Narrow<string | null>; }'` (row
  `writable-member-invariance`), with a reversed chain. This is D-933 (9):
  the inferred `TNarrow` fails its constraint strictly, so the argument is
  related at the constraint's instance. The parameter type shown is that
  instance's, which the program never wrote. Nothing names `TNarrow`, its
  inferred type or the constraint `Item` whose writable `value` fails.
- Fix: a note naming the type argument, its inferred type and its
  constraint, and a repair (`TNarrow extends Readonly<TWide>`, or a
  `readonly` member in the constraint).
- Owner: DIA-004 (profile repair hints); pick it up there.

## I-808 — Literals at two parameters of a type argument that fails its constraint alias each other

- Program (PRF-020's review round 2, 2026-12-19): `function pair<T extends
  unknown[]>(a: T, b: T): void {} pair([1], [2]);` in `submilli` mode.
- TypeScript: accepts it. Ours: TS2345 naming `array-invariance` at `[1]`.
  The inferred `number[]` fails the constraint strictly, and D-933 (9)
  aliases an argument wherever another parameter's type changes too. But
  the other parameter keeps a view only of its own value. Here both are
  literals that no other place holds, so the body's `unknown[]` view is
  the only one.
- The rejection is over-strict, not unsound.
- Fix: alias an argument only where another parameter's value can hold
  it at the pin's type and the caller holds that value (not a literal
  written there), or where a callback receives it.
- Owner: PRF-023 (the strict check's over-refusals, split from PRF-021
  by D-934).

- Fixed by PRF-023 (2026-12-19, D-939): a literal at a parameter of a
  type argument taken as its constraint is aliased only where the call's
  result keeps the pin's type or a callback parameter receives it;
  `pair([1], [2])` is accepted, `pair(xs, [2])` still rejects `xs`.
  Tests: `strict_check_sites.rs`.
## I-809 — A literal whose element or member is an assignment is aliased as a whole

- Program (PRF-020's review round 3, 2026-12-19), in `submilli` mode:
  `let a: unknown[] = []; export const b: unknown[] = [(a = [])];` and
  `let o: { p: number } = { p: 1 }; export const c: { q: unknown } = { q:
  (o = { p: 2 }) };` (also `type O = { p?: O }; let o0: O, o1: O, o2: O,
  o3: O; o0 = { p: (o1 = { p: (o2 = { p: (o3 = {}) }) }) };`, which gets
  one `optional-member-width` error per assignment, `o3 = {}` included).
- TypeScript: accepts them. Ours: TS2322 naming `array-invariance` at
  `[(a = [])]`, `writable-member-invariance` at `{ q: (o = { p: 2 }) }`
  and `optional-member-width` at each nested object.
- Cause: D-933 (2) and (6) alias the site's whole value once its spine
  passes through an assignment, so the outer literal is held as if
  another name held it. A write through `b[0]` or `c.q` replaces the
  outer literal's slot and never reaches `a` or `o`: only the assigned
  value is held elsewhere. Every place holding `o0`'s values is typed
  `O`.
- The rejection is over-strict, not unsound (the fail-safe of D-339).
  1000 nested `[b_i = …]` give one error per site, bounded by the
  parser's depth limit.
- Fix: alias only the part of the spine below the assignment (the
  assigned value), keep the enclosing literal held at its site.
- Owner: PRF-023 (the strict check's over-refusals, split from PRF-021
  by D-934).

- Fixed by PRF-023 (2026-12-19, D-940): a value with an assignment
  written as a literal's part, which no member read selects, is held
  `Below`: the enclosing literals at the site alone, an object literal
  below the assignment at one type where its target's and its slot's are
  one but for `undefined` and `null`, else related at both; all three
  programs are accepted, the neighbours (`[(a = [])]` at `number[][]`,
  `[(o = { p: 1 })][0]` at a wider member) still rejected. Tests:
  `strict_check_sites.rs`, `member_variance_hooks.rs`.
## I-810 — The lowering of a deep nest of literals takes minutes before its type nesting limit

- Program (PRF-020's review round 4, 2026-12-19), in `submilli` mode
  through `oracle::check_submilli` (the API's path, with the lowering):
  1000 levels of `{ g: () => k, w: [0, …500 zeros], n: (… satisfies
  object) }`, the outer one `(…) satisfies object;` (about 1 MB).
- TypeScript: accepts it. Ours: `CompilerFailure::Limit` ("type nesting
  exceeds the compiler limit of 512 levels"), right, but after 244 s;
  `submilli-tsc check`, the type check alone, takes 0.7 s.
- Cause: not traced. The time is the lowering's and the typed AST's
  before the limit stops them, which PRF-020 does not change.
- Fix: charge the lowering's walk of nested values to the type nesting
  budget before the work, so a nest past the limit stops in linear time.
- Owner: HRD-002 (budgets and adversarial closure; the lowering's work).

## I-811 — An assigned literal a union absorbs is reported twice

- Program (PRF-020's review round 6, 2026-12-19): `type S = { p: number;
  e?: number }; function g(s: S, n: S | undefined): void { n ?? (s = {
  p: 1 }); }` (`||` of the same operands too), in `submilli` mode.
- TypeScript: accepts it. Ours: two TS2322 errors of row
  `optional-member-width` (O-33), one at `s` (the assignment's site,
  whose value is used on, D-933 (13)) and one at the literal (the operand
  the union `S | { p: number }` absorbs, D-924). Both rejections are the
  row's: the literal is held at `S` by `s` and by the expression's value.
  They are one fault said twice.
- Fix: where an absorbed operand is the value of an assignment whose
  site reported the same row, keep the assignment's report alone.
- Owner: DIA-004 (profile repair hints); pick up there.

## I-812 — Row `shared-type-parameter-assignment`'s error keeps the pin's `extends` advice

- Program (PRF-021, 2026-12-19): `export function id<T>(x: T): T { const
  f = (y: T): T => x; const b: typeof id = f; b(1); return x; }`.
- TypeScript: accepts it (the row's O-185 rejects it).
- Ours: TS2322 at `b`, of the row, whose chain is the pin's elaboration of
  the fresh instance's failed relation: "Type 'T' is not assignable to
  type 'T'. Two different types with this name exist, but they are
  unrelated.", with the pin's related note "This type parameter might
  need an `extends T` constraint." (TS2208), which no repair of this row
  takes: the function holds the enclosing function's `T`, and the repair
  is to give it a type parameter of its own (`<U>(y: U): U`) or hold it
  at a type of no type parameters (`(y: T) => T`).
- Fix: in the row's report (`note_shared_type_parameters`), drop the
  related note TS2208 and add the row's repair.
- Owner: DIA-004 (profile repair hints); pick up there.

## I-813 — Row `generic-limits` misses a tuple read by a computed key of an object pattern

- Program (PRF-021's behavior review, round 1, 2026-12-19): `export
  function f(t: [number, string], i: number): number | string { const {
  [i]: x } = t; return x; }`, and the assignment form `({ [i]: x } = t)`.
- TypeScript: accepts it (`x` is `number | string`). The operator's O-34
  adopts the runtime's limit that a tuple's element is read only by a
  numeric literal.
- Ours: accepted; STC0077 reaches the element access `t[i]` only
  (`generic_rules::limits`, `tuple_key`).
- Fix: in `limits`, a binding element (and an object assignment pattern's
  property) of a computed property name that is no numeric literal and
  may be a number, whose pattern's value is a tuple of fixed length,
  reports STC0077 at the key.
- Owner: PRF-023 (the strict check's remaining sites and over-refusals);
  pick up there.

- Fixed by PRF-023 (2026-12-19, D-942): `pattern_tuple_key` in
  `limits`: a binding element or an assignment pattern's property of a
  computed key that is no (negative) numeric literal, whose pattern's
  value is a tuple, gets STC0077 at the key; below a computed key of an
  array the assignment pattern's type is the indexed access of its
  holder's (`assigned_type`). Tests: `generic_limits.rs`.
## I-814 — One inference gets two rows' errors where the generic target has a body

- Program (PRF-021's rust review, round 2, 2026-12-19): `export function
  id<T>(x: T): T { return x; } function pipe<A, B>(f: (a: A) => B): (a:
  A) => B { return f; } export const g: typeof id = pipe(id);`
- TypeScript: accepts it.
- Ours (`submilli`): two errors of one cause, O-185's TS2322
  (`shared-type-parameter-assignment`: `pipe(id)`'s instance holds no
  fresh type parameter) and STC0036 (`generic-value-conversions`: the
  inference converts `id`). Both rows reject the program, as the
  operator's rows say; D-935 (2) leaves an inference to STC0036 only
  where the target has no body.
- Fix: one root error: O-185's hook leaves alone a source whose value
  STC0036's rule reports (an inferred call's result of a generic
  argument), or the layer drops STC0036's error at a site O-185 fired on.
- Owner: PRF-023 (the strict check's remaining sites and over-refusals);
  pick up there.

- Fixed by PRF-023 (2026-12-19, D-943): the layer drops STC0036's
  `HeldAtGeneric` finding at a call that is the value of an error O-185
  reported (through parentheses and a conditional's branches); `g` gets
  O-185's TS2322 alone, `<U>(u: U) => U = pipe(id)` keeps STC0036. Left,
  recorded as I-819: a call inside the generic target's own body. Tests:
  `generic_conversions.rs`.
## I-815 — Writes through a union of many interfaces are quadratic in `submilli` mode

- Program (PRF-021's rust review, round 2, 2026-12-19, a base defect):
  `n` interfaces `I0..In` of a member `p: number`, `u: I0 | … | In`, and
  `n` statements `u.p = i`.
- TypeScript (`pin` mode): 5–14 ms at `n` = 250..1,000.
- Ours (`submilli`, at the base 8cdd9ee55 and after PRF-021 alike): 51 /
  173 / 670 ms at `n` = 250 / 500 / 1,000.
- Fix: find the strict check's per-write work over the union's members
  (a hook run per member per write) and key it by the pair.
- Owner: HRD-002 (budgets and adversarial closure).

## I-816 — Many comparisons of weak-typed parameters are superlinear in `submilli` mode

- Program (PRF-021's rust review, round 2, 2026-12-19, a base defect): a
  function of `n` weak-typed and `string` parameters with `n` `if (s ===
  wI)` and a `switch` of `n` cases.
- TypeScript (`pin` mode): 0.08 / 0.16 s at `n` = 250 / 500.
- Ours (`submilli`, at the base): 0.47 / 3.0 s; PRF-021's comparison
  sites add nothing measurable (base 3.12 s, candidate 3.13 s).
- Fix: profile the strict check's work per comparison in a body of many
  parameters (a deferred site's rerun per statement).
- Owner: HRD-002 (budgets and adversarial closure).

## I-817 — O-185's elaboration of a deeply nested generic target prints each level's fresh instance

- Program (PRF-021's performance review, round 2, 2026-12-19): the
  nest of `signature_hooks.rs`' `nested_shared(depth)`, `depth` generic
  functions each returning the next, the innermost holding
  `(p1: unknown) => … => [x1, …]` at `typeof a1`, where the whole type
  is inferred, not written.
- TypeScript: accepts it. A failure of the same pair the pin reports
  itself (the innermost element a `string`) costs 0.01 / 0.03 / 0.11 s
  at depths 24 / 48 / 96.
- Ours (`submilli`): O-185's TS2322 with the pin's elaboration, a line
  per level: 0.01 / 0.04 / 0.27 s, and 40 such sites take 4.4 s and
  1.5 GB. The relation itself takes under 1 ms at depth 96 (each level's
  fresh failure asks no pin relation of its own, `in_fresh_instance`,
  round 2); the rest is the reported run printing each level's types,
  whose return types are printed from their bodies (the pseudochecker)
  and, as fresh instances, are new types each level, which no print
  cache has seen. It ends: the relation depth (O-121) stops a nest of
  98 levels or more.
- Fix: bound the elaboration's printing by HRD-002's mechanism (D-842),
  or elaborate the row's error against the target as written.
- Owner: HRD-002 (the diagnostics' work and memory, D-842).

## I-818 — Prelude-container views PRF-023 left over-refused

- Program (PRF-023, I-805's residue, 2026-12-19): `const m = new Map<string,
  number>(); const e: Iterable<[string, number | string]> = m.entries();`;
  `class A extends Array<number> {} const r: ReadonlyArray<number | string>
  = new A();`; and a map at `ReadonlyMap<string, number | string>` in an
  aliased run (an assignment's value that flows on).
- TypeScript: accepts each.
- Ours (`submilli`): row `array-invariance`'s TS2322: the iterator's
  `IteratorObject` is no prelude container, an `Array` subclass's base
  chain is not read, and an aliased run relates the container
  invariantly.
- Fix: the entries iterator's fresh tuples as `Iterable`'s
  (`relate_fresh_entries` for `MapIterator`), and `Array` in
  `prelude_container_base`'s chain; an aliased readonly view is
  covariant only where no other view writes.
- Owner: PRF-009 (runtime-semantic modeling and the prelude rules, whose
  area the prelude's containers and iterators are); pick up there.

## I-819 — One inference inside a generic target's own body gets two rows' errors

- Program (PRF-023, I-814's residue, 2026-12-19): `export function
  id2<T>(x: T): T { const p = pipe((y: T): T => y); const b: typeof id2 =
  p; return x; }` with `pipe` of I-814.
- TypeScript: accepts it.
- Ours (`submilli`): O-185's TS2322 at `b` and STC0036 at the call, at
  different values: the layer's drop reads O-185's error at the call's own
  value only.
- Fix: relate STC0036's finding to the O-185 error whose source the call's
  inference made (by the inferred type), or report one with the other as
  a note.
- Owner: DIA-004 (diagnostic repairs and duplicates); pick up there.

## I-820 — The pin's elaboration of an error recorded its re-checks as the program's facts (fixed by PRF-023)

- Program (PRF-023 round 1, 2026-12-19): `export const x: { c: string }[]
  = [...[{ c: 1 }]];` in `submilli` mode, and the strict check's
  `[...[{ c: n }]]` of an `n: (1 | 2)[]` at `{ c: number[] }[]`.
- TypeScript: TS2322 at the spread's member.
- Ours before: the pin's `elaborateError` checks the spread's literal
  again in the target's context (`checkExpressionForMutableLocation`), and
  the typed facts kept those checks' records over the program's own
  check: the lowering's audit found a read record "of another check than
  its operand's", an internal failure that published nothing.
- Fix (PRF-023, D-944): an error's elaboration records nothing
  (`elaborating_quietly`, intervention I-820); tests
  `an_elaborated_spread_of_an_array_literal_publishes_its_errors`.

## I-821 — Row `shared-type-parameter-assignment`'s error at a literal keeps the rule's STC0036 beside it

- Program (PRF-023, I-814's residue, 2026-12-19): `export const gs:
  (typeof id)[] = [pipe(id)];` and `export const o: { f: typeof id } = {
  f: pipe(id) };` with `pipe` and `id` of I-814.
- TypeScript: accepts each.
- Ours (`submilli`): O-185's TS2322 at the whole value (the strict check
  does not elaborate O-185's error, D-937) and STC0036 at the call: the
  layer's drop (`is_shared_type_parameter_site`) reads a value that is
  the call, through parentheses and branches, not a literal's part, as
  the lowering covers a site's value whole only where the call is that
  value (extending the drop through a literal made a `not-lowered`
  refusal).
- Fix: elaborate O-185's error into the literal's part where the
  lowering covers that part, then drop STC0036 there; or report one with
  the other as a note.
- Owner: DIA-004 (diagnostic repairs and duplicates); pick up there.
  Tests: `a_row_shared_type_parameter_assignment_error_in_a_literal_is_the_values`.

## I-822 — A fresh array beside an assignment in a held literal is over-refused

- Program (PRF-023 round 1, 2026-12-19): `let o: { p: number } = { p: 0
  }; export const v: { q: unknown; r: unknown[] } = { q: (o = { p: 2 }),
  r: [1] };`
- TypeScript: accepts it; it is sound (the fresh `[1]` is held by `v.r`
  alone).
- Ours (`submilli`): row `array-invariance`'s TS2322 at `r`:
  `is_below_assignment` blocks every array literal of a `Below` run, not
  only those below the assignment (D-940). Not a regression: the base
  rejected the whole value.
- Fix: block only an array literal on the assignment's own spine (its
  value or a part of it).
- Owner: PRF-010 (profile closure, which classifies the corpus's
  over-refusals); pick up there.

## I-823 — A generic overload escaped the strict check's overload site

- Program (PRF-023 round 1, 2026-12-19): `export function f<T extends
  number>(x: T[]): void; export function f(x: (number | string)[]): void
  { x.push("s"); } const xs: number[] = [1]; f(xs);`
- TypeScript: accepts it (`isImplementationCompatibleWithOverload` relates
  erased signatures, each type parameter `any`); the body pushes a string
  into `xs`.
- Ours before: accepted, as the strict check related the erased
  signatures too.
- Round 2 (2026-12-19): a generic implementation escaped too: `export
  function f(x: number[]): void; export function f<U extends
  unknown[]>(x: U): void { x.push("s"); }`.
- Fix (PRF-023, D-946): the strict check relates the overload's base
  signature (at its constraints) from the implementation's, a generic one
  at the type arguments the overload infers for it, each the strict
  check rejects at its constraint taken as the constraint: row
  `array-invariance`'s TS2394 for both. A failure no hook explains (`h<T
  extends string | number>(x: T)` at `h(x: string)` or `h<U extends
  string>(x: U)`, functions, whose parameters the pin relates strictly)
  keeps the pin's answer: `Proposed` row
  `overload-type-parameter-erasure`, the operator's to decide. Tests:
  `an_overload_a_member_or_container_row_rejects_is_rejected`.
- Owner: PRF-024. The operator approved the row as O-193 on 2026-12-20
  (D-948): the hook-free failures are rejected too.
- Fixed (PRF-024, D-950): a hook-free failure of a generic pair at the
  site is the pin's TS2394 naming row `overload-type-parameter-erasure`,
  its chain the relation's own elaboration. Tests:
  `an_overload_whose_constraint_the_implementation_does_not_take_is_rejected`
  and its neighbours (`tests/strict_check_sites.rs`). The return types,
  related either way, are I-830's.
- PRF-024's review (rounds 1 and 2, D-952): the base signature took
  `K extends keyof T` at `never` and proved only a covariant position
  (`f<T extends string>(cb: (v: T) => void)` over `f(cb: (v: string) =>
  void) { cb("a"); }`, `f<T extends number>(x: T[])` over `f(x:
  number[]) { x.push(2); }` were accepted). Fixed: the site relates the
  overload with its type parameters kept (its canonical signature), from
  a generic implementation at its inferred instance or else its base
  signature. Tests:
  `an_overload_whose_type_parameter_a_body_can_misuse_in_any_position_is_rejected`,
  `an_overload_whose_implementation_takes_its_constraint_is_accepted`
  (outer type parameters, `f(x: string, y: number)` over `f<T extends
  string | number>(x: T, y: T)`),
  `an_overload_of_a_circular_constraint_keeps_the_pins_errors_alone`.

## I-824 — A write to a method member breaks a view of wider methods

- Programs (PRF-023 round 1, 2026-12-19): `class A { m(): number { return
  1; } } const a = new A(); const b: { m(): number | string } = a; b.m =
  () => "s"; export const n: number = a.m();`; and through I-805's views:
  `const st: [string, number] = ["a", 1]; const m = new Map<string,
  number>(); m.entries = (): Iterator<[string, number]> => ({ next: ():
  IteratorResult<[string, number]> => ({ done: false, value: st }) });
  const r: ReadonlyMap<string, number | string> = m; const e =
  r.entries().next(); if (!e.done) { e.value[1] = "s"; }` (the same with
  `m.iterator` at `Iterable<[string, number | string]>`).
- TypeScript: accepts each; `n` holds `"s"`, `st[1]` a string.
- Ours (`submilli`): accepted, at the base too: the variance rows exempt
  methods (D-933), whose slot a write replaces.
- Fix: `Proposed` row `method-slot-write` (D-945): reject a write to a
  method member, or relate methods invariantly where writable.
- Owner: PRF-024. The operator approved the row's first form as O-192
  on 2026-12-20 (D-948): a write to a method member is rejected.
- Fixed (PRF-024, D-949): STC0078 at each write target naming a method
  (`member_rules`); both programs rejected at `b.m` and `m.entries`
  (`the_recorded_method_writes_are_rejected`, `tests/member_rules.rs`).
  The forms the first form leaves (a call's write, a key of no literal
  type) are I-829's.

## I-829 — A method written by a call or a generic key escapes row `method-slot-write`

- Program (PRF-024, 2026-12-20): `class A { m(): number { return 1; } }
  const a = new A(); const b: { m(): number | string } = a;
  Object.assign(b, { m: () => "s" }); export const n: number = a.m();`;
  and `function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void {
  o[k] = v; } set(b, "m", () => "s");`.
- TypeScript: accepts both; `n` holds `"s"`.
- Ours (`submilli`): accepted: STC0078 (O-192, its first form) is at a
  write target that names a method; `Object.assign` writes by a call, and
  the setter's `o[k]` names no member (`K` of a generic `T`).
- Fix: `Proposed` row `method-write-by-call` (`docs/divergences.md`, the
  operator's to decide): STC0078 at an `Object.assign` whose target's type
  has a method a source's property names; a generic setter reaches only by
  a rule at its calls.
- Owner: PRF-010 (profile closure), once the operator decides the row.

## I-830 — An overload's return type is related to its implementation's either way

- Program (PRF-024, 2026-12-20): `function f(): string; function f():
  string | number { return 1; } export const s: string = f();`.
- TypeScript: accepts it (`isImplementationCompatibleWithOverload`
  relates the return types either way); `s` holds `1`.
- Ours (`submilli`): accepted: the strict check's overload site keeps the
  pin's answer for return types (D-936, D-950).
- Fix: `Proposed` row `overload-return-either-way`, recommended against:
  a strict return check rejects the common implementation that returns
  the union of its overloads' results, which no static check tells from a
  wrong one.
- Owner: PRF-010 (profile closure), once the operator decides the row.

## I-825 — An aliased run does not hold the fresh literal a function returns at its site alone

- Program (PRF-023 round 2, 2026-12-19): `declare function monitor<T
  extends (...args: any) => any>(extractor: (...args: Parameters<T>) =>
  Record<string, unknown>, executor: T): (...args: Parameters<T>) =>
  ReturnType<T>; monitor((...p) => ({ p }), (p: number) => p);`
- TypeScript: accepts it; it is sound (each call makes a fresh object
  nothing else holds).
- Ours (`submilli`): row `index-variance`'s TS2322 at `{ p }`, at the base
  too: the run is aliased (the inferred type argument fails its
  constraint strictly, D-933 (9)), and an aliased run relates a fresh
  literal a function returns as held elsewhere. PRF-023's elaboration
  now reports it at the arrow's result
  (`thislessFunctionsNotContextSensitive1`, lines 230 and 234).
- Fix: hold a fresh literal an arrow returns at each call at its site
  alone in an aliased run too, as D-933 does in a held one.
- Owner: PRF-010 (profile closure, which classifies the corpus's
  over-refusals); pick up there.

## I-826 — An overload's TS2394 of the strict check names no parameter or member

- Program (PRF-023 round 2, 2026-12-19): `function f2(x: { b: number }):
  void; function f2(x: { b?: number }) {}`.
- TypeScript: accepts it.
- Ours (`submilli`): TS2394 naming `writable-member-invariance`, its
  chain only the hook's reason ("Type 'number | undefined' is not
  assignable to type 'number'."): no "Types of parameters 'x' and 'x'
  are incompatible", no property `b`; the same for `this` and methods.
  The relation is unreported (`strict_signature_assignable`), so only the
  fired reason is kept.
- Fix: run the overload's relation reported where it fails, and keep its
  chain (the parameter's and the member's), as the pin's reported
  relations do.
- Owner: DIA-004 (diagnostic repairs); pick up there.

## I-827 — The strict elaboration of nested assignments in literals is superlinear

- Program (PRF-023 round 2, 2026-12-19): `type A = A[]; let a0: A; let
  a1: A; …; const o: A = [(a0 = [(a1 = [ … ]), []]), []];` (n nested
  assignments, each a failing strict site).
- TypeScript: accepts it.
- Ours (`submilli`): n = 800 takes 3.1 s (base 0.31 s), about cubic: each
  site's elaboration descends the whole chain through `=`'s right
  operand, each level checked again by `checkExpressionForMutableLocation`.
  The pin's own elaboration of the same shape with a pin error at each
  level is costlier (7.3 s at n = 200, base and candidate). The work ends
  (D-842: diagnostics' cost is no finding until HRD-002).
- Fix: in the strict check's elaboration, do not descend into a part
  that is itself a site whose own error is reported (an assignment's
  value), or memoize the elaboration per node and target.
- Owner: HRD-002 (the diagnostics' work and memory, D-842); pick up
  there.

## I-828 — The overload site infers a generic implementation's instance once per overload

- Program (PRF-023 round 3, 2026-12-19): an implementation of n type
  parameters, each in its parameters, under n overloads (n = 400: 16 MB
  of source at n = 800).
- TypeScript: relates erased signatures, its erased implementation
  cached once.
- Ours (`submilli`): `implementation_at` runs the pin's inference
  (`instantiateSignatureInContextOf`, then `strict_inferred_instance`)
  for each overload, O(type parameters × parameters) each: about n³ for
  n² of source (n = 400: 0.30 s, base 0.15 s; n = 800: 1.35 s, base
  0.50 s). The pin's own generic calls of the same shape cost more.
  The work ends.
- Fix: skip the inference where no implementation type parameter occurs
  in its parameters, and share the inference among overloads of one
  parameter list; or bound the overloads the strict check relates.
- Owner: HRD-002 (budgets and adversarial closure); pick up there.

## I-831 — O-132 takes any call of a value of the program as one that may run the reading function

- Program (PRF-005, D-955): a `let` of the top level that only an
  exported function assigns, narrowed, then a member call of a value of
  the program before the read:
  `let db: string | null = null; export function getDb(xs: number[]): string { if (db === null) { db = "x"; console.log(xs); } return db; }`.
- TypeScript: accepts it (`db` is a `string` at the `return`).
- Ours (`submilli`): TS2322 at `return db`, with D-956's note naming
  `console.log(xs)`: the call graph has no types, so a call whose
  argument is a value of the program (`xs`), or whose callee is a member
  of one (`xs.push(1)`, `m.get(k)`), may run any function the program
  lets out as a value, and an exported function is one. A call of the
  default library's with primitive arguments runs none (D-955). The
  row's repair works (`const v = db; …`), and an over-approximation is
  sound.
- Fix: decide what a call may run by its callee's and arguments'
  checker types (a member of the library's of a receiver of the
  library's type, a parameter of no callable type), where they are
  known without a new circularity (the types of the reading function's
  own calls, which its read's walk follows); or an exported function a
  value only where an importer may call back into the module (a
  package).
- Closed by PRF-029 (D-992): a call of a method of a primitive or of one of
  the library's containers, by its receiver's written type, whose arguments'
  written types hold no function runs none of the program's
  (`checker/profile/written_types.rs`; `narrowing_hook_tests.rs`,
  `a_call_of_a_containers_method_with_inert_arguments_…`). Left: what no
  declaration states (an inferred result, a contextual parameter, a
  generic's member, an import) may be any function's, the fail-safe.

## I-832 — D-956's note goes to every diagnostic of the refused read's statement

- Program (PRF-005 review round 1, 2026-12-20): a statement that holds a
  refused read and an unrelated error:
  `let g: string | number = "a"; function set(): void { g = 5; } function main(): number { if (typeof g === "string") { const k: number = [g, missingName].length; return k; } return 0; } set(); console.log(main());`.
- TypeScript: TS2304 at `missingName`.
- Ours (`submilli`): the TS2304 carries the note "`g` holds no narrowing
  here …", as the note is attached by statement (`hints/narrowing.rs`,
  `statement_of`), though the error does not come from the read. The
  note is true and its repair harmless, but off topic.
- Fix: attach the note only where the diagnostic's node holds the
  refused read, or where a cause relation (DIA-001's nested spans) ties
  the diagnostic to the read's type.
- Also (PRF-005 review round 3): with n distinct refused variables in
  one statement, each of its diagnostics gets a note per variable, n²
  notes in all (500 variables: about 172,000 notes, 77 MB of JSON). The
  work budget bounds it, though the notes' loop looks at the budget only
  between diagnostics. Cost that grows faster than the source but ends
  is no finding until HRD-002 (D-842).
- Owner: HRD-002 (diagnostics' precision beside their cost, D-842), or a
  DIA row that revisits the notes' anchors first; pick up there.

## I-833 — The call nodes of a long `&&` chain of calls meet the pin's quadratic `add_antecedent`

- Program (PRF-005 review round 1, 2026-12-20): `let g: string | number = "a"; function h(): boolean { return true; } function f(n: number): number { if (n === 0) { g = 5; return 0; } if (typeof g === "string") { h() && h() && … && h(); return g.length; } return -1; }`
  with 50,000 operands.
- TypeScript: accepts it.
- Ours (`submilli`): STC0002 ("declaring names takes more than the
  compiler limit") after 0.3 s; the base accepts it. Each operand's call
  node makes its false branch a distinct flow node, and the pin's
  `add_antecedent` tests each new antecedent against the label's list
  (quadratic). The binder's budget bounds it, and the pin behaves so
  already for operands that narrow (`x && x && …`).
- Fix: a set beside the label's antecedents for its duplicate test, or
  the operands' call nodes collapsed into the expression's one node.
- Owner: HRD-002 (budgets and adversarial closure); pick up there.

## I-834 — Nested `try … finally` blocks with calls grow faster than the base

- Program (PRF-005 review rounds 1 and 2, 2026-12-20): `try { g();`
  nested n deep, each closed by `} finally { x.toFixed(); }`, with `x` a
  top-level `let` whose one writer is the reading function (its walk has
  call endings).
- TypeScript: accepts it up to its TS2563 nesting limit (about 1,200
  levels in both builds).
- Ours (`submilli`): candidate / base 3.20 / 3.79 / 3.88 / 4.06× at
  n = 300 / 600 / 900 / 1,150 (7.94 s against 1.96 s at 1,150); with
  `x` a parameter (no call endings), the binder's added nodes alone give
  1.67 / 1.91 / 2.21× at n = 300 / 600 / 1,150. Each `finally` start has
  a call node of each block that may have thrown into it, and a read's
  walk passes them at each level. The growth ends at TS2563. (The base
  itself is exponential on `finally { new C(); const y: number = x; }`,
  I-568; the candidate is 1.25× of it.)
- Fix: one call node per `finally` start for the ranges together, and
  the run of a nested `finally`'s nodes passed once per reading function.
- Owner: HRD-002 (budgets and adversarial closure); pick up there.

## I-835 — The call nodes are a constant factor of 2× to 4× on the pin's quadratic walks past calls

- Program (PRF-005 review rounds 1 and 2, 2026-12-20): n calls then n
  reads of a variable, in the shapes where the pin's walk is itself
  quadratic (each read passes every call).
- TypeScript: the pin's walk passes each call's FlowCall node.
- Ours (`submilli`), candidate / base, flat as n doubles: calls of a name
  then reads (5k–20k) 2.8–2.9×, with an own call 3.5×; `g() && g();`
  statements then reads (2k–32k) 2.05× settling at 3.6–3.8× (a constant
  factor where the pin's own walk is quadratic; review round 6 found the
  same statements quadratic where the pin is linear, `c && h();` with
  reads of a parameter, fixed in PRF-005: a run of shared call nodes is
  one step); calls in a loop 3.4–3.7×; calls in a `try` with reads in `catch`/`finally`
  3.2–3.3×; nested `try … catch … finally` 2.7–3.4×; library calls with
  primitive arguments 2.2–2.3×; reads in a loop about 3.1×; from review
  round 3, calls in members' computed names 2.9–3.1× and calls in a loop
  then reads 3.85×; from review round 7, `h();` statements between
  statement-level calls of `&&` and `?:` (the pin quadratic) 2.4×,
  `c && h(1); c && h(2); x = 1;` groups 2.0–2.2× (5k–20k; it grew to 6.3×
  with the skips in a hash map, now a table by flow node for walks no
  call ends), `h(c && h(1) ? 1 : 2); x.length;` 1.35–1.39×; from
  review round 4, reads of a global after runs of
  `g();` statements 1.58–1.66× (8k–32k), and the same reads in the sole
  writer past its own calls 3.3–3.68×, converging (each run is one call
  node between the pin's FlowCall nodes, and `own_call_in` searches the
  ends at each). Each call
  has the binder's call node beside the pin's FlowCall node, so
  `past_call_nodes` skips runs of one label, and a read whose walk a
  call ended is walked a second time for the hints (`flow_walk`).
  Review round 8 (figures base / candidate, release CLI): the labels the
  pin's `finishFlowLabel` collapses keep their calls' nodes after the one
  antecedent (the collapse, D-955, since D-961 the merge at each add), so the pin's quadratic walk of each
  read back through each earlier statement passes them too: `while (gb())
  { void h(); break; }` then a read, repeated, 0.07 / 0.18 s at 4,000,
  0.22 / 0.59 s at 8,000, 0.74 / 2.83 s at 16,000 (`past_call_nodes`'
  reads of the call nodes' antecedents are as many samples as the pin's
  `get_type_at_flow_node`); `do { if (gb()) continue; void h(); } while
  (false);` 0.64 / 0.62 s at 8,000; the conditions, labeled blocks and
  `try` forms of the round flat (0.03 / 0.03 s at 8,000). A `switch` of
  `case i: void h(); break;` clauses is quadratic in the pin's
  `add_antecedent` (each clause's end is a distinct call node, where the
  pin's are one node): 0.04 / 0.09 / 0.29 s at 10,000 / 20,000 / 40,000,
  and the bind's work limit (STC0002) past about 45,000, as the pin's
  for `case i: y = i; break;` at 80,000 (the base's STC0002 too).
  Review round 10: `const { a: vJ = h() } = o; if (gb()) {}` repeated, the
  pin's quadratic check, 3.71 / 4.77 s at 10,000, 14.76 / 18.90 s at
  20,000, 59.0 / 80.4 s at 40,000 (1.3×; the bind linear).
  Review round 11: the same quadratic `add_antecedent` (its charged
  duplicate scan) for every jump past a call, as each jump's antecedent is
  its own call node where the pin's are one node: `b: { if (gb()) break b;
  … }`, `while (gb()) { if (gb()) break; … }` and `continue`, a
  constructor's or an immediately invoked function's `if (gb()) return;`:
  0.04 / 0.27 s at 40,000, and STC0002 past about 46,000 jumps (0.08 s
  in the base at 80,000). Fixed in PRF-005 (review round 11): a call node
  on a label's list is a set's test of one comparison (0.17 s at 80,000
  breaks; the `switch` clauses' too, 0.09 s at 40,000, no STC0002 at
  70,000). Review round 12: a jump past no call after jumps past calls
  still scanned the label's call nodes (`b: { 200,000 × if (gb()) break b;
  6,000 × y = 0; if (+1) break b; }`, STC0002 where the base accepts in
  0.22 s), and the set, charging a call node one comparison, let a
  `switch` whose clauses end past calls (`case i: void h(); break;`, each
  end past its own clause) go past the pin's STC0002 to the checker's
  quadratic walk of the clauses (1.75 / 6.69 / 26.0 s at 80,000 /
  160,000 / 320,000, the base's STC0002 at 0.33 / 0.38 / 0.48 s); fixed in
  PRF-005: in `submilli` mode every antecedent is the set's test, charged
  the pin's scan of the list the pin's label would have (a node for each
  distinct base of the antecedents' chains of call nodes), so STC0002
  falls where the pin's does (0.09 / 0.14 s at 80,000 / 160,000 clauses;
  0.37 s for the mixed label, the base's 0.24 s). Review round 13: a
  label that does not collapse kept each jump's call node, so each read
  past it met them all (`b: { N × if (gb()) break b; if (+1) { z = 'a';
  break b; } } R × z;`, 9.92 s at N = R = 20,000, the base's 0.04 s);
  and a loop's label (never finished) the same with `continue`s (0.78 s
  for 500 variables read after 40,000, the base's 0.05 s); fixed in
  PRF-005: a label keeps the pin's list as each antecedent is added, the
  antecedents of one base merged (D-961; 0.08 s each). Reads in a loop
  of R variables declared with calls: the pin's quadratic in R at about
  3× (1.30 / 3.82 s at 20,000, flat in the `continue`s). Review round
  14: the pin's cubic walks of nested `if (gb()) { h(); … }` and nested
  labeled blocks `lI: { if (gb()) break lI; h(); …` with reads, 2.3× to
  3.3× converging (base / candidate 2.35 / 7.83 s at N = R = 1,000 ifs,
  4.41 / 16.07 s at 1,000 labels, 3.9× with 100 reads in the fix check,
  3.0× at 1,500; TS2563 caps the nesting near 2,000).
  Still open: `do { 17 × void h(); } while (false); x.length;`
  repeated, 0.05 / 0.15 s at 2,000, 0.36 / 1.77 s at 8,000, 3.29 / 31.4 s
  at 32,000 (3× to 9.5×; one call a loop 2.2–2.9×). Review round 12
  measured it as instructions = a·n + b·n² in both (base b ≈ 39,
  candidate b ≈ 203): about 5.2× the instructions on the pin's quadratic
  term (per run passed, `past_call_nodes`' hit path), plus about 2× in
  cycles from the working set the call nodes and the skip table spread;
  the ratio converges, it does not keep rising.
- Fix: a range test of the node against the ends before `own_call_in`;
  let `past_call_nodes` pass a FlowCall node where
  `get_type_at_flow_call` itself would pass it (no assertion signature
  of the reference), or make the call node the FlowCall's own flag; walk
  the second time only where a diagnostic is reported at the read.
- Owner: HRD-002; pick up there.

## I-836 — A namespace's mutable export holds no narrowing where nothing writes it

- Program (PRF-005 review round 3, 2026-12-20): `namespace N { export let g: string | number = "a"; export function main(): number { if (typeof g === "string") { return g.length; } return 0; } } N.main();`
  (nothing assigns `g` but its declaration).
- TypeScript: accepts it.
- Ours (`submilli`): TS2339 at `g.length`, with D-956's note: a mutable
  export of a namespace holds no narrowing anywhere (D-954), as code
  that reaches the namespace's object (a qualified name, a value of the
  namespace, a merged class's `this`) may write it. The row's repair
  works (`const v = g; …`), and the rule is sound.
- Fix: refuse only where the program may write the export: track the
  namespace's values (where it is let out, a merged class's static
  `this`), resolving aliases by the binder's tables alone, never through
  the checker's (which check expressions while the analysis runs, review
  round 3's TS2303 and nested analyses).
- Closed by PRF-029 (D-992): only an export the program may write
  (`NamespaceWrites`: by the names of the members it writes and of the
  namespaces it reads as values) holds no narrowing
  (`a_namespaces_mutable_export_the_program_may_write_…`).

## I-837 — The note of a refused read can name an end before the narrowing

- Program (PRF-025 review round 1, 2026-12-21): `type B = { v: string |
  null }; declare function g(): void; declare const c: boolean; function
  f(o: B, p: B): void { g(); if (o.v !== null) { if (c) {} else { (p as
  B).v = null; } const s: string = o.v; } }`.
- TypeScript: accepts it (`o.v` is a `string`).
- Ours (`submilli`): TS2322 at `const s` (right: the write on the `else`
  branch ends the narrowing), but the note blames `g()`, before the test,
  and says to narrow "before the call". The walk keeps the first end it
  meets (`path_ended.get_or_insert`), and it meets ends while typing a
  condition's antecedent before it reaches the other branch; a loop's
  entry likewise (a block's `case` test before the loop). O-132's
  `call_ended` has the same pattern (in the base).
- Fix: keep only the ends whose declared type reaches the read's type
  (an end met on the way that the read's type passes), not those met
  while typing a condition's antecedent.
- Closed by PRF-029 (D-991): an end carries what it lets through, narrowed
  at each test between it and the read, and the note names the first whose
  members TypeScript's type lacks (`profile/walk_ends.rs`;
  `the_end_named_is_the_one_whose_type_reaches_the_read`).

## I-838 — A `case`'s test that writes any property, and a try block of a write and no call, end every path

- Programs (PRF-025, D-965, review round 1): `if (o.v !== null) { switch
  (x) { case (p.w = 2): return o.v; } }`, and `if (o.v !== null) { try {
  (p as Box).w = 1; } catch { const s: number = o.v; } }`.
- TypeScript: accepts both; JavaScript writes `w`, not `v`.
- Ours (`submilli`): TS2322 at each read. The pin binds a `case`'s test
  off the flow, so the range search counts a write of any property
  (`range_runs`); a try block whose noted write (a write node, which is
  not on the exception label's antecedents as the pin's assignments are)
  makes the catch's call node, which ends every path. A destructuring
  counts as a write whatever its targets. The same cause (PRF-025
  review round 2): a write node inside a conditional, a logical or a
  logical assignment expression (`c ? ((p as Box).w = 1) : 0;`,
  `c && ((p as Box).w = 1);`, `(p as Box).w ??= 2;`) bumps the binder's
  noted calls, so O-132's `note_calls_of` notes the whole expression as a
  range node, and the range search counts its write of `w` as ending
  every path (`if (c) { (p as Box).w = 2; }` is kept). And (PRF-025
  review round 7): a try block whose only noted call node is a range that
  runs nothing ends every path in its `catch` (or in its `finally` past a
  `throw`): `if (o.v !== null) { try { switch (x) { case 1: break;
  default: break; } } catch { const n: number = o.v; return n; } }`, and
  the same with `class C { static x = 1; }` or `{ ["k"]() { return 1; } }`
  in the block; the binder marks a block as thrown when its count of
  noted call nodes changed, and `range_runs` takes a thrown block as one
  that runs a call. A `switch` of constants in a `try` is common in
  LLM-written code.
- Fix: judge a range's writes by the path's names (`path_write_ends` of
  each write the search finds), and put the binder's write nodes on the
  exception target as the pin's mutations are, so a block that made
  only writes needs no call node.
- Closed by PRF-029 (D-991): a range ends a path by a call it runs or a
  write that may write the path (`profile/path_ranges.rs`,
  `Checker::range_end`; `a_range_ends_the_paths_a_write_in_it_may_write_alone`,
  `a_blocks_writes_of_the_path_itself_are_the_pins`).

## I-839 — A refused read whose error is in a later statement gets no note

- Program (PRF-025 review round 1, 2026-12-21): `if (o.v !== null) {
  g(); const { v } = o; return v; }` (also `const x = o.v; … return x;`,
  and O-127's and O-132's variables the same way).
- TypeScript: accepts it.
- Ours (`submilli`): TS2322 at `return v`, with no note: the note is
  attached by the statement of the refused read (`hints/narrowing.rs`,
  `statement_of`), and the error is in the statement that reads the
  `const` the refused read initialized.
- Fix: follow a `const` whose initializer (or destructuring) holds a
  refused read to the diagnostics at its reads, by the checker's record
  of the declaration's type.
- Closed by PRF-029 (D-991): an error at a read of the `const` that holds a
  refused read's value has the note, which says to narrow the `const`
  (`hints/narrowing.rs`, `held_reads`). One `const` is followed, not a chain
  of them (`const a = o.v; const b = a; return b;` has none).

## I-840 — A write by a key of `number` type ends every path

- Program (PRF-025 review round 2, 2026-12-21): `type Box = { v: number
  | null; w: number }; export function f(o: Box, n: number): number { if
  (o.v !== null) { const a: number[] = [0, 0]; for (let i = 0; i < n;
  i++) { a[i] = o.v; } return o.v; } return 0; }`.
- TypeScript: accepts it.
- Ours (`submilli`): TS2322 at both reads of `o.v`: a write by a key that
  is no literal (`a[i]`) may write any property (row
  `path-narrowing-across-calls`, `path_write_ends`), though a key of
  `number` type names only numeric properties (and `NaN`, `Infinity`).
  An over-refusal within the row's wording; a pattern LLM-written code
  uses often.
- Fix: a key whose type is `number` (or a union of numeric literals)
  writes numeric names only: it ends a path that reads an element by a
  numeric name, `length` where the target may be an array (D-968 counts
  only array indices against `length`), or a step by
  a key that names no one property.
- Closed by PRF-029 (D-991): a key that is a `number` by its written type,
  or by the type its context gave a parameter, writes a numeric name alone
  (`Checker::written_key`;
  `a_write_by_a_numbers_key_ends_only_the_paths_that_read_a_numeric_name`).

## I-841 — A `delete` of a prefix through a deeper `!` ends the path

- Program (PRF-025 review round 2, 2026-12-21): `type N = { a?: N; v?:
  number }; declare const o: N; export function f(): number { let s = 0;
  if (o!.a!.a!.a!.v === undefined) return 0; delete (o!.a); s +=
  o!.a!.a!.a!.v; return s; }`.
- TypeScript: accepts it (the pin makes no flow node for the `delete`).
- Ours (`submilli`): TS2532 at the read, the note naming `delete
  (o!.a)`: a `delete` of a prefix keeps TypeScript's narrowing (row
  `delete-element-narrowing`, `Proposed`) only for the prefixes
  `contains_matching_reference` reaches, which stops at the first `!`
  below the reference's own step (the pin's loop), so a deeper prefix is
  judged as a write. With `q!.a!.v` against `delete (q!.a)` it is kept.
  An over-refusal, consistent with the pin's containment. The same for a
  type query's qualified name (PRF-025 review round 4): `typeof o.a.v`
  past `delete o["a"]` reads the declared type (`let x: typeof o.a.v =
  null` type checks; the pin gives TS2322), as `contains_matching_reference`
  walks no qualified name.
- Fix: with row `delete-element-narrowing` (PRF-030 if the operator
  decides it, D-973), judge a `delete`
  of any prefix by `is_matching_reference` of each step, `!` skipped.
- Closed by PRF-029 (D-991): a `delete` of any prefix, at any depth and
  through `!`, and of a type query's path, passes
  (`Checker::is_path_or_prefix`;
  `a_delete_of_any_prefix_keeps_typescripts_narrowing`).

## I-842 — O-132's walk does not end at a static field's initializer

- Program (PRF-025 review round 4, 2026-12-21): `let g: string | number
  = "a"; function f(n: number): number { if (n === 0) { g = 5; return 0;
  } if (typeof g === "string") { class K { static x = f(0); } return
  g.length; } return -1; } f(1);`.
- TypeScript: accepts it; JavaScript: `f(1)` evaluates `K`, whose
  initializer runs `f(0)` (`g = 5`), then reads `(5).length`:
  `undefined` where the type is `number`.
- Ours (`submilli`): accepts it, as TypeScript: a class's static field
  initializers at its evaluation are row `implicit-calls`' (`Proposed`,
  TypeScript's behavior until the operator decides). A method's computed
  name holding the call does end the narrowing.
- Note: PRF-025 makes a static field's initializer a call node of its
  range on the enclosing flow (O-136, `tree_walk.rs`); O-132's walk
  (`hook_call_endings`, `own_calls`) does not read it. Once
  `implicit-calls` is approved, O-132 can end there by listing the
  initializer's calls as the range's.
- Owner: PRF-030 (D-968), on the operator's decision of `implicit-calls`.

## I-843 — No note names the cause of a read the flow rows of PRF-026 widen

- Program (PRF-026): `function f(k: number): number { let s: string |
  number = 1; switch (k) { case (s = "x", 5): break; } const n: number =
  s; return n; }`: `submilli` mode reports TS2322 at `n` with the
  declared type `string | number`, and no note names the `case` test's
  assignment (row `case-test-assignment`, O-187) as the narrowing that
  was not kept; nor does a read that a `??` condition no longer narrows
  (O-128, `if (p ?? false) { } else { p.toFixed(); }`: TS18047) name the
  `??`, nor one a finished loop analysis widens (O-130) the loop.
- TypeScript: accepts both programs, with no diagnostic.
- Ours: the pin's diagnostic for the wider type, with DIA-003's
  possibly-null repairs where they apply, and no note of the row.
- Fix: a `Note` naming the write of the `case` test (and its repair:
  assign the variable before the `switch`), the `??` condition (repair:
  an explicit comparison, `(p ?? false) !== false`, or a test of the
  variable itself), or the loop, as O-127's and O-136's notes name a
  call (`hints::narrowing`).
- Closed by PRF-029 (D-991): each has its row's note, with the `case`'s
  write, the `??` or the loop as a related location
  (`hints/tests_narrowing.rs`, `a_read_past_a_cases_test_…`,
  `a_read_a_coalescing_condition_…`, `a_read_a_loops_later_turn_…`). (The
  `??` program above is an error in TypeScript too, where `p` is `null` in
  that branch; the test's is one TypeScript accepts.) A loop's note is left
  out where another variable's loop, or another read's order, gives the
  wider type: I-862.

## I-844 — A jump out of a `try` block does not see its `finally`'s assignments

- Closed (D-995): the operator kept TypeScript's flow (O-198, row `finally-jump-narrowing` dropped).
- Program (PRF-026 review round 1, behavior): `function f(c1: boolean):
  string { let z: string | number = 2; L: { try { if (c1) { break L; } }
  finally { z = "a"; } z = 2; } const q: number = z; return typeof z; }`.
- TypeScript: accepts it, `z` a `number` at `q`; JavaScript: `f(true)`
  is `"string"` (the `finally` runs on the way out of the block).
- Ours (pin, base and `submilli` mode): as TypeScript. The pin's binder
  (`bindTryStatement`, `binder/binder.go`) routes a `return` and an
  exception through the `finally` (its `finallyLabel`), but a `break` or
  `continue` gives its target the flow at the jump.
- Recorded as the `Proposed` row `finally-jump-narrowing`
  (`docs/divergences.md` §7, rule 4); TypeScript's behavior until the
  operator decides.
- Owner: PRF-030, on the operator's decision.

## I-845 — The pin's flow walk is exponential in some nestings of loops

- Programs (PRF-026 review round 1, rust; release builds of the base
  `1aab89a46`, which is the pin's walk in `submilli` mode):
  - `l{i}: while (c()) { try { <inner> } finally { for (;c();) { x = x;
    if (c()) break l{i}; } } }` nested N deep: N = 10 0.38 s, N = 12
    32 s, about ten times per level;
  - the same with no `try` (`l{i}: while (c()) { <inner> for (;c();) {
    x = x; if (c()) break l{i}; } }`): N = 10 0.34 s, N = 11 6.1 s;
  - the `finally` form with no inner loop: N = 10 35 s;
  - `do { <inner> y = z; z = x; } while (c());` nested 24 deep with
    `x = y;` innermost: 17 s;
  - `while (c) { if (a === b) … }` nested 40 deep over two variables, of a
    written type or none, past 60 s at the base too (PRF-027's review,
    round 2).
- TypeScript: accepts each; the pin's walk asks each loop again from
  each path (its first antecedent incomplete, so nothing is cached).
- Ours: PRF-026's kept loop types make the first three fast in
  `submilli` mode (N = 12: 0.02 s; N = 16 of the `finally` form 0.2 s,
  N = 18 past 100 s); the `do` form ends in `Counter::FlowLoopWork`
  (D-974) after the pin's 17 s, since past the limit the walk is the
  pin's.
- Widened (PRF-026 review round 10, performance): the pin's own cost of
  a rotation whose assignments pass an array literal of E elements, every
  other one a rotated variable (`h(y, [1, y, 1, y, …])`), grows steeply
  in E (3 levels: 0.13, 1.23 and 15.7 s at E = 20, 40 and 80; past 120 s
  at E = 400). With PRF-026 it meets `Counter::FlowLoopWork` and the walk
  is the pin's from there, which, from the state the charged analyses
  left, may cost more than the base: 8 levels and E = 90 take 50 s
  (`STC0002`) against the base's 28 s, E = 80 19 s against 18 s (the
  steps past the latch pay no account since D-983; the time is the
  pin's checks, sampled).
- Fix: a work budget on the flow walk (a `Limit` where the pin would
  spend without bound), with HRD-002's adversarial closure.
- Owner: HRD-002.

## I-846 — A long `||` chain of `??` conditions with element reads is cubic

- Program (PRF-026 review round 1, rust): `declare const p: (boolean |
  null)[]; let x: string | number = 1; if ((p[0] ?? typeof x ===
  "string") || (p[1] ?? typeof x === "string") || …) { x; }` with n
  operands.
- TypeScript: accepts it.
- Ours: about cubic in n in both modes: 1,000 operands take 22 s at the
  base and 2.5 s with PRF-026 (row `coalesce-condition-narrowing` walks
  no `??` condition's branches); 3,000 take more than 60 s in both.
- Widened (PRF-026 review round 3, rust): long `||` chains are cubic in
  the pin itself, with no `??` and no element read. `if (!(a{i % 50} ||
  b) || …)` with 1,000 operands takes 26.4 s at the base and 30.0 s with
  PRF-026 (both end in TS2563); `!(a{i % 50} ?? b)` takes 24.5 s at the
  base with 1,000 operands and 106 s with 3,000, and 2.8 s and 88 s with
  PRF-026 (no diagnostic).
- Widened (PRF-026 review round 7, rust): in a loop, `declare const a:
  (number | undefined)[]; export function f() { let x: number |
  undefined; while (a[0]) { if ((a[0] ?? x) || (a[1] ?? x) || …) { … } }
  }` takes 1.4 s at the base and 0.2 s with PRF-026 at 400 operands, 9.2
  s and 0.7 s at 800, 23.9 s (TS2563) and 5.8 s (no diagnostic) at
  1,600, and more than 60 s in both at 3,000: the cube is the pin's, and
  the row only lowers its constant.
- Diagnostics: where the pin's walk of such a chain ends in TS2563 (the
  function too large for control flow analysis), `submilli` mode, whose
  `??` conditions are bound as values (row `coalesce-condition-narrowing`,
  O-128), may give none: 1,600 operands above, and `if ((p ?? false) ||
  (p ?? false) || …)` with 4,500 operands (TS2563 at the base, none with
  PRF-026, both in 0.9 s). Recorded on the row.
- Fix: with HRD-002's work budgets (the walk over the chain's element
  references and operands).
- Owner: HRD-002.

## I-847 — A loop inside a `finally` is typed from the `try`'s normal completion only

- Closed (D-995): the operator kept TypeScript's flow (O-199, row `finally-loop-narrowing` dropped).
- Program (PRF-026 review round 2, behavior):
  `function f(c: boolean): string { let y: number | boolean = true; let
  acc = ""; let i = 0; while (i < 2) { i = i + 1; try { if (c) { throw
  new Error("e"); } y = 1; } finally { let k = 0; while (k < 1) { k = k
  + 1; const n: number = y; acc = acc.concat(n.toFixed(1)); } } } return
  acc; }`.
- TypeScript (tsc 6.0.3, the pin, the base and `submilli` mode alike):
  accepts it, `y` a `number` at `n`; JavaScript: `f(true)` throws
  `TypeError: n.toFixed is not a function` (`y` is `true` there).
- Cause: the walk types the `finally` block once from the `try`'s normal
  completion (a reduce label, `FlowState::reduce_labels`, Go
  `flow.go:181-183`), and caches the inner loop's type
  (`flow_loop_cache`) by a key that ignores the reduce label; the cached
  type is then read for every path into the `finally`. Not
  `finally-jump-narrowing` (I-844): no jump.
- Recorded as the `Proposed` row `finally-loop-narrowing`
  (`docs/divergences.md` §7, rule 4); TypeScript's behavior until the
  operator decides. 8 of 2,000 of the review's fuzzed `try`/`finally`
  programs were unsound at run time in the base and the candidate alike;
  the one minimized is this shape, the others unclassified (some may be
  I-844's).
- Owner: PRF-030, on the operator's decision.


## I-848 — A primitive that `Array.isArray` narrows to an intersection with an array has members the lowering refuses

- Programs (found by PRF-027's probes, 2026-12-22): `function f(x: string
  | readonly string[]): string { if (Array.isArray(x)) { return x.map((s)
  => s).join(","); } return x; }`, and `x.length` of a `number | readonly
  number[]` in the same branch; from the corpus,
  `compiler/narrowingAssignmentReadonlyRespectsAssertion.ts`.
- TypeScript: accepted. `Array.isArray(x)` is `x is any[]`, and a
  `readonly` array is no `any[]`, so the branch's type is `(string &
  any[]) | (readonly string[] & any[])`; only arrays reach it.
- Ours: STC0025, "a `CallExpression`" and "the member `x.length` of a
  union of types", as at the review base: the lowering has no reading of
  an array's member on the primitive. `x.push(…)` lowers, its call on the
  primitive's group a call of `undefined`.
- By an index or a pattern, an internal failure, as at the base (PRF-027's
  review, round 1): `if (Array.isArray(x)) { return String(x[0]); }` of an
  `x: number | readonly string[]` ("the typed AST is invalid: a cast that
  is no view of a held receiver"; JavaScript: the element), `a[0]` of a
  `number & string[]` ("a cast that is no view through a bound"), `const {
  0: v } = a` of a `number & [string, string]`.
- Row `brand-member` (O-135) leaves such an intersection alone: no
  primitive value is one, so its members are the array's.
- Owner: INT-131: the primitive's group of such a read throws (a `Cast`
  of `undefined` to the member's type, as `undefined!`), since no value
  reaches it.

## I-849 — An equality with a `NaN` enum member narrows it away

- Closed (D-995): the operator kept TypeScript's behavior (O-200, row `nan-literal-equality` dropped).
- Programs and results: row `nan-literal-equality` of
  `docs/divergences.md` (`Proposed`, PRF-027): `if (e === E.A) { return
  null; } return e;` gives `NaN` at `E.B`, and a `switch` over the
  members, `NaN` among them, runs off its end where TypeScript finds it
  exhaustive (`undefined` at `string` in JavaScript, a `TypeError` in the
  back end). TypeScript's own unsoundness; the compiler keeps
  TypeScript's behavior until the operator decides.
- Owner: PRF-030, on the operator's decision.

## I-850 — A brand's phantom member read through a type parameter has the member's type

- Closed (D-995): the operator kept TypeScript's behavior (O-201, row `generic-brand-member` dropped).
- Programs and results: row `generic-brand-member` of
  `docs/divergences.md` (`Proposed`, PRF-027): `get(id, "__brand")` of a
  `get<T, K extends keyof T>(o: T, k: K): T[K]`, and `x.__brand` of an `x:
  T & { __brand: "id" }`, give `undefined` at `"id"` in JavaScript and in
  the back end. TypeScript's own unsoundness; the compiler keeps
  TypeScript's behavior until the operator decides.
- Owner: PRF-030, on the operator's decision.

## I-851 — An element access of a brand by a key of a type parameter is not lowered

- Program (found by PRF-027's probes, 2026-12-22): `type Id = string & {
  __brand: "id" }; function f<K extends "__brand">(x: Id, k: K): string {
  return String(x[k]); }`.
- TypeScript: accepted; JavaScript gives `"undefined"`.
- Ours: STC0025 "an element index of type `K`", as at the review base.
- Owner: INT-131, with the other element keys of a type parameter.

## I-852 — A read of a brand by a key of many members costs the members times the keys, once a key type

- Program (PRF-027's review, round 1): `type R = K & { [P in K]: 1 }` with
  `K` a union of 10,000 string literals, `declare const r: R; declare
  const k: K; export const v = r[k];`: 3.5 s at the base, 16 s with row
  `brand-member`, which asks each value of `R` for each key. The answer is
  kept by the constraints of the receiver and of the key, so more reads,
  and more generic functions over one brand, cost nothing (five reads: 3.5
  s and 16 s). The pin's union limits bound it.
- Owner: HRD-002: the values of one object part share its members.

## I-853 — A cast of a `NaN` enum member to a brand of it stops at run time

- Program (PRF-027's review, round 1, 2026-12-22): `enum E { A = 0 / 0, B
  = 1 } const x = E.A as E.A & { t: 1 }; console.log(String(x));`.
- TypeScript: accepted; JavaScript: `NaN`.
- Ours: "TypeError: type mismatch: expected E.A & { t: 1 }, got number",
  as at the review base. `n as E.A` of a `NaN` and `E.B as E.B & { t: 1 }`
  run right, so the check of the intersection's literal part compares
  `NaN` by `===`, in the plan the lowering writes or in the back end: not
  determined.
- Owner: PRF-006 (casts): find which, and record an upstream defect as
  one.

## I-854 — A narrowed read past an error of its receiver is an internal failure beside the error

- Program (PRF-027's review, round 2, 2026-12-22): `type B = (string & {
  k?: { a?: number } }) | { k?: { a?: number } } | undefined; function f(x:
  B): string { if (x.k !== undefined && x.k.a !== undefined) { return
  String(x.k.a); } return "n"; }`.
- TypeScript: TS18048 "'x' is possibly 'undefined'" three times.
- Ours: the same, and "internal compiler failure during Infer: … a
  narrowed read's path is not the reference its source reads", as at the
  review base. With no `undefined` in `B`, or `x.k` alone, the lowering is
  right.
- Owner: INT-131 (the lowering of programs with errors, D-235): the
  dispatch of a receiver whose `undefined` the error covers is no read of
  the path.

## I-855 — A fresh literal nested two levels deep at a union is rejected by row `writable-member-invariance`

- Program (PRF-027's behavior fix check, 2026-12-23): `declare function f(x:
  number | { d: { a: { b?: string } } }): string; f({ d: { a: { b: "s" } }
  });`.
- TypeScript: accepted; the row (O-21, PRF-020) says a fresh literal
  relates as TypeScript's "at a union's members too".
- Ours: TS2345 naming the row, as at the review base. One level less
  (`h({ d: {} })` at `number | { d?: { b?: string } }`) and a target that is
  no union are accepted.
- Owner: PRF-030: an over-refusal of the profile's own rule on a common
  form (an options object at a union).

## I-856 — A getter read through a type that declares a property keeps its narrowing

- Closed (D-995): the operator kept TypeScript's behavior (O-197, row `getter-behind-property-view` dropped).
- Program (found by PRF-028, 2026-12-23): `interface P { p: string | null }
  class C { n = 0; get p(): string | null { this.n = this.n + 1; return
  this.n === 1 ? "a" : null; } } function f(x: P): number { if (x.p !==
  null) { return x.p.length; } return 0; }`, `f(new C())`.
- TypeScript: accepts it. JavaScript: a `TypeError`, as the second read of
  `x.p` gives `null`.
- Ours: TypeScript's, in both modes. Row `getter-narrowing` (O-38) rejects
  the same read of a `C`, whose type says the member is a getter; `P` does
  not. Row `getter-behind-property-view`, `Proposed`.
- Owner: PRF-030, if the operator decides the row.

## I-857 — STC0079 rejects uses that take the read's type before the test

- Programs (PRF-028's behavior review, 2026-12-23), each past a test of
  `xs[0]` (`(string | null)[]`) or of a getter `c.g`: `this.last = xs[0]`
  where `last: string | null` and nothing reads `this.last` after it;
  `const t: string | null = xs[0]` likewise; `return { ok: true, v: c.g }`
  at a union of object types told apart by `ok`; `return c.g` in an arrow
  whose type its variable's annotation gives; `xs[0] satisfies string |
  null`; `({ g: u } = c)` into a `u: unknown`; `case o.v === "a":` after
  `case isNum(o.v):` in a `switch (true)`; `JSON.stringify([c.g, 1])` and
  `` `${[c.g].length}` ``; `len(xs[0] as string)`; `return c.g ?? "d"` of a
  getter tested not to be `null`; `kind === "a" && o.s.kind === "a"` with
  `kind` kept before a call; a field two classes share, read past an
  `instanceof`.
- TypeScript: accepts them. Ours: STC0079, though each takes the type
  before the test (D-989: a union a later assignment narrows, an inferred
  return, a literal at a union, a pattern, a walk that ends at a `switch`,
  the round 2 review's criterion).
- Fix: follow the reads after the store, the literal's discriminants and
  the target's type.
- Owner: PRF-030.

## I-858 — Past a budget of flow queries a path a predicate names is rejected

- Program: 400 functions, each `if (isNum(o.v)) { t++; } if (typeof o.v !==
  "number") { return 0; }`, 60 joins, `return o.v + 1`
  (`a_program_past_the_rules_flow_queries_is_over_refused_and_no_more`).
- TypeScript: accepts it, and so do we to about 270 functions. Past the
  rule's 16,384 queries per program (`narrowing_rules/predicates.rs`) each
  later read is STC0079: an error that depends on the code before it. The
  walk before a function called where it is written has the same bound at
  4,096 (`callables.rs`).
- Fix: with HRD-002's work budgets, price the queries by what they walk, or
  record the unstable narrowing in the flow walk itself.
- Owner: HRD-002.

## I-859 — A write of a member a class lacks through a narrowed value that is no literal `this`

- Decided (D-995): approved as O-195 (row `narrowed-view-member-write`); PRF-030 builds it.
- Program: `class C {} class D extends C { z = 4; } function f(c: C): void {
  if ("z" in c) { c.z = "s"; } }`, `f(new D())`; the same through `const me =
  this`.
- TypeScript: accepts it. JavaScript: `D`'s `z: number` holds `"s"`; the
  back end the same.
- Ours: TypeScript's. Row `narrowed-this-member-write` (O-173) rejects it
  of a literal `this` alone. Row `narrowed-view-member-write`, `Proposed`.
- Owner: PRF-030, if the operator decides the row.

## I-860 — Many `switch` statements in one function, and `const` conditions of one another, take minutes

- Programs (PRF-028's rust review; the base and `pin` mode alike): 300
  consecutive `switch (z)` statements of 40 clauses in one function
  (250 KB), over 120 s; a chain of `const`s that each `&&` 200 copies of
  the one before, four deep, over 120 s.
- The first is the flow walk through each statement's clauses for each
  read, the second TypeScript's inlining of aliased conditions, five levels
  deep. Both end.
- Row `stable-predicate-reference` (`narrowing_rules/predicates.rs`) adds to
  such a chain: 300 `const k = o.s_i.kind` of `readonly` members, one `const`
  that `&&`s them and 300 tests of it take 21 s where the base takes 7 s.
- Fix: HRD-002's work budgets.
- Owner: HRD-002.

## I-861 — Reads in the clauses of a `switch` whose tests write a property cost the clauses squared, or cubed

- Program (PRF-029, 2026-12-23): `if (o.v !== null) { switch (k) { case (q.w =
  0): s = s + (o.v ?? 1); break; case (q.w = 1): … } }` with `n` clauses:
  0.25 s at 1,000, 0.86 s at 2,000, 3.5 s at 4,000 (PRF-028: 0.07 s at
  4,000, where every read's walk ended at the nearest test, wrongly,
  I-838).
- Cause: each read's walk passes the call node of each earlier test, one by
  one: `past_path_writes` skips a run of calls and writes at once, but not a
  range that holds a write, which is asked for each path (`range_end`).
- The same for many `if (a ?? b)` before many reads (2,000: 0.6 s to 1.7 s),
  whose condition nodes TypeScript walks as often, up to its own limit
  (TS2563); and for many `q[k] = …` before many reads of a path.
- Cubic where the clauses fall through (round 3 of its rust review): `n`
  clauses `case (q.a[k] = c): { const z: string = o.v; }` with no `break`
  after a test of `o.v`: 0.40 s at 200, 3.4 s at 400, 29.5 s at 800 (34 KB; the
  base 0.07 s, whose walk ended at the nearest test): each read walks the
  tests before every earlier clause again.
- Fix: index the ranges of a run by what they write, as its writes are.
- Owner: HRD-002.

## I-862 — A read a finished loop widens through another variable has no note of row `loop-incomplete-narrowing`

- Program (PRF-029, 2026-12-23): the first ways of row
  `loop-incomplete-narrowing`, whose wider member comes to the read from
  another variable's loop type or through a join's cached type
  (`loop_condition_hook_tests.rs`, `a_loops_cached_type_…`): of its eight
  programs of a changed read, three have the note and five none. No program
  whose read the row does not change has one.
- The error itself is the pin's, at the wider type, with its own repairs.
- Cause: the note compares the read's type with that of a second walk whose
  loops are typed as the pin types them (`settle_walk_notes`). TypeScript's
  narrower type there came from the order in which its check asked other
  reads, which the second walk, made after the check, does not repeat.
- Fix: keep the pin's own type of each loop beside the finished one as the
  check runs.
- Owner: PRF-030.

## I-863 — A write of a namespace's export by its bare name through an assertion does not end its qualified path

- Program (PRF-029, 2026-12-23): `namespace N { export let g: string | null =
  "a"; export function f(): string { if (N.g !== null) { (g as string |
  null) = null; return N.g; } return ""; } }`.
- TypeScript: accepts it. JavaScript returns `null`.
- Ours: TypeScript's behavior, as in the base. Row
  `path-narrowing-across-calls` (O-136) ends the path at `g = null` (a flow
  node of the pin's, D-991), but the binder makes a write node of a property
  access only (`Binder::note_write`).
- Fix: a write node of an identifier written through an assertion.
- Owner: PRF-030.

## I-864 — Past the limit of a loop's analyses the check may run long

- Program (PRF-029's rust review, 2026-12-23; the base alike): 8 nested
  `do … while` loops whose bodies hold `if ((x === y) || d) { y = x; }` for
  three variables of a union type, each assigned from the next: STC0002
  (`MAX_FLOW_LOOP_WORK`) after about 16 s; 16 levels, over 25 s.
- Cause: once `Counter::FlowLoopWork` latches, the walk goes on as the
  pin's, whose nested loops with such conditions multiply; TypeScript's own
  check of the program does.
- Fix: end the check's walks where a limit latched, as the walks for notes
  end past their allowance (`Checker::note_work_spent`).
- Owner: HRD-002.

## I-865 — Nested flow questions overflow the stack past the walk's limit

- Program (PRF-029's rust review, round 2, 2026-12-23): one loop of K
  statements `v_i = v_{i+1};` of variables with no annotation of their
  value, then 900 `if (c) { i = i + 1; }`. The base's CLI overflows its 1 GiB
  stack at K = 1,000; since PRF-029's smaller frames K = 1,150 checks, and
  K = 1,200 overflows.
- Cause: the pin's limit of 2,000 is one walk's. The question of each next
  variable is a walk of its own from depth 0, so the depth is K times the
  joins.
- Fix: a depth budget that nested walks share, measured at the documented
  stack size (`FlowState::depth` started from the asking walk's).
- Owner: HRD-002.

## I-866 — A key that TypeScript names only by its flow walk names no one property

- Program (PRF-029, 2026-12-23, D-993): `function f(o: B, p: B, kk: "v" |
  "w"): string { if (o.v === null) return ""; if (kk === "w") { const k = kk;
  p[k] = null; } return o.v; }`. The same for any `const` whose initializer
  has a literal's type that no declaration states: a narrowed variable or
  path, a conditional of one literal, a generic call's result. So is a member of an `as const` object of more than
  256 properties (the budget of `written_types.rs`, D-992).
- TypeScript: accepts it, `k` of the type `"w"`. Ours: TS2322, by row
  `path-narrowing-across-calls` (O-136, a write by a key that is no literal);
  the base accepted it.
- Cause: the name is a flow walk's answer, which within a loop's analysis is
  of the union so far; the base kept such a name for good and accepted
  unsound programs.
- Fix: name the key by the walk where no analysis is unfinished and no
  question of the key is open, and ask again elsewhere.
- Owner: PRF-030.

## I-867 — An enum's member with no initializer is a key of its own name

- Closed (D-995): the operator kept TypeScript's naming (O-202, row `enum-member-key-name` dropped).
- Program and results: row `enum-member-key-name` of `docs/divergences.md`,
  `Proposed`: `t[E.A] = 1` narrows `t.A`, though it writes `t[0]`.
- TypeScript's own unsoundness, kept in both modes until the operator
  decides (rule 4).
- Owner: PRF-030.
