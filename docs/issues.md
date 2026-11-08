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
