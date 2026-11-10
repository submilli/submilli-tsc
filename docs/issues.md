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
- Also (the INT-002 review, round 9): a message may name a type of the
  internal file no program can write (`xs.flat(25)`: "`FlatDepth |
  undefined`"); DIA-002's help names the constraint instead.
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
  advice the same way; and a message may print the `Array.isArray`
  overload's conditional type
  (`T[] | (T & (T extends readonly unknown[] ? T : unknown[]))`, where
  upstream prints `T[] | (T & unknown[])`), also a type no program can
  write.
- Also (the INT-002 review, round 12): a message names the renderer's own
  types, `__submilli_hidden_1_Token` (a class of a type-only package or a
  hidden type) and `__submilli_unresolved_0_K` (a placeholder, D-104);
  DIA-002's help names the declaration instead.

## I-029 — Upstream's method-specific typing beyond the declarations

- Repro: through the API, `const rows: number[][] = [[1]];
  rows.concat([1, 2]);`, `const s: string = JSON.stringify(f)` for a
  function `f`, `const p = JSON.parse;` (found by INT-002, 2026-11-08).
- Observed: accepted as TypeScript types them from the rendered
  declarations (D-105 mirrors `flat`, the callback-predicate narrowing of
  `filter`/`find`/`findLast` and `Set#intersection`, not these).
- Pin behavior: accepted (lib.es5); upstream rejects a `concat` of arrays
  as elements (`reject_concat_arrays_as_elements`), types `JSON.stringify`
  of a value that may be `undefined` or a function as `string | undefined`
  and rejects a `void` argument (the internal file's `stringify(value:
  unknown)` accepts it, as the base's library did)
  (`json_stringify_may_return_undefined`), and rejects intrinsics used as
  values (row `product-intrinsics`). Also (found by the INT-002 review,
  round 10), each accepted here as TypeScript types the declarations and
  rejected by upstream: `const xs: number[] = Array.from({ length: 2 })`,
  `Array.from<number>({ length: 2 })`, `Array.from({ length: 2 }, (v:
  number) => v)` and `Array.from(al)` for `interface AL { length: number }`
  (`expect_error_array_from_array_like_*.ts`,
  `expect_error_array_from_interface_array_like.ts`: the array would hold
  `undefined`, so a `number[]` can hold it at run time; the base's library
  accepted these too); a tuple's mutators `p.pop()`, `p.shift()`,
  `p.splice(0, 1)` (`expect_error_tuple_mutators.ts`); `llm.call("m", "p")`
  without its type argument and `session.get<unknown>` (row `host-generics`,
  `llm_call_needs_type_argument.ts`, `session_get_unknown.ts`); and
  `Object.assign` of index signatures of different key and value types
  (`expect_error_record_compose_assign.ts`); also `expect_error_array_from_keyed_array_like.subm` (`Array.from` of an array-like with a string index signature: "doesn't read the keyed entries"), `expect_error_tuple_push.subm` and `expect_error_tuple_sort.subm` ("cannot call `push` on tuple").
- Owner: PRF-009 (prelude and stdlib rules, with `product-intrinsics` and
  `named-iterator-protocol`): a hook per rule, each a row of
  `docs/divergences.md`.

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

## I-033 — `Object`'s members are accepted on every object type

- Repro: through the API, `interface Point { x: number }` and
  `function f(p: Point, m: Map<string, number>, g: () => void, i:
  Temporal.Instant)` with `p.toJson()`, `m.toString()`, `m.toJson()`,
  `g.toString()`, `i.toJson()` (found by the INT-002 review, round 4,
  2026-11-08; the base accepted the `toString` calls through `lib.es5`).
- Observed: accepted. The prelude's `Object` (`toString`, `toJson`) is the
  global `Object`, whose members the pin gives every object type.
- Pin behavior: `toString` accepted (lib.es5's `Object`), `toJson` unknown.
- Upstream: row `object-members` (`interface_routing`, the class vtable
  slots, `undeclared_interface_to_string` in infer/lookup.rs): "no method
  `toJson` on `Point`", and the like for each call above.
- Owner: PRF-009 (prelude rules): a hook rejecting a call of `Object`'s
  members on a receiver upstream does not give them, row `object-members`
  (D-110). The library cannot express it: TypeScript's apparent type of
  every object type is the one global `Object`.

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
- Owner: PRF-008 (classes): a hook rejecting the read of a property whose
  only accessor is a setter, a row of `docs/divergences.md`.
- Also (the fixture differential, I-047): a class or accessor with only a
  setter is rejected where a readable property is needed, upstream:
  `const b: Bag = new WriteOnly()` ("expected `Bag`, got `WriteOnly`"),
  `class C implements Bag { set note(v: string) {} }` and an inherited
  setter ("member `note` is write-only (no getter)"):
  `classes/issue_987_setter_only.ts` and four
  `property_regressions/expect_error_*write_only*.ts`. The pin relates the
  setter's parameter type. Same owner and hook.

## I-037 — A function is assignable to an object type of a `length`

- Repro: through the API, `const o: { length: number } = (a: number) =>
  a;` (found by the INT-002 review, round 6, 2026-11-08; the base accepts
  it through lib.es5's `Function`).
- Observed: accepted; the pin relates a function's apparent type, the
  global `Function`, whose `length` the internal file declares (D-105).
- Pin behavior: the same.
- Upstream: "expected `{ length: number }`, got `(arg0: number) =>
  number`".
- Owner: PRF-004 (relation hooks): a hook that turns a function source to a
  non-function object target false, a row of `docs/divergences.md`.

## I-040 — A callback's inferred type predicate narrows

- Repro: through the API, `const xs: (number | undefined)[] = [1,
  undefined]; const ys: number[] = xs.filter((x) => x !== undefined);`,
  and `xs.find((x) => typeof x === "number")` (found by the INT-002
  review, round 9, 2026-11-08; the base accepted them too).
- Observed: accepted; the pin infers the arrow's type predicate, and the
  predicate overloads (D-105) narrow by it.
- Pin behavior: the same.
- Upstream: narrows only by a declared predicate: "expected `number[]`,
  got `(number | undefined)[]`".
- Owner: PRF-009 (prelude rules): a hook rejecting the narrowing by an
  inferred predicate, a row of `docs/divergences.md`.

## I-041 — `import.meta` and a namespace used as a value are accepted

- Repro: through the API, `const m = import.meta;`, `const t = Temporal;`,
  `const d = Temporal.Now;`, `import * as fs from "submilli:fs"; type F =
  typeof fs;` (found by the INT-002 review, round 9, 2026-11-08; the base
  accepted them through `lib.es5` and `lib.esnext.temporal`).
- Observed: accepted.
- Pin behavior: the same.
- Upstream: "expected expression" for `import.meta`; "namespace `Temporal`
  cannot be used as a value".
- Since INT-013 (row `namespace-import-members`, STC0030) a namespace
  import used as a value is an error; `typeof fs` in a type stays accepted,
  where upstream's `resolve_typeof` reads no namespace import ("unresolved
  identifier `fs`"), as do `const t = Temporal;` and `Temporal.Now` of the
  prelude's namespaces (row `namespace-function-value`, PRF-009).
- Owner: PRF-001 (the syntax gate: `import.meta`) and PRF-008 (modules: a
  namespace in a type query), each a row of `docs/divergences.md`.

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
- Also (INT-013 review, round 1, 2026-11-09): `const n: number = G;` for a
  namespace import `G` gives the pin's TS2322 and STC0030 "namespace `G`
  cannot be used as a value" (D-147); and (round 8) the pin's error under
  its reading of a name beside STC0034 or STC0035 (TS2554 for a
  type-only `isNaN` called with an argument, TS2339 for `Math.abs` of a
  class imported as `Math`, TS2359 for `instanceof` a namespace).
- Owner: DIA-001 (structured diagnostics): relate the pin's diagnostic to
  the STC0027 (or STC0030) at its reference as a consequence, one root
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
- Owner: PRF-009 (with `named-iterator-protocol`): a hook that rejects
  array destructuring of a non-array iterable in `submilli` mode, a row of
  `docs/divergences.md`; spreads stay accepted.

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
- Owner: PRF-009: a checker rule per upstream's (`object_assign_result`,
  `enumerated_values`), a hook that only types, no row of acceptance;
  the false rejections go with it.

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

## I-045 — Constructors, methods and namespace functions are accepted as values

- Repro: through the API, `[1].map(String)`, `[1, 2, 3].filter(Boolean)`,
  `const f: (v: unknown) => string = String`; `[1].forEach(console.log)`,
  `const f = Array.isArray`, `const g = m.get`; `[1, 4].map(Math.sqrt)`,
  `const t = Temporal.Now.instant` (found by the INT-002 review, round 11,
  2026-11-08).
- Observed: accepted. The renderer gives a constructor's `@call` signature
  a call signature (`interface_method`), a method is a function-typed
  property, and a namespace member is a property of a namespace.
- Pin behavior: accepted (the base's `lib.es5` accepted all of them; the
  runtime cannot execute them).
- Upstream rejects each: "expected `(arg0: number, ...) => U`, got
  `StringConstructor`", "method `log` must be called — a method reference
  is not a value", "namespace function `Math.sqrt` is only valid in call
  position" (`spec.md` §2.2 and the namespace and constructor passages).
- Owner: PRF-009: rows `constructor-as-function`, `method-reference-value`
  and `namespace-function-value`, each a hook that only adds a diagnostic.

## I-046 — `toString` and `toJson` on an unconstrained type parameter are rejected

- Repro: through the API, `function f<T>(x: T): string { return x.toJson();
  }` (found by the INT-002 review, round 11, 2026-11-08).
- Observed: "Property 'toJson' does not exist on type 'T'." (the same for
  `toString`).
- Pin behavior: the pin gives an unconstrained type parameter no members;
  not measured at the base.
- Upstream accepts (`generics/tostring_on_t.subm`,
  `json/to_json_via_generic.subm`): every value has `toString` and
  `toJson`.
- Owner: PRF-009, with row `object-members` (I-033): the hook that decides
  where `Object`'s members apply also gives them to a type parameter, a
  relaxation the library cannot express.
- Also (the fixture differential, I-047): a value of type `unknown` has
  them upstream: `const n: unknown = 42; n.toString()` (`unknown/tostring.subm`,
  `json/to_json_field_override.subm`, `temporal_to_json.subm`); the pin
  reports TS18046 "'n' is of type 'unknown'". Same hook.

## I-047 — Differences from upstream's front end over its own fixtures

- Repro: upstream's 514 single-file interpreter fixtures at the pin, run
  through the API (found by the INT-002 review, round 11, 2026-11-08):
  291 that upstream accepts get an error here, 222 that it rejects are
  accepted here.
- Observed and triaged in `docs/research/2026-11-08-upstream-fixture-differential.md`:
  249 + 171 are covered by existing rows and issues (typed catch 157,
  `Iterator` for-of 50, untyped catch 21, the INT-008 rules, flag-gated
  forms, ...); 11 are harness artifacts; the rest fall in 38 groups no
  record named. The note gives each group's fixtures, upstream's message
  and a proposed owner:
  - Parser forms upstream accepts (function type in a union, a
    parenthesized arrow return type, newline-separated enum members, a
    reserved word as an import name, a raw newline in a string, `f<T,>()`),
    `"k" in` an `unknown`, a class or interface as a `Record`, a recursive
    `Record` alias, object spread typing, class overrides, `instanceof`
    an alias of a class, rest of an array pattern over a literal, parameter pattern padding, `new Map().set(...)` under
    an expected type (a loss against the base's `lib` through the
    prelude's `Map`), a spread's context, `x && y` for `x: {}`, TS2839,
    narrowing by an initializer, `typeof t[0]` on tuple unions, lone
    surrogates joined by a template, TS2869 as a warning (PRF-001, 002,
    003, 005, 007, 008, 009; `import type` of a value is row
    `type-only-import`, done by INT-013).
  - Rejections upstream makes that the pin does not: setter-only
    relations, override compatibility, assigning a method, `instanceof`
    of unrelated types, a closure capturing a `for` head's pattern
    binding, `new C` without parentheses, closure return rules, use before
    declaration (corrects the `tdz` row), spread operands, an enum as a
    value, a union of recursive functions, generic methods and bound generic functions, `typeof` of a local in a
    block type, a duplicate `case`, narrowing the pin does with less care
    (corrects the section 7 note), a predicate in an alias, and four
    compile limits (INT-005, INT-006).
- Pin behavior: accepts or rejects as the note's table says; the parity
  with upstream is the PRF and INT issues' work, one rule at a time.
- Owner: the issue named per group in the note. Its sizes (PRF-009 may
  pass the size rule with these) are decided when it is selected (an
  "acceptance parity" split is a recorded re-plan). INT-009's report lists
  what remains.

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
- Owner: DIA-002 (member and name hints): a message naming a module's
  program path names its `ModulePath` instead.

## I-060 — An empty export list is accepted

- Repro: `export {};` in a script or a package module, or `import {} from
  "./m"` of a module, through the API (found by INT-013, 2026-11-09).
- Observed: accepted, as the pin accepts them; a script's other export
  lists are STC0031 (row `script-export`, D-148); an empty import list is
  never a forgiven prelude import (`import {} from "temporal"` stays the
  pin's TS2307, D-146).
- Upstream: its parser rejects an empty list in any source ("empty export
  specifier list", `parse_export_from`; "empty import specifier list").
- Owner: PRF-008 (the module rows of §2): decide whether the empty lists,
  which TypeScript writes to make a file a module and which every file is
  here (D-092), are rejected as upstream rejects them.

## I-061 — A package module re-exports what it imports

- Repro: through `infer_package_checked`, module `n` = `import { v } from
  "./m"; export { v };` (or of a package's export, or of a namespace
  import) and `lib` importing `v` from `./n` (found by the INT-013 review,
  round 1, 2026-11-09).
- Observed: accepted, as the pin accepts it (the base too).
- Upstream: `resolve_package_export_statements` looks the name up in the
  module's own declarations (`export_symbol_from` over
  `current_module_symbols`), so it reports "module `n` does not export
  `v`"; only a forgiven prelude import is rejected here (STC0033, D-146).
- Owner: INT-007 (`PackageDeclaration` export): decide what a module's
  export list of an imported name exports, against upstream's declaration.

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
  global type; upstream's parser has no import attributes.
- Owner: PRF-001 (syntax gate): reject import attributes at the source
  with an STC diagnostic, as upstream cannot parse them.

## I-064 — A string import name is accepted

- Repro: through the API, `import { "Math" as Math } from "x";` (forgiven
  as a prelude import, row `prelude-import-noop`) or `import { "g" as g }
  from "@acme/calc";` (found by the INT-013 review, round 4, 2026-11-09;
  the pin accepts the syntax in every import).
- Observed: accepted; the forgiven import decodes the string's literal
  text as upstream would an identifier.
- Upstream: its parser takes an identifier name only (`parse_specifier_list`,
  `expect_identifier_name`), so a string is a parse error.
- Owner: PRF-001 (syntax gate): reject a string module export name in
  imports and exports.

## I-065 — A top-level `function assert` is called where upstream calls its intrinsic

- Repro: through the API, `function assert(x: number): void {}` then
  `assert(1);` (found by the INT-013 review, round 6, 2026-11-09; the base
  too).
- Observed: the program's `assert` is called (the pin's binding).
- Upstream: `infer_call` dispatches a bare `assert(…)` to
  `Intrinsic::Assert` unless a local scope holds the name; a top-level
  declaration is in `top_symbols`, so the intrinsic wins. An import named
  `assert` is STC0034 since INT-013 (D-151).
- Owner: PRF-009 (row `product-intrinsics`): reject a top-level
  declaration named as an intrinsic, or read it as upstream does.

## I-067 — A top-level class named as a prelude namespace hides it

- Repro: a script `class JSON { static stringify(x: number): string {
  return "z"; } }` and `console.log(JSON.stringify(1));`, or `class Math`
  with `Math.abs(-1)` (found by the INT-013 review, round 7, 2026-11-10;
  the base too).
- Observed: accepted; the class's static is called.
- Upstream: `shadows_namespace` sees no class (a class is a type there), so
  the prelude's `JSON` and `Math` are called (`submilli run` prints `1`).
  An import of a class under such a name is STC0034 since INT-013 (D-151).
- Also (round 8): `function Error(): number { return 1; }` and `e
  instanceof Error` call the function where upstream's `instanceof` reads
  the prelude's class, and `x instanceof f` of any function is accepted
  where upstream requires a class (`x instanceof L.f` of a namespace
  import's function too, round 9).
- Owner: PRF-009 (with I-065): reject a top-level declaration named as a
  prelude namespace, class or intrinsic, or read it as upstream does.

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

## I-058 — The command line checks roots of other extensions

- Repro: `submilli-tsc check d.json` (exit 0, nothing printed),
  `check bad.json` (JSON parse errors), `check m.mts` (checked as a
  source) (found by the INT-003 review, round 4, 2026-11-09; the base does
  the same).
- Observed: the pin's loader takes any supported extension as a root; an
  import reaches only `.ts` files since INT-003 (D-139).
- Pin behavior: the same.
- Owner: PRF-001 (the syntax gate decides what a Submilli source is):
  refuse a root that is not a `.ts` source, as the command line refuses a
  declaration file (D-142).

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
- Through the command line a `/// <reference path>` to a declaration file
  is refused since INT-003 (exit 2, D-139, D-142); one to a `.ts` file
  still loads it (found by the INT-003 review, round 1, 2026-11-09).
- On a file system that ignores case, `/// <reference path="./G.D.TS" />`
  loads `g.d.ts` under the name `G.D.TS`, which the pin reads as a source,
  not a declaration file: neither refused nor reported (found by the
  INT-003 review, round 5, 2026-11-09).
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
  which loses the sign of a zero result, is `NaN` for an infinite divisor
  and inexact for large quotients; an exact remainder (fmod) needs a host
  call or a longer sequence.
- Pin behavior: TypeScript types `%` as `number`; JavaScript computes the
  exact remainder.
- Owner: upstream (a note for the runtime team). Here row
  `remainder-operator` (PRF-003) rejects `%`; the lowering refuses it
  until then (D-169).

