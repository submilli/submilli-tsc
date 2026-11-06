# Known defects

Defects found outside the current issue's scope. Each entry: ID, minimal
repro, observed behavior, the pin's behavior, owning issue. The issue that
fixes an entry removes it in the same change. IDs are never reused.

## I-003 — A build info diagnostic with a negative position panics

- Repro: a valid `.tsbuildinfo` of an incremental project whose
  `semanticDiagnosticsPerFile` entry has a diagnostic with `"pos": -5,
  "end": 3`; run `tsgo -p tsconfig.json` again so that the diagnostic is
  reported from the build info (found by the DEL-001 review, 2026-10-28; the
  base `794113e5` and the candidate behave the same).
- Observed: panic "index out of range [-1]" at
  `crates/submilli-tsc/src/scanner_util.rs:1621` (the line and column of the
  position), with or without a `source` field.
- Pin behavior: Go gets line -1 from `scanner.ComputeLineOfPosition`
  (scanner.go:2656) and panics on `lineMap[line]`; the port reproduces that
  panic on purpose (`go_panic` in `ecma_utf16_character_of_line_position`).
  It is a Go-emulation panic on input, which the product must not have.
- Owner: DEL-004 deletes incremental build info; if it is still read by then,
  SAF-006 makes the position conversion fallible.
- Resolved by DEL-004 (2026-10-29): the incremental program and its build
  info reader are deleted, so no diagnostic is read from a build info. The
  position conversion itself is SAF-006's.

## I-004 — A build info diagnostic with an unknown message key panics

- Repro: a valid `.tsbuildinfo` of an incremental `noEmit` project whose
  `semanticDiagnosticsPerFile` entry has a diagnostic with a `messageKey`
  that is not in the catalog (for example `floatingEffect_377001`, as a
  tsc-rs build before its effectfix2 fix wrote with the Effect plugin on);
  run `tsgo -p tsconfig.json` again so that the diagnostic is reported from
  the build info (found by the DEL-002 review, 2026-10-29).
- Observed: `panic: Unknown diagnostic message: <key>` at
  `crates/submilli-tsc/src/diagnostics_loc.rs:242` when the diagnostic is
  printed; exit 2. The base `f7777c38` panics the same way on any unknown
  key, and also rebuilt (did not reuse) a file that had an `effect` member;
  since DEL-002 (D-035) such a file is reused, as tsgo at the pin reuses it.
- Pin behavior: Go `diagnostics.Localize` (diagnostics.go:88) panics with
  the same message; `tsctests::build_info_corrupt::unknown_message_key_panics_when_printed`
  pins it. It is a Go-emulation panic on input, which the product must not
  have.
- Owner: DEL-004 deletes incremental build info; if it is still read by then,
  SAF-006 makes the lookup fallible.
- Resolved by DEL-004 (2026-10-29): the incremental program and its build
  info reader are deleted, so no message key is read from a build info.
  The lookup itself is SAF-006's.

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

## I-014 — A `package.json` import that maps to itself overflows the stack

- Repro: `package.json` with `{"name":"p","imports":{"#a":"#a"}}` beside `a.ts` with
  `import {v} from "#a";`, checked with `submilli-tsc check a.ts` (found by the ARC-005
  review, 2026-11-02).
- Observed, on the base and on ARC-005 alike: "has overflowed its stack", exit 134, in
  0.14 s at 1.1 GB resident. The recursion is `load_module_from_target_export_or_import`
  (`frontend/module/resolver.rs`). A chain `#a0` to `#a1` and on passes to about
  318,000 entries.
- Pin behavior: `resolver.go:961` has the same recursion with no guard; read, not run.
- Owner: SAF-006, which frees the loader of panics, with SAF-002's depth budget.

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
  SAF-006 for the front end and the program, SAF-007 to SAF-014 for the checker)
  converts its source-keyed maps to `KeyedHashMap` or `KeyedHashSet`
  (`submilli_tsc_core::hashing`) with the program's keys, measuring hot ones. SAF-003
  converted the scanner's number caches and the regular-expression group maps
  (D-070); the parser has no other text-keyed map. SAF-004 (D-071): the tree's
  identifier set (`FileCaches::identifier_sets`, which the printer's unique-name
  check reads) is keyed; the name table and the declaration map stay unkeyed, as no
  production code reads them (I-019); `ProgramFiles::by_path` is the program's
  (SAF-006).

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
  instructions, where the bind alone takes 0.03 s (the first ends in the binder's
  work limit before rendering since SAF-005; the second, with checker diagnostics,
  does not).
- Observed: `get_ecma_line_and_utf16_character_of_position`
  (`scanner_util.rs`) walks from the start of the line for each rendered
  diagnostic, so n diagnostics on a line of length L cost n × L.
- Pin behavior: the same walk (Go `GetECMALineAndCharacterOfPosition` counts
  UTF-16 units from the line start); read from the source, Go not run.
- The same review round 8 measured the cost of a diagnostic once made: one
  million strict-mode diagnostics (8 MB of `static;`) take 36 G instructions and
  1.03 GB in the CLI to collect, sort and render (about 26,000 instructions each),
  where the bind takes 0.1 s; so about 11 MB of such input passes the crash
  corpus's slow line. Base not measured.
- Owner: SAF-006 (the position conversion left in `scanner_util`, I-003, D-070),
  bounding the walk or charging it, with a test on a long line; and a budget for the
  diagnostics a program collects (count and bytes), with HRD-002.

